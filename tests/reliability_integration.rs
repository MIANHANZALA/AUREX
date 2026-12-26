use aurex::engine::{DownloadConfig, DownloadEngine, DownloadError, DownloadEvent};
use aurex::security::verify_sha256;
use sha2::{Digest, Sha256};
use std::path::Path;
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

const BUFFER_SIZE: usize = 64 * 1024;
const ETAG: &str = "\"reliability-v1\"";

fn pattern_byte(offset: u64) -> u8 {
    ((offset.wrapping_mul(31)) ^ (offset >> 8)) as u8
}

fn expected_sha256(total: u64) -> String {
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; BUFFER_SIZE];
    let mut offset = 0_u64;
    while offset < total {
        let count = (total - offset).min(BUFFER_SIZE as u64) as usize;
        for (index, byte) in buffer[..count].iter_mut().enumerate() {
            *byte = pattern_byte(offset + index as u64);
        }
        hasher.update(&buffer[..count]);
        offset += count as u64;
    }
    hex::encode(hasher.finalize())
}

#[derive(Clone)]
struct ServerConfig {
    total: u64,
    ignore_range: bool,
    chunk_delay: Duration,
    bytes_sent: Option<Arc<AtomicU64>>,
}

async fn spawn_server(config: ServerConfig) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((socket, _)) = listener.accept().await {
            let config = config.clone();
            tokio::spawn(async move {
                serve(socket, config).await;
            });
        }
    });
    format!("http://{address}/payload.bin")
}

async fn serve(mut socket: tokio::net::TcpStream, config: ServerConfig) {
    let mut request = Vec::with_capacity(1024);
    let mut byte = [0_u8; 1];
    loop {
        match socket.read(&mut byte).await {
            Ok(0) | Err(_) => return,
            Ok(_) => request.push(byte[0]),
        }
        if request.ends_with(b"\r\n\r\n") {
            break;
        }
    }
    let text = String::from_utf8_lossy(&request);
    let range = text.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.eq_ignore_ascii_case("range")
            .then(|| value.trim().strip_prefix("bytes=").and_then(parse_range))
            .flatten()
    });
    if !config.ignore_range
        && let Some((start, requested_end)) = range
        && start < config.total
    {
        let end = requested_end.min(config.total - 1);
        let header = format!(
            "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{end}/{}\r\nETag: {ETAG}\r\nConnection: close\r\n\r\n",
            end - start + 1,
            config.total
        );
        if socket.write_all(header.as_bytes()).await.is_ok() {
            stream_pattern(
                &mut socket,
                start,
                end + 1,
                config.chunk_delay,
                config.bytes_sent,
            )
            .await;
        }
        return;
    }
    let header = format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nETag: {ETAG}\r\nConnection: close\r\n\r\n",
        config.total
    );
    if socket.write_all(header.as_bytes()).await.is_ok() {
        stream_pattern(
            &mut socket,
            0,
            config.total,
            config.chunk_delay,
            config.bytes_sent,
        )
        .await;
    }
}

fn parse_range(value: &str) -> Option<(u64, u64)> {
    let (start, end) = value.split_once('-')?;
    Some((start.parse().ok()?, end.parse().ok()?))
}

async fn stream_pattern(
    socket: &mut tokio::net::TcpStream,
    mut offset: u64,
    end: u64,
    chunk_delay: Duration,
    bytes_sent: Option<Arc<AtomicU64>>,
) {
    let mut buffer = [0_u8; BUFFER_SIZE];
    while offset < end {
        let count = (end - offset).min(BUFFER_SIZE as u64) as usize;
        for (index, byte) in buffer[..count].iter_mut().enumerate() {
            *byte = pattern_byte(offset + index as u64);
        }
        if socket.write_all(&buffer[..count]).await.is_err() {
            return;
        }
        if let Some(counter) = &bytes_sent {
            counter.fetch_add(count as u64, Ordering::Relaxed);
        }
        offset += count as u64;
        if !chunk_delay.is_zero() {
            tokio::time::sleep(chunk_delay).await;
        }
    }
}

async fn wait_for_terminal(
    mut receiver: tokio::sync::mpsc::Receiver<Result<DownloadEvent, DownloadError>>,
) -> Result<(), DownloadError> {
    while let Some(event) = receiver.recv().await {
        if let DownloadEvent::Completed { .. } = event? {
            return Ok(());
        }
    }
    Err(DownloadError::Cancelled)
}

