#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadStatus {
    Downloading,
    Queued,
    Paused,
    Completed,
    Failed,
}

impl DownloadStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Downloading => "Downloading",
            Self::Queued => "Queued",
            Self::Paused => "Paused",
            Self::Completed => "Completed",
            Self::Failed => "Failed",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadFilter {
    All,
    Downloading,
    Queued,
    Paused,
    Completed,
    Failed,
}

impl DownloadFilter {
    pub const ALL: [Self; 6] = [
        Self::All,
        Self::Downloading,
        Self::Queued,
        Self::Paused,
        Self::Completed,
        Self::Failed,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Downloading => "Downloading",
            Self::Queued => "Queued",
            Self::Paused => "Paused",
            Self::Completed => "Completed",
            Self::Failed => "Failed",
        }
    }

    pub fn matches(self, status: DownloadStatus) -> bool {
        match self {
            Self::All => true,
            Self::Downloading => status == DownloadStatus::Downloading,
            Self::Queued => status == DownloadStatus::Queued,
            Self::Paused => status == DownloadStatus::Paused,
            Self::Completed => status == DownloadStatus::Completed,
            Self::Failed => status == DownloadStatus::Failed,
        }
    }
}

#[derive(Debug, Clone)]
pub struct DownloadItem {
    pub id: u64,
    pub name: String,
    pub url: String,
    pub category: String,
    pub size_gb: f32,
    pub progress: f32,
    pub display_progress: f32,
    pub speed_mbs: f32,
    pub display_speed_mbs: f32,
    pub status: DownloadStatus,
    pub eta: String,
    pub segments: [f32; 16],
    pub display_segments: [f32; 16],
    pub selected: bool,
    pub checksum_verified: bool,
    pub destination: String,
    pub status_flash_t: f32,
    pub enter_t: f32,
    pub queue_id: u64,
    pub queue_position: i64,
    pub last_error: Option<String>,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
}

fn format_bytes_short(n: u64) -> String {
    if n >= 1_073_741_824 {
        format!("{:.2} GB", n as f64 / 1_073_741_824.0)
    } else if n >= 1_048_576 {
        format!("{:.1} MB", n as f64 / 1_048_576.0)
    } else if n >= 1024 {
        format!("{:.0} KB", n as f64 / 1024.0)
    } else {
        format!("{n} B")
    }
}

impl DownloadItem {
    pub fn format_size(&self) -> String {
        if let Some(total) = self.total_bytes.filter(|n| *n > 0) {
            return format_bytes_short(total);
        }
        if self.downloaded_bytes > 0 {
            if self.status == DownloadStatus::Completed {
                return format_bytes_short(self.downloaded_bytes);
            }
            return format!("{} / ?", format_bytes_short(self.downloaded_bytes));
        }
        if self.size_gb <= 0.0 && self.status != DownloadStatus::Completed {
            return "Unknown".to_string();
        }
        if self.size_gb >= 1.0 {
            format!("{:.2} GB", self.size_gb)
        } else if self.size_gb >= 0.001 {
            format!("{:.1} MB", self.size_gb * 1024.0)
        } else if self.size_gb > 0.0 {
            format!("{:.0} KB", self.size_gb * 1_048_576.0)
        } else {
            "Unknown".to_string()
        }
    }

    pub fn short_error(&self) -> Option<String> {
        let error = self.last_error.as_deref()?.trim();
        let bytes = error.as_bytes();
        let looks_timestamped = bytes.len() >= 20
            && bytes.get(4) == Some(&b'-')
            && bytes.get(7) == Some(&b'-')
            && bytes.get(10) == Some(&b'T')
            && bytes.get(13) == Some(&b':')
            && bytes.get(16) == Some(&b':');
        if looks_timestamped && let Some(z) = error.find('Z') {
            let rest = error[z + 1..].trim_start();
            if !rest.is_empty() {
                return Some(rest.to_string());
            }
        }
        (!error.is_empty()).then(|| error.to_string())
    }

    pub fn host(&self) -> &str {
        self.url.split('/').nth(2).unwrap_or("mirror.aurex.local")
    }

    pub fn format_eta(&self) -> String {
        if self.status != DownloadStatus::Downloading || self.speed_mbs <= 0.1 {
            return self.eta.clone();
        }
        let remaining_mb = ((100.0 - self.progress).max(0.0) / 100.0) * (self.size_gb * 1024.0);
        let secs = (remaining_mb / self.speed_mbs).max(1.0) as u32;
        format!("{:02}:{:02}", secs / 60, secs % 60)
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn tick(&mut self, seed: f32) -> bool {
        if self.status != DownloadStatus::Downloading {
            return false;
        }
        let delta = ((seed * 1.7).sin() * 2.4).clamp(-3.5, 3.8);
        self.speed_mbs = (self.speed_mbs + delta).clamp(8.5, 52.0);
        let total_mb = (self.size_gb * 1024.0).max(50.0);
        self.progress = (self.progress + (self.speed_mbs / total_mb) * 100.0 * 0.72).min(100.0);
        for (i, seg) in self.segments.iter_mut().enumerate() {
            if *seg < 100.0 {
                let seg_boost = 0.75 + (i % 4) as f32 * 0.22;
                *seg = (*seg + seg_boost).min(100.0);
            }
        }
        self.eta = self.format_eta();
        if self.progress >= 100.0 {
            self.progress = 100.0;
            self.speed_mbs = 0.0;
            self.status = DownloadStatus::Completed;
            self.eta = "Done".to_string();
            self.checksum_verified = true;
            self.segments.fill(100.0);
            self.status_flash_t = 1.0;
            return true;
        }
        false
    }

    pub fn interpolate(&mut self, dt: f32, reduced_motion: bool) {
        if reduced_motion {
            self.display_progress = self.progress;
            self.display_speed_mbs = self.speed_mbs;
            self.display_segments = self.segments;
            self.status_flash_t = 0.0;
            self.enter_t = 1.0;
            return;
        }
        let k = (dt * 7.5).min(1.0);
        self.display_progress += (self.progress - self.display_progress) * k;
        if (self.progress - self.display_progress).abs() < 0.02 {
            self.display_progress = self.progress;
        }
        self.display_speed_mbs += (self.speed_mbs - self.display_speed_mbs) * k;
        if (self.speed_mbs - self.display_speed_mbs).abs() < 0.02 {
            self.display_speed_mbs = self.speed_mbs;
        }
        for (disp, real) in self.display_segments.iter_mut().zip(self.segments.iter()) {
            *disp += (*real - *disp) * k;
            if (*real - *disp).abs() < 0.05 {
                *disp = *real;
            }
        }
        if self.status_flash_t > 0.0 {
            self.status_flash_t = (self.status_flash_t - dt * 2.2).max(0.0);
        }
        if self.enter_t < 1.0 {
            self.enter_t = (self.enter_t + dt * 4.0).min(1.0);
        }
    }
}
