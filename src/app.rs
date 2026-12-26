use std::path::PathBuf;
use std::time::{Duration, Instant};
use std::{
    fs::{File, OpenOptions},
    io::{BufWriter, Write},
    sync::OnceLock,
    time::SystemTime,
};

use aurex::db::{Database, DownloadRecord};
use aurex::engine::DownloadConfig;
use aurex::service::{AppService, ServiceCommand, ServiceEvent};
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc;

#[derive(Clone)]
struct ServiceEvents(Arc<Mutex<Option<mpsc::Receiver<ServiceEvent>>>>);
impl PartialEq for ServiceEvents {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}
impl Eq for ServiceEvents {}
impl Hash for ServiceEvents {
    fn hash<H: Hasher>(&self, state: &mut H) {
        (Arc::as_ptr(&self.0) as usize).hash(state)
    }
}
#[cfg(not(test))]
#[derive(Clone)]
struct TrayEvents(Arc<Mutex<Option<mpsc::Receiver<aurex::win_native::TrayCommand>>>>);
#[cfg(not(test))]
impl PartialEq for TrayEvents {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}
#[cfg(not(test))]
impl Eq for TrayEvents {}
#[cfg(not(test))]
impl Hash for TrayEvents {
    fn hash<H: Hasher>(&self, state: &mut H) {
        (Arc::as_ptr(&self.0) as usize).hash(state)
    }
}
#[cfg(not(test))]
use aurex::security::resolve_safe_ipc_destination;
use aurex::security::{sanitize_filename, validate_download_url};

use iced::widget::{column, container, pick_list, row, scrollable, space, stack, text, text_input};
use iced::{Alignment, Element, Length, Subscription, Task};

use crate::components::sidebar::{self, Screen};
use crate::components::toast::{self, ToastItem, ToastKind};
use crate::components::{button as ui_btn, context_menu, icons, modal, splash, tooltip};
use crate::models::browser::BrowserIntegration;
use crate::models::category::CategoryItem;
use crate::models::download::{DownloadFilter, DownloadItem, DownloadStatus};
use crate::models::mock_data;
use crate::models::queue::{QueueItem, QueueState};
use crate::models::scheduler::{CompletionAction, SchedulerConfig};
use crate::models::settings::{RenderingEngine, SettingsState, SettingsTab};
use crate::models::video::{VideoAnalysisState, VideoDownloaderState, VideoFormat, VideoQuality};
use crate::motion::MotionState;
use crate::screens::settings::SettingToggle;
use crate::screens::{
    browser_integration, categories, dashboard, download_details, downloads, queue_manager,
    scheduler, settings, video_downloader,
};
use crate::theme::{palette, spacing, styles, typography};

type FrameLogWriter = Mutex<(BufWriter<File>, u64)>;

static FRAME_LOG: OnceLock<Option<FrameLogWriter>> = OnceLock::new();

fn log_frame_tick(delta_ms: f32) {
    let Some(writer) = FRAME_LOG
        .get_or_init(|| {
            let path = std::env::var_os("AUREX_FRAME_LOG")?;
            OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
                .ok()
                .map(|file| Mutex::new((BufWriter::new(file), 0)))
        })
        .as_ref()
    else {
        return;
    };

    if let Ok(mut writer) = writer.lock() {
        let unix_ms = SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();
        let (file, frame_count) = &mut *writer;
        if writeln!(file, "{unix_ms},FrameTick,{delta_ms:.3}").is_ok() {
            *frame_count += 1;
            if *frame_count % 30 == 0 {
                let _ = file.flush();
            }
        }
    }
}

fn to_library_action(action: CompletionAction) -> aurex::models::scheduler::CompletionAction {
    match action {
        CompletionAction::NotifyOnly => aurex::models::scheduler::CompletionAction::NotifyOnly,
        CompletionAction::SleepSystem => aurex::models::scheduler::CompletionAction::SleepSystem,
        CompletionAction::ExitAurex => aurex::models::scheduler::CompletionAction::ExitAurex,
        CompletionAction::ShutDown => aurex::models::scheduler::CompletionAction::ShutDown,
    }
}

fn apply_browser_diagnostics(
    b: &mut BrowserIntegration,
    diag: aurex::native_host::BrowserDiagnostics,
) {
    use crate::models::browser::BrowserConnectionState as S;
    b.installed = diag.installed;
    b.version = diag.version.unwrap_or_else(|| "Unknown".into());
    b.detail = diag.detail.clone();
    b.detected_extension_id = diag.detected_extension_ids.first().cloned();
    b.last_ping_ms = diag.rtt_ms;
    b.state = match diag.state {
        aurex::native_host::BrowserConnectionState::BrowserNotInstalled => S::BrowserNotInstalled,
        aurex::native_host::BrowserConnectionState::ExtensionNotInstalled => {
            S::ExtensionNotInstalled
        }
        aurex::native_host::BrowserConnectionState::RegistrationRequired => S::RegistrationRequired,
        aurex::native_host::BrowserConnectionState::HostRegistrationError => {
            S::HostRegistrationError
        }
        aurex::native_host::BrowserConnectionState::HostReady => S::HostReady,
        aurex::native_host::BrowserConnectionState::Connected => S::Connected,
        aurex::native_host::BrowserConnectionState::Disconnected => S::Disconnected,
    };
    if !matches!(b.state, S::HostReady | S::Connected) {
        b.last_extension_handshake = false;
    }
    if b.state == S::HostReady && b.last_extension_handshake {
        b.state = S::Connected;
    }
    b.connected = b.state == S::Connected;
    b.host_status = if b.connected {
        "Extension Connected".into()
    } else {
        diag.state.label().into()
    };
}

fn browser_kind(id: &str) -> aurex::native_host::BrowserKind {
    match id {
        "edge" => aurex::native_host::BrowserKind::Edge,
        "brave" => aurex::native_host::BrowserKind::Brave,
        "vivaldi" => aurex::native_host::BrowserKind::Vivaldi,
        _ => aurex::native_host::BrowserKind::Chrome,
    }
}

#[derive(Debug, Clone)]
pub enum ActiveModal {
    QuickDownload {
        url: String,
        category: String,
    },
    BrowserSetup {
        browser_id: &'static str,
        extension_id: String,
    },
    NewCategory {
        name: String,
        extensions: String,
    },
    EditCategory {
        index: usize,
        name: String,
        extensions: String,
        directory: String,
    },
    ConfirmDelete {
        id: u64,
        name: String,
    },
    UpdateUrl {
        id: u64,
        url: String,
    },
    ConfirmCompletionAction(CompletionAction),
    CompletionCountdown {
        action: CompletionAction,
        remaining_secs: u32,
    },
}

