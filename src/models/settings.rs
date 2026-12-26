#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    General,
    Downloads,
    Connections,
    SpeedLimits,
    Proxy,
    Browser,
    Notifications,
    Appearance,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderingEngine {
    Automatic,
    HardwareAccelerated,
    PowerSaving,
}

impl RenderingEngine {
    pub const ALL: [Self; 3] = [
        Self::Automatic,
        Self::HardwareAccelerated,
        Self::PowerSaving,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Automatic => "Automatic",
            Self::HardwareAccelerated => "Hardware Accelerated (WGPU)",
            Self::PowerSaving => "Power Saving (Tiny-Skia)",
        }
    }
    pub fn storage_value(self) -> &'static str {
        match self {
            Self::Automatic => "auto",
            Self::HardwareAccelerated => "wgpu",
            Self::PowerSaving => "tiny-skia",
        }
    }
    pub fn from_storage(value: &str) -> Self {
        match value {
            "wgpu" => Self::HardwareAccelerated,
            "tiny-skia" => Self::PowerSaving,
            _ => Self::Automatic,
        }
    }
}
impl std::fmt::Display for RenderingEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

impl SettingsTab {
    pub const ALL: [Self; 8] = [
        Self::General,
        Self::Downloads,
        Self::Connections,
        Self::SpeedLimits,
        Self::Proxy,
        Self::Browser,
        Self::Notifications,
        Self::Appearance,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Downloads => "Downloads",
            Self::Connections => "Connections",
            Self::SpeedLimits => "Speed Limits",
            Self::Proxy => "Proxy",
            Self::Browser => "Browser",
            Self::Notifications => "Notifications",
            Self::Appearance => "Appearance",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::General => "Startup lifecycle, system tray, and update preferences",
            Self::Downloads => "Default storage paths, categorization, and integrity verification",
            Self::Connections => "Segmented stream concurrency and transport tuning",
            Self::SpeedLimits => "Global throughput ceilings and adaptive throttling",
            Self::Proxy => "System and custom HTTP/HTTPS proxy configuration",
            Self::Browser => "Chromium extension capture rules and floating media bar",
            Self::Notifications => "Transfer completion alerts and audio cues",
            Self::Appearance => "Contrast, typography alignment, and accessibility motion controls",
        }
    }
}

#[derive(Debug, Clone)]
pub struct SettingsState {
    pub active_tab: SettingsTab,
    pub rendering_engine: RenderingEngine,
    pub launch_on_startup: bool,
    pub minimize_to_tray: bool,
    pub auto_check_updates: bool,
    pub auto_categorize: bool,
    pub preallocate_disk: bool,
    pub verify_checksums: bool,
    pub default_download_dir: String,
    pub default_segments: u32,
    pub prefer_http3: bool,
    pub adaptive_mirrors: bool,
    pub global_limit_enabled: bool,
    pub global_limit_mbs: u32,
    pub gaming_mode: bool,
    pub use_system_proxy: bool,
    pub bypass_local_proxy: bool,
    pub proxy_host: String,
    pub intercept_browser_downloads: bool,
    pub floating_media_bar: bool,
    pub notify_complete: bool,
    pub sound_on_fail: bool,
    pub high_contrast_theme: bool,
    pub tabular_numbers: bool,
    pub reduced_motion: bool,
}

impl Default for SettingsState {
    fn default() -> Self {
        Self {
            active_tab: SettingsTab::General,
            rendering_engine: RenderingEngine::Automatic,
            launch_on_startup: true,
            minimize_to_tray: true,
            auto_check_updates: false,
            auto_categorize: true,
            preallocate_disk: true,
            verify_checksums: true,
            default_download_dir: directories::UserDirs::new()
                .and_then(|u| u.download_dir().map(|p| p.to_string_lossy().into_owned()))
                .unwrap_or_else(|| {
                    std::env::var_os("USERPROFILE")
                        .map(|h| std::path::PathBuf::from(h).join("Downloads"))
                        .map(|p| p.to_string_lossy().into_owned())
                        .unwrap_or_else(|| ".".to_string())
                }),
            default_segments: 8,
            prefer_http3: true,
            adaptive_mirrors: true,
            global_limit_enabled: false,
            global_limit_mbs: 45,
            gaming_mode: false,
            use_system_proxy: true,
            bypass_local_proxy: true,
            proxy_host: "http://127.0.0.1:8080".to_string(),
            intercept_browser_downloads: true,
            floating_media_bar: true,
            notify_complete: true,
            sound_on_fail: false,
            high_contrast_theme: true,
            tabular_numbers: true,
            reduced_motion: false,
        }
    }
}
