//! Thread-safe coordination between the database and download engine.
use crate::security::validate_download_url;
use crate::{
    db::{Database, DownloadRecord, Queue},
    engine::{
        DownloadConfig, DownloadEngine, DownloadEvent, DownloadHandle, is_generic_filename,
        parse_content_disposition_filename,
    },
};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::sync::mpsc;

pub fn import_urls_from_text(input: &str) -> Vec<String> {
    let mut urls = Vec::new();
    for line in input.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Ok(url) = validate_download_url(line) {
            let normalized = url.to_string();
            if !urls.contains(&normalized) {
                urls.push(normalized);
            }
        }
    }
    urls
}

#[derive(Debug)]
pub struct BrowserPreflight {
    pub filename: Option<String>,
    pub total_bytes: Option<u64>,
    pub final_url: String,
    pub mime: Option<String>,
    pub initial_response: Option<reqwest::Response>,
}

pub fn export_downloads_csv(records: &[DownloadRecord]) -> String {
    fn cell(value: &str) -> String {
        if value.contains([',', '"', '\n', '\r']) {
            format!("\"{}\"", value.replace('"', "\"\""))
        } else {
            value.to_string()
        }
    }
    let mut csv =
        String::from("id,name,url,category,status,downloaded_bytes,total_bytes,destination\n");
    for r in records {
        let values = [
            r.id.map(|n| n.to_string()).unwrap_or_default(),
            r.name.clone(),
            r.url.clone(),
            r.category.clone(),
            r.status.clone(),
            r.downloaded_bytes.to_string(),
            r.total_bytes.map(|n| n.to_string()).unwrap_or_default(),
            r.destination.clone(),
        ];
        csv.push_str(&values.iter().map(|v| cell(v)).collect::<Vec<_>>().join(","));
        csv.push('\n');
    }
    csv
}

fn privacy_safe_error(error: &str) -> String {
    let mut message = error.to_string();
    for scheme in ["http://", "https://"] {
        let mut cursor = 0;
        while let Some(relative) = message[cursor..].find(scheme) {
            let start = cursor + relative;
            let end = message[start..]
                .find(char::is_whitespace)
                .map_or(message.len(), |n| start + n);
            let candidate = message[start..end].trim_end_matches([')', ']', ',', ';']);
            if let Ok(mut url) = url::Url::parse(candidate) {
                let _ = url.set_username("");
                let _ = url.set_password(None);
                url.set_query(None);
                url.set_fragment(None);
                let replacement = url.to_string();
                message.replace_range(start..start + candidate.len(), &replacement);
                cursor = start + replacement.len();
            } else {
                cursor = end;
            }
        }
    }
    format!(
        "{} {}",
        chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
        message
    )
}

#[derive(Debug, Clone)]
pub enum ServiceCommand {
    Start {
        url: String,
        destination_dir: PathBuf,
        filename: String,
        category: String,
        connections: usize,
        speed_limit_bps: Option<u64>,
    },
    StartWithHeaders {
        url: String,
        destination_dir: PathBuf,
        filename: String,
        category: String,
        connections: usize,
        speed_limit_bps: Option<u64>,
        referer: Option<String>,
        cookie: Option<String>,
    },
    StartInQueue {
        url: String,
        destination_dir: PathBuf,
        filename: String,
        category: String,
        connections: usize,
        speed_limit_bps: Option<u64>,
        queue_id: i64,
        referer: Option<String>,
        cookie: Option<String>,
    },
    UpsertQueue(Queue),
    SetQueueState {
        queue_id: i64,
        state: String,
    },
    MoveToQueue {
        id: i64,
        queue_id: i64,
    },
    ReorderInQueue {
        id: i64,
        move_up: bool,
    },
    DispatchQueues,
    Pause(i64),
    Resume(i64),
    Cancel(i64),
    Retry(i64),
    UpdateUrl {
        id: i64,
        new_url: String,
    },
    Remove {
        id: i64,
        delete_file: bool,
    },
    PauseAll,
    ResumeAll,
    SetGlobalSpeedLimit(u64),
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[test]
    fn imports_valid_urls_in_order_and_deduplicates() {
        let urls = import_urls_from_text(
            " # batch\n https://example.org/a \n\nnot a url\nhttps://example.org/a\nhttps://example.org/b",
        );
        assert_eq!(urls, vec!["https://example.org/a", "https://example.org/b"]);
    }

    #[test]
    fn exports_downloads_as_escaped_csv() {
        let record = DownloadRecord {
            id: Some(7),
            name: "a,\"b\"".into(),
            url: "https://example.org/a".into(),
            category: "Media".into(),
            destination: "D:\\a,b".into(),
            total_bytes: Some(10),
            downloaded_bytes: 4,
            status: "Completed".into(),
            checksum_sha256: None,
            created_at: String::new(),
            updated_at: String::new(),
            last_error: None,
            queue_id: 1,
            queue_position: 0,
        };
        let csv = export_downloads_csv(&[record]);
        assert_eq!(
            csv,
            "id,name,url,category,status,downloaded_bytes,total_bytes,destination\n7,\"a,\"\"b\"\"\",https://example.org/a,Media,Completed,4,10,\"D:\\a,b\"\n"
        );
    }

