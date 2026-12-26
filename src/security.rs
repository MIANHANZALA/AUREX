//! Input validation and integrity helpers used by the download backend.

use sha2::{Digest, Sha256};
use std::fs::File;
#[cfg(not(windows))]
use std::fs::OpenOptions;
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};
use url::Url;

/// Opens a single file beneath `dir` and verifies the opened handle remains confined.
pub fn open_confined_file(
    dir: &Path,
    filename: &str,
    create_new: bool,
    truncate: bool,
) -> io::Result<(File, PathBuf)> {
    if filename.is_empty()
        || Path::new(filename).components().count() != 1
        || Path::new(filename)
            .components()
            .any(|c| !matches!(c, Component::Normal(_)))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "filename must be one path component",
        ));
    }
    reject_reparse_components(dir)?;
    let root = std::fs::canonicalize(dir)?;
    #[cfg(windows)]
    let file = windows_open_confined(&root, filename, create_new, truncate)?;
    #[cfg(not(windows))]
    let file = {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(create_new)
            .create(!create_new)
            .truncate(truncate)
            .open(root.join(filename))?;
        verify_handle_confined(&file, &root)?;
        file
    };
    let path = verify_handle_confined(&file, &root)?;
    Ok((file, path))
}

fn reject_reparse_components(path: &Path) -> io::Result<()> {
    let mut cursor = PathBuf::new();
    for component in path.components() {
        cursor.push(component.as_os_str());
        if let Ok(metadata) = std::fs::symlink_metadata(&cursor)
            && metadata_is_reparse_point(&metadata)
        {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "reparse-point directory rejected",
            ));
        }
    }
    Ok(())
}

/// Returns the final path of an open file handle after proving it is strictly below root.
pub fn verify_handle_confined(file: &File, canonical_root: &Path) -> io::Result<PathBuf> {
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        use windows::Win32::Storage::FileSystem::{
            BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_REPARSE_POINT,
            GETFINALPATHNAMEBYHANDLE_FLAGS, GetFileInformationByHandle, GetFinalPathNameByHandleW,
        };
        let handle = windows::Win32::Foundation::HANDLE(file.as_raw_handle() as _);
        let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
        unsafe { GetFileInformationByHandle(handle, &mut info) }
            .map_err(|e| io::Error::other(e.to_string()))?;
        if info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "reparse-point handle rejected",
            ));
        }
        let mut buf = vec![0u16; 32768];
        let len = unsafe {
            GetFinalPathNameByHandleW(handle, &mut buf, GETFINALPATHNAMEBYHANDLE_FLAGS(0))
        };
        if len == 0 || len as usize >= buf.len() {
            return Err(io::Error::last_os_error());
        }
        let final_path = PathBuf::from(String::from_utf16_lossy(&buf[..len as usize]));
        let final_path = normalize_windows_path(&final_path);
        let canonical = std::fs::canonicalize(canonical_root)?;
        let root = normalize_windows_path(&canonical);
        if final_path.parent().is_none_or(|p| !p.starts_with(&root)) {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "opened handle escapes confined directory",
            ));
        }
        Ok(final_path)
    }
    #[cfg(not(windows))]
    {
        let path = std::fs::canonicalize(file_path_from_handle(file)?)?;
        let root = std::fs::canonicalize(canonical_root)?;
        if path.parent().is_none_or(|p| !p.starts_with(&root)) {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "opened handle escapes confined directory",
            ));
        }
        let metadata = std::fs::symlink_metadata(&path)?;
        if metadata.file_type().is_symlink() {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "symlink handle rejected",
            ));
        }
        Ok(path)
    }
}

