use aurex::db::{Database, DownloadRecord};
use aurex::engine::{DownloadConfig, DownloadEngine, DownloadError, DownloadEvent};
use aurex::security::verify_sha256;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

const BUFFER_SIZE: usize = 64 * 1024;
const ETAG: &str = "\"crash-stress-v1\"";

fn pattern_byte(offset: u64) -> u8 {
    ((offset.wrapping_mul(31)) ^ (offset >> 8)) as u8
}

fn fill_pattern(buffer: &mut [u8], offset: u64) {
    for (index, byte) in buffer.iter_mut().enumerate() {
        *byte = pattern_byte(offset + index as u64);
    }
}

fn expected_sha256(total: u64) -> String {
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; BUFFER_SIZE];
    let mut offset = 0_u64;
    while offset < total {
        let count = (total - offset).min(BUFFER_SIZE as u64) as usize;
        fill_pattern(&mut buffer[..count], offset);
        hasher.update(&buffer[..count]);
        offset += count as u64;
    }
    hex::encode(hasher.finalize())
}

async fn spawn_server(total: u64) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((socket, _)) = listener.accept().await {
            tokio::spawn(async move { serve(socket, total).await });
        }
    });
    format!("http://{address}/payload.bin")
}

async fn serve(mut socket: tokio::net::TcpStream, total: u64) {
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
            .then(|| {
                value
                    .trim()
                    .strip_prefix("bytes=")
                    .and_then(|v| parse_range(v, total))
            })
            .flatten()
    });
    if let Some((start, requested_end)) = range
        && start < total
    {
        let end = requested_end.min(total - 1);
        let header = format!(
            "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {start}-{end}/{total}\r\nETag: {ETAG}\r\nConnection: close\r\n\r\n",
            end - start + 1
        );
        if socket.write_all(header.as_bytes()).await.is_ok() {
            stream_pattern(&mut socket, start, end + 1).await;
        }
    } else {
        let header = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {total}\r\nETag: {ETAG}\r\nConnection: close\r\n\r\n"
        );
        if socket.write_all(header.as_bytes()).await.is_ok() {
            stream_pattern(&mut socket, 0, total).await;
        }
    }
}

fn parse_range(value: &str, total: u64) -> Option<(u64, u64)> {
    let (start, end) = value.split_once('-')?;
    let start = start.parse().ok()?;
    let end = if end.is_empty() {
        total.checked_sub(1)?
    } else {
        end.parse().ok()?
    };
    Some((start, end))
}

async fn stream_pattern(socket: &mut tokio::net::TcpStream, mut offset: u64, end: u64) {
    let mut buffer = [0_u8; BUFFER_SIZE];
    while offset < end {
        let count = (end - offset).min(BUFFER_SIZE as u64) as usize;
        fill_pattern(&mut buffer[..count], offset);
        if socket.write_all(&buffer[..count]).await.is_err() {
            return;
        }
        offset += count as u64;
    }
}

async fn wait_for_terminal(
    mut receiver: tokio::sync::mpsc::Receiver<Result<DownloadEvent, DownloadError>>,
) -> Result<(), DownloadError> {
    while let Some(event) = receiver.recv().await {
        if matches!(event?, DownloadEvent::Completed { .. }) {
            return Ok(());
        }
    }
    Err(DownloadError::Cancelled)
}

fn partial_path(destination: &Path) -> PathBuf {
    PathBuf::from(format!("{}.aurex-part", destination.display()))
}

fn test_record(name: String, status: &str) -> DownloadRecord {
    DownloadRecord {
        id: None,
        name,
        url: "http://127.0.0.1/payload.bin".into(),
        category: "test".into(),
        destination: "unused".into(),
        total_bytes: Some(256 * 1024),
        downloaded_bytes: 0,
        status: status.into(),
        checksum_sha256: None,
        last_error: None,
        queue_id: 1,
        queue_position: 0,
        created_at: String::new(),
        updated_at: String::new(),
    }
}

