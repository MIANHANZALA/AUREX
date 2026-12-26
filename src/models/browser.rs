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

#[derive(Debug, Clone)]
pub struct BrowserIntegration {
    pub id: &'static str,
    pub name: &'static str,
    pub version: String,
    pub state: BrowserConnectionState,
    pub connected: bool,
    pub pinging: bool,
    pub host_status: String,
    pub last_ping_ms: Option<f32>,
    pub installed: bool,
    pub detail: String,
    pub detected_extension_id: Option<String>,
    pub last_extension_handshake: bool,
}