fn assert_sidecars_removed(destination: &Path) {
    let partial = format!("{}.aurex-part", destination.display());
    assert!(!Path::new(&partial).exists());
    assert!(!Path::new(&format!("{partial}.meta.json")).exists());
}

#[tokio::test]
async fn parallel_100mb_download_matches_sha256() {
    let total = 100 * 1024 * 1024;
    let url = spawn_server(ServerConfig {
        total,
        ignore_range: false,
        chunk_delay: Duration::ZERO,
        bytes_sent: None,
    })
    .await;
    let dir = tempfile::tempdir().unwrap();
    let destination = dir.path().join("large.bin");
    let engine = DownloadEngine::new(DownloadConfig {
        parallelism: 8,
        ..Default::default()
    })
    .unwrap();
    let (handle, receiver) = engine.start(url, &destination);
    wait_for_terminal(receiver).await.unwrap();
    assert_eq!(std::fs::metadata(&destination).unwrap().len(), total);
    assert!(verify_sha256(&destination, &expected_sha256(total)).unwrap());
    assert_sidecars_removed(&destination);
    drop(handle);
}

#[tokio::test]
async fn ten_simultaneous_downloads_complete_with_shared_limit() {
    let total = 1024 * 1024;
    let url = spawn_server(ServerConfig {
        total,
        ignore_range: false,
        chunk_delay: Duration::ZERO,
        bytes_sent: None,
    })
    .await;
    let dir = tempfile::tempdir().unwrap();
    let limit = Arc::new(AtomicU64::new(0));
    let engine = DownloadEngine::new(DownloadConfig {
        parallelism: 4,
        global_speed_limit: Some(limit.clone()),
        ..Default::default()
    })
    .unwrap();
    let expected = expected_sha256(total);
    let mut tasks = tokio::task::JoinSet::new();
    for index in 0..10 {
        let destination = dir.path().join(format!("simultaneous-{index}.bin"));
        let (handle, receiver) = engine.start(url.clone(), &destination);
        tasks.spawn(async move {
            let result = wait_for_terminal(receiver).await;
            (handle, destination, result)
        });
    }
    while let Some(result) = tasks.join_next().await {
        let (_handle, destination, result) = result.unwrap();
        result.unwrap();
        assert_eq!(std::fs::metadata(&destination).unwrap().len(), total);
        assert!(verify_sha256(&destination, &expected).unwrap());
    }
    assert_eq!(limit.load(Ordering::Relaxed), 0);
}

#[tokio::test]
async fn resume_ignores_200_ok_without_corrupting_partial() {
    let total = 256 * 1024;
    let url = spawn_server(ServerConfig {
        total,
        ignore_range: true,
        chunk_delay: Duration::ZERO,
        bytes_sent: None,
    })
    .await;
    let dir = tempfile::tempdir().unwrap();
    let destination = dir.path().join("resume.bin");
    let partial = format!("{}.aurex-part", destination.display());
    std::fs::write(&partial, vec![0xA5; 128 * 1024]).unwrap();
    let metadata = serde_json::json!({
        "url": url.clone(),
        "etag": ETAG,
        "last_modified": null,
        "total_bytes": total,
        "downloaded_bytes": 128 * 1024
    });
    std::fs::write(format!("{partial}.meta.json"), metadata.to_string()).unwrap();
    let engine = DownloadEngine::new(DownloadConfig {
        parallelism: 8,
        ..Default::default()
    })
    .unwrap();
    let (handle, receiver) = engine.start(url, &destination);
    wait_for_terminal(receiver).await.unwrap();
    assert_eq!(std::fs::metadata(&destination).unwrap().len(), total);
    assert!(verify_sha256(&destination, &expected_sha256(total)).unwrap());
    drop(handle);
}

