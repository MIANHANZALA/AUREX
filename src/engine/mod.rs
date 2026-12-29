//! Concurrent HTTP/HTTPS downloads with ranged transfers and safe fallback.
//!
//! A download is written to a sibling `.aurex-part` file and atomically renamed
//! into place only after all workers finish. Callers can observe byte progress
//! and pause or cancel a running transfer through [`DownloadHandle`].

use futures_util::StreamExt;
use reqwest::header::{CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE, RANGE};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};
use std::time::{Duration, Instant};
use tokio::{
    fs::{self, File},
    io::{AsyncSeekExt, AsyncWriteExt},
    sync::{Mutex, watch},
};
use url::Url;

use crate::security::{
    UrlValidationError, commit_confined_partial, open_confined_file, validate_download_url,
};

const CHUNK_SIZE: u64 = 8 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
struct SegmentState {
    start: u64,
    end: u64,
    current: u64,
}

#[derive(Debug, Serialize, Deserialize)]
struct PartMetadata {
    url: String,
    etag: Option<String>,
    last_modified: Option<String>,
    total_bytes: Option<u64>,
    downloaded_bytes: u64,
    #[serde(default)]
    segments: Vec<SegmentState>,
}

async fn save_metadata_atomic(
    meta_path: &Path,
    metadata: &PartMetadata,
) -> Result<(), DownloadError> {
    let mut tmp = meta_path.as_os_str().to_os_string();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    let parent = meta_path.parent().unwrap_or_else(|| Path::new("."));
    let name = tmp
        .file_name()
        .ok_or_else(|| std::io::Error::other("invalid metadata path"))?
        .to_string_lossy();
    let (file, _) = open_confined_file(parent, &name, false, true)?;
    let mut file = File::from_std(file);
    file.write_all(&serde_json::to_vec(metadata).map_err(std::io::Error::other)?)
        .await?;
    file.flush().await?;
    drop(file);
    fs::rename(tmp, meta_path).await?;
    Ok(())
}

fn validate_segments(segments: &[SegmentState], total: u64) -> bool {
    if segments.is_empty()
        || total == 0
        || segments[0].start != 0
        || segments.last().is_none_or(|s| s.end != total - 1)
    {
        return false;
    }
    segments.iter().enumerate().all(|(i, s)| {
        s.start <= s.end
            && s.end < total
            && s.current >= s.start
            && s.current <= s.end.saturating_add(1)
            && (i == 0 || segments[i - 1].end.checked_add(1) == Some(s.start))
    })
}

pub fn resolve_unique_destination(path: &Path) -> PathBuf {
    if !path.exists() {
        return path.to_path_buf();
    }
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let extension = path
        .extension()
        .map(|x| format!(".{}", x.to_string_lossy()))
        .unwrap_or_default();
    for index in 1u64.. {
        let candidate = parent.join(format!("{stem} ({index}){extension}"));
        if !candidate.exists() {
            return candidate;
        }
    }
    unreachable!()
}

fn metadata_path(partial: &Path) -> PathBuf {
    PathBuf::from(format!("{}.meta.json", partial.display()))
}

#[derive(Debug, Clone)]
pub struct DownloadConfig {
    /// Number of concurrent byte ranges (clamped to 1..=32).
    pub parallelism: usize,
    /// Optional request timeout. `None` leaves requests without a total timeout.
    pub timeout: Option<std::time::Duration>,
    /// Optional user agent string.
    pub user_agent: Option<String>,
    /// Optional HTTP referer.
    pub referer: Option<String>,
    /// Optional cookie header value.
    pub cookie: Option<String>,
    /// Number of retries after the initial request.
    pub max_retries: u32,
    /// Optional HTTP proxy URL.
    pub proxy_url: Option<String>,
    /// Optional aggregate transfer ceiling in bytes per second.
    pub speed_limit: Option<u64>,
    /// Shared per-queue transfer ceiling; zero means unlimited.
    pub queue_speed_limit: Option<Arc<AtomicU64>>,
    /// Shared runtime-updatable aggregate limit; zero means unlimited.
    pub global_speed_limit: Option<Arc<AtomicU64>>,
}

