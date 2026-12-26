use crate::native_host::{HostRequest, HostResponse};
use sha2::{Digest, Sha256};
use std::time::{Duration, Instant};

pub const MAX_MESSAGE_BYTES: usize = crate::native_host::MAX_MESSAGE_SIZE;

#[derive(Debug, thiserror::Error)]
pub enum IpcError {
    #[error("named pipe IPC is only supported on Windows")]
    UnsupportedPlatform,
    #[error("named pipe I/O failed: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid named pipe message: {0}")]
    Json(#[from] serde_json::Error),
    #[error("named pipe message exceeds limit")]
    FrameTooLarge,
}

pub fn build_user_dacl_sddl(user_sid: &str) -> Result<String, IpcError> {
    if !user_sid
        .strip_prefix("S-")
        .is_some_and(|suffix| suffix.bytes().all(|b| b.is_ascii_digit() || b == b'-'))
    {
        return Err(
            std::io::Error::new(std::io::ErrorKind::InvalidInput, "invalid user SID").into(),
        );
    }
    Ok(format!("D:(A;;GA;;;SY)(A;;GA;;;{user_sid})"))
}

#[cfg(windows)]
pub fn current_user_sid() -> Result<String, IpcError> {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt};
    use windows::Win32::{
        Foundation::{CloseHandle, LocalFree},
        Security::Authorization::ConvertSidToStringSidW,
        Security::{GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser},
        System::Threading::{GetCurrentProcess, OpenProcessToken},
    };

    unsafe {
        let mut token = windows::Win32::Foundation::HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)
            .map_err(|e| std::io::Error::from_raw_os_error(e.code().0))?;
        let result = (|| {
            let mut needed = 0u32;
            let _ = GetTokenInformation(token, TokenUser, None, 0, &mut needed);
            if needed == 0 {
                return Err(std::io::Error::last_os_error().into());
            }
            let mut buffer = vec![0u8; needed as usize];
            GetTokenInformation(
                token,
                TokenUser,
                Some(buffer.as_mut_ptr().cast()),
                needed,
                &mut needed,
            )
            .map_err(|e| std::io::Error::from_raw_os_error(e.code().0))?;
            let user = &*(buffer.as_ptr().cast::<TOKEN_USER>());
            let mut sid_text = windows::core::PWSTR::null();
            ConvertSidToStringSidW(user.User.Sid, &mut sid_text)
                .map_err(|e| std::io::Error::from_raw_os_error(e.code().0))?;
            let sid = OsString::from_wide(sid_text.as_wide())
                .to_string_lossy()
                .into_owned();
            let _ = LocalFree(windows::Win32::Foundation::HLOCAL(sid_text.0 as _));
            Ok(sid)
        })();
        let _ = CloseHandle(token);
        result
    }
}

#[cfg(windows)]
pub fn create_secure_pipe(
    pipe_name: &str,
    first: bool,
) -> Result<tokio::net::windows::named_pipe::NamedPipeServer, IpcError> {
    use std::os::windows::ffi::OsStrExt;
    use tokio::net::windows::named_pipe::ServerOptions;
    use windows::Win32::{
        Foundation::{HLOCAL, LocalFree},
        Security::Authorization::{
            ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
        },
        Security::SECURITY_ATTRIBUTES,
    };

    let sddl = build_user_dacl_sddl(&current_user_sid()?)?;
    let wide: Vec<u16> = std::ffi::OsStr::new(&sddl)
        .encode_wide()
        .chain(Some(0))
        .collect();
    unsafe {
        let mut sd = windows::Win32::Security::PSECURITY_DESCRIPTOR::default();
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            windows::core::PCWSTR(wide.as_ptr()),
            SDDL_REVISION_1,
            &mut sd,
            None,
        )
        .map_err(|e| std::io::Error::from_raw_os_error(e.code().0))?;
        let mut sa = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: sd.0,
            bInheritHandle: false.into(),
        };
        let result = ServerOptions::new()
            .first_pipe_instance(first)
            .reject_remote_clients(true)
            .create_with_security_attributes_raw(pipe_name, &mut sa as *mut _ as *mut _);
        let _ = LocalFree(HLOCAL(sd.0 as _));
        Ok(result?)
    }
}

pub fn default_pipe_name() -> String {
    let user = std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .unwrap_or_default();
    let clean: String = user
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    format!(
        r"\\.\pipe\aurex-ipc-{}",
        if clean.is_empty() { "default" } else { &clean }
    )
}

const REQUEST_ID_TTL: Duration = Duration::from_secs(60);
const URL_TTL: Duration = Duration::from_secs(2);
const MAX_CACHE_ENTRIES: usize = 256;

fn request_fingerprint(req: &HostRequest) -> String {
    let normalized = serde_json::to_vec(&(&req.command, &req.payload)).unwrap_or_default();
    format!("{:x}", Sha256::digest(normalized))
}