    #[test]
    fn persisted_error_details_redact_url_queries_and_include_utc_time() {
        let safe =
            privacy_safe_error("request failed for https://example.org/file?token=secret&x=1");
        assert!(safe.starts_with("20") && safe.contains('Z'));
        assert!(safe.contains("https://example.org/file"));
        assert!(!safe.contains("secret"));
        assert!(!safe.contains("token="));
    }

    #[test]
    fn persisted_error_redacts_url_userinfo_query_and_fragment() {
        let safe = privacy_safe_error(
            "request failed for https://user:secretpass@example.org/file?token=abc#frag",
        );
        assert!(safe.starts_with("20") && safe.contains('Z'));
        assert!(safe.ends_with("https://example.org/file"), "{safe}");
        assert!(!safe.contains("secretpass"));
        assert!(!safe.contains("token=abc"));
        assert!(!safe.contains("#frag"));
    }

    #[test]
    fn global_speed_limit_is_shared_and_runtime_updatable() {
        let service =
            AppService::new(Database::in_memory().unwrap(), DownloadConfig::default()).unwrap();
        assert_eq!(service.global_speed_limit_bps(), 0);
        service.set_global_speed_limit_bps(1234);
        assert_eq!(service.global_speed_limit_bps(), 1234);
        assert_eq!(
            service.global_speed_limit_handle().load(Ordering::Relaxed),
            1234
        );
    }

    #[tokio::test]
    async fn pause_all_updates_database_records() {
        let db = Database::in_memory().unwrap();
        let r = DownloadRecord {
            id: None,
            name: "x".into(),
            url: "https://example.org/x".into(),
            category: "".into(),
            destination: "x".into(),
            total_bytes: None,
            downloaded_bytes: 5,
            status: "Downloading".into(),
            checksum_sha256: None,
            created_at: String::new(),
            updated_at: String::new(),
            last_error: None,
            queue_id: 1,
            queue_position: 0,
        };
        let id = db.insert_download(&r).unwrap();
        let service = AppService::new(db.clone(), DownloadConfig::default()).unwrap();
        service.execute(ServiceCommand::PauseAll).await.unwrap();
        assert_eq!(db.get_download(id).unwrap().unwrap().status, "Paused");
    }

    #[tokio::test]
    async fn remove_can_keep_or_delete_file() {
        let dir = std::env::temp_dir().join(format!("aurex-service-{}", std::process::id()));
        tokio::fs::create_dir_all(&dir).await.unwrap();
        let db = Database::in_memory().unwrap();
        let service = AppService::new(db.clone(), DownloadConfig::default()).unwrap();
        for (name, delete) in [("keep", false), ("delete", true)] {
            let path = dir.join(name);
            tokio::fs::write(&path, b"data").await.unwrap();
            let r = DownloadRecord {
                id: None,
                name: name.into(),
                url: "https://example.org/x".into(),
                category: "".into(),
                destination: path.to_string_lossy().into_owned(),
                total_bytes: Some(4),
                downloaded_bytes: 4,
                status: "Completed".into(),
                checksum_sha256: None,
                created_at: String::new(),
                updated_at: String::new(),
                last_error: None,
                queue_id: 1,
                queue_position: 0,
            };
            let id = db.insert_download(&r).unwrap();
            service
                .execute(ServiceCommand::Remove {
                    id,
                    delete_file: delete,
                })
                .await
                .unwrap();
            assert_eq!(path.exists(), !delete);
        }
        let _ = tokio::fs::remove_dir_all(dir).await;
    }