#[derive(Debug, Clone)]
pub enum Message {
    Navigate(Screen),
    SkipSplash,
    FrameTick(Instant),
    WindowEvent(iced::window::Event),
    #[cfg_attr(not(test), allow(dead_code))]
    SimTick,
    ServiceEvent(Box<ServiceEvent>),
    #[cfg(not(test))]
    TrayCommand(aurex::win_native::TrayCommand),
    #[cfg_attr(test, allow(dead_code))]
    SchedulerTick,
    ConfirmRemoveFile(u64, bool),
    SearchChanged(String),
    TogglePauseAll,
    OpenQuickDownload,
    CloseModal,
    QuickUrlChanged(String),
    QuickCategoryChanged(String),
    SubmitQuickDownload,
    OpenNewCategory,
    OpenEditCategory(usize),
    CategoryNameChanged(String),
    CategoryExtChanged(String),
    CategoryDirChanged(String),
    SubmitCategoryModal,
    FilterChanged(DownloadFilter),
    ToggleDownloadCheck(u64, bool),
    ToggleSelectAllDownloads(bool),
    SelectDownload(u64),
    OpenContextMenu(u64),
    CloseContextMenu,
    TogglePauseDownload(u64),
    RetryDownload(u64),
    RemoveDownload(u64),
    CopyDownloadUrl(u64),
    OpenDownloadInBrowser(u64),
    CopyDownloadDiagnostics(u64),
    OpenUpdateUrlModal(u64),
    UpdateUrlInputChanged(String),
    SubmitUpdatedUrl,
    BulkResume,
    BulkPause,
    BulkRemove,
    OpenRecent(u64),
    SelectQueue(u64),
    QueueToggle(u64),
    QueueBumpPriority(u64),
    QueueStop(u64),
    QueueSetConcurrency(u64, u32),
    ReorderDownloadInQueue(u64, bool),
    MoveDownloadToQueue(u64, u64),
    SchedulerToggleEnabled(bool),
    SchedulerStartChanged(String),
    SchedulerStopChanged(String),
    SchedulerCapChanged(u32),
    SchedulerActionChanged(CompletionAction),
    SchedulerNightly(bool),
    SchedulerAutoPrimary(bool),
    SchedulerAutoRetry(bool),
    SchedulerSave,
    VideoUrlChanged(String),
    VideoAnalyze,
    #[cfg_attr(not(test), allow(dead_code))]
    VideoAnalysisComplete,
    #[cfg_attr(test, allow(dead_code))]
    VideoProbeResult(Result<aurex::video_backend::VideoMetadata, String>),
    VideoQualityChanged(VideoQuality),
    VideoFormatChanged(VideoFormat),
    VideoAudioOnlyChanged(bool),
    VideoSubtitlesChanged(bool),
    VideoAddToDownloads,
    #[cfg_attr(test, allow(dead_code))]
    VideoDownloadFinished(Result<String, String>),
    ConfirmCompletionAction,
    CompletionCountdownTick,
    CancelCompletionCountdown,
    ExecuteCompletionActionNow,
    BrowserTest(&'static str),
    BrowserPingComplete(&'static str, aurex::native_host::BrowserDiagnostics),
    BrowserRefreshAll,
    BrowserRefreshComplete(Vec<(&'static str, aurex::native_host::BrowserDiagnostics)>),
    BrowserRepair(&'static str),
    BrowserRepairComplete(
        &'static str,
        Result<aurex::native_host::BrowserDiagnostics, String>,
    ),
    BrowserUnregister(&'static str),
    BrowserUnregisterComplete(
        &'static str,
        Result<aurex::native_host::BrowserDiagnostics, String>,
    ),
    ExtensionHandshakeReceived {
        browser: Option<String>,
    },
    BrowserGuide(&'static str),
    BrowserSetupExtIdChanged(String),
    BrowserSetupRegister,
    BrowserSetupUnregister,
    SettingsTabChanged(SettingsTab),
    SettingsRenderingEngineChanged(RenderingEngine),
    SettingsToggle(SettingToggle),
    SettingsDirChanged(String),
    SettingsProxyChanged(String),
    SettingsLimitChanged(u32),
    SettingsSegmentsChanged(u32),
    SettingsReset,
    DismissToast(u64),
}

pub struct AurexApp {
    pub screen: Screen,
    pub downloads: Vec<DownloadItem>,
    pub categories: Vec<CategoryItem>,
    pub queues: Vec<QueueItem>,
    pub selected_queue_id: u64,
    pub scheduler: SchedulerConfig,
    pub video: VideoDownloaderState,
    pub browsers: Vec<BrowserIntegration>,
    pub settings: SettingsState,
    active_backend: String,
    armed_completion_action: Option<CompletionAction>,
    scheduler_retried_ids: std::collections::HashSet<u64>,
    pub speed_history: Vec<f32>,
    pub filter: DownloadFilter,
    pub selected_id: u64,
    pub search_query: String,
    pub all_paused: bool,
    pub modal: Option<ActiveModal>,
    pub context_menu_id: Option<u64>,
    pub toasts: Vec<ToastItem>,
    pub motion: MotionState,
    pub is_minimized: bool,
    last_frame: Option<Instant>,
    #[cfg_attr(test, allow(dead_code))]
    last_native_status_update: Instant,
    next_id: u64,
    #[cfg_attr(not(test), allow(dead_code))]
    tick_count: u64,
    db: Database,
    service: Arc<AppService>,
    service_events: ServiceEvents,
    #[cfg(not(test))]
    tray: Option<Arc<aurex::win_native::TrayHandle>>,
    #[cfg(not(test))]
    tray_events: TrayEvents,
}

#[cfg(not(test))]
fn db_writer_sender() -> &'static std::sync::mpsc::Sender<Box<dyn FnOnce() + Send + 'static>> {
    use std::sync::{OnceLock, mpsc};
    static DB_WRITER: OnceLock<mpsc::Sender<Box<dyn FnOnce() + Send + 'static>>> = OnceLock::new();
    DB_WRITER.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<Box<dyn FnOnce() + Send + 'static>>();
        let _ = std::thread::Builder::new()
            .name("aurex-db-writer".into())
            .spawn(move || {
                while let Ok(job) = rx.recv() {
                    job();
                }
            });
        tx
    })
}

#[cfg(not(test))]
fn enqueue_db_write(task: Box<dyn FnOnce() + Send + 'static>) {
    let _ = db_writer_sender().send(task);
}

#[cfg(not(test))]
pub fn flush_db_writes() {
    let (done_tx, done_rx) = std::sync::mpsc::sync_channel::<()>(1);
    if db_writer_sender()
        .send(Box::new(move || {
            let _ = done_tx.send(());
        }))
        .is_ok()
    {
        let _ = done_rx.recv_timeout(Duration::from_secs(2));
    }
}

#[cfg(test)]
fn enqueue_db_write(task: Box<dyn FnOnce() + Send + 'static>) {
    task();
}

#[cfg(test)]
pub fn flush_db_writes() {}

impl Drop for AurexApp {
    fn drop(&mut self) {
        flush_db_writes();
    }
}

impl AurexApp {
    fn sync_queue_counts(&mut self) {
        for q in &mut self.queues {
            q.active_count = self
                .downloads
                .iter()
                .filter(|d| d.queue_id == q.id && d.status == DownloadStatus::Downloading)
                .count() as u32;
            q.pending_count = self
                .downloads
                .iter()
                .filter(|d| d.queue_id == q.id && d.status == DownloadStatus::Queued)
                .count() as u32;
        }
    }
    fn persist_queue(&self, id: u64) {
        if let Some(q) = self.queues.iter().find(|q| q.id == id) {
            let state = match q.state {
                QueueState::Running => "Running",
                QueueState::Paused => "Paused",
                QueueState::Scheduled => "Scheduled",
                QueueState::Idle => "Idle",
            };
            let priority = match q.priority {
                crate::models::queue::QueuePriority::High => 2,
                crate::models::queue::QueuePriority::Normal => 1,
                crate::models::queue::QueuePriority::Low => 0,
            };
            let record = aurex::db::Queue {
                id: id as i64,
                name: q.name.clone(),
                priority,
                state: state.into(),
                max_concurrent: u64::from(q.max_concurrent.max(1)),
                speed_limit_bps: q.speed_limit_bps,
            };
            let db = self.db.clone();
            enqueue_db_write(Box::new(move || {
                if let Err(error) = db.upsert_queue(&record) {
                    tracing::warn!(%error, "could not persist queue");
                }
            }));
        }
    }
    fn apply_service_event(&mut self, event: ServiceEvent) {
        fn upsert(items: &mut Vec<DownloadItem>, r: DownloadRecord) {
            let Some(id) = r.id.and_then(|x| u64::try_from(x).ok()) else {
                return;
            };
            let item = download_item_from_record(r);
            if let Some(old) = items.iter_mut().find(|d| d.id == id) {
                *old = item
            } else {
                items.insert(0, item)
            }
        }
        match event {
            ServiceEvent::Added(r) => {
                if let Some(id) = r.id.and_then(|x| u64::try_from(x).ok()) {
                    self.selected_id = id;
                }
                upsert(&mut self.downloads, r);
            }
            ServiceEvent::Started {
                id, total_bytes, ..
            } => {
                if let Some(d) = self.downloads.iter_mut().find(|d| d.id == id as u64) {
                    d.status = DownloadStatus::Downloading;
                    if let Some(n) = total_bytes {
                        d.size_gb = n as f32 / 1_073_741_824.0
                    }
                }
            }
            ServiceEvent::Progress {
                id,
                downloaded_bytes,
                total_bytes,
                speed_bps,
            } => {
                if let Some(d) = self.downloads.iter_mut().find(|d| d.id == id as u64) {
                    d.downloaded_bytes = downloaded_bytes;
                    d.total_bytes = total_bytes;
                    if let Some(n) = total_bytes.filter(|n| *n > 0) {
                        d.size_gb = n as f32 / 1_073_741_824.0;
                        d.progress = (downloaded_bytes as f32 / n as f32 * 100.0).clamp(0.0, 100.0)
                    }
                    d.speed_mbs = speed_bps as f32 / 1_048_576.0;
                    d.eta = if total_bytes.is_some_and(|n| n > 0) {
                        d.format_eta()
                    } else {
                        "—".into()
                    };
                }
                #[cfg(not(test))]
                if self.last_native_status_update.elapsed() >= Duration::from_millis(500) {
                    self.update_native_status(
                        aurex::win_native::TaskbarProgressState::Normal,
                        downloaded_bytes,
                        total_bytes.unwrap_or(0),
                    );
                    self.last_native_status_update = Instant::now();
                }
            }
            ServiceEvent::Paused { id, .. } => {
                if let Some(d) = self.downloads.iter_mut().find(|d| d.id == id as u64) {
                    d.status = DownloadStatus::Paused;
                    d.speed_mbs = 0.0;
                    d.eta = "Paused".into()
                }
                #[cfg(not(test))]
                self.update_native_status(aurex::win_native::TaskbarProgressState::Paused, 0, 0);
            }
            ServiceEvent::Completed {
                id,
                path,
                total_bytes,
                ..
            } => {
                if let Some(d) = self.downloads.iter_mut().find(|d| d.id == id as u64) {
                    d.status = DownloadStatus::Completed;
                    d.progress = 100.0;
                    d.size_gb = total_bytes as f32 / 1_073_741_824.0;
                    d.speed_mbs = 0.0;
                    d.eta = "Done".into();
                    d.destination = path.to_string_lossy().into_owned()
                }
                self.push_toast("Download completed", ToastKind::Success);
                if let Some(action) = self.armed_completion_action
                    && !self.downloads.iter().any(|d| {
                        matches!(
                            d.status,
                            DownloadStatus::Downloading | DownloadStatus::Queued
                        )
                    })
                {
                    self.armed_completion_action = None;
                    let plan = aurex::desktop::plan_completion_action(to_library_action(action));
                    self.push_toast(
                        format!("All downloads complete — {}", plan.description),
                        ToastKind::Info,
                    );
                    if plan.requires_confirmation {
                        self.modal = Some(ActiveModal::CompletionCountdown {
                            action,
                            remaining_secs: 15,
                        });
                        self.motion.open_modal();
                    }
                }
                #[cfg(not(test))]
                {
                    self.update_native_status(
                        aurex::win_native::TaskbarProgressState::NoProgress,
                        total_bytes,
                        total_bytes,
                    );
                    if self.settings.notify_complete
                        && let Some(tray) = &self.tray
                    {
                        tray.notify("Download completed", "Your download has finished.", false);
                    }
                }
            }
            ServiceEvent::Failed { id, error } => {
                if let Some(d) = self.downloads.iter_mut().find(|d| d.id == id as u64) {
                    d.status = DownloadStatus::Failed;
                    d.speed_mbs = 0.0;
                    d.eta = "—".into();
                    d.last_error = Some(error.clone());
                }
                self.push_toast(format!("Download failed: {error}"), ToastKind::Warning);
                #[cfg(not(test))]
                {
                    self.update_native_status(aurex::win_native::TaskbarProgressState::Error, 0, 0);
                    if let Some(tray) = &self.tray {
                        tray.notify("Download failed", &error, true);
                    }
                }
            }
            ServiceEvent::Removed(id) => self.downloads.retain(|d| d.id != id as u64),
        }
        self.sync_queue_counts();
    }
    #[cfg(not(test))]
    fn update_native_status(
        &self,
        state: aurex::win_native::TaskbarProgressState,
        completed: u64,
        total: u64,
    ) {
        let active: Vec<_> = self
            .downloads
            .iter()
            .filter(|d| d.status == DownloadStatus::Downloading)
            .collect();
        let speed: f32 = active.iter().map(|d| d.speed_mbs).sum();
        let tray = self.tray.clone();
        let tooltip = aurex::win_native::format_tray_tooltip(active.len(), speed);
        aurex::win_native::submit_native_status(tray, tooltip, state, completed, total);
    }
    fn effective_speed_limit_bps(&self, scheduler_cap_bps: Option<u64>) -> u64 {
        let manual_bps = if self.settings.global_limit_enabled {
            let base = u64::from(self.settings.global_limit_mbs) * 1_000_000;
            if self.settings.gaming_mode {
                base.min(15_000_000)
            } else {
                base
            }
        } else if self.settings.gaming_mode {
            15_000_000
        } else {
            0
        };
        let sched_bps = scheduler_cap_bps.unwrap_or(0);
        match (manual_bps, sched_bps) {
            (0, s) => s,
            (m, 0) => m,
            (m, s) => m.min(s),
        }
    }
    fn persist_scheduler(&self) {
        #[derive(serde::Serialize)]
        struct SchedulerSnapshot<'a> {
            enabled: bool,
            start_time: &'a str,
            stop_time: &'a str,
            speed_cap_mbs: u32,
            nightly_uncapped: bool,
            auto_start_primary: bool,
            auto_retry_failed: bool,
            completion_action: u8,
        }
        let snapshot = SchedulerSnapshot {
            enabled: self.scheduler.enabled,
            start_time: &self.scheduler.start_time,
            stop_time: &self.scheduler.stop_time,
            speed_cap_mbs: self.scheduler.speed_cap_mbs,
            nightly_uncapped: self.scheduler.nightly_uncapped,
            auto_start_primary: self.scheduler.auto_start_primary,
            auto_retry_failed: self.scheduler.auto_retry_failed,
            completion_action: match self.scheduler.completion_action {
                CompletionAction::NotifyOnly => 0,
                CompletionAction::SleepSystem => 1,
                CompletionAction::ExitAurex => 2,
                CompletionAction::ShutDown => 3,
            },
        };
        let json = match serde_json::to_string(&snapshot) {
            Ok(j) => j,
            Err(_) => return,
        };
        let db = self.db.clone();
        enqueue_db_write(Box::new(move || {
            if let Err(error) = db.set_setting("scheduler_config", &json) {
                tracing::warn!(%error, "could not persist scheduler config");
            }
        }));
    }
    fn persist_settings(&self) {
        #[derive(serde::Serialize)]
        struct SettingsSnapshot {
            launch_on_startup: bool,
            minimize_to_tray: bool,
            auto_check_updates: bool,
            auto_categorize: bool,
            preallocate_disk: bool,
            verify_checksums: bool,
            default_download_dir: String,
            default_segments: u32,
            prefer_http3: bool,
            adaptive_mirrors: bool,
            global_limit_enabled: bool,
            global_limit_mbs: u32,
            gaming_mode: bool,
            use_system_proxy: bool,
            bypass_local_proxy: bool,
            proxy_host: String,
            intercept_browser_downloads: bool,
            floating_media_bar: bool,
            notify_complete: bool,
            sound_on_fail: bool,
            high_contrast_theme: bool,
            tabular_numbers: bool,
            reduced_motion: bool,
            rendering_engine: String,
        }
        let s = &self.settings;
        let snap = SettingsSnapshot {
            launch_on_startup: s.launch_on_startup,
            minimize_to_tray: s.minimize_to_tray,
            auto_check_updates: s.auto_check_updates,
            auto_categorize: s.auto_categorize,
            preallocate_disk: s.preallocate_disk,
            verify_checksums: s.verify_checksums,
            default_download_dir: s.default_download_dir.clone(),
            default_segments: s.default_segments,
            prefer_http3: s.prefer_http3,
            adaptive_mirrors: s.adaptive_mirrors,
            global_limit_enabled: s.global_limit_enabled,
            global_limit_mbs: s.global_limit_mbs,
            gaming_mode: s.gaming_mode,
            use_system_proxy: s.use_system_proxy,
            bypass_local_proxy: s.bypass_local_proxy,
            proxy_host: s.proxy_host.clone(),
            intercept_browser_downloads: s.intercept_browser_downloads,
            floating_media_bar: s.floating_media_bar,
            notify_complete: s.notify_complete,
            sound_on_fail: s.sound_on_fail,
            high_contrast_theme: s.high_contrast_theme,
            tabular_numbers: s.tabular_numbers,
            reduced_motion: s.reduced_motion,
            rendering_engine: s.rendering_engine.storage_value().to_string(),
        };
        let db = self.db.clone();
        enqueue_db_write(Box::new(move || {
            let _ = db.set_setting("rendering_engine", &snap.rendering_engine);
            if let Ok(json) = serde_json::to_string(&snap)
                && let Err(error) = db.set_setting("settings_v2", &json)
            {
                tracing::warn!(%error, "could not persist settings_v2");
            }
            let _ = db.set_setting("settings.default_download_dir", &snap.default_download_dir);
            let _ = db.set_setting("settings.default_segments", &snap.default_segments);
            let _ = db.set_setting("settings.global_limit_mbs", &snap.global_limit_mbs);
            let _ = db.set_setting("settings.global_limit_enabled", &snap.global_limit_enabled);
            let _ = db.set_setting("settings.reduced_motion", &snap.reduced_motion);
            let _ = db.set_setting("settings.proxy_host", &snap.proxy_host);
            let _ = db.set_setting("settings.use_system_proxy", &snap.use_system_proxy);
            let _ = db.set_setting("settings.minimize_to_tray", &snap.minimize_to_tray);
            let _ = db.set_setting("settings.notify_complete", &snap.notify_complete);
            let _ = db.set_setting("settings.launch_on_startup", &snap.launch_on_startup);
        }));
    }
    pub fn new(initial_screen: Screen, show_splash: bool) -> (Self, Task<Message>) {
        #[cfg(test)]
        let db = Database::in_memory()
            .unwrap_or_else(|error| panic!("could not initialize test database: {error}"));
        #[cfg(not(test))]
        let db = match Database::open_default() {
            Ok(db) => db,
            Err(error) => {
                tracing::warn!(%error, "could not open on-disk database; using in-memory database");
                Database::in_memory()
                    .unwrap_or_else(|error| panic!("could not initialize database: {error}"))
            }
        };
        if let Err(error) = db.recover_interrupted_downloads() {
            tracing::warn!(%error, "could not recover interrupted downloads");
        }
        let service = Arc::new(
            AppService::new(db.clone(), DownloadConfig::default()).expect("service initialization"),
        );
        let service_events = Arc::new(Mutex::new(Some(
            service.take_events().expect("service event receiver"),
        )));
        #[cfg(not(test))]
        let (tray, tray_receiver) = match aurex::win_native::TrayHandle::spawn() {
            Some((tray, receiver)) => (Some(Arc::new(tray)), receiver),
            None => {
                let (_tx, receiver) = mpsc::channel(1);
                (None, receiver)
            }
        };
        let rows = db.list_downloads().unwrap_or_else(|error| {
            tracing::warn!(%error, "could not load persisted downloads");
            Vec::new()
        });
        #[cfg(test)]
        let downloads: Vec<DownloadItem> = mock_data::initial_downloads();
        #[cfg(not(test))]
        let downloads: Vec<DownloadItem> =
            rows.into_iter().map(download_item_from_record).collect();
        #[cfg(test)]
        let _ = rows;
        #[cfg(test)]
        let total_speed: f32 = downloads
            .iter()
            .filter(|d| d.status == DownloadStatus::Downloading)
            .map(|d| d.speed_mbs)
            .sum();
        #[cfg(not(test))]
        let total_speed = 0.0;
        let motion = MotionState::new(show_splash, initial_screen.indicator_y(), total_speed);
        let mut settings = SettingsState::default();
        if let Ok(Some(json)) = db.get_setting::<String>("settings_v2")
            && let Ok(v) = serde_json::from_str::<serde_json::Value>(&json)
        {
            if let Some(b) = v.get("launch_on_startup").and_then(|x| x.as_bool()) {
                settings.launch_on_startup = b;
            }
            if let Some(b) = v.get("minimize_to_tray").and_then(|x| x.as_bool()) {
                settings.minimize_to_tray = b;
            }
            if let Some(b) = v.get("auto_check_updates").and_then(|x| x.as_bool()) {
                settings.auto_check_updates = b;
            }
            if let Some(b) = v.get("auto_categorize").and_then(|x| x.as_bool()) {
                settings.auto_categorize = b;
            }
            if let Some(b) = v.get("preallocate_disk").and_then(|x| x.as_bool()) {
                settings.preallocate_disk = b;
            }
            if let Some(b) = v.get("verify_checksums").and_then(|x| x.as_bool()) {
                settings.verify_checksums = b;
            }
            if let Some(s) = v.get("default_download_dir").and_then(|x| x.as_str()) {
                settings.default_download_dir = s.to_string();
            }
            if let Some(n) = v.get("default_segments").and_then(|x| x.as_u64()) {
                settings.default_segments = n as u32;
            }
            if let Some(b) = v.get("prefer_http3").and_then(|x| x.as_bool()) {
                settings.prefer_http3 = b;
            }
            if let Some(b) = v.get("adaptive_mirrors").and_then(|x| x.as_bool()) {
                settings.adaptive_mirrors = b;
            }
            if let Some(b) = v.get("global_limit_enabled").and_then(|x| x.as_bool()) {
                settings.global_limit_enabled = b;
            }
            if let Some(n) = v.get("global_limit_mbs").and_then(|x| x.as_u64()) {
                settings.global_limit_mbs = n as u32;
            }
            if let Some(b) = v.get("gaming_mode").and_then(|x| x.as_bool()) {
                settings.gaming_mode = b;
            }
            if let Some(b) = v.get("use_system_proxy").and_then(|x| x.as_bool()) {
                settings.use_system_proxy = b;
            }
            if let Some(b) = v.get("bypass_local_proxy").and_then(|x| x.as_bool()) {
                settings.bypass_local_proxy = b;
            }
            if let Some(s) = v.get("proxy_host").and_then(|x| x.as_str()) {
                settings.proxy_host = s.to_string();
            }
            if let Some(b) = v
                .get("intercept_browser_downloads")
                .and_then(|x| x.as_bool())
            {
                settings.intercept_browser_downloads = b;
            }
            if let Some(b) = v.get("floating_media_bar").and_then(|x| x.as_bool()) {
                settings.floating_media_bar = b;
            }
            if let Some(b) = v.get("notify_complete").and_then(|x| x.as_bool()) {
                settings.notify_complete = b;
            }
            if let Some(b) = v.get("sound_on_fail").and_then(|x| x.as_bool()) {
                settings.sound_on_fail = b;
            }
            if let Some(b) = v.get("high_contrast_theme").and_then(|x| x.as_bool()) {
                settings.high_contrast_theme = b;
            }
            if let Some(b) = v.get("tabular_numbers").and_then(|x| x.as_bool()) {
                settings.tabular_numbers = b;
            }
            if let Some(b) = v.get("reduced_motion").and_then(|x| x.as_bool()) {
                settings.reduced_motion = b;
            }
            if let Some(s) = v.get("rendering_engine").and_then(|x| x.as_str()) {
                settings.rendering_engine = RenderingEngine::from_storage(s);
            }
        }
        if let Ok(Some(value)) = db.get_setting::<String>("rendering_engine") {
            settings.rendering_engine = RenderingEngine::from_storage(&value);
        }
        if let Ok(Some(value)) = db.get_setting("settings.default_download_dir") {
            settings.default_download_dir = value;
        }
        if let Ok(Some(value)) = db.get_setting("settings.default_segments") {
            settings.default_segments = value;
        }
        if let Ok(Some(value)) = db.get_setting("settings.global_limit_mbs") {
            settings.global_limit_mbs = value;
        }
        if let Ok(Some(value)) = db.get_setting("settings.global_limit_enabled") {
            settings.global_limit_enabled = value;
        }
        if let Ok(Some(value)) = db.get_setting("settings.reduced_motion") {
            settings.reduced_motion = value;
        }
        if let Ok(Some(value)) = db.get_setting("settings.proxy_host") {
            settings.proxy_host = value;
        }
        if let Ok(Some(value)) = db.get_setting("settings.use_system_proxy") {
            settings.use_system_proxy = value;
        }
        if let Ok(Some(value)) = db.get_setting("settings.minimize_to_tray") {
            settings.minimize_to_tray = value;
        }
        if let Ok(Some(value)) = db.get_setting("settings.notify_complete") {
            settings.notify_complete = value;
        }
        if let Ok(Some(value)) = db.get_setting("settings.launch_on_startup") {
            settings.launch_on_startup = value;
        }
        service.set_global_speed_limit_bps(if settings.global_limit_enabled {
            u64::from(settings.global_limit_mbs) * 1024 * 1024
        } else {
            0
        });
        #[cfg(not(test))]
        let stored_categories = db.list_categories().unwrap_or_default();
        #[cfg(test)]
        let stored_categories: Vec<aurex::db::Category> = Vec::new();
        #[cfg(not(test))]
        let stored_queues = db.list_queues().unwrap_or_default();
        #[cfg(test)]
        let stored_queues: Vec<aurex::db::Queue> = Vec::new();
        let app = Self {
            screen: initial_screen,
            downloads,
            categories: if stored_categories.is_empty() {
                mock_data::initial_categories()
            } else {
                stored_categories
                    .into_iter()
                    .map(|x| CategoryItem {
                        name: x.name,
                        extensions: x.extensions,
                        directory: x.directory,
                        item_count: x.item_count as u32,
                        storage_share: 0.0,
                    })
                    .collect()
            },
            queues: if stored_queues.is_empty() {
                mock_data::initial_queues()
            } else {
                stored_queues
                    .into_iter()
                    .map(|x| QueueItem {
                        id: x.id as u64,
                        name: x.name,
                        state: match x.state.as_str() {
                            "Paused" => QueueState::Paused,
                            "Scheduled" => QueueState::Scheduled,
                            "Idle" => QueueState::Idle,
                            _ => QueueState::Running,
                        },
                        active_count: 0,
                        pending_count: 0,
                        speed_limit: x
                            .speed_limit_bps
                            .map(|v| format!("{} MB/s", v / 1_000_000))
                            .unwrap_or_else(|| "Unlimited".into()),
                        speed_limit_bps: x.speed_limit_bps,
                        max_concurrent: x.max_concurrent.clamp(1, 32) as u32,
                        priority: match x.priority {
                            2 => crate::models::queue::QueuePriority::High,
                            0 => crate::models::queue::QueuePriority::Low,
                            _ => crate::models::queue::QueuePriority::Normal,
                        },
                    })
                    .collect()
            },
            selected_queue_id: 1,
            scheduler: {
                let mut sc = mock_data::initial_scheduler();
                if let Ok(Some(json)) = db.get_setting::<String>("scheduler_config")
                    && let Ok(v) = serde_json::from_str::<serde_json::Value>(&json)
                {
                    if let Some(b) = v.get("enabled").and_then(|x| x.as_bool()) {
                        sc.enabled = b;
                    }
                    if let Some(s) = v.get("start_time").and_then(|x| x.as_str()) {
                        sc.start_time = s.to_string();
                    }
                    if let Some(s) = v.get("stop_time").and_then(|x| x.as_str()) {
                        sc.stop_time = s.to_string();
                    }
                    if let Some(n) = v.get("speed_cap_mbs").and_then(|x| x.as_u64()) {
                        sc.speed_cap_mbs = n as u32;
                    }
                    if let Some(b) = v.get("nightly_uncapped").and_then(|x| x.as_bool()) {
                        sc.nightly_uncapped = b;
                    }
                    if let Some(b) = v.get("auto_start_primary").and_then(|x| x.as_bool()) {
                        sc.auto_start_primary = b;
                    }
                    if let Some(b) = v.get("auto_retry_failed").and_then(|x| x.as_bool()) {
                        sc.auto_retry_failed = b;
                    }
                    if let Some(n) = v.get("completion_action").and_then(|x| x.as_u64()) {
                        sc.completion_action = match n {
                            1 => CompletionAction::SleepSystem,
                            2 => CompletionAction::ExitAurex,
                            3 => CompletionAction::ShutDown,
                            _ => CompletionAction::NotifyOnly,
                        };
                    }
                }
                sc
            },
            video: mock_data::initial_video_state(),
            browsers: mock_data::initial_browsers(),
            settings,
            active_backend: {
                let raw = if std::env::var("ICED_BACKEND").as_deref() == Ok("tiny-skia") {
                    "tiny-skia"
                } else {
                    "wgpu"
                };
                if std::env::var_os("AUREX_BACKEND_ENV_OVERRIDE").is_some() {
                    format!("env:{raw}")
                } else {
                    raw.into()
                }
            },
            armed_completion_action: None,
            scheduler_retried_ids: std::collections::HashSet::new(),
            speed_history: {
                #[cfg(test)]
                {
                    mock_data::initial_speed_history()
                }
                #[cfg(not(test))]
                {
                    vec![0.0; 36]
                }
            },
            filter: DownloadFilter::All,
            selected_id: 1,
            search_query: String::new(),
            all_paused: false,
            modal: None,
            context_menu_id: None,
            toasts: Vec::new(),
            motion,
            is_minimized: false,
            last_frame: None,
            last_native_status_update: Instant::now() - Duration::from_secs(1),
            next_id: 100,
            tick_count: 0,
            db,
            service,
            service_events: ServiceEvents(service_events),
            #[cfg(not(test))]
            tray,
            #[cfg(not(test))]
            tray_events: TrayEvents(Arc::new(Mutex::new(Some(tray_receiver)))),
        };
        (app, Task::done(Message::BrowserRefreshAll))
    }

    pub fn push_toast(&mut self, msg: impl Into<String>, kind: ToastKind) {
        self.next_id += 1;
        self.toasts.push(ToastItem {
            id: self.next_id,
            message: msg.into(),
            kind,
            elapsed: 0.0,
            duration: 3.2,
        });
        if self.toasts.len() > 4 {
            self.toasts.remove(0);
        }
    }

    fn has_spinner(&self) -> bool {
        self.video.analysis == VideoAnalysisState::Loading
            || self.browsers.iter().any(|b| b.pinging)
    }

    fn has_active_downloads(&self) -> bool {
        self.downloads
            .iter()
            .any(|d| d.status == DownloadStatus::Downloading)
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::WindowEvent(event) => match event {
                iced::window::Event::Opened { size, .. } | iced::window::Event::Resized(size) => {
                    self.is_minimized = size.width <= 0.0 || size.height <= 0.0;
                }
                iced::window::Event::Focused => self.is_minimized = false,
                iced::window::Event::Unfocused => self.is_minimized = true,
                iced::window::Event::CloseRequested => {
                    if self.settings.minimize_to_tray {
                        #[cfg(not(test))]
                        let _ = aurex::win_native::hide_main_window();
                        self.is_minimized = true;
                        return Task::none();
                    }
                    flush_db_writes();
                    return iced::exit();
                }
                _ => {}
            },
            Message::Navigate(screen) => {
                if self.screen != screen {
                    self.screen = screen;
                    self.context_menu_id = None;
                    self.motion
                        .trigger_screen_enter(screen.indicator_y(), screen == Screen::Dashboard);
                }
                if screen == Screen::BrowserIntegration {
                    return Task::done(Message::BrowserRefreshAll);
                }
            }
            Message::SkipSplash => {
                self.motion.skip_splash();
            }
            Message::FrameTick(now) => {
                let dt = self
                    .last_frame
                    .map(|prev| (now - prev).as_secs_f32().clamp(0.001, 0.05))
                    .unwrap_or(0.016);
                log_frame_tick(dt * 1000.0);
                self.last_frame = Some(now);

                let target_speed: f32 = self
                    .downloads
                    .iter()
                    .filter(|d| d.status == DownloadStatus::Downloading)
                    .map(|d| d.speed_mbs)
                    .sum();
                let has_active = self.has_active_downloads();
                let has_spin = self.has_spinner();

                let should_unmount_modal =
                    self.motion.advance(dt, target_speed, has_active, has_spin);
                if should_unmount_modal {
                    self.modal = None;
                }

                for d in &mut self.downloads {
                    d.interpolate(dt, self.motion.reduced_motion);
                }

                for t in &mut self.toasts {
                    t.elapsed += dt;
                }
                self.toasts.retain(|t| t.elapsed < t.duration);

                if !self.motion.needs_frames(
                    &self.downloads,
                    &self.toasts,
                    self.modal.is_some(),
                    has_spin,
                    self.is_minimized,
                ) {
                    self.last_frame = None;
                }
            }
            Message::SimTick => {
                #[cfg(test)]
                {
                    self.tick_count += 1;
                    let mut completed_names = Vec::new();
                    let mut total_speed = 0.0;
                    for (idx, item) in self.downloads.iter_mut().enumerate() {
                        if item.tick((self.tick_count + idx as u64) as f32) {
                            completed_names.push(item.name.clone());
                        }
                        if item.status == DownloadStatus::Downloading {
                            total_speed += item.speed_mbs;
                        }
                    }
                    for name in completed_names {
                        self.push_toast(format!("Completed: {name}"), ToastKind::Success);
                    }
                    if self.speed_history.len() >= 36 {
                        self.speed_history.remove(0);
                    }
                    self.speed_history.push(total_speed);
                }
            }
            Message::ServiceEvent(event) => {
                self.apply_service_event(*event);
            }
            #[cfg(not(test))]
            Message::TrayCommand(command) => match command {
                aurex::win_native::TrayCommand::ShowHide => {
                    let _ = aurex::win_native::toggle_main_window_visibility();
                }
                aurex::win_native::TrayCommand::PauseAll
                | aurex::win_native::TrayCommand::ResumeAll => {
                    let service = self.service.clone();
                    let command = if matches!(command, aurex::win_native::TrayCommand::PauseAll) {
                        ServiceCommand::PauseAll
                    } else {
                        ServiceCommand::ResumeAll
                    };
                    return Task::perform(
                        async move {
                            let _ = service.execute(command).await;
                        },
                        |_| Message::DismissToast(0),
                    );
                }
                aurex::win_native::TrayCommand::Exit => {
                    flush_db_writes();
                    return iced::exit();
                }
            },
            Message::SchedulerTick => {
                let cfg = aurex::models::scheduler::SchedulerConfig {
                    enabled: self.scheduler.enabled,
                    start_time: self.scheduler.start_time.clone(),
                    stop_time: self.scheduler.stop_time.clone(),
                    speed_cap_mbs: self.scheduler.speed_cap_mbs,
                    completion_action: match self.scheduler.completion_action {
                        CompletionAction::NotifyOnly => {
                            aurex::models::scheduler::CompletionAction::NotifyOnly
                        }
                        CompletionAction::SleepSystem => {
                            aurex::models::scheduler::CompletionAction::SleepSystem
                        }
                        CompletionAction::ExitAurex => {
                            aurex::models::scheduler::CompletionAction::ExitAurex
                        }
                        CompletionAction::ShutDown => {
                            aurex::models::scheduler::CompletionAction::ShutDown
                        }
                    },
                    nightly_uncapped: self.scheduler.nightly_uncapped,
                    auto_start_primary: self.scheduler.auto_start_primary,
                    auto_retry_failed: self.scheduler.auto_retry_failed,
                };
                let decision = aurex::scheduler::evaluate(&cfg, chrono::Local::now().time());
                if let Ok(decision) = decision {
                    let cap = self.effective_speed_limit_bps(decision.speed_limit_bytes_per_second);
                    self.service.set_global_speed_limit_bps(cap);
                    let mut cmds = vec![ServiceCommand::SetGlobalSpeedLimit(cap)];
                    let primary_active = self
                        .queues
                        .first()
                        .is_some_and(|q| q.state != QueueState::Paused);
                    if decision.should_auto_start
                        && primary_active
                        && let Some(queued) = self
                            .downloads
                            .iter()
                            .find(|d| d.status == DownloadStatus::Queued)
                    {
                        cmds.push(ServiceCommand::Resume(queued.id as i64));
                    }
                    if decision.should_retry_failed {
                        let to_retry: Vec<u64> = self
                            .downloads
                            .iter()
                            .filter(|d| {
                                d.status == DownloadStatus::Failed
                                    && !self.scheduler_retried_ids.contains(&d.id)
                            })
                            .map(|d| d.id)
                            .collect();
                        for id in to_retry {
                            self.scheduler_retried_ids.insert(id);
                            cmds.push(ServiceCommand::Retry(id as i64));
                        }
                    }
                    let service = self.service.clone();
                    return Task::perform(
                        async move {
                            for cmd in cmds {
                                let _ = service.execute(cmd).await;
                            }
                        },
                        |_| Message::DismissToast(0),
                    );
                }
            }
            Message::ConfirmRemoveFile(id, delete_file) => {
                self.modal = None;
                let service = self.service.clone();
                return Task::perform(
                    async move {
                        let _ = service
                            .execute(ServiceCommand::Remove {
                                id: id as i64,
                                delete_file,
                            })
                            .await;
                    },
                    |_| Message::CloseModal,
                );
            }
            Message::SearchChanged(q) => {
                self.search_query = q;
                if self.screen != Screen::Downloads {
                    self.screen = Screen::Downloads;
                    self.motion
                        .trigger_screen_enter(Screen::Downloads.indicator_y(), false);
                }
            }
            Message::TogglePauseAll => {
                self.all_paused = !self.all_paused;
                for d in &mut self.downloads {
                    if self.all_paused && d.status == DownloadStatus::Downloading {
                        d.status = DownloadStatus::Paused;
                        d.speed_mbs = 0.0;
                        d.eta = "Paused".to_string();
                        d.status_flash_t = 1.0;
                    } else if !self.all_paused && d.status == DownloadStatus::Paused {
                        d.status = DownloadStatus::Downloading;
                        d.speed_mbs = 22.4;
                        d.eta = d.format_eta();
                        d.status_flash_t = 1.0;
                    }
                }
                let msg = if self.all_paused {
                    "All active transfers paused"
                } else {
                    "Paused transfers resumed"
                };
                self.push_toast(msg, ToastKind::Success);
                let service = self.service.clone();
                let command = if self.all_paused {
                    ServiceCommand::PauseAll
                } else {
                    ServiceCommand::ResumeAll
                };
                return Task::perform(
                    async move {
                        let _ = service.execute(command).await;
                    },
                    |_| Message::DismissToast(0),
                );
            }
            Message::OpenQuickDownload => {
                self.modal = Some(ActiveModal::QuickDownload {
                    url: "https://mirror.example.org/releases/aurex-benchmark.tar.zst".to_string(),
                    category: "Software".to_string(),
                });
                self.motion.open_modal();
            }
            Message::CloseModal => {
                if self.motion.close_modal() {
                    self.modal = None;
                } else {
                    self.context_menu_id = None;
                }
            }
            Message::QuickUrlChanged(url) => {
                if let Some(ActiveModal::QuickDownload { url: u, .. }) = &mut self.modal {
                    *u = url;
                }
            }
            Message::QuickCategoryChanged(cat) => {
                if let Some(ActiveModal::QuickDownload { category, .. }) = &mut self.modal {
                    *category = cat;
                }
            }
            Message::SubmitQuickDownload => {
                if let Some(ActiveModal::QuickDownload { url, category }) = self.modal.clone() {
                    let valid = match validate_download_url(url.trim()) {
                        Ok(url) => url,
                        Err(error) => {
                            self.push_toast(
                                format!("Invalid download URL: {error}"),
                                ToastKind::Warning,
                            );
                            return Task::none();
                        }
                    };
                    let name = sanitize_filename(
                        valid
                            .path_segments()
                            .and_then(|mut parts| parts.next_back())
                            .filter(|s| !s.is_empty())
                            .unwrap_or("download"),
                    );
                    let directory = self
                        .categories
                        .iter()
                        .find(|c| c.name == category)
                        .map(|c| c.directory.clone())
                        .filter(|d| !d.trim().is_empty())
                        .unwrap_or_else(|| self.settings.default_download_dir.clone());
                    if self.motion.close_modal() {
                        self.modal = None;
                    }
                    let service = self.service.clone();
                    let url = valid.to_string();
                    let filename = name;
                    let dir = PathBuf::from(directory);
                    let connections = self.settings.default_segments as usize;
                    return Task::perform(
                        async move {
                            service
                                .execute(ServiceCommand::Start {
                                    url,
                                    destination_dir: dir,
                                    filename,
                                    category,
                                    connections,
                                    speed_limit_bps: None,
                                })
                                .await
                        },
                        |_| Message::CloseModal,
                    );
                }
            }
            Message::OpenNewCategory => {
                self.modal = Some(ActiveModal::NewCategory {
                    name: String::new(),
                    extensions: String::new(),
                });
                self.motion.open_modal();
            }
            Message::OpenEditCategory(idx) => {
                if let Some(c) = self.categories.get(idx) {
                    self.modal = Some(ActiveModal::EditCategory {
                        index: idx,
                        name: c.name.clone(),
                        extensions: c.extensions.clone(),
                        directory: c.directory.clone(),
                    });
                    self.motion.open_modal();
                }
            }
            Message::CategoryNameChanged(val) => match &mut self.modal {
                Some(ActiveModal::NewCategory { name, .. })
                | Some(ActiveModal::EditCategory { name, .. }) => *name = val,
                _ => {}
            },
            Message::CategoryExtChanged(val) => match &mut self.modal {
                Some(ActiveModal::NewCategory { extensions, .. })
                | Some(ActiveModal::EditCategory { extensions, .. }) => *extensions = val,
                _ => {}
            },
            Message::CategoryDirChanged(val) => {
                if let Some(ActiveModal::EditCategory { directory, .. }) = &mut self.modal {
                    *directory = val;
                }
            }
            Message::SubmitCategoryModal => {
                if let Some(m) = self.modal.clone() {
                    match m {
                        ActiveModal::NewCategory { name, extensions } => {
                            let cat_name = if name.trim().is_empty() {
                                "Datasets".to_string()
                            } else {
                                name.trim().to_string()
                            };
                            let exts = if extensions.trim().is_empty() {
                                ".parquet .csv .jsonl".to_string()
                            } else {
                                extensions.trim().to_string()
                            };
                            self.categories.push(CategoryItem {
                                name: cat_name.clone(),
                                extensions: exts,
                                item_count: 0,
                                directory: PathBuf::from(&self.settings.default_download_dir)
                                    .join(&cat_name)
                                    .to_string_lossy()
                                    .into_owned(),
                                storage_share: 0.08,
                            });
                            self.push_toast(
                                format!("Category \"{cat_name}\" created"),
                                ToastKind::Success,
                            );
                        }
                        ActiveModal::EditCategory {
                            index,
                            name,
                            extensions,
                            directory,
                        } => {
                            if let Some(c) = self.categories.get_mut(index) {
                                c.name = name.trim().to_string();
                                c.extensions = extensions.trim().to_string();
                                c.directory = directory.trim().to_string();
                                let updated_name = c.name.clone();
                                self.push_toast(
                                    format!("Updated rules for {updated_name}"),
                                    ToastKind::Success,
                                );
                            }
                        }
                        ActiveModal::QuickDownload { .. } | ActiveModal::ConfirmDelete { .. } => {}
                        ActiveModal::BrowserSetup { .. } => {}
                        ActiveModal::ConfirmCompletionAction(_) => {}
                        ActiveModal::CompletionCountdown { .. } => {}
                        ActiveModal::UpdateUrl { .. } => {}
                    }
                    let cats: Vec<aurex::db::Category> = self
                        .categories
                        .iter()
                        .enumerate()
                        .map(|(index, category)| aurex::db::Category {
                            id: index as i64 + 1,
                            name: category.name.clone(),
                            extensions: category.extensions.clone(),
                            directory: category.directory.clone(),
                            item_count: category.item_count as u64,
                        })
                        .collect();
                    let db = self.db.clone();
                    enqueue_db_write(Box::new(move || {
                        for cat in cats {
                            if let Err(error) = db.upsert_category(&cat) {
                                tracing::warn!(%error, "could not persist category");
                            }
                        }
                    }));
                    if self.motion.close_modal() {
                        self.modal = None;
                    }
                }
            }
            Message::FilterChanged(f) => {
                self.filter = f;
                self.motion.trigger_tab_enter();
            }
            Message::ToggleDownloadCheck(id, checked) => {
                if let Some(d) = self.downloads.iter_mut().find(|x| x.id == id) {
                    d.selected = checked;
                }
            }
            Message::ToggleSelectAllDownloads(select) => {
                let q = self.search_query.trim().to_ascii_lowercase();
                let mut matched = false;
                for d in &mut self.downloads {
                    let matches = self.filter.matches(d.status)
                        && (q.is_empty()
                            || d.name.to_ascii_lowercase().contains(&q)
                            || d.category.to_ascii_lowercase().contains(&q)
                            || d.url.to_ascii_lowercase().contains(&q));
                    if matches {
                        matched = true;
                        d.selected = select;
                    }
                }
                if !select && !matched {
                    for d in &mut self.downloads {
                        d.selected = false;
                    }
                }
            }
            Message::SelectDownload(id) => {
                self.selected_id = id;
                self.context_menu_id = None;
                self.screen = Screen::DownloadDetails;
                self.motion
                    .trigger_screen_enter(Screen::DownloadDetails.indicator_y(), false);
            }
            Message::OpenContextMenu(id) => {
                self.context_menu_id = Some(id);
            }
            Message::CloseContextMenu => {
                self.context_menu_id = None;
            }
            Message::TogglePauseDownload(id) => {
                self.context_menu_id = None;
                let mut msg = None;
                if let Some(d) = self.downloads.iter_mut().find(|x| x.id == id) {
                    if d.status == DownloadStatus::Completed {
                        return Task::none();
                    }
                    if d.status == DownloadStatus::Downloading {
                        d.status = DownloadStatus::Paused;
                        d.speed_mbs = 0.0;
                        d.eta = "Paused".to_string();
                        d.status_flash_t = 1.0;
                        msg = Some(format!("Paused {}", d.name));
                    } else {
                        d.status = DownloadStatus::Downloading;
                        d.speed_mbs = 24.0;
                        d.eta = d.format_eta();
                        d.status_flash_t = 1.0;
                        msg = Some(format!("Resumed {}", d.name));
                    }
                }
                if let Some(m) = msg {
                    self.push_toast(m, ToastKind::Info);
                }
                let paused = self
                    .downloads
                    .iter()
                    .find(|x| x.id == id)
                    .is_some_and(|x| x.status == DownloadStatus::Paused);
                let service = self.service.clone();
                return Task::perform(
                    async move {
                        let _ = service
                            .execute(if paused {
                                ServiceCommand::Pause(id as i64)
                            } else {
                                ServiceCommand::Resume(id as i64)
                            })
                            .await;
                    },
                    |_| Message::DismissToast(0),
                );
            }
            Message::RetryDownload(id) => {
                let mut msg = None;
                if let Some(d) = self.downloads.iter_mut().find(|x| x.id == id) {
                    d.status = DownloadStatus::Downloading;
                    d.speed_mbs = 0.0;
                    d.eta = "Starting…".into();
                    d.status_flash_t = 1.0;
                    msg = Some(format!("Retrying {}", d.name));
                }
                if let Some(m) = msg {
                    self.push_toast(m, ToastKind::Info);
                }
                let service = self.service.clone();
                return Task::perform(
                    async move {
                        let _ = service.execute(ServiceCommand::Retry(id as i64)).await;
                    },
                    |_| Message::DismissToast(0),
                );
            }
            Message::RemoveDownload(id) => {
                self.context_menu_id = None;
                if let Some(item) = self.downloads.iter().find(|d| d.id == id) {
                    self.modal = Some(ActiveModal::ConfirmDelete {
                        id,
                        name: item.name.clone(),
                    });
                    self.motion.open_modal();
                    return Task::none();
                }
                if let Err(error) = self.db.delete_download(id as i64) {
                    tracing::warn!(%error, id, "could not delete download record");
                }
                if let Some(pos) = self.downloads.iter().position(|x| x.id == id) {
                    let removed = self.downloads.remove(pos);
                    if self.selected_id == id {
                        self.selected_id = self.downloads.first().map(|d| d.id).unwrap_or(0);
                    }
                    self.push_toast(format!("Removed {}", removed.name), ToastKind::Warning);
                }
            }
            Message::CopyDownloadUrl(id) => {
                self.context_menu_id = None;
                if let Some(d) = self.downloads.iter().find(|x| x.id == id) {
                    let url = d.url.clone();
                    self.push_toast(format!("Copied URL for {}", d.name), ToastKind::Success);
                    return iced::clipboard::write(url);
                }
            }
            Message::OpenDownloadInBrowser(id) => {
                self.context_menu_id = None;
                if let Some(item) = self.downloads.iter().find(|x| x.id == id) {
                    match validate_download_url(&item.url) {
                        Ok(url) if matches!(url.scheme(), "http" | "https") => {
                            let safe_url = url.to_string();
                            #[cfg(windows)]
                            {
                                use std::os::windows::process::CommandExt;
                                let escaped = safe_url.replace('"', "");
                                let _ = std::process::Command::new("cmd")
                                    .args(["/C", "start", "", &format!("\"{escaped}\"")])
                                    .creation_flags(0x08000000)
                                    .spawn();
                            }
                            self.push_toast("Opened download URL in browser", ToastKind::Info);
                        }
                        _ => self.push_toast(
                            "Only valid HTTP/HTTPS URLs can be opened",
                            ToastKind::Warning,
                        ),
                    }
                }
            }
            Message::CopyDownloadDiagnostics(id) => {
                self.context_menu_id = None;
                if let Some(item) = self.downloads.iter().find(|x| x.id == id) {
                    let safe_url = url::Url::parse(&item.url)
                        .ok()
                        .map(|url| {
                            let path = url.path().chars().take(180).collect::<String>();
                            format!("{}{}", url.host_str().unwrap_or("unknown host"), path)
                        })
                        .unwrap_or_else(|| "unknown host".to_string());
                    let diagnostics = format!(
                        "File: {}\nStatus: {}\nSize: {}\nSource: {}\nError: {}",
                        item.name,
                        item.status.label(),
                        item.format_size(),
                        safe_url,
                        item.short_error().unwrap_or_else(|| "None".to_string())
                    );
                    self.push_toast("Copied privacy-safe diagnostics", ToastKind::Success);
                    return iced::clipboard::write(diagnostics);
                }
            }
            Message::OpenUpdateUrlModal(id) => {
                self.context_menu_id = None;
                if let Some(item) = self.downloads.iter().find(|x| x.id == id) {
                    self.modal = Some(ActiveModal::UpdateUrl {
                        id,
                        url: item.url.clone(),
                    });
                    self.motion.open_modal();
                }
            }
            Message::UpdateUrlInputChanged(value) => {
                if let Some(ActiveModal::UpdateUrl { url, .. }) = &mut self.modal {
                    *url = value;
                }
            }
            Message::SubmitUpdatedUrl => {
                if let Some(ActiveModal::UpdateUrl { id, url }) = self.modal.clone() {
                    if let Err(error) = validate_download_url(url.trim()) {
                        self.push_toast(
                            format!("Invalid download URL: {error}"),
                            ToastKind::Warning,
                        );
                        return Task::none();
                    }
                    if self.motion.close_modal() {
                        self.modal = None;
                    }
                    let service = self.service.clone();
                    return Task::perform(
                        async move {
                            service
                                .execute(ServiceCommand::UpdateUrl {
                                    id: id as i64,
                                    new_url: url.trim().to_string(),
                                })
                                .await
                        },
                        |_| Message::CloseModal,
                    );
                }
            }
            Message::BulkResume => {
                let any_selected = self.downloads.iter().any(|d| d.selected);
                let ids: Vec<u64> = self
                    .downloads
                    .iter()
                    .filter(|d| {
                        (d.selected || !any_selected)
                            && d.status != DownloadStatus::Completed
                            && d.status != DownloadStatus::Downloading
                    })
                    .map(|d| d.id)
                    .collect();
                for d in &mut self.downloads {
                    if ids.contains(&d.id) {
                        d.status = DownloadStatus::Downloading;
                        d.eta = d.format_eta();
                        d.status_flash_t = 1.0;
                    }
                }
                self.push_toast(
                    format!("Resumed {} transfer(s)", ids.len()),
                    ToastKind::Success,
                );
                #[cfg(not(test))]
                if !ids.is_empty() {
                    let service = self.service.clone();
                    return Task::perform(
                        async move {
                            for id in ids {
                                let _ = service.execute(ServiceCommand::Resume(id as i64)).await;
                            }
                        },
                        |_| Message::DismissToast(0),
                    );
                }
            }
            Message::BulkPause => {
                let any_selected = self.downloads.iter().any(|d| d.selected);
                let ids: Vec<u64> = self
                    .downloads
                    .iter()
                    .filter(|d| {
                        (d.selected || !any_selected) && d.status == DownloadStatus::Downloading
                    })
                    .map(|d| d.id)
                    .collect();
                for d in &mut self.downloads {
                    if ids.contains(&d.id) {
                        d.status = DownloadStatus::Paused;
                        d.speed_mbs = 0.0;
                        d.eta = "Paused".to_string();
                        d.status_flash_t = 1.0;
                    }
                }
                self.push_toast(format!("Paused {} transfer(s)", ids.len()), ToastKind::Info);
                #[cfg(not(test))]
                if !ids.is_empty() {
                    let service = self.service.clone();
                    return Task::perform(
                        async move {
                            for id in ids {
                                let _ = service.execute(ServiceCommand::Pause(id as i64)).await;
                            }
                        },
                        |_| Message::DismissToast(0),
                    );
                }
            }
            Message::BulkRemove => {
                let ids: Vec<u64> = self
                    .downloads
                    .iter()
                    .filter(|d| d.selected)
                    .map(|d| d.id)
                    .collect();
                self.downloads.retain(|d| !d.selected);
                self.push_toast(
                    format!("Removed {} selected transfer(s) from history", ids.len()),
                    ToastKind::Warning,
                );
                #[cfg(not(test))]
                if !ids.is_empty() {
                    let service = self.service.clone();
                    return Task::perform(
                        async move {
                            for id in ids {
                                let _ = service
                                    .execute(ServiceCommand::Remove {
                                        id: id as i64,
                                        delete_file: false,
                                    })
                                    .await;
                            }
                        },
                        |_| Message::DismissToast(0),
                    );
                }
            }
            Message::OpenRecent(id) => {
                if let Some(d) = self.downloads.iter().find(|x| x.id == id) {
                    let destination = PathBuf::from(&d.destination);
                    let path = if destination
                        .file_name()
                        .is_some_and(|name| name == d.name.as_str())
                    {
                        destination
                    } else {
                        destination.join(&d.name)
                    };
                    if path.exists() {
                        #[cfg(windows)]
                        {
                            let _ = std::process::Command::new("explorer")
                                .arg(format!("/select,{}", path.display()))
                                .spawn();
                        }
                        self.push_toast(format!("Opened folder for {}", d.name), ToastKind::Info);
                    } else {
                        self.push_toast(
                            format!("File is not on disk yet: {}", d.name),
                            ToastKind::Warning,
                        );
                    }
                }
            }
            Message::SelectQueue(id) => {
                self.selected_queue_id = id;
            }
            Message::QueueToggle(id) => {
                let mut msg = None;
                let mut new_state = None;
                if let Some(q) = self.queues.iter_mut().find(|x| x.id == id) {
                    q.state = if q.state == QueueState::Running {
                        QueueState::Paused
                    } else {
                        QueueState::Running
                    };
                    new_state = Some(q.state);
                    msg = Some(format!("{} is now {}", q.name, q.state.label()));
                }
                if let Some(m) = msg {
                    self.push_toast(m, ToastKind::Info);
                }
                self.persist_queue(id);
                let queue_state = new_state.map(|st| st.label().to_string());
                if let Some(state) = queue_state {
                    let service = self.service.clone();
                    return Task::perform(
                        async move {
                            let _ = service
                                .execute(ServiceCommand::SetQueueState {
                                    queue_id: id as i64,
                                    state,
                                })
                                .await;
                        },
                        |_| Message::DismissToast(0),
                    );
                }
            }
            Message::QueueBumpPriority(id) => {
                let mut msg = None;
                let mut record = None;
                if let Some(q) = self.queues.iter_mut().find(|x| x.id == id) {
                    q.priority = q.priority.bump_up();
                    msg = Some(format!("{} priority set to {}", q.name, q.priority.label()));
                    record = Some(aurex::db::Queue {
                        id: q.id as i64,
                        name: q.name.clone(),
                        priority: match q.priority {
                            crate::models::queue::QueuePriority::High => 2,
                            crate::models::queue::QueuePriority::Normal => 1,
                            crate::models::queue::QueuePriority::Low => 0,
                        },
                        state: q.state.label().to_string(),
                        max_concurrent: u64::from(q.max_concurrent.max(1)),
                        speed_limit_bps: q.speed_limit_bps,
                    });
                }
                if let Some(m) = msg {
                    self.push_toast(m, ToastKind::Success);
                }
                self.persist_queue(id);
                #[cfg(not(test))]
                if let Some(q) = record {
                    let service = self.service.clone();
                    return Task::perform(
                        async move {
                            let _ = service.execute(ServiceCommand::UpsertQueue(q)).await;
                        },
                        |_| Message::DismissToast(0),
                    );
                }
                #[cfg(test)]
                let _ = record;
            }
            Message::QueueStop(id) => {
                let mut msg = None;
                if let Some(q) = self.queues.iter_mut().find(|x| x.id == id) {
                    q.state = QueueState::Idle;
                    msg = Some(format!("Stopped {}", q.name));
                }
                if let Some(m) = msg {
                    self.push_toast(m, ToastKind::Warning);
                }
                self.persist_queue(id);
                #[cfg(not(test))]
                {
                    let service = self.service.clone();
                    return Task::perform(
                        async move {
                            let _ = service
                                .execute(ServiceCommand::SetQueueState {
                                    queue_id: id as i64,
                                    state: "Idle".into(),
                                })
                                .await;
                        },
                        |_| Message::DismissToast(0),
                    );
                }
            }
            Message::QueueSetConcurrency(id, value) => {
                let clamped = value.clamp(1, 16);
                let mut record = None;
                if let Some(q) = self.queues.iter_mut().find(|x| x.id == id) {
                    q.max_concurrent = clamped;
                    record = Some(aurex::db::Queue {
                        id: q.id as i64,
                        name: q.name.clone(),
                        priority: match q.priority {
                            crate::models::queue::QueuePriority::High => 2,
                            crate::models::queue::QueuePriority::Normal => 1,
                            crate::models::queue::QueuePriority::Low => 0,
                        },
                        state: q.state.label().to_string(),
                        max_concurrent: u64::from(clamped),
                        speed_limit_bps: q.speed_limit_bps,
                    });
                }
                self.persist_queue(id);
                self.push_toast(
                    format!("Queue concurrency set to {clamped}"),
                    ToastKind::Info,
                );
                #[cfg(not(test))]
                if let Some(q) = record {
                    let service = self.service.clone();
                    return Task::perform(
                        async move {
                            let _ = service.execute(ServiceCommand::UpsertQueue(q)).await;
                        },
                        |_| Message::DismissToast(0),
                    );
                }
                #[cfg(test)]
                let _ = record;
            }
            Message::ReorderDownloadInQueue(id, move_up) => {
                let _ = self.db.reorder_download_in_queue(id as i64, move_up);
                if let Some(queue_id) = self
                    .downloads
                    .iter()
                    .find(|d| d.id == id)
                    .map(|d| d.queue_id)
                {
                    let mut same: Vec<&mut DownloadItem> = self
                        .downloads
                        .iter_mut()
                        .filter(|d| d.queue_id == queue_id)
                        .collect();
                    same.sort_by_key(|d| (d.queue_position, d.id));
                    if let Some(idx) = same.iter().position(|d| d.id == id) {
                        let swap = if move_up {
                            idx.checked_sub(1)
                        } else if idx + 1 < same.len() {
                            Some(idx + 1)
                        } else {
                            None
                        };
                        if let Some(target) = swap {
                            let tmp = same[idx].queue_position;
                            same[idx].queue_position = same[target].queue_position;
                            same[target].queue_position = tmp;
                        }
                    }
                }
                #[cfg(not(test))]
                {
                    let service = self.service.clone();
                    return Task::perform(
                        async move {
                            let _ = service
                                .execute(ServiceCommand::ReorderInQueue {
                                    id: id as i64,
                                    move_up,
                                })
                                .await;
                        },
                        |_| Message::DismissToast(0),
                    );
                }
            }
            Message::MoveDownloadToQueue(id, queue_id) => {
                let next_pos = self
                    .downloads
                    .iter()
                    .filter(|d| d.queue_id == queue_id)
                    .map(|d| d.queue_position)
                    .max()
                    .map_or(0, |m| m + 1);
                if let Some(d) = self.downloads.iter_mut().find(|d| d.id == id) {
                    d.queue_id = queue_id;
                    d.queue_position = next_pos;
                }
                self.sync_queue_counts();
                let _ = self
                    .db
                    .update_download_queue(id as i64, queue_id as i64, next_pos);
                self.push_toast(
                    format!("Moved transfer to queue #{queue_id}"),
                    ToastKind::Info,
                );
                #[cfg(not(test))]
                {
                    let service = self.service.clone();
                    return Task::perform(
                        async move {
                            let _ = service
                                .execute(ServiceCommand::MoveToQueue {
                                    id: id as i64,
                                    queue_id: queue_id as i64,
                                })
                                .await;
                        },
                        |_| Message::DismissToast(0),
                    );
                }
            }
            Message::SchedulerToggleEnabled(v) => {
                self.scheduler.enabled = v;
                self.push_toast(
                    if v {
                        "Scheduler enabled"
                    } else {
                        "Scheduler paused"
                    },
                    ToastKind::Info,
                );
            }
            Message::SchedulerStartChanged(v) => self.scheduler.start_time = v,
            Message::SchedulerStopChanged(v) => self.scheduler.stop_time = v,
            Message::SchedulerCapChanged(v) => self.scheduler.speed_cap_mbs = v,
            Message::SchedulerActionChanged(a) => self.scheduler.completion_action = a,
            Message::SchedulerNightly(v) => self.scheduler.nightly_uncapped = v,
            Message::SchedulerAutoPrimary(v) => self.scheduler.auto_start_primary = v,
            Message::SchedulerAutoRetry(v) => self.scheduler.auto_retry_failed = v,
            Message::SchedulerSave => {
                self.persist_scheduler();
                let plan = aurex::desktop::plan_completion_action(to_library_action(
                    self.scheduler.completion_action,
                ));
                if plan.requires_confirmation {
                    self.modal = Some(ActiveModal::ConfirmCompletionAction(
                        self.scheduler.completion_action,
                    ));
                    self.motion.open_modal();
                    return Task::none();
                }
                self.armed_completion_action = None;
                let cap = self.effective_speed_limit_bps(None);
                self.service.set_global_speed_limit_bps(cap);
                self.push_toast(
                    format!(
                        "Saved window {} - {}",
                        self.scheduler.start_time, self.scheduler.stop_time
                    ),
                    ToastKind::Success,
                );
            }
            Message::VideoUrlChanged(u) => self.video.url_input = u,
            Message::VideoAnalyze => {
                if let Err(error) = validate_download_url(&self.video.url_input) {
                    self.push_toast(format!("Invalid video URL: {error}"), ToastKind::Warning);
                    return Task::none();
                }
                self.video.analysis = VideoAnalysisState::Loading;
                #[cfg(not(test))]
                {
                    let url = self.video.url_input.clone();
                    return Task::perform(
                        async move {
                            aurex::video_backend::probe_media(&url)
                                .await
                                .map_err(|e| e.to_string())
                        },
                        Message::VideoProbeResult,
                    );
                }
                #[cfg(test)]
                return Task::perform(sleep_ms(750), |_| Message::VideoAnalysisComplete);
            }
            Message::VideoProbeResult(result) => match result {
                Ok(info) => {
                    let duration = info
                        .duration_secs
                        .map(|s| format!("{:02}:{:02}", s as u64 / 60, s as u64 % 60))
                        .unwrap_or_else(|| "Unknown duration".into());
                    self.video.analysis = VideoAnalysisState::Ready {
                        title: info.title,
                        duration,
                        estimated_gb: "Estimate unavailable".into(),
                    };
                }
                Err(error) => {
                    self.video.analysis = VideoAnalysisState::Idle;
                    self.push_toast(
                        format!("Video analysis failed: {error}"),
                        ToastKind::Warning,
                    );
                }
            },
            Message::VideoAnalysisComplete => {
                self.video.analysis = VideoAnalysisState::Ready {
                    title: "AUREX Architecture Walkthrough — 4K HDR Master".to_string(),
                    duration: "14:28".to_string(),
                    estimated_gb: if self.video.audio_only {
                        "0.18 GB".to_string()
                    } else {
                        "2.64 GB".to_string()
                    },
                };
            }
            Message::VideoQualityChanged(q) => self.video.quality = q,
            Message::VideoFormatChanged(f) => self.video.format = f,
            Message::VideoAudioOnlyChanged(a) => self.video.audio_only = a,
            Message::VideoSubtitlesChanged(s) => self.video.include_subtitles = s,
            Message::VideoAddToDownloads => {
                let valid = match validate_download_url(self.video.url_input.trim()) {
                    Ok(url) => url.to_string(),
                    Err(error) => {
                        self.push_toast(format!("Invalid video URL: {error}"), ToastKind::Warning);
                        return Task::none();
                    }
                };
                #[cfg(not(test))]
                {
                    let format_id = match self.video.quality {
                        VideoQuality::Uhd4k => {
                            Some("bestvideo[height<=2160]+bestaudio/best".to_string())
                        }
                        VideoQuality::Qhd2k => {
                            Some("bestvideo[height<=1440]+bestaudio/best".to_string())
                        }
                        VideoQuality::FullHd1080 => {
                            Some("bestvideo[height<=1080]+bestaudio/best".to_string())
                        }
                        VideoQuality::Hd720 => {
                            Some("bestvideo[height<=720]+bestaudio/best".to_string())
                        }
                    };
                    let output_format = if self.video.audio_only {
                        Some("flac".to_string())
                    } else {
                        Some(self.video.format.to_string().to_ascii_lowercase())
                    };
                    let request = aurex::video_backend::VideoDownloadRequest {
                        url: valid,
                        format_id: if self.video.audio_only {
                            Some("bestaudio/best".to_string())
                        } else {
                            format_id
                        },
                        audio_only: self.video.audio_only,
                        subtitles: self.video.include_subtitles,
                        output_dir: PathBuf::from(self.settings.default_download_dir.clone()),
                    };
                    let ffmpeg = aurex::video_backend::find_in_path("ffmpeg");
                    let db = self.db.clone();
                    let category = if self.video.audio_only {
                        "Music".to_string()
                    } else {
                        "Videos".to_string()
                    };
                    let extension = output_format.clone().unwrap_or_else(|| "mkv".to_string());
                    let title_stem = match &self.video.analysis {
                        VideoAnalysisState::Ready { title, .. } if !title.trim().is_empty() => {
                            sanitize_filename(title)
                        }
                        _ => "video".to_string(),
                    };
                    let filename = sanitize_filename(&format!("{title_stem}.{extension}"));
                    let destination = request
                        .output_dir
                        .join(&filename)
                        .to_string_lossy()
                        .into_owned();
                    return Task::perform(
                        async move {
                            let (tx, _rx) = mpsc::channel(1);
                            let (_cancel_tx, cancel_rx) = tokio::sync::watch::channel(false);
                            match aurex::video_backend::download_media_with_format(
                                &request,
                                ffmpeg.as_deref(),
                                output_format.as_deref(),
                                tx,
                                cancel_rx,
                            )
                            .await
                            {
                                Ok(()) => {
                                    let record = DownloadRecord {
                                        id: None,
                                        name: filename,
                                        url: request.url,
                                        category,
                                        destination,
                                        total_bytes: None,
                                        downloaded_bytes: 0,
                                        status: "Completed".into(),
                                        checksum_sha256: None,
                                        last_error: None,
                                        queue_id: 1,
                                        queue_position: 0,
                                        created_at: String::new(),
                                        updated_at: String::new(),
                                    };
                                    db.insert_download(&record)
                                        .map(|id| format!("Video saved to history (#{id})"))
                                        .map_err(|e| e.to_string())
                                }
                                Err(error) => Err(error.to_string()),
                            }
                        },
                        Message::VideoDownloadFinished,
                    );
                }
                #[cfg(test)]
                {
                    let _ = valid;
                }
            }
            Message::VideoDownloadFinished(result) => match result {
                Ok(message) => self.push_toast(message, ToastKind::Success),
                Err(error) => self.push_toast(
                    format!("Video download failed: {error}"),
                    ToastKind::Warning,
                ),
            },
            Message::ConfirmCompletionAction => {
                let action = match self.modal {
                    Some(ActiveModal::ConfirmCompletionAction(action)) => action,
                    _ => return Task::none(),
                };
                let plan = aurex::desktop::plan_completion_action(to_library_action(action));
                self.armed_completion_action = Some(action);
                if self.motion.close_modal() {
                    self.modal = None;
                }
                self.push_toast(
                    format!("Armed completion action: {}", plan.description),
                    ToastKind::Info,
                );
            }
            Message::CompletionCountdownTick => {
                let next = match self.modal {
                    Some(ActiveModal::CompletionCountdown {
                        action,
                        remaining_secs,
                    }) => Some((action, remaining_secs.saturating_sub(1))),
                    _ => None,
                };
                if let Some((action, remaining)) = next {
                    if remaining == 0 {
                        self.modal = None;
                        flush_db_writes();
                        if matches!(action, CompletionAction::ExitAurex) {
                            #[cfg(not(test))]
                            return iced::exit();
                            #[cfg(test)]
                            self.push_toast(
                                "Executed completion action: Exit AUREX",
                                ToastKind::Info,
                            );
                        } else {
                            let res = aurex::desktop::execute_completion_action(
                                to_library_action(action),
                                true,
                                cfg!(test),
                            );
                            match res {
                                Ok(note) => self.push_toast(
                                    format!("Completion action: {note}"),
                                    ToastKind::Info,
                                ),
                                Err(err) => self.push_toast(
                                    format!("Completion action failed: {err}"),
                                    ToastKind::Warning,
                                ),
                            }
                        }
                    } else {
                        self.modal = Some(ActiveModal::CompletionCountdown {
                            action,
                            remaining_secs: remaining,
                        });
                    }
                }
            }
            Message::CancelCompletionCountdown => {
                self.armed_completion_action = None;
                let _ = self.motion.close_modal();
                self.modal = None;
                self.push_toast("Completion action cancelled", ToastKind::Info);
            }
            Message::ExecuteCompletionActionNow => {
                let action = match self.modal {
                    Some(ActiveModal::CompletionCountdown { action, .. }) => Some(action),
                    _ => None,
                };
                if let Some(action) = action {
                    self.modal = None;
                    flush_db_writes();
                    if matches!(action, CompletionAction::ExitAurex) {
                        #[cfg(not(test))]
                        return iced::exit();
                        #[cfg(test)]
                        self.push_toast("Executed completion action: Exit AUREX", ToastKind::Info);
                    } else {
                        let res = aurex::desktop::execute_completion_action(
                            to_library_action(action),
                            true,
                            cfg!(test),
                        );
                        match res {
                            Ok(note) => self
                                .push_toast(format!("Completion action: {note}"), ToastKind::Info),
                            Err(err) => self.push_toast(
                                format!("Completion action failed: {err}"),
                                ToastKind::Warning,
                            ),
                        }
                    }
                }
            }
            Message::BrowserRefreshAll => {
                let ids = ["chrome", "edge", "brave", "vivaldi"];
                return Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            ids.into_iter()
                                .map(|id| {
                                    let kind = browser_kind(id);
                                    (id, aurex::native_host::verify_browser_connection(kind))
                                })
                                .collect()
                        })
                        .await
                        .unwrap_or_default()
                    },
                    Message::BrowserRefreshComplete,
                );
            }
            Message::BrowserRefreshComplete(items) => {
                for (id, diag) in items {
                    if let Some(b) = self.browsers.iter_mut().find(|b| b.id == id) {
                        apply_browser_diagnostics(b, diag);
                    }
                }
            }
            Message::BrowserRepair(id) => {
                let kind = browser_kind(id);
                return Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            aurex::native_host::repair_browser_registration(kind, None)
                                .map_err(|e| e.to_string())
                        })
                        .await
                        .unwrap_or_else(|e| Err(e.to_string()))
                    },
                    move |r| Message::BrowserRepairComplete(id, r),
                );
            }
            Message::BrowserRepairComplete(id, result) => {
                if let Some(b) = self.browsers.iter_mut().find(|b| b.id == id) {
                    b.pinging = false;
                }
                match result {
                    Ok(diag) => {
                        if let Some(b) = self.browsers.iter_mut().find(|b| b.id == id) {
                            apply_browser_diagnostics(b, diag);
                        }
                        self.push_toast("Browser registration refreshed", ToastKind::Success);
                    }
                    Err(e) => {
                        self.push_toast(format!("Browser repair failed: {e}"), ToastKind::Warning)
                    }
                }
            }
            Message::BrowserUnregister(id) => {
                let kind = browser_kind(id);
                return Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            aurex::native_host::unregister_host(
                                kind,
                                aurex::native_host::HOST_NAME,
                            )
                            .map_err(|e| e.to_string())?;
                            Ok(aurex::native_host::verify_browser_connection(kind))
                        })
                        .await
                        .unwrap_or_else(|e| Err(e.to_string()))
                    },
                    move |r| Message::BrowserUnregisterComplete(id, r),
                );
            }
            Message::BrowserUnregisterComplete(id, result) => match result {
                Ok(diag) => {
                    if let Some(b) = self.browsers.iter_mut().find(|b| b.id == id) {
                        apply_browser_diagnostics(b, diag);
                    }
                    self.push_toast("Browser host unregistered", ToastKind::Success);
                }
                Err(e) => self.push_toast(
                    format!("Browser unregister failed: {e}"),
                    ToastKind::Warning,
                ),
            },
            Message::ExtensionHandshakeReceived { browser } => {
                for b in &mut self.browsers {
                    let matches = browser
                        .as_ref()
                        .map(|v| v.eq_ignore_ascii_case(b.id) || v.eq_ignore_ascii_case(b.name))
                        .unwrap_or(
                            b.installed
                                && matches!(
                                    b.state,
                                    crate::models::browser::BrowserConnectionState::HostReady
                                        | crate::models::browser::BrowserConnectionState::Connected
                                ),
                        );
                    if matches {
                        b.state = crate::models::browser::BrowserConnectionState::Connected;
                        b.connected = true;
                        b.last_extension_handshake = true;
                        b.host_status = "Extension Connected".into();
                    }
                }
            }
            Message::BrowserTest(id) => {
                if let Some(b) = self.browsers.iter_mut().find(|x| x.id == id) {
                    b.pinging = true;
                }
                let kind = match id {
                    "edge" => aurex::native_host::BrowserKind::Edge,
                    "brave" => aurex::native_host::BrowserKind::Brave,
                    "vivaldi" => aurex::native_host::BrowserKind::Vivaldi,
                    _ => aurex::native_host::BrowserKind::Chrome,
                };
                return Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            aurex::native_host::verify_browser_connection(kind)
                        })
                        .await
                        .unwrap_or(
                            aurex::native_host::BrowserDiagnostics {
                                installed: true,
                                version: None,
                                detected_extension_ids: vec![],
                                manifest_path: None,
                                host_exe_path: None,
                                state: aurex::native_host::BrowserConnectionState::Disconnected,
                                detail: "verification task failed".into(),
                                rtt_ms: None,
                                registered_origins: Vec::new(),
                            },
                        )
                    },
                    move |diag| Message::BrowserPingComplete(id, diag),
                );
            }
            Message::BrowserPingComplete(id, diag) => {
                let ok = matches!(
                    diag.state,
                    aurex::native_host::BrowserConnectionState::HostReady
                        | aurex::native_host::BrowserConnectionState::Connected
                );
                let mut msg = None;
                if let Some(b) = self.browsers.iter_mut().find(|x| x.id == id) {
                    b.pinging = false;
                    apply_browser_diagnostics(b, diag);
                    msg = Some(format!("{}: {}", b.name, b.host_status));
                }
                if let Some(m) = msg {
                    self.push_toast(
                        m,
                        if ok {
                            ToastKind::Success
                        } else {
                            ToastKind::Warning
                        },
                    );
                }
            }
            Message::BrowserGuide(id) => {
                self.modal = Some(ActiveModal::BrowserSetup {
                    browser_id: id,
                    extension_id: String::new(),
                });
                self.motion.open_modal();
            }
            Message::BrowserSetupExtIdChanged(value) => {
                if let Some(ActiveModal::BrowserSetup { extension_id, .. }) = &mut self.modal {
                    *extension_id = value;
                }
            }
            Message::BrowserSetupRegister => {
                let Some(ActiveModal::BrowserSetup {
                    browser_id,
                    extension_id,
                }) = self.modal.clone()
                else {
                    return Task::none();
                };
                if !matches!(browser_id, "chrome" | "edge" | "brave" | "vivaldi") {
                    self.push_toast("Unsupported browser", ToastKind::Warning);
                    return Task::none();
                }
                let browser = browser_kind(browser_id);
                let manual_ext = {
                    let trimmed = extension_id.trim();
                    if trimmed.is_empty() {
                        None
                    } else {
                        Some(trimmed.to_string())
                    }
                };
                if let Some(b) = self.browsers.iter_mut().find(|b| b.id == browser_id) {
                    b.pinging = true;
                }
                if self.motion.close_modal() {
                    self.modal = None;
                }
                return Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            aurex::native_host::repair_browser_registration(
                                browser,
                                manual_ext.as_deref(),
                            )
                            .map_err(|e| e.to_string())
                        })
                        .await
                        .unwrap_or_else(|e| Err(e.to_string()))
                    },
                    move |r| Message::BrowserRepairComplete(browser_id, r),
                );
            }
            Message::BrowserSetupUnregister => {
                let Some(ActiveModal::BrowserSetup { browser_id, .. }) = self.modal.clone() else {
                    return Task::none();
                };
                let browser = match browser_id {
                    "chrome" => Some(aurex::native_host::BrowserKind::Chrome),
                    "edge" => Some(aurex::native_host::BrowserKind::Edge),
                    "brave" => Some(aurex::native_host::BrowserKind::Brave),
                    "vivaldi" => Some(aurex::native_host::BrowserKind::Vivaldi),
                    _ => None,
                };
                let result = if let Some(browser) = browser {
                    #[cfg(not(test))]
                    {
                        aurex::native_host::unregister_host(browser, aurex::native_host::HOST_NAME)
                            .map_err(|e| e.to_string())
                    }
                    #[cfg(test)]
                    {
                        let _ = browser;
                        Err("Browser unregistration is unavailable in tests".to_string())
                    }
                } else {
                    Err("Unsupported browser".to_string())
                };
                match result {
                    Ok(()) => {
                        if let Some(b) = self.browsers.iter_mut().find(|b| b.id == browser_id) {
                            b.connected = false;
                            b.host_status = "Awaiting Install".to_string();
                        }
                        if self.motion.close_modal() {
                            self.modal = None;
                        }
                        self.push_toast("Native messaging host unregistered", ToastKind::Info);
                    }
                    Err(error) => self.push_toast(
                        format!("Could not unregister host: {error}"),
                        ToastKind::Warning,
                    ),
                }
            }
            Message::SettingsTabChanged(t) => {
                self.settings.active_tab = t;
                self.motion.trigger_tab_enter();
            }
            Message::SettingsRenderingEngineChanged(engine) => {
                self.settings.rendering_engine = engine;
                self.persist_settings();
            }
            Message::SettingsToggle(t) => {
                match t {
                    SettingToggle::LaunchOnStartup(v) => {
                        self.settings.launch_on_startup = v;
                        #[cfg(not(test))]
                        {
                            if let Ok(exe) = std::env::current_exe()
                                && let Err(error) =
                                    aurex::desktop::set_launch_on_startup("AUREX", &exe, v)
                            {
                                eprintln!(
                                    "Warning: failed to update startup registration: {error}"
                                );
                            }
                        }
                    }
                    SettingToggle::MinimizeToTray(v) => self.settings.minimize_to_tray = v,
                    SettingToggle::AutoCheckUpdates(v) => self.settings.auto_check_updates = v,
                    SettingToggle::AutoCategorize(v) => self.settings.auto_categorize = v,
                    SettingToggle::PreallocateDisk(v) => self.settings.preallocate_disk = v,
                    SettingToggle::VerifyChecksums(v) => self.settings.verify_checksums = v,
                    SettingToggle::PreferHttp3(v) => self.settings.prefer_http3 = v,
                    SettingToggle::AdaptiveMirrors(v) => self.settings.adaptive_mirrors = v,
                    SettingToggle::GlobalLimitEnabled(v) => self.settings.global_limit_enabled = v,
                    SettingToggle::GamingMode(v) => self.settings.gaming_mode = v,
                    SettingToggle::UseSystemProxy(v) => self.settings.use_system_proxy = v,
                    SettingToggle::BypassLocalProxy(v) => self.settings.bypass_local_proxy = v,
                    SettingToggle::InterceptBrowser(v) => {
                        self.settings.intercept_browser_downloads = v
                    }
                    SettingToggle::FloatingMediaBar(v) => self.settings.floating_media_bar = v,
                    SettingToggle::NotifyComplete(v) => self.settings.notify_complete = v,
                    SettingToggle::SoundOnFail(v) => self.settings.sound_on_fail = v,
                    SettingToggle::HighContrast(v) => self.settings.high_contrast_theme = v,
                    SettingToggle::TabularNumbers(v) => self.settings.tabular_numbers = v,
                    SettingToggle::ReducedMotion(v) => {
                        self.settings.reduced_motion = v;
                        self.motion.reduced_motion = v;
                    }
                }
                self.push_toast("Preference updated", ToastKind::Info);
                self.persist_settings();
                let cap = self.effective_speed_limit_bps(None);
                self.service.set_global_speed_limit_bps(cap);
                let service = self.service.clone();
                return Task::perform(
                    async move {
                        let _ = service
                            .execute(ServiceCommand::SetGlobalSpeedLimit(cap))
                            .await;
                    },
                    |_| Message::DismissToast(0),
                );
            }
            Message::SettingsDirChanged(d) => {
                self.settings.default_download_dir = d;
                self.persist_settings();
            }
            Message::SettingsProxyChanged(p) => {
                self.settings.proxy_host = p;
                self.persist_settings();
            }
            Message::SettingsLimitChanged(l) => {
                self.settings.global_limit_mbs = l;
                self.persist_settings();
                let cap = self.effective_speed_limit_bps(None);
                self.service.set_global_speed_limit_bps(cap);
                let service = self.service.clone();
                return Task::perform(
                    async move {
                        let _ = service
                            .execute(ServiceCommand::SetGlobalSpeedLimit(cap))
                            .await;
                    },
                    |_| Message::DismissToast(0),
                );
            }
            Message::SettingsSegmentsChanged(s) => {
                self.settings.default_segments = s;
                self.persist_settings();
            }
            Message::SettingsReset => {
                let tab = self.settings.active_tab;
                self.settings = SettingsState {
                    active_tab: tab,
                    ..SettingsState::default()
                };
                self.motion.reduced_motion = false;
                self.persist_settings();
                self.push_toast("Settings reset to defaults", ToastKind::Warning);
            }
            Message::DismissToast(id) => self.toasts.retain(|t| t.id != id),
        }
        Task::none()
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let mut subs = vec![iced::window::events().map(|(_, event)| Message::WindowEvent(event))];
        subs.push(iced::event::listen().filter_map(|event| match event {
            iced::Event::Keyboard(iced::keyboard::Event::KeyPressed { key, modifiers, .. })
                if modifiers.control() && matches!(key.as_ref(), iced::keyboard::Key::Character(s) if s.eq_ignore_ascii_case("n")) => Some(Message::OpenQuickDownload),
            iced::Event::Keyboard(iced::keyboard::Event::KeyPressed { key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape), .. }) => Some(Message::CloseModal),
            _ => None,
        }));
        #[cfg(test)]
        if self.has_active_downloads() {
            subs.push(iced::time::every(Duration::from_millis(1100)).map(|_| Message::SimTick));
        }
        subs.push(iced::Subscription::run_with(
            self.service_events.clone(),
            service_event_stream,
        ));
        #[cfg(not(test))]
        subs.push(iced::Subscription::run_with(
            self.tray_events.clone(),
            tray_event_stream,
        ));
        #[cfg(not(test))]
        subs.push(iced::Subscription::run_with(
            IpcContext {
                service: self.service.clone(),
                directory: PathBuf::from(self.settings.default_download_dir.clone()),
                connections: self.settings.default_segments as usize,
            },
            ipc_request_stream,
        ));
        #[cfg(not(test))]
        subs.push(iced::time::every(Duration::from_secs(30)).map(|_| Message::SchedulerTick));
        if matches!(self.modal, Some(ActiveModal::CompletionCountdown { .. })) {
            subs.push(
                iced::time::every(Duration::from_secs(1)).map(|_| Message::CompletionCountdownTick),
            );
        }
        if let Some(interval) = self.motion.frame_interval(
            &self.downloads,
            &self.toasts,
            self.modal.is_some(),
            self.has_spinner(),
            self.is_minimized,
        ) {
            subs.push(iced::time::every(interval).map(Message::FrameTick));
        }
        if subs.is_empty() {
            Subscription::none()
        } else {
            Subscription::batch(subs)
        }
    }

    pub fn view(&self) -> Element<'_, Message> {
        let active_count = self
            .downloads
            .iter()
            .filter(|d| d.status == DownloadStatus::Downloading)
            .count();

        let side = sidebar::sidebar(
            self.screen,
            self.motion.nav_indicator_y.value(),
            self.downloads.len(),
            self.queues.len(),
            active_count,
            self.motion.display_total_speed,
            Message::Navigate,
        );

        let search_box = container(
            row![
                icons::search(14.0, palette::TEXT_MUTED),
                text_input("Filter transfers, categories…", &self.search_query)
                    .on_input(Message::SearchChanged)
                    .size(typography::SIZE_SUB)
                    .padding([5, 4])
                    .width(Length::Fill)
                    .style(styles::search_input),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .width(240)
        .height(34)
        .padding([0, 10])
        .align_y(Alignment::Center)
        .style(styles::card_nested);

        let pause_label = if self.all_paused {
            "Resume All"
        } else {
            "Pause All"
        };

        let topbar = container(
            row![
                row![
                    text(self.screen.title())
                        .size(typography::SIZE_TITLE)
                        .font(typography::FONT_UI_SEMIBOLD)
                        .color(palette::SILVER_HI),
                    text(self.screen.subtitle())
                        .size(typography::SIZE_CAPTION)
                        .color(palette::TEXT_MUTED),
                ]
                .spacing(14)
                .align_y(Alignment::Center),
                space::horizontal(),
                search_box,
                tooltip::with_tooltip(
                    ui_btn::secondary_with_icon(
                        icons::pause(13.0, palette::TEXT_PRIMARY).into(),
                        pause_label,
                        Message::TogglePauseAll,
                    ),
                    "Pause or resume all active transfers",
                ),
                ui_btn::primary_with_icon(
                    icons::plus(13.0, palette::ACCENT_TEXT_ON).into(),
                    "Quick Download",
                    Message::OpenQuickDownload,
                ),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .height(spacing::TOPBAR_H)
        .align_y(Alignment::Center)
        .padding([0, spacing::PAGE_PAD_X as u16])
        .style(styles::topbar);

        let screen_body: Element<'_, Message> = match self.screen {
            Screen::Dashboard => dashboard::view(dashboard::DashboardProps {
                downloads: &self.downloads,
                speed_history: &self.speed_history,
                display_total_speed: self.motion.display_total_speed,
                kpi_progress: self.motion.kpi_progress(),
                shimmer_phase: self.motion.shimmer_phase,
                on_inspect: Box::new(Message::SelectDownload),
                on_view_all: Message::Navigate(Screen::Downloads),
                on_inspect_segments: Message::Navigate(Screen::DownloadDetails),
                on_open_recent: Box::new(Message::OpenRecent),
            }),
            Screen::Downloads => downloads::view(
                &self.downloads,
                self.filter,
                self.selected_id,
                &self.search_query,
                Message::FilterChanged,
                Message::ToggleDownloadCheck,
                Message::ToggleSelectAllDownloads,
                Message::SelectDownload,
                Message::TogglePauseDownload,
                Message::RetryDownload,
                Message::OpenContextMenu,
                Message::BulkResume,
                Message::BulkPause,
                Message::BulkRemove,
                self.motion.tab_progress(),
            ),
            Screen::DownloadDetails => {
                let item = self
                    .downloads
                    .iter()
                    .find(|d| d.id == self.selected_id)
                    .or_else(|| self.downloads.first());
                download_details::view(
                    item,
                    &self.speed_history,
                    self.motion.shimmer_phase,
                    Message::TogglePauseDownload,
                    Message::RetryDownload,
                    Message::RemoveDownload,
                    Message::OpenDownloadInBrowser,
                    Message::OpenUpdateUrlModal,
                    Message::CopyDownloadDiagnostics,
                )
            }
            Screen::Categories => categories::view(
                &self.categories,
                Message::OpenNewCategory,
                Message::OpenEditCategory,
            ),
            Screen::QueueManager => queue_manager::view(
                &self.queues,
                self.selected_queue_id,
                &self.downloads,
                Message::SelectQueue,
                Message::QueueToggle,
                Message::QueueBumpPriority,
                Message::QueueStop,
                Message::QueueSetConcurrency,
                Message::ReorderDownloadInQueue,
                Message::MoveDownloadToQueue,
            ),
            Screen::Scheduler => scheduler::view(
                &self.scheduler,
                Message::SchedulerToggleEnabled,
                Message::SchedulerStartChanged,
                Message::SchedulerStopChanged,
                Message::SchedulerCapChanged,
                Message::SchedulerActionChanged,
                Message::SchedulerNightly,
                Message::SchedulerAutoPrimary,
                Message::SchedulerAutoRetry,
                Message::SchedulerSave,
            ),
            Screen::VideoDownloader => video_downloader::view(
                &self.video,
                self.motion.spinner_angle,
                Message::VideoUrlChanged,
                Message::VideoAnalyze,
                Message::VideoQualityChanged,
                Message::VideoFormatChanged,
                Message::VideoAudioOnlyChanged,
                Message::VideoSubtitlesChanged,
                Message::VideoAddToDownloads,
            ),
            Screen::BrowserIntegration => browser_integration::view(
                &self.browsers,
                self.motion.spinner_angle,
                Message::BrowserTest,
                Message::BrowserRepair,
                Message::BrowserUnregister,
                Message::BrowserGuide,
            ),
            Screen::Settings => settings::view(
                &self.settings,
                Message::SettingsTabChanged,
                Message::SettingsToggle,
                Message::SettingsDirChanged,
                Message::SettingsProxyChanged,
                Message::SettingsLimitChanged,
                Message::SettingsSegmentsChanged,
                Message::SettingsRenderingEngineChanged,
                &self.active_backend,
                Message::SettingsReset,
                self.motion.tab_progress(),
            ),
        };

        // Smooth vertical entrance lift on screen transitions
        let enter_offset = (1.0 - self.motion.screen_progress()) * 24.0;
        let animated_body = column![space::vertical().height(enter_offset), screen_body];

        let content = scrollable(
            container(animated_body)
                .padding([spacing::PAGE_PAD_Y as u16, spacing::PAGE_PAD_X as u16])
                .width(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .style(styles::scroll);

        let main_col = container(column![
            topbar,
            container("")
                .width(Length::Fill)
                .height(1)
                .style(styles::hairline_h),
            content,
        ])
        .width(Length::Fill)
        .height(Length::Fill)
        .style(styles::canvas_bg);

        let base = row![
            side,
            container("")
                .width(1)
                .height(Length::Fill)
                .style(styles::hairline_v),
            main_col,
        ]
        .width(Length::Fill)
        .height(Length::Fill);

        let mut layers = stack![base];

        if let Some(ctx_id) = self.context_menu_id
            && let Some(d) = self.downloads.iter().find(|x| x.id == ctx_id)
        {
            layers = layers.push(
                container(
                    column![
                        context_menu::menu_card(
                            &d.name,
                            Message::SelectDownload(ctx_id),
                            Message::TogglePauseDownload(ctx_id),
                            Message::CopyDownloadUrl(ctx_id),
                            Message::RemoveDownload(ctx_id),
                            Message::CloseContextMenu,
                        ),
                        ui_btn::secondary(
                            "Open in Browser",
                            Message::OpenDownloadInBrowser(ctx_id)
                        ),
                        ui_btn::secondary(
                            "Copy Diagnostics",
                            Message::CopyDownloadDiagnostics(ctx_id)
                        ),
                    ]
                    .spacing(4),
                )
                .width(Length::Fill)
                .height(Length::Fill)
                .padding([128, 48])
                .align_x(Alignment::End)
                .align_y(Alignment::Start),
            );
        }

        if let Some(active_modal) = &self.modal {
            let body: Element<'_, Message> = match active_modal {
                ActiveModal::QuickDownload { url, category } => {
                    let cat_names: Vec<String> =
                        self.categories.iter().map(|c| c.name.clone()).collect();
                    column![
                        text("Quick Download")
                            .size(17)
                            .font(typography::FONT_UI_SEMIBOLD)
                            .color(palette::SILVER_HI),
                        column![
                            text("Source URL")
                                .size(typography::SIZE_CAPTION)
                                .color(palette::TEXT_SECONDARY),
                            text_input("https://…", url)
                                .on_input(Message::QuickUrlChanged)
                                .padding([9, 12])
                                .font(typography::FONT_MONO)
                                .style(styles::input),
                        ]
                        .spacing(6),
                        column![
                            text("Category")
                                .size(typography::SIZE_CAPTION)
                                .color(palette::TEXT_SECONDARY),
                            pick_list(
                                cat_names,
                                Some(category.clone()),
                                Message::QuickCategoryChanged
                            )
                            .width(Length::Fill)
                            .padding([9, 12])
                            .style(styles::pick),
                        ]
                        .spacing(6),
                        row![
                            space::horizontal(),
                            ui_btn::secondary("Cancel", Message::CloseModal),
                            ui_btn::primary("Start Download", Message::SubmitQuickDownload),
                        ]
                        .spacing(10),
                    ]
                    .spacing(16)
                    .into()
                }
                ActiveModal::BrowserSetup {
                    browser_id,
                    extension_id,
                } => {
                    let browser_name = self
                        .browsers
                        .iter()
                        .find(|b| b.id == *browser_id)
                        .map(|b| b.name)
                        .unwrap_or("Chromium browser");
                    column![
                        text("Browser Setup")
                            .size(17)
                            .font(typography::FONT_UI_SEMIBOLD)
                            .color(palette::SILVER_HI),
                        column![
                            text(format!("{browser_name} Extension ID"))
                                .size(typography::SIZE_CAPTION)
                                .color(palette::TEXT_SECONDARY),
                            text_input("32-character extension ID", extension_id)
                                .on_input(Message::BrowserSetupExtIdChanged)
                                .padding([9, 12])
                                .font(typography::FONT_MONO)
                                .style(styles::input),
                        ]
                        .spacing(6),
                        row![
                            space::horizontal(),
                            ui_btn::secondary("Cancel", Message::CloseModal),
                            ui_btn::secondary("Unregister", Message::BrowserSetupUnregister),
                            ui_btn::primary("Register Host", Message::BrowserSetupRegister),
                        ]
                        .spacing(10),
                    ]
                    .spacing(16)
                    .into()
                }
                ActiveModal::NewCategory { name, extensions } => column![
                    text("Create Custom Category")
                        .size(17)
                        .font(typography::FONT_UI_SEMIBOLD)
                        .color(palette::SILVER_HI),
                    column![
                        text("Category Name")
                            .size(typography::SIZE_CAPTION)
                            .color(palette::TEXT_SECONDARY),
                        text_input("e.g. Datasets", name)
                            .on_input(Message::CategoryNameChanged)
                            .padding([9, 12])
                            .style(styles::input),
                    ]
                    .spacing(6),
                    column![
                        text("File Extensions")
                            .size(typography::SIZE_CAPTION)
                            .color(palette::TEXT_SECONDARY),
                        text_input(".parquet .csv .jsonl", extensions)
                            .on_input(Message::CategoryExtChanged)
                            .padding([9, 12])
                            .font(typography::FONT_MONO)
                            .style(styles::input),
                    ]
                    .spacing(6),
                    row![
                        space::horizontal(),
                        ui_btn::secondary("Cancel", Message::CloseModal),
                        ui_btn::primary("Create Category", Message::SubmitCategoryModal),
                    ]
                    .spacing(10),
                ]
                .spacing(16)
                .into(),
                ActiveModal::EditCategory {
                    name,
                    extensions,
                    directory,
                    ..
                } => column![
                    text("Edit Category Rules")
                        .size(17)
                        .font(typography::FONT_UI_SEMIBOLD)
                        .color(palette::SILVER_HI),
                    column![
                        text("Category Name")
                            .size(typography::SIZE_CAPTION)
                            .color(palette::TEXT_SECONDARY),
                        text_input("Category name", name)
                            .on_input(Message::CategoryNameChanged)
                            .padding([9, 12])
                            .style(styles::input),
                    ]
                    .spacing(6),
                    column![
                        text("File Extensions")
                            .size(typography::SIZE_CAPTION)
                            .color(palette::TEXT_SECONDARY),
                        text_input(".zip .rar", extensions)
                            .on_input(Message::CategoryExtChanged)
                            .padding([9, 12])
                            .font(typography::FONT_MONO)
                            .style(styles::input),
                    ]
                    .spacing(6),
                    column![
                        text("Destination Directory")
                            .size(typography::SIZE_CAPTION)
                            .color(palette::TEXT_SECONDARY),
                        text_input("D:\\Downloads", directory)
                            .on_input(Message::CategoryDirChanged)
                            .padding([9, 12])
                            .font(typography::FONT_MONO)
                            .style(styles::input),
                    ]
                    .spacing(6),
                    row![
                        space::horizontal(),
                        ui_btn::secondary("Cancel", Message::CloseModal),
                        ui_btn::primary("Save Rules", Message::SubmitCategoryModal),
                    ]
                    .spacing(10),
                ]
                .spacing(16)
                .into(),
                ActiveModal::ConfirmDelete { id, name } => column![
                    text("Remove Download")
                        .size(17)
                        .font(typography::FONT_UI_SEMIBOLD)
                        .color(palette::SILVER_HI),
                    text(
                        "Choose whether to remove only the entry or also delete the file from disk."
                    )
                    .size(typography::SIZE_CAPTION)
                    .color(palette::TEXT_SECONDARY),
                    text(name.as_str())
                        .size(typography::SIZE_BODY)
                        .font(typography::FONT_MONO)
                        .color(palette::TEXT_PRIMARY),
                    row![
                        space::horizontal(),
                        ui_btn::secondary("Cancel", Message::CloseModal),
                        ui_btn::secondary("Remove Entry", Message::ConfirmRemoveFile(*id, false)),
                        ui_btn::primary("Delete File", Message::ConfirmRemoveFile(*id, true)),
                    ]
                    .spacing(10),
                ]
                .spacing(16)
                .into(),
                ActiveModal::UpdateUrl { id: _, url } => column![
                    text("Update Download URL")
                        .size(17)
                        .font(typography::FONT_UI_SEMIBOLD)
                        .color(palette::SILVER_HI),
                    text("Replace the source URL for this transfer.")
                        .size(typography::SIZE_CAPTION)
                        .color(palette::TEXT_SECONDARY),
                    text_input("https://…", url)
                        .on_input(Message::UpdateUrlInputChanged)
                        .padding([9, 12])
                        .font(typography::FONT_MONO)
                        .style(styles::input),
                    row![
                        space::horizontal(),
                        ui_btn::secondary("Cancel", Message::CloseModal),
                        ui_btn::primary("Save", Message::SubmitUpdatedUrl),
                    ]
                    .spacing(10),
                ]
                .spacing(16)
                .into(),
                ActiveModal::ConfirmCompletionAction(action) => {
                    let plan = aurex::desktop::plan_completion_action(to_library_action(*action));
                    column![
                        text("Confirm Completion Action")
                            .size(17)
                            .font(typography::FONT_UI_SEMIBOLD)
                            .color(palette::SILVER_HI),
                        text(plan.description)
                            .size(typography::SIZE_BODY)
                            .color(palette::TEXT_PRIMARY),
                        text("This action requires explicit operating system confirmation.")
                            .size(typography::SIZE_CAPTION)
                            .color(palette::TEXT_SECONDARY),
                        row![
                            space::horizontal(),
                            ui_btn::secondary("Cancel", Message::CloseModal),
                            ui_btn::primary("Confirm", Message::ConfirmCompletionAction)
                        ]
                        .spacing(10),
                    ]
                    .spacing(16)
                    .into()
                }
                ActiveModal::CompletionCountdown {
                    action,
                    remaining_secs,
                } => {
                    let plan = aurex::desktop::plan_completion_action(to_library_action(*action));
                    column![
                        text("Completion Action Countdown")
                            .size(17)
                            .font(typography::FONT_UI_SEMIBOLD)
                            .color(palette::SILVER_HI),
                        text(format!("{} in {remaining_secs}s", plan.description))
                            .size(typography::SIZE_BODY)
                            .font(typography::FONT_MONO)
                            .color(palette::ACCENT_CYAN),
                        text("Cancel now to keep your session running.")
                            .size(typography::SIZE_CAPTION)
                            .color(palette::TEXT_SECONDARY),
                        row![
                            space::horizontal(),
                            ui_btn::secondary("Cancel", Message::CancelCompletionCountdown),
                            ui_btn::primary("Execute Now", Message::ExecuteCompletionActionNow),
                        ]
                        .spacing(10),
                    ]
                    .spacing(16)
                    .into()
                }
            };
            layers = layers.push(modal::modal_overlay(
                body,
                self.motion.modal_progress(),
                Message::CloseModal,
            ));
        }

        if !self.toasts.is_empty() {
            layers = layers.push(toast::toast_stack(&self.toasts, Message::DismissToast));
        }

        if self.motion.splash_active {
            layers = layers.push(splash::splash_overlay(
                self.motion.splash_t,
                Message::SkipSplash,
            ));
        }

        layers.into()
    }
}

fn service_event_stream(
    events: &ServiceEvents,
) -> std::pin::Pin<Box<dyn futures_util::Stream<Item = Message> + Send>> {
    let receiver = events.0.lock().ok().and_then(|mut slot| slot.take());
    Box::pin(futures_util::stream::unfold(
        receiver,
        |mut rx| async move {
            let event = rx.as_mut()?.recv().await?;
            Some((Message::ServiceEvent(Box::new(event)), rx))
        },
    ))
}

#[cfg(not(test))]
fn tray_event_stream(
    events: &TrayEvents,
) -> std::pin::Pin<Box<dyn futures_util::Stream<Item = Message> + Send>> {
    let receiver = events.0.lock().ok().and_then(|mut slot| slot.take());
    Box::pin(futures_util::stream::unfold(
        receiver,
        |mut rx| async move {
            let command = rx.as_mut()?.recv().await?;
            Some((Message::TrayCommand(command), rx))
        },
    ))
}

#[cfg(not(test))]
#[derive(Clone)]
struct IpcContext {
    service: Arc<AppService>,
    directory: PathBuf,
    connections: usize,
}
#[cfg(not(test))]
impl PartialEq for IpcContext {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.service, &other.service)
            && self.directory == other.directory
            && self.connections == other.connections
    }
}
#[cfg(not(test))]
impl Eq for IpcContext {}
#[cfg(not(test))]
impl Hash for IpcContext {
    fn hash<H: Hasher>(&self, state: &mut H) {
        (Arc::as_ptr(&self.service) as usize).hash(state);
        self.directory.hash(state);
        self.connections.hash(state);
    }
}
#[cfg(not(test))]
fn ipc_request_stream(
    context: &IpcContext,
) -> std::pin::Pin<Box<dyn futures_util::Stream<Item = Message> + Send>> {
    let (tx, rx) = mpsc::channel(8);
    let service = context.service.clone();
    let directory = context.directory.clone();
    let connections = context.connections;
    let tx_events = tx.clone();
    tokio::spawn(async move {
        let (_shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
        let handler = move |req: aurex::native_host::HostRequest| {
            let service = service.clone();
            let dir = directory.clone();
            let tx_events = tx_events.clone();
            async move {
                use aurex::native_host::HostResponse;
                let from_extension =
                    req.payload.get("source").and_then(|v| v.as_str()) == Some("extension");
                let browser_hint = req
                    .payload
                    .get("browser")
                    .and_then(|v| v.as_str())
                    .map(str::to_owned);
                if req.command == "show" {
                    let shown = aurex::win_native::show_main_window();
                    return HostResponse::success(req.id, serde_json::json!({"shown": shown}));
                }
                if req.command == "ping" {
                    if from_extension {
                        let _ = tx_events.try_send(Message::ExtensionHandshakeReceived {
                            browser: browser_hint,
                        });
                    }
                    return HostResponse::success(
                        req.id,
                        serde_json::json!({"version": env!("CARGO_PKG_VERSION"), "product":"AUREX"}),
                    );
                }
                if req.command != "add_download" {
                    return HostResponse::failure(req.id, "unsupported command");
                }
                if from_extension {
                    let _ = tx_events.try_send(Message::ExtensionHandshakeReceived {
                        browser: browser_hint,
                    });
                }
                let auto_capture = req
                    .payload
                    .get("auto_capture")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let final_url = req.payload.get("finalUrl").and_then(|v| v.as_str());
                let raw = final_url
                    .filter(|candidate| validate_download_url(candidate).is_ok())
                    .or_else(|| req.payload.get("url").and_then(|v| v.as_str()));
                let Some(raw) = raw else {
                    return HostResponse::failure(req.id, "missing url");
                };
                let valid = match validate_download_url(raw) {
                    Ok(v) => v,
                    Err(e) => return HostResponse::failure(req.id, e.to_string()),
                };
                let fallback = valid
                    .path_segments()
                    .and_then(|mut s| s.next_back())
                    .filter(|s| !s.is_empty())
                    .unwrap_or("download.bin");
                let filename = sanitize_filename(
                    req.payload
                        .get("filename")
                        .and_then(|v| v.as_str())
                        .unwrap_or(fallback),
                );
                let target_dir = resolve_safe_ipc_destination(
                    req.payload.get("destination").and_then(|v| v.as_str()),
                    &dir,
                    std::env::var_os("AUREX_ALLOW_TEMP_IPC_DEST").is_some(),
                );
                let referer = req
                    .payload
                    .get("referer")
                    .or_else(|| req.payload.get("referrer"))
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned);
                let cookie = req
                    .payload
                    .get("cookie")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned);
                let _mime = req.payload.get("mime").and_then(|v| v.as_str());
                let _file_size = req.payload.get("fileSize").and_then(|v| v.as_u64());
                let _referrer = referer.as_deref();
                if auto_capture {
                    let pf = match service
                        .preflight_browser_download(
                            valid.as_str(),
                            referer.as_deref(),
                            cookie.as_deref(),
                            Some(&filename),
                        )
                        .await
                    {
                        Err(reason) => return HostResponse::failure(req.id, reason),
                        Ok(pf) => pf,
                    };
                    return match service
                        .start_from_browser_preflight(
                            valid.to_string(),
                            target_dir,
                            filename.clone(),
                            String::new(),
                            connections,
                            None,
                            referer,
                            cookie,
                            pf,
                        )
                        .await
                    {
                        Ok(id) => HostResponse::success(
                            req.id,
                            serde_json::json!({"id":id,"filename":filename,"status":"accepted"}),
                        ),
                        Err(e) => HostResponse::failure(req.id, e.to_string()),
                    };
                }
                match service
                    .execute(ServiceCommand::StartWithHeaders {
                        url: valid.to_string(),
                        destination_dir: target_dir,
                        filename: filename.clone(),
                        category: String::new(),
                        connections,
                        speed_limit_bps: None,
                        referer,
                        cookie,
                    })
                    .await
                {
                    Ok(Some(id)) => HostResponse::success(
                        req.id,
                        serde_json::json!({"id":id,"filename":filename,"status":"accepted"}),
                    ),
                    Ok(None) => HostResponse::failure(req.id, "download was not started"),
                    Err(e) => HostResponse::failure(req.id, e.to_string()),
                }
            }
        };
        let pipe_name = aurex::ipc::default_pipe_name();
        loop {
            if *shutdown_rx.borrow() {
                break;
            }
            let _ = aurex::ipc::serve(&pipe_name, shutdown_rx.clone(), handler.clone()).await;
            if *shutdown_rx.borrow() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
        drop(tx);
    });
    Box::pin(futures_util::stream::unfold(rx, |mut rx| async move {
        rx.recv().await.map(|m| (m, rx))
    }))
}