#[derive(Default)]
struct DuplicateFilter {
    requests: std::collections::HashMap<String, (Instant, String, HostResponse)>,
    urls: std::collections::HashMap<String, Instant>,
}
impl DuplicateFilter {
    fn cached_response(
        &mut self,
        id: &str,
        fingerprint: &str,
        now: Instant,
    ) -> Option<HostResponse> {
        self.requests
            .retain(|_, (t, _, _)| now.duration_since(*t) < REQUEST_ID_TTL);
        self.requests
            .get(id)
            .and_then(|(_, cached_fingerprint, response)| {
                (cached_fingerprint == fingerprint).then(|| response.clone())
            })
    }

    fn contains_request_id(&mut self, id: &str, now: Instant) -> bool {
        self.requests
            .retain(|_, (t, _, _)| now.duration_since(*t) < REQUEST_ID_TTL);
        self.requests.contains_key(id)
    }

    fn reject_url(&mut self, url: &str, now: Instant) -> bool {
        self.urls.retain(|_, t| now.duration_since(*t) < URL_TTL);
        if self.urls.contains_key(url) {
            true
        } else {
            if self.urls.len() == MAX_CACHE_ENTRIES
                && let Some(oldest) = self
                    .urls
                    .iter()
                    .min_by_key(|(_, t)| *t)
                    .map(|(k, _)| k.clone())
            {
                self.urls.remove(&oldest);
            }
            self.urls.insert(url.to_owned(), now);
            false
        }
    }

    fn remember_response(
        &mut self,
        id: String,
        fingerprint: String,
        response: HostResponse,
        now: Instant,
    ) {
        self.requests
            .retain(|_, (t, _, _)| now.duration_since(*t) < REQUEST_ID_TTL);
        if !self.requests.contains_key(&id)
            && self.requests.len() == MAX_CACHE_ENTRIES
            && let Some(oldest) = self
                .requests
                .iter()
                .min_by_key(|(_, (t, _, _))| *t)
                .map(|(k, _)| k.clone())
        {
            self.requests.remove(&oldest);
        }
        self.requests.insert(id, (now, fingerprint, response));
    }
}

#[cfg(windows)]
pub async fn send_request(
    pipe_name: &str,
    request: &HostRequest,
) -> Result<HostResponse, IpcError> {
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::windows::named_pipe::ClientOptions,
    };
    let data = serde_json::to_vec(request)?;
    if data.is_empty() || data.len() > MAX_MESSAGE_BYTES {
        return Err(IpcError::FrameTooLarge);
    }
    let deadline = tokio::time::Instant::now() + Duration::from_secs(3);
    let mut delay = Duration::from_millis(30);
    let mut client = loop {
        match ClientOptions::new().open(pipe_name) {
            Ok(pipe) => break pipe,
            Err(e) if e.raw_os_error() == Some(231) && tokio::time::Instant::now() < deadline => {
                tokio::time::sleep(delay).await;
                delay = (delay * 2).min(Duration::from_millis(250));
            }
            Err(e) => return Err(e.into()),
        }
    };
    client.write_all(&(data.len() as u32).to_le_bytes()).await?;
    client.write_all(&data).await?;
    let mut header = [0; 4];
    client.read_exact(&mut header).await?;
    let len = u32::from_le_bytes(header) as usize;
    if len == 0 || len > MAX_MESSAGE_BYTES {
        return Err(IpcError::FrameTooLarge);
    }
    let mut bytes = vec![0; len];
    client.read_exact(&mut bytes).await?;
    Ok(serde_json::from_slice(&bytes)?)
}

#[cfg(windows)]
pub async fn serve<F, Fut>(
    pipe_name: &str,
    mut shutdown: tokio::sync::watch::Receiver<bool>,
    handler: F,
) -> Result<(), IpcError>
where
    F: Fn(HostRequest) -> Fut + Send + Sync + Clone + 'static,
    Fut: std::future::Future<Output = HostResponse> + Send + 'static,
{
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut duplicates = DuplicateFilter::default();
    let mut first = true;
    loop {
        let server = create_secure_pipe(pipe_name, first)?;
        first = false;
        tokio::select! { _ = shutdown.changed() => if *shutdown.borrow() { return Ok(()); }, res = server.connect() => res? }
        let mut server = server;
        let mut header = [0; 4];
        if server.read_exact(&mut header).await.is_err() {
            continue;
        }
        let len = u32::from_le_bytes(header) as usize;
        if len == 0 || len > MAX_MESSAGE_BYTES {
            continue;
        }
        let mut bytes = vec![0; len];
        if server.read_exact(&mut bytes).await.is_err() {
            continue;
        }
        let req: HostRequest = match serde_json::from_slice(&bytes) {
            Ok(r) => r,
            Err(_) => continue,
        };
        let fingerprint = request_fingerprint(&req);
        if let Some(response) = duplicates.cached_response(&req.id, &fingerprint, Instant::now()) {
            let out = serde_json::to_vec(&response)?;
            server.write_all(&(out.len() as u32).to_le_bytes()).await?;
            server.write_all(&out).await?;
            continue;
        }
        if duplicates.contains_request_id(&req.id, Instant::now()) {
            let response =
                HostResponse::failure(req.id, "request ID reused with a different payload");
            let out = serde_json::to_vec(&response)?;
            server.write_all(&(out.len() as u32).to_le_bytes()).await?;
            server.write_all(&out).await?;
            continue;
        }
        let request_id = req.id.clone();
        let duplicate = req.command == "add_download"
            && req
                .payload
                .get("url")
                .and_then(|v| v.as_str())
                .is_some_and(|u| duplicates.reject_url(u, Instant::now()));
        let response = if duplicate {
            HostResponse::failure(req.id, "duplicate URL rejected within 2 second window")
        } else {
            handler(req).await
        };
        duplicates.remember_response(request_id, fingerprint, response.clone(), Instant::now());
        let out = serde_json::to_vec(&response)?;
        server.write_all(&(out.len() as u32).to_le_bytes()).await?;
        server.write_all(&out).await?;
    }
}