    #[tokio::test]
    async fn resume_preserves_started_progress_and_completes_with_sha256() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = [0; 1024];
            let _ = socket.read(&mut request).await;
            socket
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\nConnection: close\r\n\r\n")
                .await
                .unwrap();
            tokio::time::sleep(Duration::from_millis(250)).await;
            socket.write_all(b"data").await.unwrap();
        });
        let dir = std::env::temp_dir().join(format!("aurex-resume-{}", std::process::id()));
        tokio::fs::create_dir_all(&dir).await.unwrap();
        let dest = dir.join("resume.bin");
        let db = Database::in_memory().unwrap();
        let id = db
            .insert_download(&DownloadRecord {
                id: None,
                name: "resume.bin".into(),
                url: format!("http://{address}/file"),
                category: "".into(),
                destination: dest.to_string_lossy().into_owned(),
                total_bytes: Some(4),
                downloaded_bytes: 2,
                status: "Paused".into(),
                checksum_sha256: None,
                created_at: String::new(),
                updated_at: String::new(),
                last_error: None,
                queue_id: 1,
                queue_position: 0,
            })
            .unwrap();
        let service = AppService::new(db.clone(), DownloadConfig::default()).unwrap();
        let mut events = service.take_events().unwrap();
        service.execute(ServiceCommand::Resume(id)).await.unwrap();
        loop {
            if let Some(ServiceEvent::Started { id: started, .. }) = events.recv().await {
                assert_eq!(started, id);
                assert_eq!(db.get_download(id).unwrap().unwrap().downloaded_bytes, 2);
                break;
            }
        }
        loop {
            if matches!(events.recv().await, Some(ServiceEvent::Completed { id: completed, .. }) if completed == id)
            {
                break;
            }
        }
        let record = db.get_download(id).unwrap().unwrap();
        assert_eq!(record.status, "Completed");
        assert_eq!(record.total_bytes, Some(4));
        assert_eq!(record.downloaded_bytes, 4);
        assert_eq!(
            record.checksum_sha256.as_deref(),
            Some("3a6eb0790f39ac87c94f3856b2dd2c5d110e6811602261a9a923d3bb23adc8b7")
        );
        server.await.unwrap();
        let _ = tokio::fs::remove_dir_all(dir).await;
    }

    #[tokio::test]
    async fn shared_client_isolates_credential_headers() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let mut seen = Vec::new();
            for _ in 0..2 {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut request = Vec::new();
                let mut buffer = [0_u8; 1024];
                loop {
                    let count = stream.read(&mut buffer).await.unwrap();
                    request.extend_from_slice(&buffer[..count]);
                    if request.windows(4).any(|window| window == b"\r\n\r\n") {
                        break;
                    }
                }
                seen.push(String::from_utf8_lossy(&request).to_ascii_lowercase());
                stream
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                    .await
                    .unwrap();
            }
            seen
        });
        let config = DownloadConfig::default();
        let client = crate::engine::build_http_client(&config).unwrap();
        let first = client
            .get(format!("http://{address}/one"))
            .header("cookie", "session=alpha")
            .header("referer", "https://one.example/")
            .send();
        let second = client
            .get(format!("http://{address}/two"))
            .header("cookie", "session=beta")
            .header("referer", "https://two.example/")
            .send();
        let (first, second) = tokio::join!(first, second);
        first.unwrap();
        second.unwrap();
        let requests = server.await.unwrap();
        let one = requests
            .iter()
            .find(|request| request.contains("/one "))
            .unwrap();
        let two = requests
            .iter()
            .find(|request| request.contains("/two "))
            .unwrap();
        assert!(one.contains("cookie: session=alpha"));
        assert!(one.contains("referer: https://one.example/"));
        assert!(!one.contains("session=beta"));
        assert!(two.contains("cookie: session=beta"));
        assert!(two.contains("referer: https://two.example/"));
        assert!(!two.contains("session=alpha"));
    }

    #[tokio::test]
    async fn streaming_sha256_and_100_sequential_downloads_release_active_map() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            for _ in 0..200 {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut request = Vec::new();
                let mut buffer = [0_u8; 1024];
                loop {
                    let count = stream.read(&mut buffer).await.unwrap();
                    if count == 0 {
                        break;
                    }
                    request.extend_from_slice(&buffer[..count]);
                    if request.windows(4).any(|window| window == b"\r\n\r\n") {
                        break;
                    }
                }
                stream
                    .write_all(b"HTTP/1.1 206 Partial Content\r\nContent-Length: 1\r\nContent-Range: bytes 0-0/1\r\nConnection: close\r\n\r\nx")
                    .await
                    .unwrap();
            }
        });
        let temp = tempfile::tempdir().unwrap();
        let service =
            AppService::new(Database::in_memory().unwrap(), DownloadConfig::default()).unwrap();
        let mut events = service.take_events().unwrap();
        let _drain = tokio::spawn(async move { while events.recv().await.is_some() {} });
        for index in 0..100 {
            let destination = temp.path().join(format!("{index}.bin"));
            let record = DownloadRecord {
                id: None,
                name: format!("{index}.bin"),
                url: format!("http://{address}/file"),
                category: String::new(),
                destination: destination.to_string_lossy().into_owned(),
                total_bytes: None,
                downloaded_bytes: 0,
                status: "Queued".into(),
                checksum_sha256: None,
                created_at: String::new(),
                updated_at: String::new(),
                last_error: None,
                queue_id: 1,
                queue_position: index,
            };
            let id = service.database.insert_download(&record).unwrap();
            service
                .spawn_record_engine(
                    id,
                    record.url,
                    destination.clone(),
                    DownloadConfig::default(),
                    0,
                )
                .unwrap();
            tokio::time::timeout(Duration::from_secs(5), async {
                loop {
                    if service.database.get_download(id).unwrap().unwrap().status == "Completed"
                        && service.active.lock().unwrap().is_empty()
                    {
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            })
            .await
            .unwrap();
            let saved = service.database.get_download(id).unwrap().unwrap();
            assert_eq!(
                saved.checksum_sha256.as_deref(),
                Some("2d711642b726b04401627ca9fbac32f5c8530fb1903cc4db02258717921a4881")
            );
            assert_eq!(std::fs::read(destination).unwrap(), b"x");
        }
        server.await.unwrap();
        assert!(service.active.lock().unwrap().is_empty());
    }
}
#[derive(Debug, Clone, PartialEq)]
pub enum ServiceEvent {
    Added(DownloadRecord),
    Started {
        id: i64,
        total_bytes: Option<u64>,
        parallel: bool,
    },
    Progress {
        id: i64,
        downloaded_bytes: u64,
        total_bytes: Option<u64>,
        speed_bps: f64,
    },
    Paused {
        id: i64,
        downloaded_bytes: u64,
    },
    Completed {
        id: i64,
        path: PathBuf,
        total_bytes: u64,
        sha256: Option<String>,
    },
    Failed {
        id: i64,
        error: String,
    },
    Removed(i64),
}
#[derive(Debug, thiserror::Error)]
pub enum ServiceError {
    #[error(transparent)]
    Database(#[from] crate::db::DbError),
    #[error(transparent)]
    Engine(#[from] crate::engine::DownloadError),
    #[error("service lock poisoned")]
    LockPoisoned,
    #[error("download id is missing")]
    MissingId,
    #[error("invalid destination filename")]
    InvalidFilename,
    #[error("invalid download URL")]
    InvalidUrl,
    #[error("event receiver has already been taken")]
    ReceiverTaken,
}
#[derive(Clone)]
pub struct AppService {
    database: Database,
    active: Arc<Mutex<HashMap<i64, DownloadHandle>>>,
    events_tx: mpsc::Sender<ServiceEvent>,
    events_rx: Arc<Mutex<Option<mpsc::Receiver<ServiceEvent>>>>,
    global_speed_limit_bps: Arc<AtomicU64>,
    config: DownloadConfig,
    client: reqwest::Client,
    queue_speed_limits: Arc<Mutex<HashMap<i64, Arc<AtomicU64>>>>,
}
impl AppService {
    pub fn new(database: Database, config: DownloadConfig) -> Result<Self, ServiceError> {
        let client = crate::engine::build_http_client(&config)?;
        let (tx, rx) = mpsc::channel(128);
        Ok(Self {
            database,
            active: Arc::new(Mutex::new(HashMap::new())),
            events_tx: tx,
            events_rx: Arc::new(Mutex::new(Some(rx))),
            global_speed_limit_bps: Arc::new(AtomicU64::new(0)),
            config,
            client,
            queue_speed_limits: Arc::new(Mutex::new(HashMap::new())),
        })
    }
    pub fn set_global_speed_limit_bps(&self, bps: u64) {
        self.global_speed_limit_bps.store(bps, Ordering::Relaxed);
    }
    pub fn global_speed_limit_bps(&self) -> u64 {
        self.global_speed_limit_bps.load(Ordering::Relaxed)
    }
    pub fn global_speed_limit_handle(&self) -> Arc<AtomicU64> {
        self.global_speed_limit_bps.clone()
    }
    pub fn database(&self) -> &Database {
        &self.database
    }
    pub async fn preflight_browser_download(
        &self,
        url: &str,
        referer: Option<&str>,
        cookie: Option<&str>,
        suggested_filename: Option<&str>,
    ) -> Result<BrowserPreflight, String> {
        let parsed = validate_download_url(url).map_err(|_| "invalid download URL".to_string())?;
        let mut response = crate::engine::send_with_safe_redirects(
            &self.client,
            reqwest::Method::GET,
            parsed.clone(),
            Some("bytes=0-0"),
            referer,
            cookie,
            Some(Duration::from_secs(12)),
        )
        .await
        .map_err(|e| format!("browser_fallback_required: preflight request failed ({e})"))?;
        if matches!(response.status().as_u16(), 400 | 405 | 416 | 501) {
            response = crate::engine::send_with_safe_redirects(
                &self.client,
                reqwest::Method::GET,
                parsed,
                None,
                referer,
                cookie,
                Some(Duration::from_secs(12)),
            )
            .await
            .map_err(|e| format!("browser_fallback_required: preflight request failed ({e})"))?;
        }
        let status = response.status();
        if matches!(status.as_u16(), 401 | 403 | 407) {
            return Err(format!(
                "browser_fallback_required: authentication required (HTTP {status})"
            ));
        }
        if status.as_u16() >= 400 {
            return Err(format!("browser_fallback_required: HTTP {status}"));
        }
        let headers = response.headers();
        let mime = headers
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        if mime
            .as_deref()
            .is_some_and(|v| v.to_ascii_lowercase().starts_with("text/html"))
            && !suggested_filename.is_some_and(|v| {
                v.to_ascii_lowercase().ends_with(".html")
                    || v.to_ascii_lowercase().ends_with(".htm")
            })
        {
            return Err("browser_fallback_required: server returned HTML instead of a file".into());
        }
        let mut filename = headers
            .get(reqwest::header::CONTENT_DISPOSITION)
            .and_then(|v| v.to_str().ok())
            .and_then(parse_content_disposition_filename);
        if filename.as_deref().is_none_or(is_generic_filename) {
            filename = response
                .url()
                .path_segments()
                .and_then(|mut s| s.next_back())
                .filter(|s| !s.is_empty())
                .map(crate::security::sanitize_filename)
                .filter(|s| !is_generic_filename(s));
        }
        let total_bytes = headers
            .get(reqwest::header::CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.rsplit('/').next())
            .and_then(|v| v.parse().ok())
            .or_else(|| {
                headers
                    .get(reqwest::header::CONTENT_LENGTH)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| v.parse().ok())
            });
        let final_url = response.url().to_string();
        Ok(BrowserPreflight {
            filename,
            total_bytes,
            final_url,
            mime,
            initial_response: Some(response),
        })
    }
    pub fn take_events(&self) -> Result<mpsc::Receiver<ServiceEvent>, ServiceError> {
        self.events_rx
            .lock()
            .map_err(|_| ServiceError::LockPoisoned)?
            .take()
            .ok_or(ServiceError::ReceiverTaken)
    }
    pub async fn execute(&self, command: ServiceCommand) -> Result<Option<i64>, ServiceError> {
        match command {
            ServiceCommand::Start {
                url,
                destination_dir,
                filename,
                category,
                connections,
                speed_limit_bps,
            } => self
                .start(
                    url,
                    destination_dir,
                    filename,
                    category,
                    connections,
                    speed_limit_bps,
                    None,
                    None,
                    1,
                    None,
                    None,
                )
                .await
                .map(Some),
            ServiceCommand::StartWithHeaders {
                url,
                destination_dir,
                filename,
                category,
                connections,
                speed_limit_bps,
                referer,
                cookie,
            } => self
                .start(
                    url,
                    destination_dir,
                    filename,
                    category,
                    connections,
                    speed_limit_bps,
                    referer,
                    cookie,
                    1,
                    None,
                    None,
                )
                .await
                .map(Some),
            ServiceCommand::StartInQueue {
                url,
                destination_dir,
                filename,
                category,
                connections,
                speed_limit_bps,
                queue_id,
                referer,
                cookie,
            } => self
                .start(
                    url,
                    destination_dir,
                    filename,
                    category,
                    connections,
                    speed_limit_bps,
                    referer,
                    cookie,
                    queue_id,
                    None,
                    None,
                )
                .await
                .map(Some),
            ServiceCommand::UpsertQueue(queue) => {
                self.database.upsert_queue(&queue)?;
                self.dispatch_queues().await?;
                Ok(None)
            }
            ServiceCommand::SetQueueState { queue_id, state } => {
                if let Some(mut q) = self
                    .database
                    .list_queues()?
                    .into_iter()
                    .find(|q| q.id == queue_id)
                {
                    q.state = state;
                    self.database.upsert_queue(&q)?;
                }
                self.dispatch_queues().await?;
                Ok(None)
            }
            ServiceCommand::MoveToQueue { id, queue_id } => {
                let pos = self.database.list_downloads_by_queue(queue_id)?.len() as i64;
                self.database.update_download_queue(id, queue_id, pos)?;
                self.dispatch_queues().await?;
                Ok(None)
            }
            ServiceCommand::ReorderInQueue { id, move_up } => {
                self.database.reorder_download_in_queue(id, move_up)?;
                self.dispatch_queues().await?;
                Ok(None)
            }
            ServiceCommand::DispatchQueues => {
                self.dispatch_queues().await?;
                Ok(None)
            }
            ServiceCommand::Pause(id) => {
                let handle = {
                    self.active
                        .lock()
                        .map_err(|_| ServiceError::LockPoisoned)?
                        .get(&id)
                        .cloned()
                };
                if let Some(h) = handle {
                    h.pause();
                    let n = self
                        .database
                        .get_download(id)?
                        .map_or(0, |r| r.downloaded_bytes);
                    self.database.update_progress(id, n, "Paused")?;
                    let _ = self
                        .events_tx
                        .send(ServiceEvent::Paused {
                            id,
                            downloaded_bytes: n,
                        })
                        .await;
                }
                self.dispatch_queues().await?;
                Ok(None)
            }
            ServiceCommand::Resume(id) => {
                let handle = {
                    self.active
                        .lock()
                        .map_err(|_| ServiceError::LockPoisoned)?
                        .get(&id)
                        .cloned()
                };
                if let Some(h) = handle {
                    h.resume();
                    self.database.update_progress(
                        id,
                        self.database
                            .get_download(id)?
                            .map_or(0, |r| r.downloaded_bytes),
                        "Downloading",
                    )?;
                } else {
                    let record = self
                        .database
                        .get_download(id)?
                        .ok_or(ServiceError::MissingId)?;
                    if matches!(
                        record.status.as_str(),
                        "Paused" | "Failed" | "Queued" | "queued" | "downloading" | "Downloading"
                    ) {
                        self.spawn_for_record(record, 8).await?;
                    }
                }
                Ok(None)
            }
            ServiceCommand::Cancel(id) => {
                let handle = {
                    self.active
                        .lock()
                        .map_err(|_| ServiceError::LockPoisoned)?
                        .get(&id)
                        .cloned()
                };
                if let Some(h) = handle {
                    h.cancel();
                }
                self.dispatch_queues().await?;
                Ok(None)
            }
            ServiceCommand::Retry(id) => {
                let r = self
                    .database
                    .get_download(id)?
                    .ok_or(ServiceError::MissingId)?;
                self.spawn_for_record(r, 8).await.map(Some)
            }
            ServiceCommand::Remove { id, delete_file } => {
                if let Some(h) = self
                    .active
                    .lock()
                    .map_err(|_| ServiceError::LockPoisoned)?
                    .remove(&id)
                {
                    h.cancel();
                }
                if delete_file && let Some(r) = self.database.get_download(id)? {
                    let _ = tokio::fs::remove_file(r.destination).await;
                }
                self.database.delete_download(id)?;
                let _ = self.events_tx.send(ServiceEvent::Removed(id)).await;
                self.dispatch_queues().await?;
                Ok(None)
            }
            ServiceCommand::UpdateUrl { id, new_url } => {
                let normalized = validate_download_url(&new_url)
                    .map_err(|_| ServiceError::InvalidUrl)?
                    .to_string();
                self.database.update_download_url(id, &normalized)?;
                Ok(None)
            }
            ServiceCommand::PauseAll => {
                let handles = {
                    self.active
                        .lock()
                        .map_err(|_| ServiceError::LockPoisoned)?
                        .values()
                        .cloned()
                        .collect::<Vec<_>>()
                };
                for h in handles {
                    h.pause();
                }
                for r in self.database.list_downloads()? {
                    if matches!(r.status.as_str(), "Downloading" | "downloading") {
                        self.database.update_progress(
                            r.id.unwrap_or_default(),
                            r.downloaded_bytes,
                            "Paused",
                        )?;
                    }
                }
                Ok(None)
            }
            ServiceCommand::ResumeAll => {
                let records = self.database.list_downloads()?;
                for r in records {
                    if matches!(r.status.as_str(), "Paused" | "Failed") {
                        let id = r.id.ok_or(ServiceError::MissingId)?;
                        let handle = {
                            self.active
                                .lock()
                                .map_err(|_| ServiceError::LockPoisoned)?
                                .get(&id)
                                .cloned()
                        };
                        if let Some(h) = handle {
                            h.resume();
                            self.database
                                .update_progress(id, r.downloaded_bytes, "Downloading")?;
                        } else {
                            self.spawn_for_record(r, 8).await?;
                        }
                    }
                }
                Ok(None)
            }
            ServiceCommand::SetGlobalSpeedLimit(bps) => {
                self.set_global_speed_limit_bps(bps);
                Ok(None)
            }
        }
    }
    #[allow(clippy::too_many_arguments)]
    async fn start(
        &self,
        url: String,
        dir: PathBuf,
        filename: String,
        category: String,
        connections: usize,
        speed_limit_bps: Option<u64>,
        referer: Option<String>,
        cookie: Option<String>,
        queue_id: i64,
        initial_response: Option<reqwest::Response>,
        initial_total: Option<u64>,
    ) -> Result<i64, ServiceError> {
        if filename.is_empty() || PathBuf::from(&filename).components().count() != 1 {
            return Err(ServiceError::InvalidFilename);
        }
        let destination = dir.join(&filename);
        let record = DownloadRecord {
            id: None,
            name: filename,
            url: url.clone(),
            category,
            destination: destination.to_string_lossy().into_owned(),
            total_bytes: initial_total,
            downloaded_bytes: 0,
            status: "Queued".into(),
            checksum_sha256: None,
            created_at: String::new(),
            updated_at: String::new(),
            last_error: None,
            queue_id,
            queue_position: self.database.list_downloads_by_queue(queue_id)?.len() as i64,
        };
        let id = self.database.insert_download(&record)?;
        let _ = self
            .events_tx
            .send(ServiceEvent::Added(
                self.database
                    .get_download(id)?
                    .ok_or(ServiceError::MissingId)?,
            ))
            .await;
        let queues = self.database.list_queues()?;
        let queue = queues.iter().find(|q| q.id == queue_id);
        let queued = queue.is_some_and(|q| !q.state.eq_ignore_ascii_case("running"));
        let qlimit = queue.and_then(|q| q.speed_limit_bps).unwrap_or(0);
        let handle = {
            let mut limits = self
                .queue_speed_limits
                .lock()
                .map_err(|_| ServiceError::LockPoisoned)?;
            limits
                .entry(queue_id)
                .or_insert_with(|| Arc::new(AtomicU64::new(qlimit)))
                .clone()
        };
        handle.store(qlimit, Ordering::Relaxed);
        let config = DownloadConfig {
            parallelism: connections.clamp(1, 32),
            speed_limit: speed_limit_bps,
            global_speed_limit: Some(self.global_speed_limit_bps.clone()),
            queue_speed_limit: Some(handle),
            referer,
            cookie,
            ..self.config.clone()
        };
        if queue.is_none() || initial_response.is_some() {
            self.spawn_record_engine_with_response(
                id,
                url,
                destination,
                config,
                0,
                initial_response,
            )?;
        } else {
            if queued {
                self.database.update_progress(id, 0, "Queued")?;
            }
            self.dispatch_queues().await?;
        }
        Ok(id)
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn start_from_browser_preflight(
        &self,
        url: String,
        destination_dir: PathBuf,
        filename: String,
        category: String,
        connections: usize,
        speed_limit_bps: Option<u64>,
        referer: Option<String>,
        cookie: Option<String>,
        preflight: BrowserPreflight,
    ) -> Result<i64, ServiceError> {
        let filename = if is_generic_filename(&filename) {
            preflight
                .filename
                .clone()
                .filter(|name| !is_generic_filename(name))
                .unwrap_or(filename)
        } else {
            filename
        };
        self.start(
            url,
            destination_dir,
            filename,
            category,
            connections,
            speed_limit_bps,
            referer,
            cookie,
            1,
            preflight.initial_response,
            preflight.total_bytes,
        )
        .await
    }
    pub async fn dispatch_queues(&self) -> Result<(), ServiceError> {
        let queues = self.database.list_queues()?;
        let mut ordered = queues.clone();
        ordered.sort_by(|a, b| b.priority.cmp(&a.priority).then(a.id.cmp(&b.id)));
        for q in ordered {
            let limit = {
                let mut m = self
                    .queue_speed_limits
                    .lock()
                    .map_err(|_| ServiceError::LockPoisoned)?;
                m.entry(q.id)
                    .or_insert_with(|| Arc::new(AtomicU64::new(0)))
                    .clone()
            };
            limit.store(q.speed_limit_bps.unwrap_or(0), Ordering::Relaxed);
            let records = self.database.list_downloads_by_queue(q.id)?;
            let mut active_ids = {
                let active = self.active.lock().map_err(|_| ServiceError::LockPoisoned)?;
                records
                    .iter()
                    .filter_map(|r| r.id)
                    .filter(|id| active.contains_key(id))
                    .collect::<std::collections::HashSet<_>>()
            };
            if !q.state.eq_ignore_ascii_case("running") {
                for r in records {
                    if let Some(id) = r.id
                        && active_ids.remove(&id)
                    {
                        if let Some(h) = self
                            .active
                            .lock()
                            .map_err(|_| ServiceError::LockPoisoned)?
                            .get(&id)
                        {
                            h.pause();
                        }
                        self.database
                            .update_progress(id, r.downloaded_bytes, "Paused")?;
                    }
                }
                continue;
            }
            let capacity = usize::try_from(q.max_concurrent).unwrap_or(usize::MAX);
            let mut slots = capacity.saturating_sub(active_ids.len());
            for r in records {
                if slots == 0 {
                    break;
                }
                if r.status == "Queued" {
                    self.spawn_for_record(r, 8).await?;
                    slots -= 1;
                }
            }
        }
        Ok(())
    }
    async fn spawn_for_record(
        &self,
        record: DownloadRecord,
        connections: usize,
    ) -> Result<i64, ServiceError> {
        let id = record.id.ok_or(ServiceError::MissingId)?;
        let config = DownloadConfig {
            parallelism: connections.clamp(1, 32),
            global_speed_limit: Some(self.global_speed_limit_bps.clone()),
            queue_speed_limit: Some({
                let queue_id = record.queue_id;
                let qlimit = self
                    .database
                    .list_queues()?
                    .into_iter()
                    .find(|q| q.id == queue_id)
                    .and_then(|q| q.speed_limit_bps)
                    .unwrap_or(0);
                let mut limits = self
                    .queue_speed_limits
                    .lock()
                    .map_err(|_| ServiceError::LockPoisoned)?;
                let handle = limits
                    .entry(queue_id)
                    .or_insert_with(|| Arc::new(AtomicU64::new(qlimit)))
                    .clone();
                handle.store(qlimit, Ordering::Relaxed);
                handle
            }),
            ..self.config.clone()
        };
        self.database
            .update_progress(id, record.downloaded_bytes, "Downloading")?;
        self.spawn_record_engine(
            id,
            record.url,
            PathBuf::from(record.destination),
            config,
            record.downloaded_bytes,
        )?;
        Ok(id)
    }
    fn spawn_record_engine(
        &self,
        id: i64,
        url: String,
        destination: PathBuf,
        config: DownloadConfig,
        initial_downloaded: u64,
    ) -> Result<(), ServiceError> {
        self.spawn_record_engine_with_response(
            id,
            url,
            destination,
            config,
            initial_downloaded,
            None,
        )
    }
    fn spawn_record_engine_with_response(
        &self,
        id: i64,
        url: String,
        destination: PathBuf,
        config: DownloadConfig,
        initial_downloaded: u64,
        initial_response: Option<reqwest::Response>,
    ) -> Result<(), ServiceError> {
        let client = if config.proxy_url != self.config.proxy_url
            || config.timeout != self.config.timeout
            || config.user_agent != self.config.user_agent
        {
            crate::engine::build_http_client(&config)?
        } else {
            self.client.clone()
        };
        let engine = DownloadEngine::new_with_client(config, client)?;
        let (handle, mut rx) =
            engine.start_with_response(url, destination.clone(), initial_response);
        self.active
            .lock()
            .map_err(|_| ServiceError::LockPoisoned)?
            .insert(id, handle);
        let db = self.database.clone();
        let events = self.events_tx.clone();
        let active = self.active.clone();
        let service_for_dispatch = self.clone();
        tokio::spawn(async move {
            struct ActiveGuard {
                active: Arc<Mutex<HashMap<i64, DownloadHandle>>>,
                id: i64,
            }
            impl Drop for ActiveGuard {
                fn drop(&mut self) {
                    if let Ok(mut map) = self.active.lock() {
                        map.remove(&self.id);
                    }
                }
            }
            let _active_guard = ActiveGuard { active, id };
            let mut last_write = Instant::now() - Duration::from_secs(1);
            let mut last_event = Instant::now() - Duration::from_secs(1);
            let mut latest = initial_downloaded;
            let mut prev_bytes = None;
            let mut prev_time = Instant::now();
            let mut ema_speed = 0.0f64;
            while let Some(item) = rx.recv().await {
                match item {
                    Ok(DownloadEvent::Started {
                        total_bytes,
                        parallel,
                        resolved_filename,
                    }) => {
                        let _ = db.update_error(id, None);
                        if let Some(new_name) = resolved_filename
                            && let Some(record) = db.get_download(id).ok().flatten()
                            && is_generic_filename(&record.name)
                        {
                            let _ = db.update_resolved_filename(id, &new_name);
                        }
                        if let Some(total) = total_bytes {
                            let _ = db.update_total_bytes(id, total);
                        }
                        let _ = db.update_progress(id, latest, "Downloading");
                        let _ = events
                            .send(ServiceEvent::Started {
                                id,
                                total_bytes,
                                parallel,
                            })
                            .await;
                    }
                    Ok(DownloadEvent::Progress {
                        downloaded_bytes,
                        total_bytes,
                    }) => {
                        latest = downloaded_bytes;
                        let now = Instant::now();
                        if let Some(previous) = prev_bytes {
                            let dt = now.duration_since(prev_time).as_secs_f64();
                            if dt >= 0.1 && downloaded_bytes >= previous {
                                let instant = (downloaded_bytes - previous) as f64 / dt;
                                ema_speed = if ema_speed == 0.0 {
                                    instant
                                } else {
                                    ema_speed * 0.7 + instant * 0.3
                                };
                                prev_bytes = Some(downloaded_bytes);
                                prev_time = now;
                            }
                        } else {
                            prev_bytes = Some(downloaded_bytes);
                            prev_time = now;
                            ema_speed = 0.0;
                        }
                        if last_write.elapsed() >= Duration::from_millis(500) {
                            let _ = db.update_progress(id, latest, "Downloading");
                            last_write = Instant::now();
                        }
                        if last_event.elapsed() >= Duration::from_millis(100) {
                            let _ = events.try_send(ServiceEvent::Progress {
                                id,
                                downloaded_bytes,
                                total_bytes,
                                speed_bps: ema_speed,
                            });
                            last_event = now;
                        }
                    }
                    Ok(DownloadEvent::Paused {
                        downloaded_bytes, ..
                    }) => {
                        let _ = db.update_progress(id, downloaded_bytes, "Paused");
                        let _ = events
                            .send(ServiceEvent::Paused {
                                id,
                                downloaded_bytes,
                            })
                            .await;
                    }
                    Ok(DownloadEvent::Completed { path, total_bytes }) => {
                        let hash_path = path.clone();
                        let sha256 = tokio::task::spawn_blocking(move || {
                            crate::security::sha256_file(&hash_path).ok()
                        })
                        .await
                        .ok()
                        .flatten();
                        let _ = db.update_error(id, None);
                        let _ = db.update_total_bytes(id, total_bytes);
                        let _ = db.update_progress(id, total_bytes, "Completed");
                        if let Some(checksum) = sha256.as_deref() {
                            let _ = db.update_checksum_sha256(id, checksum);
                        }
                        let _ = events
                            .send(ServiceEvent::Completed {
                                id,
                                path,
                                total_bytes,
                                sha256,
                            })
                            .await;
                        break;
                    }
                    Err(e) => {
                        let msg = privacy_safe_error(&e.to_string());
                        let _ = db.update_error(id, Some(&msg));
                        let _ = db.update_progress(id, latest, "Failed");
                        let _ = events.send(ServiceEvent::Failed { id, error: msg }).await;
                        break;
                    }
                }
            }
            drop(_active_guard);
            let _ = service_for_dispatch.dispatch_queues().await;
        });
        Ok(())
    }
}
