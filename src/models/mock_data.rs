use super::browser::BrowserIntegration;
use super::category::CategoryItem;
#[cfg(test)]
use super::download::{DownloadItem, DownloadStatus};
use super::queue::{QueueItem, QueuePriority, QueueState};
use super::scheduler::{CompletionAction, SchedulerConfig};
use super::video::{VideoAnalysisState, VideoDownloaderState, VideoFormat, VideoQuality};

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
fn make_download(
    id: u64,
    name: &str,
    url: &str,
    category: &str,
    size_gb: f32,
    progress: f32,
    speed_mbs: f32,
    status: DownloadStatus,
    eta: &str,
    segments: [f32; 16],
    checksum_verified: bool,
    destination: &str,
) -> DownloadItem {
    DownloadItem {
        id,
        name: name.to_string(),
        url: url.to_string(),
        category: category.to_string(),
        size_gb,
        progress,
        display_progress: progress,
        speed_mbs,
        display_speed_mbs: speed_mbs,
        status,
        eta: eta.to_string(),
        segments,
        display_segments: segments,
        selected: false,
        checksum_verified,
        destination: destination.to_string(),
        status_flash_t: 0.0,
        enter_t: 1.0,
        queue_id: 1,
        queue_position: id as i64,
        last_error: None,
        downloaded_bytes: ((size_gb as f64) * 1_073_741_824.0 * (progress as f64 / 100.0)) as u64,
        total_bytes: (size_gb > 0.0).then_some(((size_gb as f64) * 1_073_741_824.0) as u64),
    }
}

#[cfg(test)]
pub fn initial_downloads() -> Vec<DownloadItem> {
    vec![
        make_download(
            1,
            "rust-1.100.1-x86_64-pc-windows-msvc.msi",
            "https://static.rust-lang.org/dist/rust-1.100.1-msvc.msi",
            "Software",
            0.42,
            68.4,
            34.2,
            DownloadStatus::Downloading,
            "00:04",
            [
                100.0, 100.0, 100.0, 96.0, 88.0, 82.0, 74.0, 68.0, 62.0, 56.0, 48.0, 44.0, 40.0,
                37.0, 31.0, 26.0,
            ],
            false,
            "D:\\Downloads\\Software",
        ),
        make_download(
            2,
            "ubuntu-26.04-desktop-amd64.iso",
            "https://releases.ubuntu.com/26.04/ubuntu-26.04-desktop-amd64.iso",
            "Software",
            5.84,
            41.2,
            28.6,
            DownloadStatus::Downloading,
            "02:04",
            [
                92.0, 84.0, 74.0, 65.0, 58.0, 49.0, 43.0, 38.0, 34.0, 31.0, 28.0, 26.0, 23.0, 21.0,
                18.0, 16.0,
            ],
            false,
            "D:\\Downloads\\Software",
        ),
        make_download(
            3,
            "blender-5.2-studio-assets-pack.7z",
            "https://download.blender.org/demo/studio-assets-5.2.7z",
            "Archives",
            3.10,
            52.7,
            21.8,
            DownloadStatus::Downloading,
            "01:09",
            [
                100.0, 96.0, 90.0, 84.0, 72.0, 61.0, 55.0, 49.0, 44.0, 40.0, 36.0, 33.0, 31.0,
                29.0, 26.0, 24.0,
            ],
            false,
            "D:\\Downloads\\Archives",
        ),
        make_download(
            4,
            "orbital-showcase-4k-master.mkv",
            "https://cdn.aurex.local/media/orbital-showcase-4k.mkv",
            "Videos",
            4.25,
            0.0,
            0.0,
            DownloadStatus::Queued,
            "—",
            [0.0; 16],
            false,
            "D:\\Downloads\\Videos",
        ),
        make_download(
            5,
            "horizon-engine-sdk-win64.zip",
            "https://sdk.example.org/horizon-engine-sdk-win64.zip",
            "Games",
            8.60,
            0.0,
            0.0,
            DownloadStatus::Queued,
            "—",
            [0.0; 16],
            false,
            "D:\\Downloads\\Games",
        ),
        make_download(
            6,
            "symphony-no9-lossless-flac.tar",
            "https://audio.archive.org/symphony-no9-flac.tar",
            "Music",
            1.48,
            37.5,
            0.0,
            DownloadStatus::Paused,
            "Paused",
            [
                100.0, 100.0, 100.0, 100.0, 78.0, 62.0, 40.0, 20.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
                0.0, 0.0,
            ],
            false,
            "D:\\Downloads\\Music",
        ),
        make_download(
            7,
            "q4-quant-research-report-2026.pdf",
            "https://docs.example.org/q4-quant-report-2026.pdf",
            "Documents",
            0.08,
            100.0,
            0.0,
            DownloadStatus::Completed,
            "Done",
            [100.0; 16],
            true,
            "D:\\Downloads\\Documents",
        ),
        make_download(
            8,
            "aurex-brand-guidelines-kit.zip",
            "https://assets.aurex.local/brand/aurex-guidelines-kit.zip",
            "Archives",
            0.24,
            100.0,
            0.0,
            DownloadStatus::Completed,
            "Done",
            [100.0; 16],
            true,
            "D:\\Downloads\\Archives",
        ),
        make_download(
            9,
            "vulkan-sdk-1.4-windows-x64.exe",
            "https://sdk.lunarg.com/sdk/download/vulkan-sdk-1.4.exe",
            "Software",
            0.36,
            100.0,
            0.0,
            DownloadStatus::Completed,
            "Done",
            [100.0; 16],
            true,
            "D:\\Downloads\\Software",
        ),
        make_download(
            10,
            "cuda-toolkit-13.2-patch.exe",
            "https://mirror.example.org/cuda-13.2-patch.exe",
            "Software",
            1.92,
            19.0,
            0.0,
            DownloadStatus::Failed,
            "Error 503",
            [
                100.0, 100.0, 62.0, 42.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
                0.0,
            ],
            false,
            "D:\\Downloads\\Software",
        ),
    ]
}