#[cfg(not(windows))]
pub async fn send_request(
    _pipe_name: &str,
    _request: &HostRequest,
) -> Result<HostResponse, IpcError> {
    Err(IpcError::UnsupportedPlatform)
}
#[cfg(not(windows))]
pub async fn serve<F, Fut>(
    _pipe_name: &str,
    _shutdown: tokio::sync::watch::Receiver<bool>,
    _handler: F,
) -> Result<(), IpcError>
where
    F: Fn(HostRequest) -> Fut + Send + Sync + Clone + 'static,
    Fut: std::future::Future<Output = HostResponse> + Send + 'static,
{
    Err(IpcError::UnsupportedPlatform)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn username_is_sanitized() {
        let name = default_pipe_name();
        assert!(name.starts_with(r"\\.\pipe\aurex-ipc-"));
        assert!(
            name.rsplit('-')
                .next()
                .unwrap()
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        );
    }
    #[test]
    fn user_dacl_sddl_validates_and_formats() {
        assert_eq!(
            build_user_dacl_sddl("S-1-5-21-123-456").unwrap(),
            "D:(A;;GA;;;SY)(A;;GA;;;S-1-5-21-123-456)"
        );
        assert!(build_user_dacl_sddl("S-1-5-21-1;)(A;;FA;;;WD").is_err());
        assert!(build_user_dacl_sddl("not-a-sid").is_err());
    }
    #[cfg(windows)]
    #[test]
    fn current_user_sid_starts_with_s() {
        assert!(current_user_sid().unwrap().starts_with("S-"));
    }
    #[test]
    fn duplicate_filter_expires() {
        let mut f = DuplicateFilter::default();
        let now = Instant::now();
        assert!(!f.reject_url("https://example.test", now));
        assert!(f.reject_url("https://example.test", now + Duration::from_secs(1)));
        assert!(!f.reject_url("https://example.test", now + Duration::from_secs(3)));
    }

    #[test]
    fn request_id_returns_cached_response() {
        let mut f = DuplicateFilter::default();
        let now = Instant::now();
        let response = HostResponse::success("request-1", serde_json::json!({"id": 17}));
        f.remember_response(
            "request-1".into(),
            "fingerprint-a".into(),
            response.clone(),
            now,
        );
        assert_eq!(
            f.cached_response("request-1", "fingerprint-a", now + Duration::from_secs(1)),
            Some(response)
        );
        assert!(
            f.cached_response("request-1", "fingerprint-a", now + REQUEST_ID_TTL)
                .is_none()
        );
    }

    #[test]
    fn request_cache_evicts_oldest_at_capacity() {
        let mut f = DuplicateFilter::default();
        let now = Instant::now();
        for n in 0..=MAX_CACHE_ENTRIES {
            let id = format!("request-{n}");
            f.remember_response(
                id.clone(),
                id.clone(),
                HostResponse::success(id, serde_json::json!({})),
                now + Duration::from_millis(n as u64),
            );
        }
        assert_eq!(f.requests.len(), MAX_CACHE_ENTRIES);
        assert!(
            f.cached_response("request-0", "request-0", now + Duration::from_secs(1))
                .is_none()
        );
        assert!(
            f.cached_response("request-256", "request-256", now + Duration::from_secs(1))
                .is_some()
        );
    }

    #[test]
    fn request_id_with_different_payload_does_not_replay_cached_response() {
        let mut f = DuplicateFilter::default();
        let now = Instant::now();
        let first_request = HostRequest {
            id: "shared".into(),
            command: "add_download".into(),
            payload: serde_json::json!({"url": "https://one.example/file"}),
        };
        let second_request = HostRequest {
            payload: serde_json::json!({"url": "https://two.example/file"}),
            ..first_request.clone()
        };
        let first_fingerprint = request_fingerprint(&first_request);
        let second_fingerprint = request_fingerprint(&second_request);
        assert_ne!(first_fingerprint, second_fingerprint);
        let first = HostResponse::success("shared", serde_json::json!({"id": 17}));
        f.remember_response(
            "shared".into(),
            first_fingerprint.clone(),
            first.clone(),
            now,
        );
        assert_eq!(
            f.cached_response("shared", &first_fingerprint, now + Duration::from_secs(1)),
            Some(first)
        );
        assert!(f.contains_request_id("shared", now + Duration::from_secs(1)));
        assert!(
            f.cached_response("shared", &second_fingerprint, now + Duration::from_secs(1))
                .is_none()
        );
    }
}
