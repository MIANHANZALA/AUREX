//! Chrome/Firefox Native Messaging framing and request handling primitives.
//!
//! Native Messaging uses a four-byte little-endian length followed by one JSON
//! value. This module provides bounded, blocking I/O suitable for a small host
//! process, while leaving application policy to the caller.

use serde::{Deserialize, Serialize};
use std::io::{self, Read, Write};
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
#[cfg(windows)]
use std::process::Stdio;
#[cfg(windows)]
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowserConnectionState {
    BrowserNotInstalled,
    ExtensionNotInstalled,
    RegistrationRequired,
    HostRegistrationError,
    HostReady,
    Connected,
    Disconnected,
}
impl BrowserConnectionState {
    pub fn label(self) -> &'static str {
        match self {
            Self::BrowserNotInstalled => "Browser Not Installed",
            Self::ExtensionNotInstalled => "Extension Not Installed",
            Self::RegistrationRequired => "Registration Required",
            Self::HostRegistrationError => "Host Registration Error",
            Self::HostReady => "Host Ready",
            Self::Connected => "Connected",
            Self::Disconnected => "Disconnected",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BrowserDiagnostics {
    pub installed: bool,
    pub version: Option<String>,
    pub detected_extension_ids: Vec<String>,
    pub manifest_path: Option<PathBuf>,
    pub host_exe_path: Option<PathBuf>,
    pub state: BrowserConnectionState,
    pub detail: String,
    pub rtt_ms: Option<f32>,
    pub registered_origins: Vec<String>,
}

fn valid_extension_origin(origin: &str) -> bool {
    origin
        .strip_prefix("chrome-extension://")
        .and_then(|s| s.strip_suffix('/'))
        .is_some_and(|id| id.len() == 32 && id.bytes().all(|b| (b'a'..=b'p').contains(&b)))
}

fn merge_valid_extension_origins(ids: &mut Vec<String>, origins: impl IntoIterator<Item = String>) {
    for origin in origins {
        if let Some(id) = origin
            .strip_prefix("chrome-extension://")
            .and_then(|s| s.strip_suffix('/'))
            .filter(|id| id.len() == 32 && id.bytes().all(|b| (b'a'..=b'p').contains(&b)))
            && !ids.iter().any(|existing| existing == id)
        {
            ids.push(id.to_owned());
        }
    }
}

pub fn parse_reg_default_sz(stdout: &str) -> Option<PathBuf> {
    stdout.lines().find_map(|line| {
        let line = line.trim_start();
        line.starts_with("(Default)")
            .then_some(line)
            .and_then(|line| {
                let (_, value) = line.split_once("REG_SZ")?;
                let value = value.trim();
                (!value.is_empty()).then(|| PathBuf::from(value))
            })
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrowserInstallation {
    pub exe_path: PathBuf,
    pub version: Option<String>,
}

fn browser_paths(browser: BrowserKind) -> (&'static str, &'static str) {
    match browser {
        BrowserKind::Chrome => (r"Google\Chrome\Application", "chrome.exe"),
        BrowserKind::Edge => (r"Microsoft\Edge\Application", "msedge.exe"),
        BrowserKind::Brave => (r"BraveSoftware\Brave-Browser\Application", "brave.exe"),
        BrowserKind::Vivaldi => (r"Vivaldi\Application", "vivaldi.exe"),
    }
}

fn numeric_version(s: &str) -> Option<Vec<u64>> {
    let v: Vec<_> = s
        .split('.')
        .map(str::parse::<u64>)
        .collect::<Result<_, _>>()
        .ok()?;
    (v.len() >= 2).then_some(v)
}

pub fn detect_browser_installation(browser: BrowserKind) -> Option<BrowserInstallation> {
    let (relative, exe) = browser_paths(browser);
    let mut roots = Vec::new();
    for key in ["PROGRAMFILES", "PROGRAMFILES(X86)", "LOCALAPPDATA"] {
        if let Some(p) = std::env::var_os(key) {
            roots.push(PathBuf::from(p));
        }
    }
    for root in roots {
        let app = root.join(relative);
        let path = app.join(exe);
        if path.is_file() {
            let version = std::fs::read_dir(&app)
                .ok()
                .into_iter()
                .flatten()
                .flatten()
                .filter_map(|e| e.file_name().into_string().ok())
                .filter_map(|s| numeric_version(&s).map(|n| (n, s)))
                .max_by(|a, b| a.0.cmp(&b.0))
                .map(|(_, s)| s);
            return Some(BrowserInstallation {
                exe_path: path,
                version,
            });
        }
    }
    None
}

pub fn detect_extension_ids_from_preferences(prefs_json: &str, names: &[&str]) -> Vec<String> {
    detect_extensions_from_preferences(prefs_json, names)
        .into_iter()
        .map(|extension| extension.id)
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetectedExtension {
    pub id: String,
    pub enabled: bool,
}

pub fn detect_extensions_from_preferences(
    prefs_json: &str,
    expected_names: &[&str],
) -> Vec<DetectedExtension> {
    let Ok(prefs) = serde_json::from_str::<serde_json::Value>(prefs_json) else {
        return vec![];
    };
    let Some(settings) = prefs
        .pointer("/extensions/settings")
        .and_then(serde_json::Value::as_object)
    else {
        return vec![];
    };
    settings
        .iter()
        .filter_map(|(id, entry)| {
            if id.len() != 32 || !id.bytes().all(|b| (b'a'..=b'p').contains(&b)) {
                return None;
            }
            let inline_name = entry
                .pointer("/manifest/name")
                .and_then(serde_json::Value::as_str);
            let path_name = if inline_name.is_none() {
                entry
                    .get("path")
                    .and_then(serde_json::Value::as_str)
                    .filter(|path| !path.trim().is_empty())
                    .and_then(|path| {
                        std::fs::read_to_string(Path::new(path).join("manifest.json")).ok()
                    })
                    .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
                    .and_then(|manifest| {
                        manifest
                            .get("name")
                            .and_then(serde_json::Value::as_str)
                            .map(str::to_owned)
                    })
            } else {
                None
            };
            let name = inline_name.or(path_name.as_deref())?;
            if !expected_names.contains(&name) {
                return None;
            }
            let disabled = entry.get("state").and_then(serde_json::Value::as_i64) == Some(0)
                || entry
                    .get("disable_reasons")
                    .and_then(serde_json::Value::as_array)
                    .is_some_and(|a| !a.is_empty());
            Some(DetectedExtension {
                id: id.clone(),
                enabled: !disabled,
            })
        })
        .collect()
}

pub fn detect_installed_extensions(browser: BrowserKind) -> Vec<DetectedExtension> {
    let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) else {
        return vec![];
    };
    let (vendor, product) = match browser {
        BrowserKind::Chrome => ("Google", "Chrome"),
        BrowserKind::Edge => ("Microsoft", "Edge"),
        BrowserKind::Brave => ("BraveSoftware", "Brave-Browser"),
        BrowserKind::Vivaldi => ("Vivaldi", "Vivaldi"),
    };
    let root = local.join(vendor).join(product).join("User Data");
    let mut detected: Vec<DetectedExtension> = Vec::new();
    if let Ok(profiles) = std::fs::read_dir(root) {
        for profile in profiles.flatten() {
            for filename in ["Preferences", "Secure Preferences"] {
                if let Ok(raw) = std::fs::read_to_string(profile.path().join(filename)) {
                    for extension in detect_extensions_from_preferences(
                        &raw,
                        &["AUREX Download Capture", "AUREX Browser Capture"],
                    ) {
                        if let Some(existing) = detected.iter_mut().find(|e| e.id == extension.id) {
                            existing.enabled &= extension.enabled;
                        } else {
                            detected.push(extension);
                        }
                    }
                }
            }
        }
    }
    detected.sort_by(|a, b| a.id.cmp(&b.id));
    detected
}

pub fn detect_installed_extension_ids(browser: BrowserKind) -> Vec<String> {
    detect_installed_extensions(browser)
        .into_iter()
        .map(|e| e.id)
        .collect()
}

pub fn canonical_manifest_path() -> Option<PathBuf> {
    dirs_manifest_path()
}

pub fn resolve_native_host_exe() -> Option<PathBuf> {
    if let Ok(current) = std::env::current_exe() {
        let sibling = current.parent()?.join("aurex-native-host.exe");
        if sibling.is_file() {
            return Some(sibling);
        }
    }
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .map(|p| {
            p.join("Programs")
                .join("AUREX")
                .join("aurex-native-host.exe")
        })
        .filter(|p| p.is_file())
}

pub fn inspect_manifest_json(
    raw: &str,
) -> Result<(PathBuf, Vec<String>), (BrowserConnectionState, String)> {
    let manifest: serde_json::Value = serde_json::from_str(raw).map_err(|e| {
        (
            BrowserConnectionState::HostRegistrationError,
            format!("manifest JSON is invalid: {e}"),
        )
    })?;
    let path = manifest
        .get("path")
        .and_then(serde_json::Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| {
            (
                BrowserConnectionState::HostRegistrationError,
                "manifest has no executable path".into(),
            )
        })?;
    if manifest.get("name").and_then(serde_json::Value::as_str) != Some(HOST_NAME) {
        return Err((
            BrowserConnectionState::HostRegistrationError,
            "manifest name is missing or does not match com.aurex.downloader".into(),
        ));
    }
    let origins = manifest
        .get("allowed_origins")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| {
            (
                BrowserConnectionState::ExtensionNotInstalled,
                "manifest has no allowed_origins array".into(),
            )
        })?
        .iter()
        .filter_map(serde_json::Value::as_str)
        .filter(|s| valid_extension_origin(s))
        .map(str::to_owned)
        .collect::<Vec<_>>();
    Ok((PathBuf::from(path), origins))
}

fn browser_diag(
    state: BrowserConnectionState,
    detail: impl Into<String>,
    rtt_ms: Option<f32>,
    registered_origins: Vec<String>,
) -> BrowserDiagnostics {
    BrowserDiagnostics {
        installed: state != BrowserConnectionState::BrowserNotInstalled,
        version: None,
        detected_extension_ids: vec![],
        manifest_path: None,
        host_exe_path: None,
        state,
        detail: detail.into(),
        rtt_ms,
        registered_origins,
    }
}

fn response_diagnostics(
    response: HostResponse,
    rtt_ms: f32,
    origins: Vec<String>,
) -> BrowserDiagnostics {
    if response.ok && response.id == "aurex-health-ping" {
        browser_diag(
            BrowserConnectionState::HostReady,
            "native host responded; load extension in browser to complete connection",
            Some(rtt_ms),
            origins,
        )
    } else {
        browser_diag(
            BrowserConnectionState::Disconnected,
            response
                .error
                .unwrap_or_else(|| "native host ping failed or response ID mismatched".into()),
            Some(rtt_ms),
            origins,
        )
    }
}

pub fn verify_browser_connection(browser: BrowserKind) -> BrowserDiagnostics {
    let installation = detect_browser_installation(browser);
    let detected = detect_installed_extensions(browser);
    let manifest_path = registered_manifest_path(browser);
    let host_exe_path = manifest_path
        .as_ref()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|raw| inspect_manifest_json(&raw).ok().map(|v| v.0));
    let mut diag = verify_browser_connection_inner(browser);
    diag.installed = installation.is_some();
    diag.version = installation.and_then(|i| i.version);
    diag.detected_extension_ids = detected.into_iter().map(|e| e.id).collect();
    diag.manifest_path = manifest_path;
    diag.host_exe_path = host_exe_path;
    diag
}

fn verify_browser_connection_inner(browser: BrowserKind) -> BrowserDiagnostics {
    let Some(installation) = detect_browser_installation(browser) else {
        return browser_diag(
            BrowserConnectionState::BrowserNotInstalled,
            "Browser is not installed on this system",
            None,
            vec![],
        );
    };
    let detected = detect_installed_extensions(browser);
    let active_ids: Vec<_> = detected
        .iter()
        .filter(|e| e.enabled)
        .map(|e| e.id.clone())
        .collect();
    let disabled_ids: Vec<_> = detected
        .iter()
        .filter(|e| !e.enabled)
        .map(|e| e.id.clone())
        .collect();
    #[cfg(not(windows))]
    {
        return browser_diag(
            BrowserConnectionState::HostRegistrationError,
            "browser registration inspection requires Windows",
            None,
            vec![],
        );
    }
    #[cfg(windows)]
    {
        let output = match Command::new("reg.exe")
            .args(["query", &browser.registry_key_path(HOST_NAME), "/ve"])
            .creation_flags(0x0800_0000)
            .output()
        {
            Ok(out) if out.status.success() => out,
            Ok(out) => {
                return browser_diag(
                    BrowserConnectionState::HostRegistrationError,
                    String::from_utf8_lossy(&out.stderr).trim().to_owned(),
                    None,
                    vec![],
                );
            }
            Err(e) => {
                return browser_diag(
                    BrowserConnectionState::HostRegistrationError,
                    e.to_string(),
                    None,
                    vec![],
                );
            }
        };
        let text = String::from_utf8_lossy(&output.stdout);
        let manifest_path = match parse_reg_default_sz(&text) {
            Some(path) => path,
            None => {
                return browser_diag(
                    BrowserConnectionState::HostRegistrationError,
                    "registry default manifest path is missing or invalid",
                    None,
                    vec![],
                );
            }
        };
        let raw = match std::fs::read_to_string(&manifest_path) {
            Ok(raw) => raw,
            Err(e) => {
                return browser_diag(
                    BrowserConnectionState::HostRegistrationError,
                    format!("cannot read manifest: {e}"),
                    None,
                    vec![],
                );
            }
        };
        let (exe, origins) = match inspect_manifest_json(&raw) {
            Ok(parsed) => parsed,
            Err((state, detail)) => return browser_diag(state, detail, None, vec![]),
        };
        if !exe.is_file() {
            return browser_diag(
                BrowserConnectionState::HostRegistrationError,
                format!(
                    "registered host executable does not exist: {}",
                    exe.display()
                ),
                None,
                origins,
            );
        }
        if active_ids.is_empty() && !disabled_ids.is_empty() {
            return browser_diag(
                BrowserConnectionState::ExtensionNotInstalled,
                "AUREX extension is installed but disabled in this browser",
                None,
                origins,
            );
        }
        if active_ids.is_empty() {
            return browser_diag(
                BrowserConnectionState::ExtensionNotInstalled,
                "Native host is registered, but the AUREX extension is not installed in this browser",
                None,
                origins,
            );
        }
        if active_ids
            .iter()
            .any(|id| !origins.contains(&format!("chrome-extension://{id}/")))
        {
            return browser_diag(
                BrowserConnectionState::HostRegistrationError,
                "Installed extension ID is not in allowed_origins — click Fix Now to repair",
                None,
                origins,
            );
        }
        let request = HostRequest {
            id: "aurex-health-ping".into(),
            command: "ping".into(),
            payload: serde_json::json!({}),
        };
        let mut child = match Command::new(&exe)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .creation_flags(0x0800_0000)
            .spawn()
        {
            Ok(child) => child,
            Err(e) => {
                return browser_diag(
                    BrowserConnectionState::Disconnected,
                    format!("could not start native host: {e}"),
                    None,
                    origins,
                );
            }
        };
        let started = Instant::now();
        if let Some(mut stdin) = child.stdin.take()
            && let Err(e) = write_message(&mut stdin, &request)
        {
            let _ = child.kill();
            let _ = child.wait();
            return browser_diag(
                BrowserConnectionState::Disconnected,
                format!("could not send health ping: {e}"),
                None,
                origins,
            );
        }
        let Some(mut stdout) = child.stdout.take() else {
            let _ = child.kill();
            let _ = child.wait();
            return browser_diag(
                BrowserConnectionState::Disconnected,
                "native host stdout unavailable",
                None,
                origins,
            );
        };
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let result = read_message::<_, HostResponse>(&mut stdout);
            let _ = tx.send(result);
        });
        let response = match rx.recv_timeout(Duration::from_secs(3)) {
            Ok(Ok(Some(response))) => response,
            Ok(Ok(None)) => {
                let _ = child.kill();
                let _ = child.wait();
                return browser_diag(
                    BrowserConnectionState::Disconnected,
                    "native host closed without a response",
                    None,
                    origins,
                );
            }
            Ok(Err(e)) => {
                let _ = child.kill();
                let _ = child.wait();
                return browser_diag(
                    BrowserConnectionState::Disconnected,
                    format!("invalid native host response: {e}"),
                    None,
                    origins,
                );
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return browser_diag(
                    BrowserConnectionState::Disconnected,
                    "native host ping timed out after 3 seconds",
                    None,
                    origins,
                );
            }
        };
        let rtt = started.elapsed().as_secs_f32() * 1000.0;
        let _ = child.kill();
        let _ = child.wait();
        let mut diag = response_diagnostics(response, rtt, origins);
        diag.installed = true;
        diag.version = installation.version;
        diag.detected_extension_ids = detected.into_iter().map(|e| e.id).collect();
        diag.manifest_path = Some(manifest_path);
        diag.host_exe_path = Some(exe);
        diag
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowserKind {
    Chrome,
    Edge,
    Brave,
    Vivaldi,
}
impl BrowserKind {
    pub fn registry_key_path(&self, host_name: &str) -> String {
        let key = match self {
            Self::Chrome => "Google\\Chrome",
            Self::Edge => "Microsoft\\Edge",
            Self::Brave => "BraveSoftware\\Brave-Browser",
            Self::Vivaldi => "Vivaldi",
        };
        format!(r"HKCU\Software\{key}\NativeMessagingHosts\{host_name}")
    }
}

pub fn default_host_manifest_exists() -> bool {
    dirs_manifest_path().is_some_and(|p| p.exists())
}
fn dirs_manifest_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .map(|p| p.join("AUREX").join(format!("{HOST_NAME}.json")))
}

pub fn repair_browser_registration(
    browser: BrowserKind,
    manual_ext_id: Option<&str>,
) -> Result<BrowserDiagnostics, NativeHostError> {
    let exe = resolve_native_host_exe().ok_or_else(|| NativeHostError::Registry("aurex-native-host.exe was not found next to AUREX or in %LOCALAPPDATA%\\Programs\\AUREX".into()))?;
    let mut ids = Vec::new();
    let mut add = |id: &str| {
        if id.len() == 32
            && id.bytes().all(|b| (b'a'..=b'p').contains(&b))
            && !ids.iter().any(|v| v == id)
        {
            ids.push(id.to_owned());
        }
    };
    if let Some(id) = manual_ext_id {
        add(id.trim());
    }
    for id in detect_installed_extension_ids(browser) {
        add(&id);
    }
    for candidate in [canonical_manifest_path(), registered_manifest_path(browser)]
        .into_iter()
        .flatten()
    {
        if let Ok(raw) = std::fs::read_to_string(candidate)
            && let Ok((_, origins)) = inspect_manifest_json(&raw)
        {
            merge_valid_extension_origins(&mut ids, origins);
        }
    }
    let refs: Vec<_> = ids.iter().map(String::as_str).collect();
    let manifest = build_chrome_manifest(&exe, &refs)?;
    let path = canonical_manifest_path()
        .ok_or_else(|| NativeHostError::Registry("APPDATA is not available".into()))?;
    let parent = path.parent().ok_or_else(|| {
        NativeHostError::Registry("canonical manifest directory is invalid".into())
    })?;
    std::fs::create_dir_all(parent)?;
    std::fs::write(&path, serde_json::to_vec_pretty(&manifest)?)?;
    #[cfg(windows)]
    {
        let out = Command::new("reg.exe")
            .args([
                "add",
                &browser.registry_key_path(HOST_NAME),
                "/ve",
                "/t",
                "REG_SZ",
                "/d",
                &path.to_string_lossy(),
                "/f",
            ])
            .creation_flags(0x0800_0000)
            .output()?;
        if !out.status.success() {
            return Err(NativeHostError::Registry(
                String::from_utf8_lossy(&out.stderr).trim().into(),
            ));
        }
    }
    Ok(verify_browser_connection(browser))
}

#[cfg(windows)]
fn registered_manifest_path(browser: BrowserKind) -> Option<PathBuf> {
    let out = Command::new("reg.exe")
        .args(["query", &browser.registry_key_path(HOST_NAME), "/ve"])
        .creation_flags(0x0800_0000)
        .output()
        .ok()?;
    parse_reg_default_sz(&String::from_utf8_lossy(&out.stdout))
}
#[cfg(not(windows))]
fn registered_manifest_path(_: BrowserKind) -> Option<PathBuf> {
    None
}

pub fn install_manifest_and_register(
    browser: BrowserKind,
    host_name: &str,
    exe_path: &Path,
    extension_ids: &[String],
    manifest_dir: &Path,
) -> Result<PathBuf, NativeHostError> {
    let refs: Vec<&str> = extension_ids.iter().map(String::as_str).collect();
    let mut manifest = build_chrome_manifest(exe_path, &refs)?;
    manifest["name"] = serde_json::Value::String(host_name.to_owned());
    std::fs::create_dir_all(manifest_dir)?;
    let path = manifest_dir.join(format!("{host_name}.json"));
    std::fs::write(&path, serde_json::to_vec_pretty(&manifest)?)?;
    #[cfg(windows)]
    {
        let output = Command::new("reg.exe")
            .args([
                "add",
                &browser.registry_key_path(host_name),
                "/ve",
                "/t",
                "REG_SZ",
                "/d",
                &path.to_string_lossy(),
                "/f",
            ])
            .creation_flags(0x0800_0000)
            .output()?;
        if !output.status.success() {
            return Err(NativeHostError::Registry(
                String::from_utf8_lossy(&output.stderr).into_owned(),
            ));
        }
    }
    #[cfg(not(windows))]
    let _ = browser;
    Ok(path)
}
pub fn unregister_host(browser: BrowserKind, host_name: &str) -> Result<(), NativeHostError> {
    #[cfg(windows)]
    {
        let output = Command::new("reg.exe")
            .args(["delete", &browser.registry_key_path(host_name), "/f"])
            .creation_flags(0x0800_0000)
            .output()?;
        if !output.status.success() {
            return Err(NativeHostError::Registry(
                String::from_utf8_lossy(&output.stderr).into_owned(),
            ));
        }
    }
    #[cfg(not(windows))]
    let _ = (browser, host_name);
    Ok(())
}

/// Maximum accepted frame size (1 MiB), preventing unbounded allocation from a
/// browser or a corrupted input stream.
pub const MAX_MESSAGE_SIZE: usize = 1024 * 1024;
pub const HOST_NAME: &str = "com.aurex.downloader";

/// Finds the Chromium extension ID whose installed manifest has `expected_name`.
pub fn detect_extension_id_from_preferences(
    prefs_json: &str,
    expected_name: &str,
) -> Option<String> {
    let preferences = serde_json::from_str::<serde_json::Value>(prefs_json).ok()?;
    let settings = preferences.pointer("/extensions/settings")?.as_object()?;
    settings.iter().find_map(|(id, entry)| {
        (id.len() == 32
            && id.bytes().all(|byte| (b'a'..=b'p').contains(&byte))
            && entry
                .pointer("/manifest/name")
                .and_then(serde_json::Value::as_str)
                == Some(expected_name))
        .then(|| id.clone())
    })
}

#[derive(Debug, thiserror::Error)]
pub enum NativeHostError {
    #[error("native messaging I/O failed: {0}")]
    Io(#[from] io::Error),
    #[error("native messaging frame is empty")]
    EmptyFrame,
    #[error("native messaging frame exceeds the {MAX_MESSAGE_SIZE}-byte limit")]
    FrameTooLarge,
    #[error("native messaging JSON is invalid: {0}")]
    Json(#[from] serde_json::Error),
    #[error("invalid native messaging extension ID: {0}")]
    InvalidExtensionId(String),
    #[error("native host registry operation failed: {0}")]
    Registry(String),
}

/// Builds a Chromium Native Messaging host manifest for the given extension IDs.
pub fn build_chrome_manifest(
    host_exe_path: &Path,
    extension_ids: &[&str],
) -> Result<serde_json::Value, NativeHostError> {
    let mut allowed_origins = Vec::with_capacity(extension_ids.len());
    for id in extension_ids {
        if id.is_empty() || id.contains(['/', '\\', ':', '?', '#']) {
            return Err(NativeHostError::InvalidExtensionId((*id).to_string()));
        }
        allowed_origins.push(format!("chrome-extension://{id}/"));
    }
    Ok(serde_json::json!({
        "name": HOST_NAME,
        "description": "AUREX Downloader native messaging host",
        "path": host_exe_path.to_string_lossy(),
        "type": "stdio",
        "allowed_origins": allowed_origins,
    }))
}

/// Reads one JSON message from a native messaging input stream.
/// Returns `Ok(None)` only when EOF occurs before any frame header byte.
pub fn read_message<R, T>(reader: &mut R) -> Result<Option<T>, NativeHostError>
where
    R: Read,
    T: for<'de> Deserialize<'de>,
{
    let mut header = [0_u8; 4];
    let mut read = 0;
    while read < header.len() {
        match reader.read(&mut header[read..])? {
            0 if read == 0 => return Ok(None),
            0 => {
                return Err(
                    io::Error::new(io::ErrorKind::UnexpectedEof, "truncated frame header").into(),
                );
            }
            count => read += count,
        }
    }
    let length = u32::from_le_bytes(header) as usize;
    if length == 0 {
        return Err(NativeHostError::EmptyFrame);
    }
    if length > MAX_MESSAGE_SIZE {
        return Err(NativeHostError::FrameTooLarge);
    }
    let mut payload = vec![0; length];
    reader.read_exact(&mut payload)?;
    Ok(Some(serde_json::from_slice(&payload)?))
}

/// Writes one JSON message and flushes it so the browser receives the reply.
pub fn write_message<W, T>(writer: &mut W, message: &T) -> Result<(), NativeHostError>
where
    W: Write,
    T: Serialize + ?Sized,
{
    let payload = serde_json::to_vec(message)?;
    if payload.is_empty() {
        return Err(NativeHostError::EmptyFrame);
    }
    if payload.len() > MAX_MESSAGE_SIZE || payload.len() > u32::MAX as usize {
        return Err(NativeHostError::FrameTooLarge);
    }
    writer.write_all(&(payload.len() as u32).to_le_bytes())?;
    writer.write_all(&payload)?;
    writer.flush()?;
    Ok(())
}

/// A small, versioned envelope for extension-to-host requests.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostRequest {
    pub id: String,
    pub command: String,
    #[serde(default)]
    pub payload: serde_json::Value,
}

/// A response envelope paired with the request identifier.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostResponse {
    pub id: String,
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub payload: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl HostResponse {
    pub fn success(id: impl Into<String>, payload: serde_json::Value) -> Self {
        Self {
            id: id.into(),
            ok: true,
            payload: Some(payload),
            error: None,
        }
    }

    pub fn failure(id: impl Into<String>, error: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            ok: false,
            payload: None,
            error: Some(error.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_extension_id_from_preferences() {
        let prefs = r#"{"extensions":{"settings":{"abcdefghijklmnopabcdefghijklmnop":{"manifest":{"name":"AUREX Browser Capture"}}}}}"#;
        assert_eq!(
            detect_extension_id_from_preferences(prefs, "AUREX Browser Capture"),
            Some("abcdefghijklmnopabcdefghijklmnop".to_string())
        );
    }

    #[test]
    fn does_not_detect_invalid_or_unmatched_extension_ids() {
        let prefs = r#"{"extensions":{"settings":{"abcdefghijklmnopabcdefghijklmnop":{"manifest":{"name":"Other"}},"abcdefghijklmnopabcdefghijklmnopx":{"manifest":{"name":"AUREX Browser Capture"}}}}}"#;
        assert_eq!(
            detect_extension_id_from_preferences(prefs, "AUREX Browser Capture"),
            None
        );
        assert_eq!(
            detect_extension_id_from_preferences("not json", "AUREX Browser Capture"),
            None
        );
    }

    #[test]
    fn registry_paths_cover_chromium_browsers() {
        assert_eq!(
            BrowserKind::Chrome.registry_key_path(HOST_NAME),
            r"HKCU\Software\Google\Chrome\NativeMessagingHosts\com.aurex.downloader"
        );
        assert_eq!(
            BrowserKind::Edge.registry_key_path(HOST_NAME),
            r"HKCU\Software\Microsoft\Edge\NativeMessagingHosts\com.aurex.downloader"
        );
        assert_eq!(
            BrowserKind::Brave.registry_key_path(HOST_NAME),
            r"HKCU\Software\BraveSoftware\Brave-Browser\NativeMessagingHosts\com.aurex.downloader"
        );
        assert_eq!(
            BrowserKind::Vivaldi.registry_key_path(HOST_NAME),
            r"HKCU\Software\Vivaldi\NativeMessagingHosts\com.aurex.downloader"
        );
    }

    #[test]
    fn builds_chrome_manifest_with_valid_origins() {
        let manifest = build_chrome_manifest(
            Path::new(r"C:\AUREX\aurex-native-host.exe"),
            &["abcdefghijklmnop", "qrstuvwxyzabcdef"],
        )
        .unwrap();
        assert_eq!(manifest["name"], HOST_NAME);
        assert_eq!(manifest["type"], "stdio");
        assert_eq!(manifest["path"], r"C:\AUREX\aurex-native-host.exe");
        assert_eq!(
            manifest["allowed_origins"],
            serde_json::json!([
                "chrome-extension://abcdefghijklmnop/",
                "chrome-extension://qrstuvwxyzabcdef/"
            ])
        );
    }

    #[test]
    fn rejects_malformed_extension_ids() {
        for id in ["", "abc/def", "abc\\def", "https:abc", "abc?def", "abc#def"] {
            assert!(matches!(
                build_chrome_manifest(Path::new("host.exe"), &[id]),
                Err(NativeHostError::InvalidExtensionId(_))
            ));
        }
    }

    #[test]
    fn round_trips_framed_json() {
        let request = HostRequest {
            id: "42".into(),
            command: "enqueue".into(),
            payload: serde_json::json!({"url":"https://example.com/a"}),
        };
        let mut bytes = Vec::new();
        write_message(&mut bytes, &request).unwrap();
        let decoded: HostRequest = read_message(&mut bytes.as_slice()).unwrap().unwrap();
        assert_eq!(decoded, request);
    }

    #[test]
    fn rejects_empty_and_oversized_frames() {
        assert!(matches!(
            read_message::<_, serde_json::Value>(&mut &[0, 0, 0, 0][..]),
            Err(NativeHostError::EmptyFrame)
        ));
        let size = (MAX_MESSAGE_SIZE as u32 + 1).to_le_bytes();
        assert!(matches!(
            read_message::<_, serde_json::Value>(&mut size.as_slice()),
            Err(NativeHostError::FrameTooLarge)
        ));
    }

    #[test]
    fn inspect_manifest_filters_origins_and_reports_invalid_data() {
        let raw = r#"{"name":"com.aurex.downloader","path":"host.exe","allowed_origins":["chrome-extension://abcdefghijklmnopabcdefghijklmnop/","chrome-extension://bad/","https://example.com"]}"#;
        let (path, origins) = inspect_manifest_json(raw).unwrap();
        assert_eq!(path, PathBuf::from("host.exe"));
        assert_eq!(
            origins,
            vec!["chrome-extension://abcdefghijklmnopabcdefghijklmnop/"]
        );
        assert!(matches!(
            inspect_manifest_json("not json"),
            Err((BrowserConnectionState::HostRegistrationError, _))
        ));
        let (_, origins) = inspect_manifest_json(
            r#"{"name":"com.aurex.downloader","path":"host.exe","allowed_origins":["chrome-extension://invalid/"]}"#,
        )
        .unwrap();
        assert!(origins.is_empty());
    }

    #[test]
    fn diagnostics_cover_all_connection_states_and_labels() {
        assert_eq!(BrowserConnectionState::Connected.label(), "Connected");
        assert_eq!(BrowserConnectionState::HostReady.label(), "Host Ready");
        // Desktop self-ping must report HostReady, never falsely claiming browser Connected.
        assert_eq!(
            response_diagnostics(
                HostResponse::success("aurex-health-ping", serde_json::json!({})),
                1.0,
                vec![]
            )
            .state,
            BrowserConnectionState::HostReady
        );
        assert_eq!(
            response_diagnostics(
                HostResponse::failure("aurex-health-ping", "no ping"),
                1.0,
                vec![]
            )
            .state,
            BrowserConnectionState::Disconnected
        );
        assert_eq!(
            browser_diag(
                BrowserConnectionState::ExtensionNotInstalled,
                "missing",
                None,
                vec![]
            )
            .state,
            BrowserConnectionState::ExtensionNotInstalled
        );
        assert_eq!(
            browser_diag(
                BrowserConnectionState::HostRegistrationError,
                "bad registration",
                None,
                vec![]
            )
            .state,
            BrowserConnectionState::HostRegistrationError
        );
    }

    #[test]
    fn framed_ping_protocol_round_trips_response() {
        let request = HostRequest {
            id: "aurex-health-ping".into(),
            command: "ping".into(),
            payload: serde_json::json!({}),
        };
        let mut bytes = Vec::new();
        write_message(
            &mut bytes,
            &HostResponse::success(request.id.clone(), serde_json::json!({"pong":true})),
        )
        .unwrap();
        let response: HostResponse = read_message(&mut bytes.as_slice()).unwrap().unwrap();
        assert_eq!(response.id, request.id);
        assert!(response.ok);
    }

    #[test]
    fn parses_reg_exe_four_space_default_sz_output() {
        let output = concat!(
            "\r\n",
            "HKEY_CURRENT_USER\\Software\\Google\\Chrome\\NativeMessagingHosts\\com.aurex.downloader\r\n",
            "    (Default)    REG_SZ    C:\\Users\\Test User\\AppData\\Roaming\\AUREX\\com.aurex.downloader.json\r\n",
            "\r\n"
        );
        assert_eq!(
            parse_reg_default_sz(output),
            Some(PathBuf::from(
                r"C:\Users\Test User\AppData\Roaming\AUREX\com.aurex.downloader.json"
            ))
        );
        assert_eq!(parse_reg_default_sz("HKEY_CURRENT_USER\\Foo\r\n"), None);
        assert_eq!(
            parse_reg_default_sz("    (Default)    REG_SZ    \r\n"),
            None
        );
    }

    #[test]
    fn rejects_manifest_with_missing_or_wrong_name() {
        assert!(matches!(
            inspect_manifest_json(r#"{"path":"host.exe","allowed_origins":[]}"#),
            Err((BrowserConnectionState::HostRegistrationError, _))
        ));
        assert!(matches!(
            inspect_manifest_json(
                r#"{"name":"com.other.host","path":"host.exe","allowed_origins":[]}"#
            ),
            Err((BrowserConnectionState::HostRegistrationError, _))
        ));
    }

    #[test]
    fn detects_aurex_download_capture_extension_name() {
        let id = "hfjedipodaioebonmahnckkcodheaoem";
        let prefs = format!(
            r#"{{"extensions":{{"settings":{{"{id}":{{"manifest":{{"name":"AUREX Download Capture"}}}}}}}}}}"#
        );
        assert_eq!(
            detect_extension_id_from_preferences(&prefs, "AUREX Download Capture"),
            Some(id.to_string())
        );
    }

    #[test]
    fn detects_unpacked_extension_from_manifest_path_enabled_and_disabled() {
        let temp = tempfile::tempdir().unwrap();
        let manifest = temp.path().join("manifest.json");
        std::fs::write(&manifest, r#"{"name":"AUREX Download Capture"}"#).unwrap();
        let id = "abcdefghijklmnopabcdefghijklmnop";
        let prefs = |extra: &str| {
            format!(
                r#"{{"extensions":{{"settings":{{"{id}":{{"path":{:?}{extra}}}}}}}}}"#,
                manifest.parent().unwrap().to_string_lossy()
            )
        };
        let detected = detect_extensions_from_preferences(
            &prefs(r#", "disable_reasons":[]"#),
            &["AUREX Download Capture"],
        );
        assert_eq!(
            detected,
            vec![DetectedExtension {
                id: id.into(),
                enabled: true
            }]
        );
        for extra in [r#", "disable_reasons":[1]"#, r#", "state":0"#] {
            let detected =
                detect_extensions_from_preferences(&prefs(extra), &["AUREX Download Capture"]);
            assert_eq!(
                detected,
                vec![DetectedExtension {
                    id: id.into(),
                    enabled: false
                }]
            );
        }
    }

    #[test]
    fn repair_origin_merge_preserves_other_browser_origins() {
        let chrome = "abcdefghijklmnopabcdefghijklmnop";
        let edge = "ponmlkjihgfedcbaponmlkjihgfedcba";
        let mut merged = vec![chrome.to_owned()];
        merge_valid_extension_origins(
            &mut merged,
            [
                format!("chrome-extension://{edge}/"),
                "chrome-extension://bad/".into(),
            ],
        );
        assert_eq!(merged, vec![chrome, edge]);
    }

    #[test]
    fn no_mojibake_in_ui_source_files() {
        fn files_under(dir: &Path, out: &mut Vec<PathBuf>) {
            if let Ok(entries) = std::fs::read_dir(dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_dir() {
                        files_under(&path, out);
                    } else {
                        out.push(path);
                    }
                }
            }
        }
        let mut files = Vec::new();
        for dir in [Path::new("src"), Path::new("browser-extension/src")] {
            files_under(dir, &mut files);
        }
        let patterns = [
            String::from(char::from_u32(0xfffd).unwrap()),
            [0x00c3, 0x0192]
                .into_iter()
                .filter_map(char::from_u32)
                .collect(),
            [0x00e2, 0x201a, 0x00ac]
                .into_iter()
                .filter_map(char::from_u32)
                .collect(),
            [0x00e2, 0x201e, 0x00a2]
                .into_iter()
                .filter_map(char::from_u32)
                .collect(),
            String::from(char::from_u32(0x9d).unwrap()),
        ];
        for file in files {
            if let Ok(text) = std::fs::read_to_string(&file) {
                for pattern in &patterns {
                    assert!(
                        !text.contains(pattern),
                        "mojibake pattern in {}",
                        file.display()
                    );
                }
            }
        }
        assert_eq!(
            crate::security::sanitize_filename("日本語_файл_résumé.zip"),
            "日本語_файл_résumé.zip"
        );
    }
}