#[tokio::test]
async fn crash_recovery_reuses_valid_partial_and_matches_sha256() {
    let total = 2 * 1024 * 1024;
    let prefix = 512 * 1024;
    let url = spawn_server(total).await;
    let dir = tempfile::tempdir().unwrap();
    let destination = dir.path().join("resumed.bin");
    let partial = partial_path(&destination);
    let mut prefix_bytes = vec![0_u8; prefix as usize];
    for (index, byte) in prefix_bytes.iter_mut().enumerate() {
        *byte = pattern_byte(index as u64);
    }
    std::fs::write(&partial, prefix_bytes).unwrap();
    std::fs::write(
        format!("{}.meta.json", partial.display()),
        serde_json::json!({
            "url": url,
            "etag": ETAG,
            "last_modified": null,
            "total_bytes": total,
            "downloaded_bytes": prefix
        })
        .to_string(),
    )
    .unwrap();

    let db = Database::open(dir.path().join("recovery.sqlite")).unwrap();
    let id = db
        .insert_download(&test_record("resumed.bin".into(), "Downloading"))
        .unwrap();
    assert_eq!(db.recover_interrupted_downloads().unwrap(), 1);
    assert_eq!(db.get_download(id).unwrap().unwrap().status, "Paused");

    let engine = DownloadEngine::new(DownloadConfig::default()).unwrap();
    let (handle, receiver) = engine.start(url, &destination);
    wait_for_terminal(receiver).await.unwrap();
    assert_eq!(std::fs::metadata(&destination).unwrap().len(), total);
    assert!(verify_sha256(&destination, &expected_sha256(total)).unwrap());
    drop(handle);
}

#[tokio::test]
async fn missing_metadata_sidecar_discards_partial_and_downloads_fresh() {
    let total = 2 * 1024 * 1024;
    let url = spawn_server(total).await;
    let dir = tempfile::tempdir().unwrap();
    let destination = dir.path().join("orphan.bin");
    std::fs::write(partial_path(&destination), vec![0xA5; 128 * 1024]).unwrap();
    let engine = DownloadEngine::new(DownloadConfig::default()).unwrap();
    let (handle, receiver) = engine.start(url, &destination);
    wait_for_terminal(receiver).await.unwrap();
    assert_eq!(std::fs::metadata(&destination).unwrap().len(), total);
    assert!(verify_sha256(&destination, &expected_sha256(total)).unwrap());
    drop(handle);
}

#[tokio::test]
async fn twenty_five_simultaneous_downloads_match_sha256() {
    let total = 256 * 1024;
    let url = spawn_server(total).await;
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
    for index in 0..25 {
        let destination = dir.path().join(format!("concurrent-{index}.bin"));
        let (handle, receiver) = engine.start(url.clone(), &destination);
        tasks.spawn(async move {
            let result = wait_for_terminal(receiver).await;
            (handle, destination, result)
        });
    }
    let mut completed = 0;
    while let Some(result) = tasks.join_next().await {
        let (_handle, destination, result) = result.unwrap();
        result.unwrap();
        assert_eq!(std::fs::metadata(&destination).unwrap().len(), total);
        assert!(verify_sha256(&destination, &expected).unwrap());
        completed += 1;
    }
    assert_eq!(completed, 25);
    assert_eq!(limit.load(Ordering::Relaxed), 0);
}

#[test]
fn fifty_queued_and_250_history_records_persist_in_sqlite() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.sqlite");
    {
        let db = Database::open(&path).unwrap();
        for index in 0..250 {
            db.insert_download(&test_record(format!("completed-{index}"), "Completed"))
                .unwrap();
        }
        for index in 0..50 {
            db.insert_download(&test_record(format!("queued-{index}"), "Queued"))
                .unwrap();
        }
    }
    let db = Database::open(&path).unwrap();
    assert_eq!(db.recover_interrupted_downloads().unwrap(), 0);
    let records = db.list_downloads().unwrap();
    assert_eq!(records.len(), 300);
    assert_eq!(
        records.iter().filter(|row| row.status == "Queued").count(),
        50
    );
    assert_eq!(
        records
            .iter()
            .filter(|row| row.status == "Completed")
            .count(),
        250
    );
}

#[tokio::test]
#[ignore]
async fn over_4gb_parallel_download_matches_sha256() {
    let total = 4_300_000_000;
    let url = spawn_server(total).await;
    let dir = tempfile::tempdir().unwrap();
    let destination = dir.path().join("over-four-gib.bin");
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