fn download_item_from_record(record: DownloadRecord) -> DownloadItem {
    let id = record.id.and_then(|id| u64::try_from(id).ok()).unwrap_or(0);
    let total = record.total_bytes.unwrap_or(0);
    let progress = if record.status == "Completed" {
        100.0
    } else if total == 0 {
        0.0
    } else {
        (record.downloaded_bytes as f32 / total as f32 * 100.0).clamp(0.0, 100.0)
    };
    let status = match record.status.as_str() {
        "Downloading" | "downloading" => DownloadStatus::Downloading,
        "Queued" => DownloadStatus::Queued,
        "Completed" => DownloadStatus::Completed,
        "Failed" => DownloadStatus::Failed,
        _ => DownloadStatus::Paused,
    };
    DownloadItem {
        id,
        name: record.name,
        url: record.url,
        category: record.category,
        size_gb: total as f32 / 1_073_741_824.0,
        progress,
        display_progress: progress,
        speed_mbs: 0.0,
        display_speed_mbs: 0.0,
        status,
        eta: match status {
            DownloadStatus::Completed => "Done",
            DownloadStatus::Failed | DownloadStatus::Queued | DownloadStatus::Paused => "—",
            DownloadStatus::Downloading => "",
        }
        .into(),
        segments: [0.0; 16],
        display_segments: [0.0; 16],
        selected: false,
        checksum_verified: record.checksum_sha256.is_some(),
        destination: record.destination,
        status_flash_t: 0.0,
        enter_t: 1.0,
        queue_id: record.queue_id.max(1) as u64,
        queue_position: record.queue_position,
        last_error: record.last_error,
        downloaded_bytes: record.downloaded_bytes,
        total_bytes: record.total_bytes,
    }
}