/// Commits a confined partial file without replacing an existing destination.
pub fn commit_confined_partial(partial: &Path, destination: &Path) -> io::Result<PathBuf> {
    let parent = destination.parent().unwrap_or_else(|| Path::new("."));
    reject_reparse_components(parent)?;
    let root = std::fs::canonicalize(parent)?;
    let partial_parent = partial.parent().unwrap_or_else(|| Path::new("."));
    reject_reparse_components(partial_parent)?;
    if std::fs::canonicalize(partial_parent)? != root {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "partial and destination must share a directory",
        ));
    }
    let partial_name = partial
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "invalid partial path"))?
        .to_string_lossy();
    let (partial_file, _) = open_confined_file(partial_parent, &partial_name, false, false)?;
    drop(partial_file);
    let stem = destination
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy();
    let ext = destination
        .extension()
        .map(|x| format!(".{}", x.to_string_lossy()))
        .unwrap_or_default();
    for i in 0u64.. {
        let candidate = if i == 0 {
            destination.to_path_buf()
        } else {
            parent.join(format!("{stem} ({i}){ext}"))
        };
        match std::fs::hard_link(partial, &candidate) {
            Ok(()) => {
                std::fs::remove_file(partial)?;
                return Ok(candidate);
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    unreachable!()
}

#[cfg(windows)]
fn normalize_windows_path(path: &Path) -> PathBuf {
    let s = path.to_string_lossy();
    let normalized = s
        .strip_prefix(r"\\?\UNC\")
        .map(|x| format!(r"\\{x}"))
        .or_else(|| s.strip_prefix(r"\\?\").map(str::to_owned))
        .unwrap_or_else(|| s.into_owned());
    PathBuf::from(normalized)
}

#[cfg(windows)]
fn windows_open_confined(
    root: &Path,
    filename: &str,
    create_new: bool,
    truncate: bool,
) -> io::Result<File> {
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::FromRawHandle;
    use windows::Win32::Storage::FileSystem::{
        CREATE_ALWAYS, CREATE_NEW, CreateFileW, FILE_ATTRIBUTE_NORMAL,
        FILE_FLAG_OPEN_REPARSE_POINT, FILE_GENERIC_READ, FILE_GENERIC_WRITE, FILE_SHARE_DELETE,
        FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_ALWAYS, OPEN_EXISTING,
    };
    use windows::core::PCWSTR;
    let path = root.join(filename);
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let disposition = if create_new {
        CREATE_NEW
    } else if truncate {
        CREATE_ALWAYS
    } else if path.exists() {
        OPEN_EXISTING
    } else {
        OPEN_ALWAYS
    };
    let handle = unsafe {
        CreateFileW(
            PCWSTR(wide.as_ptr()),
            FILE_GENERIC_READ.0 | FILE_GENERIC_WRITE.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            None,
            disposition,
            FILE_FLAG_OPEN_REPARSE_POINT | FILE_ATTRIBUTE_NORMAL,
            None,
        )
    }
    .map_err(|e| io::Error::other(e.to_string()))?;
    let file = unsafe { File::from_raw_handle(handle.0 as _) };
    Ok(file)
}

#[cfg(not(windows))]
fn file_path_from_handle(file: &File) -> io::Result<PathBuf> {
    use std::os::fd::AsRawFd;
    std::fs::read_link(format!("/proc/self/fd/{}", file.as_raw_fd()))
}

/// Errors returned when validating a remote download URL.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum UrlValidationError {
    #[error("URL is not valid")]
    Invalid,
    #[error("only HTTP and HTTPS URLs are supported")]
    UnsupportedScheme,
    #[error("URL must include a host")]
    MissingHost,
    #[error("URL must not contain embedded credentials")]
    EmbeddedCredentials,
}

/// Parses and validates an HTTP(S) URL suitable for a download request.
pub fn validate_download_url(input: &str) -> Result<Url, UrlValidationError> {
    let url = Url::parse(input).map_err(|_| UrlValidationError::Invalid)?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(UrlValidationError::UnsupportedScheme);
    }
    if url.host().is_none() {
        return Err(UrlValidationError::MissingHost);
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(UrlValidationError::EmbeddedCredentials);
    }
    Ok(url)
}

pub fn resolve_safe_ipc_destination(
    requested: Option<&str>,
    allowed_root: &Path,
    allow_temp_override: bool,
) -> PathBuf {
    let Some(value) = requested.map(str::trim).filter(|s| !s.is_empty()) else {
        return allowed_root.to_path_buf();
    };
    if value.contains('\0') || value.starts_with("\\\\") || value.starts_with("//") {
        return allowed_root.to_path_buf();
    }
    let path = Path::new(value);
    if path.components().any(|c| c == Component::ParentDir) {
        return allowed_root.to_path_buf();
    }
    let normalized = if path.is_absolute() {
        path.to_path_buf()
    } else {
        allowed_root.join(path)
    };
    let canonicalized_root = std::fs::canonicalize(allowed_root).ok();
    let canonical_root = canonicalized_root
        .clone()
        .unwrap_or_else(|| allowed_root.to_path_buf());
    let under_temp = allow_temp_override && normalized.starts_with(std::env::temp_dir());
    if !normalized.starts_with(allowed_root) && !under_temp {
        return allowed_root.to_path_buf();
    }
    let mut cursor = PathBuf::new();
    for component in normalized.components() {
        cursor.push(component.as_os_str());
        let Ok(metadata) = std::fs::symlink_metadata(&cursor) else {
            continue;
        };
        if metadata_is_reparse_point(&metadata) {
            return allowed_root.to_path_buf();
        }
        if !under_temp && canonicalized_root.is_some() {
            let canonical = std::fs::canonicalize(&cursor).unwrap_or_else(|_| cursor.clone());
            if !canonical.starts_with(&canonical_root) {
                return allowed_root.to_path_buf();
            }
        }
    }
    normalized
}

fn metadata_is_reparse_point(metadata: &std::fs::Metadata) -> bool {
    if metadata.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    false
}

/// Produces a safe single path component from a remote filename.
pub fn sanitize_filename(name: &str) -> String {
    let decoded = decode_percent_encoded(name);
    // Treat both separator styles as path separators on every platform. This is
    // important when a filename received on Unix is later used on Windows (or
    // vice versa).
    let leaf = decoded.rsplit(['/', '\\']).next().unwrap_or(&decoded);
    let cleaned: String = leaf
        .chars()
        .map(|ch| {
            if ch.is_control() || matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
            {
                '_'
            } else {
                ch
            }
        })
        .collect();
    let cleaned = cleaned.trim().trim_matches('.');
    if cleaned.is_empty() || matches!(cleaned, "." | "..") {
        "download".to_string()
    } else {
        let mut result: String = cleaned.chars().take(255).collect();
        // Windows ignores trailing spaces and dots, and reserves these device
        // names even when they have an extension.
        while result.ends_with([' ', '.']) {
            result.pop();
        }
        let stem = result.split('.').next().unwrap_or("").trim_end();
        let upper_stem = stem.to_ascii_uppercase();
        if matches!(upper_stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || (upper_stem.len() == 4
                && (upper_stem.starts_with("COM") || upper_stem.starts_with("LPT"))
                && matches!(upper_stem.as_bytes()[3], b'1'..=b'9'))
        {
            result.insert(0, '_');
        }
        if result.is_empty() {
            "download".to_string()
        } else {
            result
        }
    }
}

/// Decodes valid percent-encoded UTF-8 bytes, preserving malformed escapes.
pub fn decode_percent_encoded(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(a), Some(b)) = (hex_value(bytes[i + 1]), hex_value(bytes[i + 2]))
        {
            let first = (a << 4) | b;
            let mut seq = vec![first];
            let mut j = i + 3;
            while j + 2 < bytes.len() && bytes[j] == b'%' {
                if let (Some(a), Some(b)) = (hex_value(bytes[j + 1]), hex_value(bytes[j + 2])) {
                    seq.push((a << 4) | b);
                    j += 3;
                } else {
                    break;
                }
            }
            if let Ok(decoded) = std::str::from_utf8(&seq) {
                out.push_str(decoded);
                i = j;
                continue;
            }
        }
        let ch = input[i..].chars().next().expect("valid UTF-8 boundary");
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// Computes a lowercase SHA-256 hex digest for a file without loading it all into memory.
pub fn sha256_file(path: impl AsRef<Path>) -> io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
    }
    Ok(hex::encode(hasher.finalize()))
}

/// Compares a file's SHA-256 digest with an expected hex digest.
pub fn verify_sha256(path: impl AsRef<Path>, expected: &str) -> io::Result<bool> {
    let expected = expected.trim();
    if expected.len() != 64 || !expected.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Ok(false);
    }
    let actual = sha256_file(path)?;
    Ok(actual.eq_ignore_ascii_case(expected))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_only_credential_free_http_urls() {
        assert!(validate_download_url("https://example.com/file").is_ok());
        assert_eq!(
            validate_download_url("file:///tmp/a"),
            Err(UrlValidationError::UnsupportedScheme)
        );
        assert_eq!(
            validate_download_url("https://user:pass@example.com/a"),
            Err(UrlValidationError::EmbeddedCredentials)
        );
        assert_eq!(
            validate_download_url("not a url"),
            Err(UrlValidationError::Invalid)
        );
    }

    #[test]
    fn ipc_destinations_stay_under_allowed_root() {
        let root = Path::new("C:\\Users\\Alice\\Downloads");
        for bad in [
            "C:\\Windows\\System32",
            "..\\..\\Startup",
            "\\\\evil\\share",
            "bad\0path",
        ] {
            assert_eq!(resolve_safe_ipc_destination(Some(bad), root, false), root);
        }
        assert_eq!(
            resolve_safe_ipc_destination(Some("subfolder"), root, false),
            root.join("subfolder")
        );
    }

    #[test]
    fn sanitizes_both_path_separator_styles_and_windows_device_names() {
        assert_eq!(sanitize_filename("../../folder\\CON.txt"), "_CON.txt");
        assert_eq!(sanitize_filename("..."), "download");
        assert!(!sanitize_filename("bad/name?.zip").contains('/'));
        assert_eq!(sanitize_filename("aéa.txt"), "aéa.txt");
    }

    #[test]
    fn decodes_encoded_filenames_and_sanitizes_traversal() {
        assert_eq!(
            sanitize_filename("Sample%20Release%20(2026)%20-%201080P.mkv"),
            "Sample Release (2026) - 1080P.mkv"
        );
        assert_eq!(sanitize_filename("100%.mkv"), "100%.mkv");
        assert_eq!(sanitize_filename("%2e%2e%2fevil.exe"), "evil.exe");
    }

    #[test]
    fn hashes_files_and_rejects_malformed_digests() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("payload");
        std::fs::write(&path, b"abc").unwrap();
        assert_eq!(
            sha256_file(&path).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert!(
            verify_sha256(
                &path,
                "BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD"
            )
            .unwrap()
        );
        assert!(
            !verify_sha256(
                &path,
                "0000000000000000000000000000000000000000000000000000000000000000"
            )
            .unwrap()
        );
        assert!(!verify_sha256(&path, "bad").unwrap());
    }

    #[test]
    fn confined_open_and_commit_preserve_collisions() {
        let dir = tempfile::tempdir().unwrap();
        let (mut file, opened) = open_confined_file(dir.path(), "part", true, false).unwrap();
        use std::io::Write;
        file.write_all(b"new payload").unwrap();
        let expected_root = std::fs::canonicalize(dir.path()).unwrap();
        #[cfg(windows)]
        let expected_root = normalize_windows_path(&expected_root);
        assert!(opened.starts_with(expected_root));
        assert!(verify_handle_confined(&file, dir.path()).is_ok());
        drop(file);
        let destination = dir.path().join("result.bin");
        std::fs::write(&destination, b"keep").unwrap();
        let committed = commit_confined_partial(&dir.path().join("part"), &destination).unwrap();
        assert_eq!(std::fs::read(&destination).unwrap(), b"keep");
        assert_eq!(std::fs::read(committed).unwrap(), b"new payload");
    }

    #[cfg(windows)]
    #[test]
    fn rejects_directory_junction_and_file_reparse_point() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("root");
        let outside = temp.path().join("outside");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        let junction = root.join("junction");
        let status = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(&junction)
            .arg(&outside)
            .status()
            .unwrap();
        assert!(status.success());
        assert!(open_confined_file(&junction, "escape.bin", true, false).is_err());
        let target = outside.join("target.bin");
        std::fs::write(&target, b"x").unwrap();
        let link = root.join("link.bin");
        let status = std::process::Command::new("cmd")
            .args(["/c", "mklink"])
            .arg(&link)
            .arg(&target)
            .status()
            .unwrap();
        if status.success() {
            assert!(open_confined_file(&root, "link.bin", false, false).is_err());
        }
    }

    #[cfg(unix)]
    #[test]
    fn rejects_symlink_ancestor_escaping_allowed_root() {
        use std::os::unix::fs::symlink;
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("root");
        let outside = temp.path().join("outside");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        symlink(&outside, root.join("escape")).unwrap();
        assert_eq!(
            resolve_safe_ipc_destination(Some("escape/file.bin"), &root, false),
            root
        );
    }
}