impl Default for DownloadConfig {
    fn default() -> Self {
        Self {
            parallelism: 8,
            timeout: Some(std::time::Duration::from_secs(300)),
            user_agent: Some("AUREX/0.1".into()),
            referer: None,
            cookie: None,
            max_retries: 5,
            proxy_url: None,
            speed_limit: None,
            queue_speed_limit: None,
            global_speed_limit: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DownloadEvent {
    Started {
        total_bytes: Option<u64>,
        parallel: bool,
        resolved_filename: Option<String>,
    },
    Progress {
        downloaded_bytes: u64,
        total_bytes: Option<u64>,
    },
    Paused {
        downloaded_bytes: u64,
        total_bytes: Option<u64>,
    },
    Completed {
        path: PathBuf,
        total_bytes: u64,
    },
}

#[derive(Debug, thiserror::Error)]
pub enum DownloadError {
    #[error(transparent)]
    Url(#[from] UrlValidationError),
    #[error("HTTP request failed: {0}")]
    Http(#[from] reqwest::Error),
    #[error("download failed: {0}")]
    Io(#[from] std::io::Error),
    #[error("server returned HTTP status {0} ({reason})", reason = .0.canonical_reason().unwrap_or("unknown status"))]
    HttpStatus(reqwest::StatusCode),
    #[error(
        "server returned an HTML page instead of a file (login or confirmation may be required)"
    )]
    HtmlResponse,
    #[error("server returned an invalid byte range")]
    InvalidRange,
    #[error("download was cancelled")]
    Cancelled,
}

/// A live transfer and its control channel. Clones control the same transfer.
#[derive(Clone)]
pub struct DownloadHandle {
    control: watch::Sender<Control>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Control {
    Run,
    Pause,
    Cancel,
}

impl DownloadHandle {
    pub fn pause(&self) {
        let _ = self.control.send(Control::Pause);
    }
    pub fn resume(&self) {
        let _ = self.control.send(Control::Run);
    }
    pub fn cancel(&self) {
        let _ = self.control.send(Control::Cancel);
    }
}

/// HTTP/HTTPS transfer engine.
#[derive(Clone)]
pub struct DownloadEngine {
    client: reqwest::Client,
    parallelism: usize,
    speed_limit: Option<u64>,
    queue_speed_limit: Option<Arc<AtomicU64>>,
    global_speed_limit: Option<Arc<AtomicU64>>,
    referer: Option<String>,
    cookie: Option<String>,
    max_retries: u32,
}

pub fn build_http_client(config: &DownloadConfig) -> Result<reqwest::Client, DownloadError> {
    let mut builder = reqwest::Client::builder()
        .pool_max_idle_per_host(4)
        .pool_idle_timeout(Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::none());
    if let Some(timeout) = config.timeout {
        // Apply timeout to connect and idle reads rather than capping total transfer duration.
        builder = builder
            .connect_timeout(timeout.min(Duration::from_secs(30)))
            .read_timeout(timeout);
    }
    if let Some(agent) = &config.user_agent {
        builder = builder.user_agent(agent);
    }
    if let Some(proxy) = &config.proxy_url {
        builder = builder.proxy(reqwest::Proxy::all(proxy)?);
    }
    Ok(builder.build()?)
}

pub(crate) async fn send_with_safe_redirects(
    client: &reqwest::Client,
    method: reqwest::Method,
    url: Url,
    range: Option<&str>,
    referer: Option<&str>,
    cookie: Option<&str>,
    timeout: Option<Duration>,
) -> Result<reqwest::Response, DownloadError> {
    let initial_origin = (
        url.scheme().to_owned(),
        url.host_str().map(str::to_owned),
        url.port_or_known_default(),
    );
    let mut current = url;
    let mut current_cookie = cookie;
    for redirects in 0..=10 {
        validate_download_url(current.as_str())?;
        let origin = (
            current.scheme().to_owned(),
            current.host_str().map(str::to_owned),
            current.port_or_known_default(),
        );
        if origin != initial_origin {
            current_cookie = None;
        }
        let mut request = client.request(method.clone(), current.clone());
        if let Some(value) = range {
            request = request.header(RANGE, value);
        }
        if let Some(value) = referer {
            request = request.header(reqwest::header::REFERER, value);
        }
        if let Some(value) = current_cookie {
            request = request.header(reqwest::header::COOKIE, value);
        }
        let response = if let Some(value) = timeout {
            // Bound only receiving response headers so body streams handed off from preflight
            // are never aborted by a short total-request timeout.
            tokio::time::timeout(value, request.send())
                .await
                .map_err(|_| {
                    std::io::Error::new(std::io::ErrorKind::TimedOut, "request headers timed out")
                })??
        } else {
            request.send().await?
        };
        if !matches!(response.status().as_u16(), 301 | 302 | 303 | 307 | 308) {
            return Ok(response);
        }
        if redirects == 10 {
            return Err(DownloadError::HttpStatus(response.status()));
        }
        let location = response
            .headers()
            .get(reqwest::header::LOCATION)
            .and_then(|v| v.to_str().ok())
            .ok_or(DownloadError::HttpStatus(response.status()))?;
        let next = current
            .join(location)
            .map_err(|_| DownloadError::HttpStatus(response.status()))?;
        validate_download_url(next.as_str())?;
        drop(response);
        current = next;
    }
    unreachable!()
}

impl DownloadEngine {
    pub fn new(config: DownloadConfig) -> Result<Self, DownloadError> {
        let client = build_http_client(&config)?;
        Self::new_with_client(config, client)
    }

    pub fn new_with_client(
        config: DownloadConfig,
        client: reqwest::Client,
    ) -> Result<Self, DownloadError> {
        Ok(Self {
            client,
            parallelism: config.parallelism.clamp(1, 32),
            speed_limit: config.speed_limit.filter(|limit| *limit > 0),
            queue_speed_limit: config.queue_speed_limit,
            global_speed_limit: config.global_speed_limit,
            referer: config.referer,
            cookie: config.cookie,
            max_retries: config.max_retries,
        })
    }

    /// Starts a transfer task. The returned receiver yields progress and terminal events.
    pub fn start(
        &self,
        url: impl Into<String>,
        destination: impl Into<PathBuf>,
    ) -> (
        DownloadHandle,
        tokio::sync::mpsc::Receiver<Result<DownloadEvent, DownloadError>>,
    ) {
        self.start_with_response(url, destination, None)
    }

    pub fn start_with_response(
        &self,
        url: impl Into<String>,
        destination: impl Into<PathBuf>,
        initial_response: Option<reqwest::Response>,
    ) -> (
        DownloadHandle,
        tokio::sync::mpsc::Receiver<Result<DownloadEvent, DownloadError>>,
    ) {
        let (control, control_rx) = watch::channel(Control::Run);
        let (events_tx, events_rx) = tokio::sync::mpsc::channel(256);
        let engine = self.clone();
        let url = url.into();
        let destination = destination.into();
        tokio::spawn(async move {
            if let Err(error) = engine
                .run(
                    url,
                    destination,
                    control_rx,
                    events_tx.clone(),
                    initial_response,
                )
                .await
            {
                let _ = events_tx.send(Err(error)).await;
            }
        });
        (DownloadHandle { control }, events_rx)
    }

    async fn run(
        &self,
        raw_url: String,
        destination: PathBuf,
        mut control: watch::Receiver<Control>,
        events: tokio::sync::mpsc::Sender<Result<DownloadEvent, DownloadError>>,
        initial_response: Option<reqwest::Response>,
    ) -> Result<(), DownloadError> {
        let url = validate_download_url(&raw_url)?;
        let probe = if let Some(response) = initial_response {
            response
        } else {
            let mut response = self
                .request_retry(url.clone(), Some("bytes=0-0"), control.clone())
                .await?;
            if matches!(response.status().as_u16(), 400 | 405 | 416 | 501) {
                response = self
                    .request_retry(url.clone(), None, control.clone())
                    .await?;
            }
            response
        };
        if !probe.status().is_success() && probe.status() != reqwest::StatusCode::PARTIAL_CONTENT {
            return Err(DownloadError::HttpStatus(probe.status()));
        }
        let range_supported = probe.status() == reqwest::StatusCode::PARTIAL_CONTENT
            && probe.headers().contains_key(CONTENT_RANGE);
        let cd_name = probe
            .headers()
            .get(CONTENT_DISPOSITION)
            .and_then(|v| v.to_str().ok())
            .and_then(parse_content_disposition_filename);
        let suggested_name = destination
            .file_name()
            .map(|v| v.to_string_lossy().into_owned())
            .unwrap_or_default();
        let resolved_filename = cd_name.clone();
        let effective_name = if is_generic_filename(&suggested_name)
            && cd_name.as_deref().is_some_and(|n| !is_generic_filename(n))
        {
            cd_name.clone().unwrap()
        } else {
            suggested_name.clone()
        };
        let content_type = probe
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        if content_type.to_ascii_lowercase().starts_with("text/html")
            && !has_html_extension(&effective_name)
        {
            return Err(DownloadError::HtmlResponse);
        }
        let etag = probe.headers().get(reqwest::header::ETAG).cloned();
        let last_modified = probe
            .headers()
            .get(reqwest::header::LAST_MODIFIED)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        let total = if range_supported {
            parse_total(
                probe
                    .headers()
                    .get(CONTENT_RANGE)
                    .and_then(|v| v.to_str().ok()),
            )
        } else {
            probe
                .headers()
                .get(CONTENT_LENGTH)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.parse().ok())
        };
        let initial_stream_response =
            if !range_supported && probe.status() == reqwest::StatusCode::OK {
                Some(probe)
            } else {
                drop(probe);
                None
            };
        let parallel = range_supported && total.is_some_and(|n| n > 1) && self.parallelism > 1;
        let destination = if is_generic_filename(&suggested_name)
            && cd_name.as_deref().is_some_and(|n| !is_generic_filename(n))
        {
            destination
                .parent()
                .unwrap_or_else(|| Path::new("."))
                .join(cd_name.as_ref().unwrap())
        } else {
            destination
        };
        let _ = events
            .send(Ok(DownloadEvent::Started {
                total_bytes: total,
                parallel,
                resolved_filename: resolved_filename.clone(),
            }))
            .await;
        let parent = destination
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf();
        fs::create_dir_all(&parent).await?;
        let partial = partial_path(&destination);
        let meta_path = metadata_path(&partial);
        let mut tmp_path = meta_path.as_os_str().to_os_string();
        tmp_path.push(".tmp");
        let tmp_path = PathBuf::from(tmp_path);
        let remote_etag = etag
            .as_ref()
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        let existing = if partial.exists() && meta_path.exists() {
            fs::read(&meta_path)
                .await
                .ok()
                .and_then(|b| serde_json::from_slice::<PartMetadata>(&b).ok())
        } else {
            None
        };
        let mut resume_at = 0u64;
        let has_validator = remote_etag.is_some() || last_modified.is_some();
        let matches = has_validator
            && existing.as_ref().is_some_and(|m| {
                m.url == raw_url
                    && m.etag == remote_etag
                    && m.last_modified == last_modified
                    && m.total_bytes == total
            });
        let mut reusable_segments = None;
        if matches && range_supported {
            let file_len = fs::metadata(&partial).await.map(|m| m.len()).unwrap_or(0);
            let recorded = existing.as_ref().map_or(0, |m| m.downloaded_bytes);
            resume_at = compute_resume_offset(recorded, file_len, total);
            if let (Some(size), Some(meta)) = (total, existing.as_ref())
                && file_len >= size
                && validate_segments(&meta.segments, size)
            {
                reusable_segments = Some(meta.segments.clone());
                resume_at = meta
                    .segments
                    .iter()
                    .map(|segment| segment.current.saturating_sub(segment.start))
                    .sum();
            }
        }
        if !(matches && range_supported) {
            if partial.exists() {
                preserve_stale_partial(&partial).await?;
            }
            let _ = fs::remove_file(&meta_path).await;
        }
        let destination = if resume_at == 0 {
            resolve_unique_destination(&destination)
        } else {
            destination
        };
        let partial = partial_path(&destination);
        let meta_path = metadata_path(&partial);
        let metadata = PartMetadata {
            url: raw_url.clone(),
            etag: remote_etag,
            last_modified: last_modified.clone(),
            total_bytes: total,
            downloaded_bytes: resume_at,
            segments: reusable_segments.clone().unwrap_or_default(),
        };
        let part_name = partial
            .file_name()
            .ok_or_else(|| std::io::Error::other("invalid partial path"))?
            .to_string_lossy();
        let (part_file, _) = open_confined_file(
            &parent,
            &part_name,
            false,
            resume_at == 0 && reusable_segments.is_none(),
        )?;
        let file = Arc::new(Mutex::new(File::from_std(part_file)));
        if let Some(size) = total
            && resume_at == 0
            && reusable_segments.is_none()
        {
            file.lock().await.set_len(size).await?;
        }
        let metadata = Arc::new(Mutex::new(metadata));
        let metadata_path_arc = Arc::new(meta_path.clone());
        let progress_start = reusable_segments.as_ref().map_or(resume_at, |segments| {
            segments
                .iter()
                .map(|s| s.current.saturating_sub(s.start))
                .sum()
        });
        let progress = Arc::new(AtomicU64::new(progress_start));
        let paused = Arc::new(AtomicU64::new(0));
        let started_at = Arc::new(Instant::now());

        let mut result = if parallel && reusable_segments.is_none() {
            let Some(size) = total else {
                return Err(DownloadError::InvalidRange);
            };
            let count = self
                .parallelism
                .min(size.div_ceil(CHUNK_SIZE) as usize)
                .max(1);
            let span = size.div_ceil(count as u64);
            {
                let mut m = metadata.lock().await;
                m.segments = (0..count)
                    .filter_map(|index| {
                        let start = index as u64 * span;
                        (start < size).then_some(SegmentState {
                            start,
                            end: (start + span - 1).min(size - 1),
                            current: start,
                        })
                    })
                    .collect();
                save_metadata_atomic(&meta_path, &m).await?;
            }
            let mut tasks = tokio::task::JoinSet::new();
            for index in 0..count {
                let start = index as u64 * span;
                if start >= size {
                    break;
                }
                let end = (start + span - 1).min(size - 1);
                let client = self.client.clone();
                let url = url.clone();
                let file = file.clone();
                let progress = progress.clone();
                let paused = paused.clone();
                let control = control.clone();
                let started_at = started_at.clone();
                let speed_limit = self.speed_limit;
                let global_speed_limit = self.global_speed_limit.clone();
                let queue_speed_limit = self.queue_speed_limit.clone();
                let max_retries = self.max_retries;
                let referer = self.referer.clone();
                let cookie = self.cookie.clone();
                let etag = etag.clone();
                let last_modified = last_modified.clone();
                let events = events.clone();
                let metadata = metadata.clone();
                let meta_path = metadata_path_arc.clone();
                tasks.spawn(async move {
                    fetch_range(
                        client,
                        url,
                        file,
                        progress,
                        paused,
                        control,
                        events,
                        Some(size),
                        start,
                        end,
                        started_at,
                        speed_limit,
                        global_speed_limit,
                        queue_speed_limit,
                        etag,
                        last_modified,
                        referer,
                        cookie,
                        max_retries,
                        index,
                        metadata,
                        meta_path,
                    )
                    .await
                });
            }
            let mut outcome = Ok(());
            while let Some(joined) = tasks.join_next().await {
                match joined {
                    Ok(Ok(())) => {}
                    Ok(Err(e)) => {
                        outcome = Err(e);
                        tasks.abort_all();
                        break;
                    }
                    Err(_) => {
                        outcome = Err(std::io::Error::other("download worker failed").into());
                        tasks.abort_all();
                        break;
                    }
                }
            }
            outcome
        } else if parallel && reusable_segments.is_some() {
            let segments = reusable_segments.unwrap();
            let mut tasks = tokio::task::JoinSet::new();
            for (index, seg) in segments
                .into_iter()
                .enumerate()
                .filter(|(_, s)| s.current <= s.end)
            {
                let (start, end) = (seg.current, seg.end);
                let client = self.client.clone();
                let url = url.clone();
                let file = file.clone();
                let progress = progress.clone();
                let paused = paused.clone();
                let control = control.clone();
                let started_at = started_at.clone();
                let events = events.clone();
                let metadata = metadata.clone();
                let meta_path = metadata_path_arc.clone();
                tasks.spawn(fetch_range(
                    client,
                    url,
                    file,
                    progress,
                    paused,
                    control,
                    events,
                    total,
                    start,
                    end,
                    started_at,
                    self.speed_limit,
                    self.global_speed_limit.clone(),
                    self.queue_speed_limit.clone(),
                    etag.clone(),
                    last_modified.clone(),
                    self.referer.clone(),
                    self.cookie.clone(),
                    self.max_retries,
                    index,
                    metadata,
                    meta_path,
                ));
            }
            let mut outcome = Ok(());
            while let Some(joined) = tasks.join_next().await {
                if let Err(e) = joined
                    .unwrap_or_else(|_| Err(std::io::Error::other("download worker failed").into()))
                {
                    outcome = Err(e);
                    tasks.abort_all();
                    break;
                }
            }
            outcome
        } else {
            {
                let mut m = metadata.lock().await;
                if let Some(size) = total {
                    m.segments = vec![SegmentState {
                        start: 0,
                        end: size.saturating_sub(1),
                        current: resume_at,
                    }];
                }
                save_metadata_atomic(&meta_path, &m).await?;
            }
            fetch_stream(
                self.client.clone(),
                url.clone(),
                file.clone(),
                progress.clone(),
                paused.clone(),
                control.clone(),
                events.clone(),
                total,
                started_at.clone(),
                self.speed_limit,
                self.global_speed_limit.clone(),
                self.queue_speed_limit.clone(),
                self.referer.clone(),
                self.cookie.clone(),
                self.max_retries,
                resume_at,
                initial_stream_response,
                etag.clone(),
                last_modified.clone(),
                metadata.clone(),
                metadata_path_arc.clone(),
            )
            .await
        };
        if parallel
            && matches!(
                result,
                Err(DownloadError::HttpStatus(
                    reqwest::StatusCode::TOO_MANY_REQUESTS
                ))
            )
        {
            cancellable_retry_sleep(
                Duration::from_secs(1),
                &mut control,
                &paused,
                &progress,
                total,
                &events,
            )
            .await?;
            let segments = metadata.lock().await.segments.clone();
            progress.store(
                segments
                    .iter()
                    .map(|seg| seg.current.saturating_sub(seg.start))
                    .sum(),
                Ordering::Relaxed,
            );
            let mut sequential = Ok(());
            for (index, seg) in segments
                .iter()
                .enumerate()
                .filter(|(_, seg)| seg.current <= seg.end)
            {
                sequential = fetch_range(
                    self.client.clone(),
                    url.clone(),
                    file.clone(),
                    progress.clone(),
                    paused.clone(),
                    control.clone(),
                    events.clone(),
                    total,
                    seg.current,
                    seg.end,
                    started_at.clone(),
                    self.speed_limit,
                    self.global_speed_limit.clone(),
                    self.queue_speed_limit.clone(),
                    etag.clone(),
                    last_modified.clone(),
                    self.referer.clone(),
                    self.cookie.clone(),
                    self.max_retries,
                    index,
                    metadata.clone(),
                    metadata_path_arc.clone(),
                )
                .await;
                if sequential.is_err() {
                    break;
                }
            }
            result = sequential;
            if matches!(
                result,
                Err(DownloadError::HttpStatus(
                    reqwest::StatusCode::TOO_MANY_REQUESTS
                ))
            ) {
                cancellable_retry_sleep(
                    Duration::from_secs(1),
                    &mut control,
                    &paused,
                    &progress,
                    total,
                    &events,
                )
                .await?;
                progress.store(0, Ordering::Relaxed);
                {
                    let mut m = metadata.lock().await;
                    m.downloaded_bytes = 0;
                    m.segments = if let Some(size) = total {
                        vec![SegmentState {
                            start: 0,
                            end: size.saturating_sub(1),
                            current: 0,
                        }]
                    } else {
                        Vec::new()
                    };
                    save_metadata_atomic(&meta_path, &m).await?;
                }
                {
                    let mut guard = file.lock().await;
                    guard.set_len(0).await?;
                    guard.seek(std::io::SeekFrom::Start(0)).await?;
                    drop(guard);
                }
                result = fetch_stream(
                    self.client.clone(),
                    url.clone(),
                    file.clone(),
                    progress.clone(),
                    paused.clone(),
                    control.clone(),
                    events.clone(),
                    total,
                    started_at.clone(),
                    self.speed_limit,
                    self.global_speed_limit.clone(),
                    self.queue_speed_limit.clone(),
                    self.referer.clone(),
                    self.cookie.clone(),
                    self.max_retries,
                    0,
                    None,
                    etag.clone(),
                    last_modified.clone(),
                    metadata.clone(),
                    metadata_path_arc.clone(),
                )
                .await;
            }
        }
        if let Err(error) = result {
            if matches!(error, DownloadError::Cancelled) {
                let _ = fs::remove_file(&partial).await;
                let _ = fs::remove_file(&meta_path).await;
                let _ = fs::remove_file(&tmp_path).await;
            }
            return Err(error);
        }
        if *control.borrow() == Control::Cancel {
            let _ = fs::remove_file(&partial).await;
            let _ = fs::remove_file(&meta_path).await;
            let _ = fs::remove_file(&tmp_path).await;
            return Err(DownloadError::Cancelled);
        }
        file.lock().await.flush().await?;
        drop(file);
        let destination = commit_confined_partial(&partial, &destination)?;
        let _ = fs::remove_file(&meta_path).await;
        let _ = fs::remove_file(&tmp_path).await;
        let bytes = progress.load(Ordering::Relaxed);
        let _ = events
            .send(Ok(DownloadEvent::Completed {
                path: destination,
                total_bytes: bytes,
            }))
            .await;
        Ok(())
    }

    async fn request_retry(
        &self,
        url: url::Url,
        range: Option<&str>,
        mut control: watch::Receiver<Control>,
    ) -> Result<reqwest::Response, DownloadError> {
        for attempt in 0..=self.max_retries {
            match send_with_safe_redirects(
                &self.client,
                reqwest::Method::GET,
                url.clone(),
                range,
                self.referer.as_deref(),
                self.cookie.as_deref(),
                None,
            )
            .await
            {
                Ok(response)
                    if response.status() == reqwest::StatusCode::TOO_MANY_REQUESTS
                        || response.status().is_server_error() =>
                {
                    if attempt == self.max_retries {
                        return Err(DownloadError::HttpStatus(response.status()));
                    }
                    let retry = retry_delay(&response, attempt);
                    drop(response);
                    cancellable_delay(retry, &mut control).await?;
                }
                Ok(response) => return Ok(response),
                Err(e) if attempt == self.max_retries => return Err(e),
                Err(_) => {
                    cancellable_delay(
                        Duration::from_millis(100 * (1u64 << attempt.min(5))),
                        &mut control,
                    )
                    .await?
                }
            }
        }
        unreachable!()
    }
}

async fn cancellable_delay(
    delay: Duration,
    control: &mut watch::Receiver<Control>,
) -> Result<(), DownloadError> {
    loop {
        let state = *control.borrow();
        match state {
            Control::Cancel => return Err(DownloadError::Cancelled),
            Control::Pause => {
                control
                    .changed()
                    .await
                    .map_err(|_| DownloadError::Cancelled)?;
            }
            Control::Run => break,
        }
    }
    let sleep = tokio::time::sleep(delay);
    tokio::pin!(sleep);
    loop {
        tokio::select! {
            _ = &mut sleep => return Ok(()),
            changed = control.changed() => {
                changed.map_err(|_| DownloadError::Cancelled)?;
                let state = *control.borrow();
                match state {
                    Control::Cancel => return Err(DownloadError::Cancelled),
                    Control::Pause => {
                        while *control.borrow() == Control::Pause {
                            control.changed().await.map_err(|_| DownloadError::Cancelled)?;
                        }
                        if *control.borrow() == Control::Cancel { return Err(DownloadError::Cancelled); }
                        sleep.as_mut().reset(tokio::time::Instant::now() + delay);
                    }
                    Control::Run => {}
                }
            }
        }
    }
}

async fn cancellable_retry_sleep(
    delay: Duration,
    control: &mut watch::Receiver<Control>,
    paused: &AtomicU64,
    progress: &AtomicU64,
    total: Option<u64>,
    events: &tokio::sync::mpsc::Sender<Result<DownloadEvent, DownloadError>>,
) -> Result<(), DownloadError> {
    await_control(control, paused, progress, total, events).await?;
    cancellable_delay(delay, control).await?;
    await_control(control, paused, progress, total, events).await
}

fn parse_total(value: Option<&str>) -> Option<u64> {
    parse_content_range(value?).and_then(|(_, _, total)| total)
}

/// Parses a safe filename from an HTTP Content-Disposition value.
pub fn parse_content_disposition_filename(header: &str) -> Option<String> {
    let mut plain = None;
    for part in header.split(';').skip(1) {
        let Some((key, raw)) = part.trim().split_once('=') else {
            continue;
        };
        if key.trim().eq_ignore_ascii_case("filename*") {
            let value = raw.trim().trim_matches('"');
            if let Some((charset, encoded)) = value.split_once("''")
                && charset.eq_ignore_ascii_case("UTF-8")
                && let Some(decoded) = decode_percent_utf8(encoded)
            {
                let safe = crate::security::sanitize_filename(&decoded);
                if !safe.is_empty() && safe != "download" {
                    return Some(safe);
                }
            }
        } else if key.trim().eq_ignore_ascii_case("filename") && plain.is_none() {
            let value = raw.trim();
            let value = if value.starts_with('"') {
                value.strip_prefix('"')?.split('"').next()?
            } else {
                value.split(';').next()?.trim()
            };
            plain = Some(value.to_string());
        }
    }
    let safe = crate::security::sanitize_filename(plain.as_deref()?);
    (!safe.is_empty() && safe != "download").then_some(safe)
}

fn decode_percent_utf8(value: &str) -> Option<String> {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hi = *bytes.get(i + 1)?;
            let lo = *bytes.get(i + 2)?;
            let hex = |b: u8| -> Option<u8> {
                match b {
                    b'0'..=b'9' => Some(b - b'0'),
                    b'a'..=b'f' => Some(b - b'a' + 10),
                    b'A'..=b'F' => Some(b - b'A' + 10),
                    _ => None,
                }
            };
            out.push(hex(hi)? * 16 + hex(lo)?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

pub fn is_generic_filename(name: &str) -> bool {
    let name = name.trim();
    name.is_empty()
        || ["download", "download.bin", "file", "index"]
            .iter()
            .any(|n| name.eq_ignore_ascii_case(n))
        || Path::new(name).extension().is_none()
}

fn has_html_extension(name: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("html") || ext.eq_ignore_ascii_case("htm"))
}

fn parse_content_range(header: &str) -> Option<(u64, u64, Option<u64>)> {
    let value = header.strip_prefix("bytes ")?;
    let (range, total) = value.split_once('/')?;
    let (start, end) = range.split_once('-')?;
    let start = start.parse().ok()?;
    let end = end.parse().ok()?;
    let total = if total == "*" {
        None
    } else {
        Some(total.parse().ok()?)
    };
    Some((start, end, total))
}

fn parse_retry_after(value: &str) -> Option<Duration> {
    if let Ok(seconds) = value.trim().parse::<u64>() {
        return Some(Duration::from_secs(seconds.min(300)));
    }
    let date = chrono::DateTime::parse_from_rfc2822(value.trim()).ok()?;
    let now = chrono::Utc::now();
    let delay = (date.with_timezone(&chrono::Utc) - now)
        .to_std()
        .unwrap_or(Duration::ZERO);
    Some(delay.min(Duration::from_secs(300)))
}

async fn preserve_stale_partial(partial: &Path) -> Result<(), DownloadError> {
    let base = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    for suffix in 0u64.. {
        let stale = PathBuf::from(format!("{}.stale-{}-{suffix}", partial.display(), base));
        match fs::hard_link(partial, &stale).await {
            Ok(()) => {
                fs::remove_file(partial).await?;
                return Ok(());
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error.into()),
        }
    }
    unreachable!()
}

fn compute_resume_offset(recorded_downloaded: u64, file_len: u64, total: Option<u64>) -> u64 {
    let offset = recorded_downloaded.min(file_len);
    match total {
        Some(size) if offset < size => offset,
        Some(_) => 0,
        None => offset,
    }
}

fn validate_resume_response(
    status: reqwest::StatusCode,
    content_range: Option<&str>,
    expected_offset: u64,
    expected_total: Option<u64>,
    requested_end: Option<u64>,
) -> Result<(), DownloadError> {
    if status != reqwest::StatusCode::PARTIAL_CONTENT {
        return Err(DownloadError::HttpStatus(status));
    }
    let Some((start, end, total)) = content_range.and_then(parse_content_range) else {
        return Err(DownloadError::InvalidRange);
    };
    if start != expected_offset
        || end < start
        || requested_end.is_some_and(|requested| end > requested)
        || expected_total.is_some_and(|expected| total != Some(expected))
    {
        return Err(DownloadError::InvalidRange);
    }
    Ok(())
}

fn validate_response_validators(
    response: &reqwest::Response,
    etag: Option<&reqwest::header::HeaderValue>,
    last_modified: Option<&str>,
) -> Result<(), DownloadError> {
    if etag.is_some_and(|expected| response.headers().get(reqwest::header::ETAG) != Some(expected))
        || last_modified.is_some_and(|expected| {
            response
                .headers()
                .get(reqwest::header::LAST_MODIFIED)
                .and_then(|v| v.to_str().ok())
                != Some(expected)
        })
    {
        return Err(DownloadError::InvalidRange);
    }
    Ok(())
}

fn partial_path(destination: &Path) -> PathBuf {
    let mut name = destination.as_os_str().to_os_string();
    name.push(".aurex-part");
    PathBuf::from(name)
}

async fn await_control(
    control: &mut watch::Receiver<Control>,
    paused: &AtomicU64,
    progress: &AtomicU64,
    total: Option<u64>,
    events: &tokio::sync::mpsc::Sender<Result<DownloadEvent, DownloadError>>,
) -> Result<(), DownloadError> {
    loop {
        let state = *control.borrow();
        match state {
            Control::Run => {
                paused.store(0, Ordering::Relaxed);
                return Ok(());
            }
            Control::Cancel => return Err(DownloadError::Cancelled),
            Control::Pause => {
                if paused.swap(1, Ordering::Relaxed) == 0 {
                    let _ = events
                        .send(Ok(DownloadEvent::Paused {
                            downloaded_bytes: progress.load(Ordering::Relaxed),
                            total_bytes: total,
                        }))
                        .await;
                }
                control
                    .changed()
                    .await
                    .map_err(|_| DownloadError::Cancelled)?;
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn fetch_range(
    client: reqwest::Client,
    url: url::Url,
    file: Arc<Mutex<File>>,
    progress: Arc<AtomicU64>,
    paused: Arc<AtomicU64>,
    mut control: watch::Receiver<Control>,
    events: tokio::sync::mpsc::Sender<Result<DownloadEvent, DownloadError>>,
    total: Option<u64>,
    start: u64,
    end: u64,
    started_at: Arc<Instant>,
    speed_limit: Option<u64>,
    global_speed_limit: Option<Arc<AtomicU64>>,
    queue_speed_limit: Option<Arc<AtomicU64>>,
    etag: Option<reqwest::header::HeaderValue>,
    last_modified: Option<String>,
    referer: Option<String>,
    cookie: Option<String>,
    max_retries: u32,
    segment_index: usize,
    metadata: Arc<Mutex<PartMetadata>>,
    meta_path: Arc<PathBuf>,
) -> Result<(), DownloadError> {
    let mut offset = start;
    let mut checkpoint_bytes = 0u64;
    let mut checkpoint_at = Instant::now();
    let mut retries = 0;
    while offset <= end {
        await_control(&mut control, &paused, &progress, total, &events).await?;
        let response = match send_with_safe_redirects(
            &client,
            reqwest::Method::GET,
            url.clone(),
            Some(&format!("bytes={offset}-{end}")),
            referer.as_deref(),
            cookie.as_deref(),
            None,
        )
        .await
        {
            Ok(r) if r.status() == reqwest::StatusCode::PARTIAL_CONTENT => r,
            Ok(r)
                if (r.status().is_server_error()
                    || r.status() == reqwest::StatusCode::TOO_MANY_REQUESTS)
                    && retries < max_retries =>
            {
                let delay = retry_delay(&r, retries);
                retries += 1;
                cancellable_retry_sleep(delay, &mut control, &paused, &progress, total, &events)
                    .await?;
                continue;
            }
            Ok(r) => return Err(DownloadError::HttpStatus(r.status())),
            Err(_e) if retries < max_retries => {
                cancellable_retry_sleep(
                    Duration::from_millis(100 * (1_u64 << retries.min(8))),
                    &mut control,
                    &paused,
                    &progress,
                    total,
                    &events,
                )
                .await?;
                retries += 1;
                continue;
            }
            Err(e) => return Err(e),
        };
        let content_range = response
            .headers()
            .get(reqwest::header::CONTENT_RANGE)
            .and_then(|v| v.to_str().ok());
        let Some((response_start, response_end, response_total)) =
            content_range.and_then(parse_content_range)
        else {
            return Err(DownloadError::InvalidRange);
        };
        if response_start != offset
            || response_end < response_start
            || response_end > end
            || total.is_some_and(|expected| response_total != Some(expected))
        {
            return Err(DownloadError::InvalidRange);
        }
        if let Some(expected) = etag.as_ref()
            && response.headers().get(reqwest::header::ETAG) != Some(expected)
        {
            return Err(DownloadError::InvalidRange);
        }
        if let Some(expected) = &last_modified
            && response
                .headers()
                .get(reqwest::header::LAST_MODIFIED)
                .and_then(|v| v.to_str().ok())
                != Some(expected.as_str())
        {
            return Err(DownloadError::InvalidRange);
        }
        let response_length = response_end - response_start + 1;
        let mut stream = response.bytes_stream();
        let response_start_offset = offset;
        let mut stream_failed = false;
        while let Some(item) = stream.next().await {
            let chunk = match item {
                Ok(chunk) => chunk,
                Err(_) => {
                    stream_failed = true;
                    break;
                }
            };
            await_control(&mut control, &paused, &progress, total, &events).await?;
            let remaining = response_length.saturating_sub(offset - response_start_offset);
            if chunk.len() as u64 > remaining {
                return Err(DownloadError::InvalidRange);
            }
            {
                let mut file = file.lock().await;
                file.seek(std::io::SeekFrom::Start(offset)).await?;
                file.write_all(&chunk).await?;
            }
            offset += chunk.len() as u64;
            checkpoint_bytes += chunk.len() as u64;
            let downloaded =
                progress.fetch_add(chunk.len() as u64, Ordering::Relaxed) + chunk.len() as u64;
            let _ = events.try_send(Ok(DownloadEvent::Progress {
                downloaded_bytes: downloaded,
                total_bytes: total,
            }));
            if checkpoint_bytes >= 1_048_576
                || checkpoint_at.elapsed() >= Duration::from_millis(500)
            {
                file.lock().await.flush().await?;
                let mut m = metadata.lock().await;
                m.segments[segment_index].current = offset;
                m.downloaded_bytes = progress.load(Ordering::Relaxed);
                save_metadata_atomic(&meta_path, &m).await?;
                checkpoint_bytes = 0;
                checkpoint_at = Instant::now();
            }
            throttle(
                started_at.as_ref(),
                downloaded,
                speed_limit,
                global_speed_limit.as_deref(),
                queue_speed_limit.as_deref(),
            )
            .await;
        }
        if !stream_failed && offset - response_start_offset != response_length {
            return Err(DownloadError::InvalidRange);
        }
        if offset > end {
            break;
        }
        if retries >= max_retries {
            return Err(DownloadError::InvalidRange);
        }
        retries += 1;
        cancellable_retry_sleep(
            Duration::from_millis(100 * (1_u64 << (retries - 1).min(8))),
            &mut control,
            &paused,
            &progress,
            total,
            &events,
        )
        .await?;
        let _ = stream_failed;
    }
    file.lock().await.flush().await?;
    let mut m = metadata.lock().await;
    m.segments[segment_index].current = offset;
    m.downloaded_bytes = progress.load(Ordering::Relaxed);
    save_metadata_atomic(&meta_path, &m).await?;
    Ok(())
}

fn retry_delay(response: &reqwest::Response, attempt: u32) -> Duration {
    if let Some(delay) = response
        .headers()
        .get(reqwest::header::RETRY_AFTER)
        .and_then(|v| v.to_str().ok())
        .and_then(parse_retry_after)
    {
        return delay;
    }
    if response.status() == reqwest::StatusCode::TOO_MANY_REQUESTS {
        Duration::from_secs(1u64 << attempt.min(4))
    } else {
        Duration::from_millis(100 * (1_u64 << attempt.min(8)))
    }
}

#[allow(clippy::too_many_arguments)]
async fn fetch_stream(
    client: reqwest::Client,
    url: url::Url,
    file: Arc<Mutex<File>>,
    progress: Arc<AtomicU64>,
    paused: Arc<AtomicU64>,
    mut control: watch::Receiver<Control>,
    events: tokio::sync::mpsc::Sender<Result<DownloadEvent, DownloadError>>,
    total: Option<u64>,
    started_at: Arc<Instant>,
    speed_limit: Option<u64>,
    global_speed_limit: Option<Arc<AtomicU64>>,
    queue_speed_limit: Option<Arc<AtomicU64>>,
    referer: Option<String>,
    cookie: Option<String>,
    max_retries: u32,
    resume_at: u64,
    initial_response: Option<reqwest::Response>,
    etag: Option<reqwest::header::HeaderValue>,
    last_modified: Option<String>,
    metadata: Arc<Mutex<PartMetadata>>,
    meta_path: Arc<PathBuf>,
) -> Result<(), DownloadError> {
    let mut response = initial_response;
    for attempt in 0..=max_retries {
        if response.is_some() {
            break;
        }
        await_control(&mut control, &paused, &progress, total, &events).await?;
        let range = (resume_at > 0).then(|| format!("bytes={resume_at}-"));
        match send_with_safe_redirects(
            &client,
            reqwest::Method::GET,
            url.clone(),
            range.as_deref(),
            referer.as_deref(),
            cookie.as_deref(),
            None,
        )
        .await
        {
            Ok(r)
                if (resume_at == 0 && r.status().is_success())
                    || (resume_at > 0 && r.status() == reqwest::StatusCode::PARTIAL_CONTENT) =>
            {
                response = Some(r);
                break;
            }
            Ok(r)
                if r.status().is_server_error()
                    || r.status() == reqwest::StatusCode::TOO_MANY_REQUESTS =>
            {
                if attempt == max_retries {
                    return Err(DownloadError::HttpStatus(r.status()));
                }
                let delay = retry_delay(&r, attempt);
                drop(r);
                cancellable_retry_sleep(delay, &mut control, &paused, &progress, total, &events)
                    .await?;
                continue;
            }
            Ok(r) => return Err(DownloadError::HttpStatus(r.status())),
            Err(error) if attempt == max_retries => return Err(error),
            Err(_) => {}
        }
        let delay = Duration::from_millis(100 * (1_u64 << attempt.min(8)));
        tokio::select! {
            _ = tokio::time::sleep(delay) => {},
            _ = control.changed() => {
                await_control(&mut control, &paused, &progress, total, &events).await?;
            },
        }
    }
    let response = response.ok_or_else(|| std::io::Error::other("stream retries exhausted"))?;
    if !response.status().is_success() {
        return Err(DownloadError::HttpStatus(response.status()));
    }
    if resume_at > 0 {
        validate_resume_response(
            response.status(),
            response
                .headers()
                .get(CONTENT_RANGE)
                .and_then(|value| value.to_str().ok()),
            resume_at,
            total,
            total.map(|n| n - 1),
        )?;
        validate_response_validators(&response, etag.as_ref(), last_modified.as_deref())?;
    }
    let mut stream = response.bytes_stream();
    let mut offset = resume_at;
    let expected_end = total.filter(|&n| n > 0).map(|n| n - 1);
    let mut checkpoint_bytes = 0u64;
    let mut checkpoint_at = Instant::now();
    let mut stream_retries = 0u32;
    while let Some(chunk) = stream.next().await {
        let chunk = match chunk {
            Ok(v) => v,
            Err(_err) if offset > resume_at && stream_retries < max_retries => {
                stream_retries += 1;
                let response = send_with_safe_redirects(
                    &client,
                    reqwest::Method::GET,
                    url.clone(),
                    Some(&format!("bytes={offset}-")),
                    referer.as_deref(),
                    cookie.as_deref(),
                    None,
                )
                .await?;
                if resume_at == 0
                    && response.status() == reqwest::StatusCode::OK
                    && !response.headers().contains_key(CONTENT_RANGE)
                {
                    // Non-range / chunked dynamic response (e.g. codeload.github.com): restart cleanly from byte 0.
                    let mut locked = file.lock().await;
                    locked.set_len(0).await?;
                    locked.seek(std::io::SeekFrom::Start(0)).await?;
                    drop(locked);
                    offset = 0;
                    checkpoint_bytes = 0;
                    progress.store(0, Ordering::Relaxed);
                    stream = response.bytes_stream();
                    continue;
                }
                validate_resume_response(
                    response.status(),
                    response
                        .headers()
                        .get(CONTENT_RANGE)
                        .and_then(|value| value.to_str().ok()),
                    offset,
                    total,
                    total.map(|n| n - 1),
                )?;
                validate_response_validators(&response, etag.as_ref(), last_modified.as_deref())?;
                stream = response.bytes_stream();
                continue;
            }
            Err(err) => return Err(err.into()),
        };
        await_control(&mut control, &paused, &progress, total, &events).await?;
        if expected_end
            .is_some_and(|end| offset.saturating_add(chunk.len() as u64) > end.saturating_add(1))
        {
            return Err(DownloadError::InvalidRange);
        }
        {
            let mut file = file.lock().await;
            file.seek(std::io::SeekFrom::Start(offset)).await?;
            file.write_all(&chunk).await?;
        }
        offset += chunk.len() as u64;
        checkpoint_bytes += chunk.len() as u64;
        let downloaded =
            progress.fetch_add(chunk.len() as u64, Ordering::Relaxed) + chunk.len() as u64;
        let _ = events.try_send(Ok(DownloadEvent::Progress {
            downloaded_bytes: downloaded,
            total_bytes: total,
        }));
        if checkpoint_bytes >= 1_048_576 || checkpoint_at.elapsed() >= Duration::from_millis(500) {
            file.lock().await.flush().await?;
            let mut m = metadata.lock().await;
            m.downloaded_bytes = progress.load(Ordering::Relaxed);
            if let Some(s) = m.segments.first_mut() {
                s.current = offset;
            }
            save_metadata_atomic(&meta_path, &m).await?;
            checkpoint_bytes = 0;
            checkpoint_at = Instant::now();
        }
        throttle(
            started_at.as_ref(),
            downloaded,
            speed_limit,
            global_speed_limit.as_deref(),
            queue_speed_limit.as_deref(),
        )
        .await;
    }
    if expected_end.is_some_and(|end| offset != end.saturating_add(1)) {
        return Err(DownloadError::InvalidRange);
    }
    file.lock().await.flush().await?;
    let mut m = metadata.lock().await;
    m.downloaded_bytes = progress.load(Ordering::Relaxed);
    if let Some(s) = m.segments.first_mut() {
        s.current = offset;
    }
    save_metadata_atomic(&meta_path, &m).await?;
    Ok(())
}

async fn throttle(
    started_at: &Instant,
    downloaded: u64,
    speed_limit: Option<u64>,
    global: Option<&AtomicU64>,
    queue: Option<&AtomicU64>,
) {
    let limit = [
        speed_limit,
        queue.map(|g| g.load(Ordering::Relaxed)),
        global.map(|g| g.load(Ordering::Relaxed)),
    ]
    .into_iter()
    .flatten()
    .filter(|n| *n > 0)
    .min();
    if let Some(limit) = limit {
        let target = Duration::from_secs_f64(downloaded as f64 / limit as f64);
        if let Some(wait) = target.checked_sub(started_at.elapsed()) {
            tokio::time::sleep(wait).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn part_metadata_backward_compatible_and_round_trips_segments() {
        let old =
            r#"{"url":"u","etag":null,"last_modified":null,"total_bytes":4,"downloaded_bytes":2}"#;
        let mut metadata: PartMetadata = serde_json::from_str(old).unwrap();
        assert!(metadata.segments.is_empty());
        metadata.segments.push(SegmentState {
            start: 0,
            end: 3,
            current: 2,
        });
        let round: PartMetadata =
            serde_json::from_slice(&serde_json::to_vec(&metadata).unwrap()).unwrap();
        assert_eq!(round.segments, metadata.segments);
    }

    #[test]
    fn validate_segments_accepts_contiguous_and_rejects_gaps_or_overlaps() {
        let valid = vec![
            SegmentState {
                start: 0,
                end: 4,
                current: 5,
            },
            SegmentState {
                start: 5,
                end: 9,
                current: 7,
            },
        ];
        assert!(validate_segments(&valid, 10));
        let gap = vec![
            valid[0].clone(),
            SegmentState {
                start: 6,
                end: 9,
                current: 6,
            },
        ];
        assert!(!validate_segments(&gap, 10));
        let overlap = vec![
            valid[0].clone(),
            SegmentState {
                start: 4,
                end: 9,
                current: 4,
            },
        ];
        assert!(!validate_segments(&overlap, 10));
    }

    #[test]
    fn stream_recovery_rejects_full_body_response() {
        assert!(matches!(
            validate_resume_response(reqwest::StatusCode::OK, None, 128, None, None),
            Err(DownloadError::HttpStatus(reqwest::StatusCode::OK))
        ));
    }

    #[test]
    fn resume_offset_never_trusts_preallocated_file_length() {
        // Pre-allocated 4 MiB file with 0 confirmed bytes written must restart at 0.
        assert_eq!(compute_resume_offset(0, 4_194_304, Some(4_194_304)), 0);
        // Confirmed 512 KiB prefix in a 4 MiB pre-allocated file resumes at 512 KiB.
        assert_eq!(
            compute_resume_offset(524_288, 4_194_304, Some(4_194_304)),
            524_288
        );
        // Recorded offset >= total resets to 0 instead of sending Range: bytes=total-.
        assert_eq!(
            compute_resume_offset(4_194_304, 4_194_304, Some(4_194_304)),
            0
        );
    }

    #[test]
    fn stream_recovery_rejects_wrong_content_range_offset() {
        assert!(matches!(
            validate_resume_response(
                reqwest::StatusCode::PARTIAL_CONTENT,
                Some("bytes 0-255/512"),
                128,
                None,
                None
            ),
            Err(DownloadError::InvalidRange)
        ));
        assert!(
            validate_resume_response(
                reqwest::StatusCode::PARTIAL_CONTENT,
                Some("bytes 128-255/512"),
                128,
                Some(512),
                Some(511)
            )
            .is_ok()
        );
    }
}