#[cfg(test)]
async fn sleep_ms(ms: u64) {
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(ms) {
        std::thread::sleep(Duration::from_millis(25));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quick_download_adds_item_and_selects_it() {
        let (mut app, _) = AurexApp::new(Screen::Dashboard, false);
        let initial = app.downloads.len();
        let _ = app.update(Message::OpenQuickDownload);
        let _ = app.update(Message::QuickUrlChanged(
            "https://example.org/file.tar.zst".to_string(),
        ));
        let _ = app.update(Message::SubmitQuickDownload);
        let _ = app.update(Message::ServiceEvent(Box::new(ServiceEvent::Added(
            DownloadRecord {
                id: Some(9001),
                name: "file.tar.zst".to_string(),
                url: "https://example.org/file.tar.zst".to_string(),
                category: "Archives".to_string(),
                destination: "D:\\Downloads\\file.tar.zst".to_string(),
                total_bytes: Some(1_048_576),
                downloaded_bytes: 0,
                status: "Queued".to_string(),
                checksum_sha256: None,
                last_error: None,
                queue_id: 1,
                queue_position: 0,
                created_at: String::new(),
                updated_at: String::new(),
            },
        ))));
        assert_eq!(app.downloads.len(), initial + 1);
        assert_eq!(app.downloads[0].name, "file.tar.zst");
        assert_eq!(app.selected_id, app.downloads[0].id);
    }

    #[test]
    fn pause_all_and_resume_all_toggle_correctly() {
        let (mut app, _) = AurexApp::new(Screen::Dashboard, false);
        let _ = app.update(Message::TogglePauseAll);
        assert!(
            app.downloads
                .iter()
                .all(|d| d.status != DownloadStatus::Downloading)
        );
        let _ = app.update(Message::TogglePauseAll);
        assert!(
            app.downloads
                .iter()
                .any(|d| d.status == DownloadStatus::Downloading)
        );
    }

    #[test]
    fn tick_advances_progress_and_history() {
        let (mut app, _) = AurexApp::new(Screen::Dashboard, false);
        let before = app.downloads[0].progress;
        let _ = app.update(Message::SimTick);
        assert!(app.downloads[0].progress > before);
        assert_eq!(app.speed_history.len(), 36);
    }

    #[test]
    fn edit_category_updates_rules() {
        let (mut app, _) = AurexApp::new(Screen::Categories, false);
        let _ = app.update(Message::OpenEditCategory(0));
        let _ = app.update(Message::CategoryExtChanged(".exe .msi .appx".to_string()));
        let _ = app.update(Message::SubmitCategoryModal);
        assert_eq!(app.categories[0].extensions, ".exe .msi .appx");
    }

    #[test]
    fn reduced_motion_syncs_and_modal_closes_instantly() {
        let (mut app, _) = AurexApp::new(Screen::Settings, false);
        let _ = app.update(Message::SettingsToggle(SettingToggle::ReducedMotion(true)));
        assert!(app.motion.reduced_motion);
        let _ = app.update(Message::OpenQuickDownload);
        assert!(app.modal.is_some());
        let _ = app.update(Message::CloseModal);
        assert!(app.modal.is_none());
    }

    #[test]
    fn screen_arg_parses_all_nine_screens() {
        assert_eq!(Screen::from_arg("dashboard"), Some(Screen::Dashboard));
        assert_eq!(Screen::from_arg("downloads"), Some(Screen::Downloads));
        assert_eq!(Screen::from_arg("details"), Some(Screen::DownloadDetails));
        assert_eq!(Screen::from_arg("categories"), Some(Screen::Categories));
        assert_eq!(Screen::from_arg("queues"), Some(Screen::QueueManager));
        assert_eq!(Screen::from_arg("scheduler"), Some(Screen::Scheduler));
        assert_eq!(Screen::from_arg("video"), Some(Screen::VideoDownloader));
        assert_eq!(
            Screen::from_arg("browser"),
            Some(Screen::BrowserIntegration)
        );
        assert_eq!(Screen::from_arg("settings"), Some(Screen::Settings));
    }

    #[test]
    fn manual_global_limit_survives_disabled_scheduler_tick() {
        let (mut app, _) = AurexApp::new(Screen::Dashboard, false);
        let _ = app.update(Message::SchedulerToggleEnabled(false));
        let _ = app.update(Message::SettingsLimitChanged(25));
        let _ = app.update(Message::SettingsToggle(SettingToggle::GlobalLimitEnabled(
            true,
        )));
        assert_eq!(app.service.global_speed_limit_bps(), 25_000_000);
        let _ = app.update(Message::SchedulerTick);
        assert_eq!(app.service.global_speed_limit_bps(), 25_000_000);
        let _ = app.update(Message::SettingsToggle(SettingToggle::GamingMode(true)));
        assert_eq!(app.service.global_speed_limit_bps(), 15_000_000);
        let _ = app.update(Message::SchedulerTick);
        assert_eq!(app.service.global_speed_limit_bps(), 15_000_000);
    }

    #[test]
    fn settings_and_scheduler_persist_round_trip() {
        let (mut app, _) = AurexApp::new(Screen::Settings, false);
        let _ = app.update(Message::SettingsToggle(SettingToggle::GamingMode(true)));
        let _ = app.update(Message::SettingsToggle(SettingToggle::TabularNumbers(
            false,
        )));
        let _ = app.update(Message::SettingsToggle(SettingToggle::VerifyChecksums(
            false,
        )));
        let _ = app.update(Message::SchedulerStartChanged("02:15".into()));
        let _ = app.update(Message::SchedulerAutoRetry(true));
        let _ = app.update(Message::SchedulerSave);

        let raw_settings = app
            .db
            .get_setting::<String>("settings_v2")
            .unwrap()
            .expect("settings_v2 persisted");
        let parsed: serde_json::Value = serde_json::from_str(&raw_settings).unwrap();
        assert_eq!(parsed["gaming_mode"], true);
        assert_eq!(parsed["tabular_numbers"], false);
        assert_eq!(parsed["verify_checksums"], false);

        let raw_sched = app
            .db
            .get_setting::<String>("scheduler_config")
            .unwrap()
            .expect("scheduler_config persisted");
        let sched: serde_json::Value = serde_json::from_str(&raw_sched).unwrap();
        assert_eq!(sched["start_time"], "02:15");
        assert_eq!(sched["auto_retry_failed"], true);
    }

    #[test]
    fn fifo_db_writer_flushes_in_order() {
        let log = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        for i in 0..5 {
            let log = log.clone();
            enqueue_db_write(Box::new(move || {
                log.lock().unwrap().push(i);
            }));
        }
        flush_db_writes();
        assert_eq!(*log.lock().unwrap(), vec![0, 1, 2, 3, 4]);

        // Also verify a real threaded FIFO channel + rendezvous flush barrier.
        let (tx, rx) = std::sync::mpsc::channel::<Box<dyn FnOnce() + Send + 'static>>();
        let handle = std::thread::spawn(move || {
            while let Ok(job) = rx.recv() {
                job();
            }
        });
        let threaded_log = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        for i in 0..5 {
            let l = threaded_log.clone();
            tx.send(Box::new(move || {
                if i == 0 {
                    std::thread::sleep(Duration::from_millis(20));
                }
                l.lock().unwrap().push(i);
            }))
            .unwrap();
        }
        let (done_tx, done_rx) = std::sync::mpsc::sync_channel::<()>(1);
        tx.send(Box::new(move || {
            let _ = done_tx.send(());
        }))
        .unwrap();
        done_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(*threaded_log.lock().unwrap(), vec![0, 1, 2, 3, 4]);
        drop(tx);
        handle.join().unwrap();
    }

    #[test]
    fn scheduler_countdown_ticks_cancels_and_dry_run_executes() {
        let (mut app, _) = AurexApp::new(Screen::Scheduler, false);
        app.downloads.clear();
        app.armed_completion_action = Some(CompletionAction::SleepSystem);
        let _ = app.update(Message::ServiceEvent(Box::new(ServiceEvent::Completed {
            id: 1,
            path: PathBuf::from("test.bin"),
            total_bytes: 16,
            sha256: None,
        })));
        assert!(matches!(
            app.modal,
            Some(ActiveModal::CompletionCountdown {
                action: CompletionAction::SleepSystem,
                remaining_secs: 15
            })
        ));
        let _ = app.update(Message::CompletionCountdownTick);
        assert!(matches!(
            app.modal,
            Some(ActiveModal::CompletionCountdown {
                remaining_secs: 14,
                ..
            })
        ));
        let _ = app.update(Message::CancelCompletionCountdown);
        assert!(app.modal.is_none());
        assert!(app.armed_completion_action.is_none());

        app.modal = Some(ActiveModal::CompletionCountdown {
            action: CompletionAction::ShutDown,
            remaining_secs: 1,
        });
        let _ = app.update(Message::CompletionCountdownTick);
        assert!(app.modal.is_none());
        assert!(app.toasts.iter().any(|t| t.message.contains("dry-run")));
    }

    #[test]
    fn browser_diagnostics_update_all_four_states() {
        use aurex::native_host::{BrowserConnectionState, BrowserDiagnostics};
        let (mut app, _) = AurexApp::new(Screen::BrowserIntegration, false);
        for (state, expected_connected) in [
            (BrowserConnectionState::Connected, true),
            (BrowserConnectionState::HostReady, false),
            (BrowserConnectionState::Disconnected, false),
            (BrowserConnectionState::ExtensionNotInstalled, false),
            (BrowserConnectionState::HostRegistrationError, false),
        ] {
            let _ = app.update(Message::BrowserPingComplete(
                "chrome",
                BrowserDiagnostics {
                    installed: true,
                    version: None,
                    detected_extension_ids: vec![],
                    manifest_path: None,
                    host_exe_path: None,
                    state,
                    detail: "test".into(),
                    rtt_ms: Some(1.5),
                    registered_origins: vec![],
                },
            ));
            let b = app.browsers.iter().find(|b| b.id == "chrome").unwrap();
            let expected_state = match state {
                BrowserConnectionState::Connected => {
                    crate::models::browser::BrowserConnectionState::Connected
                }
                BrowserConnectionState::HostReady => {
                    crate::models::browser::BrowserConnectionState::HostReady
                }
                BrowserConnectionState::Disconnected => {
                    crate::models::browser::BrowserConnectionState::Disconnected
                }
                BrowserConnectionState::ExtensionNotInstalled => {
                    crate::models::browser::BrowserConnectionState::ExtensionNotInstalled
                }
                BrowserConnectionState::HostRegistrationError => {
                    crate::models::browser::BrowserConnectionState::HostRegistrationError
                }
                BrowserConnectionState::BrowserNotInstalled => {
                    crate::models::browser::BrowserConnectionState::BrowserNotInstalled
                }
                BrowserConnectionState::RegistrationRequired => {
                    crate::models::browser::BrowserConnectionState::RegistrationRequired
                }
            };
            assert_eq!(b.state, expected_state);
            assert_eq!(b.connected, expected_connected);
        }
    }

    #[test]
    fn queue_controls_update_and_persist() {
        let (mut app, _) = AurexApp::new(Screen::QueueManager, false);
        let _ = app.update(Message::QueueSetConcurrency(1, 5));
        assert_eq!(app.queues[0].max_concurrent, 5);
        let stored = app.db.list_queues().unwrap();
        let q1 = stored.into_iter().find(|q| q.id == 1).unwrap();
        assert_eq!(q1.max_concurrent, 5);
        let _ = app.update(Message::QueueToggle(1));
        assert_eq!(app.queues[0].state, QueueState::Paused);
    }

    #[test]
    fn extension_handshake_transitions_matching_browser_to_connected() {
        let (mut app, _) = AurexApp::new(Screen::BrowserIntegration, false);
        let ready = aurex::native_host::BrowserDiagnostics {
            installed: true,
            version: Some("159.0.8154.113".into()),
            detected_extension_ids: vec![],
            manifest_path: None,
            host_exe_path: None,
            state: aurex::native_host::BrowserConnectionState::HostReady,
            detail: "Native host verified; awaiting live extension handshake".into(),
            rtt_ms: Some(12.5),
            registered_origins: vec![],
        };
        let _ = app.update(Message::BrowserPingComplete("chrome", ready.clone()));
        assert_eq!(
            app.browsers[0].state,
            crate::models::browser::BrowserConnectionState::HostReady
        );
        assert!(!app.browsers[0].connected);

        let _ = app.update(Message::ExtensionHandshakeReceived {
            browser: Some("chrome".into()),
        });
        assert_eq!(
            app.browsers[0].state,
            crate::models::browser::BrowserConnectionState::Connected
        );
        assert!(app.browsers[0].connected);
        assert!(app.browsers[0].last_extension_handshake);
        assert_ne!(
            app.browsers[1].state,
            crate::models::browser::BrowserConnectionState::Connected
        );

        let _ = app.update(Message::BrowserPingComplete("chrome", ready));
        assert_eq!(
            app.browsers[0].state,
            crate::models::browser::BrowserConnectionState::Connected
        );
    }

    #[test]
    fn connected_drops_when_extension_disabled_or_host_unavailable() {
        use aurex::native_host::{BrowserConnectionState as N, BrowserDiagnostics};
        let (mut app, _) = AurexApp::new(Screen::BrowserIntegration, false);
        let diag = |state| BrowserDiagnostics {
            installed: true,
            version: Some("test".into()),
            detected_extension_ids: vec![],
            manifest_path: None,
            host_exe_path: None,
            state,
            detail: "test".into(),
            rtt_ms: None,
            registered_origins: vec![],
        };
        let _ = app.update(Message::BrowserPingComplete("chrome", diag(N::HostReady)));
        let _ = app.update(Message::ExtensionHandshakeReceived {
            browser: Some("chrome".into()),
        });
        assert_eq!(
            app.browsers[0].state,
            crate::models::browser::BrowserConnectionState::Connected
        );
        assert!(app.browsers[0].last_extension_handshake);

        apply_browser_diagnostics(&mut app.browsers[0], diag(N::ExtensionNotInstalled));
        assert_eq!(
            app.browsers[0].state,
            crate::models::browser::BrowserConnectionState::ExtensionNotInstalled
        );
        assert!(!app.browsers[0].connected);
        assert!(!app.browsers[0].last_extension_handshake);

        apply_browser_diagnostics(&mut app.browsers[0], diag(N::HostReady));
        assert_eq!(
            app.browsers[0].state,
            crate::models::browser::BrowserConnectionState::HostReady
        );
        assert!(!app.browsers[0].connected);
    }

    #[test]
    fn toggle_select_all_respects_active_filter_and_search() {
        let (mut app, _) = AurexApp::new(Screen::Downloads, false);
        let mk = |id: i64, name: &str, status: &str, category: &str| {
            download_item_from_record(aurex::db::DownloadRecord {
                id: Some(id),
                name: name.into(),
                url: format!("https://example.com/{name}"),
                category: category.into(),
                destination: "C:\\Downloads".into(),
                total_bytes: Some(100),
                downloaded_bytes: 100,
                status: status.into(),
                checksum_sha256: None,
                created_at: "2026-12-25T00:00:00Z".into(),
                updated_at: "2026-12-25T00:00:00Z".into(),
                last_error: None,
                queue_id: 1,
                queue_position: id,
            })
        };
        app.downloads = vec![
            mk(1, "alpha-file.zip", "Completed", "Archives"),
            mk(2, "beta-file.zip", "Failed", "Archives"),
            mk(3, "alpha-doc.pdf", "Completed", "Documents"),
        ];
        app.filter = crate::models::download::DownloadFilter::Completed;
        app.search_query = "alpha".into();

        let _ = app.update(Message::ToggleSelectAllDownloads(true));
        assert!(app.downloads[0].selected);
        assert!(!app.downloads[1].selected);
        assert!(app.downloads[2].selected);

        let _ = app.update(Message::ToggleSelectAllDownloads(false));
        assert!(!app.downloads[0].selected);
        assert!(!app.downloads[1].selected);
        assert!(!app.downloads[2].selected);
    }
}