#[tokio::test]
async fn cancel_parallel_download_cleans_partial_and_sidecar() {
    let total = 100 * 1024 * 1024;
    let url = spawn_server(ServerConfig {
        total,
        ignore_range: false,
        chunk_delay: Duration::from_millis(8),
        bytes_sent: None,
    })
    .await;
    let dir = tempfile::tempdir().unwrap();
    let destination = dir.path().join("cancel-large.bin");
    let engine = DownloadEngine::new(DownloadConfig {
        parallelism: 8,
        ..Default::default()
    })
    .unwrap();
    let (handle, mut receiver) = engine.start(url, &destination);
    tokio::time::timeout(Duration::from_secs(5), async {
        while let Some(event) = receiver.recv().await {
            if matches!(event, Ok(DownloadEvent::Progress { .. })) {
                break;
            }
        }
    })
    .await
    .unwrap();
    handle.cancel();
    let terminal = tokio::time::timeout(Duration::from_secs(10), async {
        while let Some(event) = receiver.recv().await {
            if matches!(event, Err(DownloadError::Cancelled)) {
                return true;
            }
            if matches!(event, Ok(DownloadEvent::Completed { .. })) {
                return false;
            }
        }
        false
    })
    .await
    .unwrap();
    assert!(terminal);
    assert_sidecars_removed(&destination);
    assert!(!destination.exists());
}

#[tokio::test]
async fn resume_16_segment_checkpoint_with_8_connections() {
    let total = 16 * 64 * 1024;
    let sent = Arc::new(AtomicU64::new(0));
    let url = spawn_server(ServerConfig {
        total,
        ignore_range: false,
        chunk_delay: Duration::ZERO,
        bytes_sent: Some(sent.clone()),
    })
    .await;
    let dir = tempfile::tempdir().unwrap();
    let destination = dir.path().join("checkpoint.bin");
    let partial = format!("{}.aurex-part", destination.display());
    let segment_size = total / 16;
    let percentages = [
        25_u64, 60, 80, 88, 90, 95, 99, 25, 60, 80, 88, 90, 95, 99, 25, 60,
    ];
    let mut segments = Vec::with_capacity(16);
    let mut seeded_bytes = 0_u64;
    let mut file = std::fs::File::create(&partial).unwrap();
    file.set_len(total).unwrap();
    use std::io::{Seek, SeekFrom, Write};
    for (index, percentage) in percentages.into_iter().enumerate() {
        let start = index as u64 * segment_size;
        let end = start + segment_size - 1;
        let written = segment_size * percentage / 100;
        let mut buffer = vec![0; written as usize];
        for (offset, byte) in buffer.iter_mut().enumerate() {
            *byte = pattern_byte(start + offset as u64);
        }
        file.seek(SeekFrom::Start(start)).unwrap();
        file.write_all(&buffer).unwrap();
        seeded_bytes += written;
        segments.push(serde_json::json!({
            "start": start,
            "end": end,
            "current": start + written
        }));
    }
    let metadata = serde_json::json!({
        "url": url,
        "etag": ETAG,
        "last_modified": null,
        "total_bytes": total,
        "downloaded_bytes": seeded_bytes,
        "segments": segments
    });
    std::fs::write(format!("{partial}.meta.json"), metadata.to_string()).unwrap();
    let engine = DownloadEngine::new(DownloadConfig {
        parallelism: 8,
        ..Default::default()
    })
    .unwrap();
    let (handle, receiver) = engine.start(url, &destination);
    wait_for_terminal(receiver).await.unwrap();
    assert_eq!(std::fs::metadata(&destination).unwrap().len(), total);
    assert!(verify_sha256(&destination, &expected_sha256(total)).unwrap());
    // Exact remaining bytes across all 16 segments + the 1-byte Range: bytes=0-0 probe.
    assert_eq!(sent.load(Ordering::Relaxed), total - seeded_bytes + 1);
    assert_sidecars_removed(&destination);
    drop(handle);
}

#[tokio::test]
#[ignore]
async fn large_1gb_parallel_download_matches_sha256() {
    let total = 1024 * 1024 * 1024;
    let url = spawn_server(ServerConfig {
        total,
        ignore_range: false,
        chunk_delay: Duration::ZERO,
        bytes_sent: None,
    })
    .await;
    let dir = tempfile::tempdir().unwrap();
    let destination = dir.path().join("one-gib.bin");
    let engine = DownloadEngine::new(DownloadConfig {
        parallelism: 8,
        ..Default::default()
    })
    .unwrap();
    let (handle, receiver) = engine.start(url, &destination);
    wait_for_terminal(receiver).await.unwrap();
    assert_eq!(std::fs::metadata(&destination).unwrap().len(), total);
    assert!(verify_sha256(&destination, &expected_sha256(total)).unwrap());
    drop(handle);
}