pub fn initial_categories() -> Vec<CategoryItem> {
    let downloads_dir = directories::UserDirs::new()
        .and_then(|users| users.download_dir().map(|path| path.to_path_buf()))
        .unwrap_or_else(|| {
            #[cfg(windows)]
            {
                std::path::PathBuf::from(r"C:\Users\Public\Downloads")
            }
            #[cfg(not(windows))]
            {
                std::path::PathBuf::from("Downloads")
            }
        });
    vec![
        CategoryItem {
            name: "Software".to_string(),
            extensions: ".exe .msi .iso .dmg".to_string(),
            item_count: 0,
            directory: downloads_dir
                .join("Software")
                .to_string_lossy()
                .into_owned(),
            storage_share: 0.0,
        },
        CategoryItem {
            name: "Games".to_string(),
            extensions: ".zip .pak .bin .iso".to_string(),
            item_count: 0,
            directory: downloads_dir.join("Games").to_string_lossy().into_owned(),
            storage_share: 0.0,
        },
        CategoryItem {
            name: "Videos".to_string(),
            extensions: ".mp4 .mkv .webm .mov".to_string(),
            item_count: 0,
            directory: downloads_dir.join("Videos").to_string_lossy().into_owned(),
            storage_share: 0.0,
        },
        CategoryItem {
            name: "Music".to_string(),
            extensions: ".flac .mp3 .wav .opus".to_string(),
            item_count: 0,
            directory: downloads_dir.join("Music").to_string_lossy().into_owned(),
            storage_share: 0.0,
        },
        CategoryItem {
            name: "Documents".to_string(),
            extensions: ".pdf .docx .xlsx .pptx".to_string(),
            item_count: 0,
            directory: downloads_dir
                .join("Documents")
                .to_string_lossy()
                .into_owned(),
            storage_share: 0.0,
        },
        CategoryItem {
            name: "Archives".to_string(),
            extensions: ".7z .rar .tar .zst".to_string(),
            item_count: 0,
            directory: downloads_dir
                .join("Archives")
                .to_string_lossy()
                .into_owned(),
            storage_share: 0.0,
        },
    ]
}

pub fn initial_queues() -> Vec<QueueItem> {
    vec![
        QueueItem {
            id: 1,
            name: "Primary Queue".to_string(),
            state: QueueState::Running,
            active_count: 0,
            pending_count: 0,
            speed_limit: "Unlimited".to_string(),
            speed_limit_bps: None,
            max_concurrent: 3,
            priority: QueuePriority::High,
        },
        QueueItem {
            id: 2,
            name: "Media & Video".to_string(),
            state: QueueState::Scheduled,
            active_count: 0,
            pending_count: 0,
            speed_limit: "45 MB/s".to_string(),
            speed_limit_bps: Some(45_000_000),
            max_concurrent: 2,
            priority: QueuePriority::Normal,
        },
        QueueItem {
            id: 3,
            name: "Nightly Bulk".to_string(),
            state: QueueState::Idle,
            active_count: 0,
            pending_count: 0,
            speed_limit: "Uncapped".to_string(),
            speed_limit_bps: None,
            max_concurrent: 4,
            priority: QueuePriority::Low,
        },
    ]
}

pub fn initial_scheduler() -> SchedulerConfig {
    SchedulerConfig {
        enabled: true,
        start_time: "01:30".to_string(),
        stop_time: "07:00".to_string(),
        speed_cap_mbs: 45,
        nightly_uncapped: true,
        auto_start_primary: true,
        auto_retry_failed: false,
        completion_action: CompletionAction::NotifyOnly,
    }
}

pub fn initial_video_state() -> VideoDownloaderState {
    VideoDownloaderState {
        url_input: String::new(),
        quality: VideoQuality::Uhd4k,
        format: VideoFormat::Mkv,
        audio_only: false,
        include_subtitles: true,
        analysis: VideoAnalysisState::Idle,
    }
}

pub fn initial_browsers() -> Vec<BrowserIntegration> {
    [
        ("chrome", "Google Chrome"),
        ("edge", "Microsoft Edge"),
        ("brave", "Brave Browser"),
        ("vivaldi", "Vivaldi"),
    ]
    .into_iter()
    .map(|(id, name)| BrowserIntegration {
        id,
        name,
        version: "Checking…".into(),
        state: crate::models::browser::BrowserConnectionState::RegistrationRequired,
        connected: false,
        pinging: false,
        host_status: "Checking registration…".into(),
        last_ping_ms: None,
        installed: true,
        detail: String::new(),
        detected_extension_id: None,
        last_extension_handshake: false,
    })
    .collect()
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn initial_speed_history() -> Vec<f32> {
    (0..36)
        .map(|i| {
            let x = i as f32;
            64.0 + (x * 0.38).sin() * 14.0 + (x * 0.17).cos() * 7.0
        })
        .collect()
}
