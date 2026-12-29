use aurex::engine::{
    DownloadConfig, DownloadEngine, DownloadError, DownloadEvent,
    parse_content_disposition_filename, resolve_unique_destination,
};
use aurex::security::{
    commit_confined_partial, open_confined_file, verify_handle_confined, verify_sha256,
};
use sha2::{Digest, Sha256};
use std::sync::{
    Arc,
    atomic::{AtomicU64, AtomicUsize, Ordering},
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

#[test]
fn parses_content_disposition_filename_and_filename_star() {
    assert_eq!(
        parse_content_disposition_filename("attachment; filename=plain.zip"),
        Some("plain.zip".into())
    );
    assert_eq!(
        parse_content_disposition_filename("attachment; filename=\"folder\\secret file.zip\""),
        Some("secret file.zip".into())
    );
    assert_eq!(
        parse_content_disposition_filename(
            "attachment; filename=old.zip; filename*=UTF-8''new%20name.zip"
        ),
        Some("new name.zip".into())
    );
    assert_eq!(
        parse_content_disposition_filename("attachment; filename*=UTF-8''%FF"),
        None
    );
}

async fn serve_scripted<F>(mut handler: F) -> String
where
    F: FnMut(String) -> (String, Vec<u8>) + Send + 'static,
{
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let mut buf = [0; 4096];
            let n = socket.read(&mut buf).await.unwrap_or(0);
            let request = String::from_utf8_lossy(&buf[..n]).into_owned();
            let (head, body) = handler(request);
            let _ = socket.write_all(head.as_bytes()).await;
            let _ = socket.write_all(&body).await;
        }
    });
    format!("http://{addr}/file")
}

#[tokio::test]
async fn range_416_falls_back_to_plain_get_and_matches_sha256() {
    let payload = b"google drive payload".to_vec();
    let expected = hex::encode(Sha256::digest(&payload));
    let data = payload.clone();
    let url = serve_scripted(move |request| {
        if request.to_ascii_lowercase().contains("range: bytes=0-0") {
            ("HTTP/1.1 416 Range Not Satisfiable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into(), vec![])
        } else {
            (format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", data.len()), data.clone())
        }
    }).await;
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("drive.bin");
    let events = collect(
        DownloadEngine::new(DownloadConfig::default()).unwrap(),
        url,
        &dest,
    )
    .await;
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Ok(DownloadEvent::Completed { .. })))
    );
    assert!(verify_sha256(&dest, &expected).unwrap());
}

#[tokio::test]
async fn single_use_200_ok_probe_is_reused_without_second_get() {
    let payload = b"single use response".to_vec();
    let expected = hex::encode(Sha256::digest(&payload));
    let data = payload.clone();
    let count = Arc::new(AtomicU64::new(0));
    let c = count.clone();
    let url = serve_scripted(move |_| {
        if c.fetch_add(1, Ordering::SeqCst) == 0 {
            (
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    data.len()
                ),
                data.clone(),
            )
        } else {
            (
                "HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into(),
                vec![],
            )
        }
    })
    .await;
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("one-shot.bin");
    let events = collect(
        DownloadEngine::new(DownloadConfig::default()).unwrap(),
        url,
        &dest,
    )
    .await;
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Ok(DownloadEvent::Completed { .. })))
    );
    assert_eq!(count.load(Ordering::SeqCst), 1);
    assert!(verify_sha256(&dest, &expected).unwrap());
}

#[tokio::test]
async fn html_response_is_rejected() {
    let url = serve_scripted(|_| ("HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: 18\r\nConnection: close\r\n\r\n".into(), b"<html>login</html>".to_vec())).await;
    let dir = tempfile::tempdir().unwrap();
    let events = collect(
        DownloadEngine::new(DownloadConfig::default()).unwrap(),
        url,
        &dir.path().join("download"),
    )
    .await;
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Err(DownloadError::HtmlResponse)))
    );
}

#[tokio::test]
async fn preflight_rejects_403_and_html_and_accepts_downloadable_file() {
    use aurex::service::AppService;
    use aurex::{db::Database, service::BrowserPreflight};
    let url = serve_scripted(|request| {
        let path = request.lines().next().unwrap_or("");
        if path.contains("/forbidden") { ("HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into(), vec![]) }
        else if path.contains("/html") { ("HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: 5\r\nConnection: close\r\n\r\n".into(), b"<html".to_vec()) }
        else { ("HTTP/1.1 200 OK\r\nContent-Type: application/zip\r\nContent-Disposition: attachment; filename=\"real.zip\"\r\nContent-Length: 12\r\nConnection: close\r\n\r\n".into(), vec![]) }
    }).await;
    let service =
        AppService::new(Database::in_memory().unwrap(), DownloadConfig::default()).unwrap();
    let base = url.trim_end_matches("/file");
    assert!(
        service
            .preflight_browser_download(
                &format!("{base}/forbidden"),
                None,
                None,
                Some("download.bin")
            )
            .await
            .unwrap_err()
            .contains("browser_fallback_required")
    );
    assert!(
        service
            .preflight_browser_download(&format!("{base}/html"), None, None, Some("download.bin"))
            .await
            .unwrap_err()
            .contains("HTML")
    );
    let result: BrowserPreflight = service
        .preflight_browser_download(&format!("{base}/file"), None, None, Some("download.bin"))
        .await
        .unwrap();
    assert_eq!(result.filename.as_deref(), Some("real.zip"));
    assert_eq!(result.total_bytes, Some(12));
}

#[tokio::test]
async fn auto_capture_preflight_single_use_url_uses_exactly_one_http_request() {
    use aurex::{db::Database, service::AppService};
    let payload = b"single use browser body".to_vec();
    let expected = hex::encode(Sha256::digest(&payload));
    let data = payload.clone();
    let count = Arc::new(AtomicU64::new(0));
    let c = count.clone();
    let url = serve_scripted(move |_| {
        if c.fetch_add(1, Ordering::SeqCst) == 0 {
            (
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    data.len()
                ),
                data.clone(),
            )
        } else {
            (
                "HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into(),
                vec![],
            )
        }
    })
    .await;
    let dir = tempfile::tempdir().unwrap();
    let service =
        AppService::new(Database::in_memory().unwrap(), DownloadConfig::default()).unwrap();
    let pf = service
        .preflight_browser_download(&url, None, None, Some("single.bin"))
        .await
        .unwrap();
    let id = service
        .start_from_browser_preflight(
            url,
            dir.path().to_path_buf(),
            "single.bin".into(),
            String::new(),
            1,
            None,
            None,
            None,
            pf,
        )
        .await
        .unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            if service
                .database()
                .get_download(id)
                .unwrap()
                .is_some_and(|d| d.status == "Completed")
            {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(count.load(Ordering::SeqCst), 1);
    assert!(verify_sha256(dir.path().join("single.bin"), &expected).unwrap());
}

#[tokio::test]
async fn cross_origin_redirect_strips_cookie_header() {
    let listener_b = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr_b = listener_b.local_addr().unwrap();
    let (tx, rx) = tokio::sync::oneshot::channel();
    tokio::spawn(async move {
        let (mut socket, _) = listener_b.accept().await.unwrap();
        let mut buf = [0; 2048];
        let n = socket.read(&mut buf).await.unwrap();
        let req = String::from_utf8_lossy(&buf[..n]).to_ascii_lowercase();
        let _ = tx.send(req.contains("cookie:"));
        let _ = socket
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
            .await;
    });
    let url = serve_scripted(move |_| (format!("HTTP/1.1 302 Found\r\nLocation: http://{addr_b}/file\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"), vec![])).await;
    let dir = tempfile::tempdir().unwrap();
    let events = collect(
        DownloadEngine::new(DownloadConfig {
            parallelism: 1,
            cookie: Some("secret=1".into()),
            ..Default::default()
        })
        .unwrap(),
        url,
        &dir.path().join("redirect.bin"),
    )
    .await;
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Ok(DownloadEvent::Completed { .. })))
    );
    assert!(!rx.await.unwrap());
}

#[tokio::test]
async fn http_416_on_existing_partial_preserves_stale_partial_without_corruption() {
    let payload = b"replacement payload".to_vec();
    let expected = hex::encode(Sha256::digest(&payload));
    let data = payload.clone();
    let url = serve_scripted(move |request| if request.to_ascii_lowercase().contains("range:") {
        ("HTTP/1.1 416 Range Not Satisfiable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into(), vec![])
    } else { (format!("HTTP/1.1 200 OK\r\nETag: \"stable\"\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", data.len()), data.clone()) }).await;
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("preserve.bin");
    let part = std::path::PathBuf::from(format!("{}.aurex-part", dest.display()));
    std::fs::write(&part, b"sentinel old partial").unwrap();
    std::fs::write(format!("{}.meta.json", part.display()), serde_json::json!({"url":url,"etag":"\"stable\"","last_modified":null,"total_bytes":payload.len(),"downloaded_bytes":8}).to_string()).unwrap();
    let events = collect(
        DownloadEngine::new(DownloadConfig {
            parallelism: 1,
            ..Default::default()
        })
        .unwrap(),
        url,
        &dest,
    )
    .await;
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Ok(DownloadEvent::Completed { .. })))
    );
    assert!(verify_sha256(&dest, &expected).unwrap());
    let stale = std::fs::read_dir(dir.path())
        .unwrap()
        .filter_map(Result::ok)
        .find(|e| e.file_name().to_string_lossy().contains(".stale-"))
        .unwrap();
    assert_eq!(
        std::fs::read(stale.path()).unwrap(),
        b"sentinel old partial"
    );
}

#[tokio::test]
async fn empty_zero_byte_file_completes_after_416_fallback() {
    let url = serve_scripted(|request| if request.to_ascii_lowercase().contains("range: bytes=0-0") {
        ("HTTP/1.1 416 Range Not Satisfiable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into(), vec![])
    } else { ("HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into(), vec![]) }).await;
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("empty.bin");
    let events = collect(
        DownloadEngine::new(DownloadConfig::default()).unwrap(),
        url,
        &dest,
    )
    .await;
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Ok(DownloadEvent::Completed { total_bytes: 0, .. })))
    );
    assert_eq!(std::fs::metadata(dest).unwrap().len(), 0);
}

#[test]
fn unique_destination_numbers_existing_files() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().join("file.bin");
    std::fs::write(&base, b"x").unwrap();
    assert_eq!(
        resolve_unique_destination(&base),
        dir.path().join("file (1).bin")
    );
    std::fs::write(dir.path().join("file (1).bin"), b"x").unwrap();
    assert_eq!(
        resolve_unique_destination(&base),
        dir.path().join("file (2).bin")
    );
}

#[test]
fn confined_partial_commit_keeps_existing_destination() {
    let dir = tempfile::tempdir().unwrap();
    let (mut part, _) = open_confined_file(dir.path(), "payload.aurex-part", true, false).unwrap();
    use std::io::Write;
    part.write_all(b"download").unwrap();
    assert!(verify_handle_confined(&part, dir.path()).is_ok());
    drop(part);
    let destination = dir.path().join("payload.bin");
    std::fs::write(&destination, b"original").unwrap();
    let committed =
        commit_confined_partial(&dir.path().join("payload.aurex-part"), &destination).unwrap();
    assert_eq!(std::fs::read(&destination).unwrap(), b"original");
    assert_eq!(std::fs::read(committed).unwrap(), b"download");
}

#[cfg(windows)]
#[test]
fn engine_security_rejects_junction_parent() {
    let dir = tempfile::tempdir().unwrap();
    let outside = dir.path().join("outside");
    let root = dir.path().join("root");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::create_dir_all(&root).unwrap();
    let junction = root.join("linked");
    let status = std::process::Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(&junction)
        .arg(&outside)
        .status()
        .unwrap();
    assert!(status.success());
    assert!(open_confined_file(&junction, "file.bin", true, false).is_err());
}

#[tokio::test]
async fn too_many_requests_retry_after_zero_succeeds() {
    let payload = b"retry after works".to_vec();
    let expected = hex::encode(Sha256::digest(&payload));
    let data = payload.clone();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let mut first = true;
        while let Ok((mut s, _)) = listener.accept().await {
            let mut b = [0; 1024];
            let _ = s.read(&mut b).await;
            if first {
                first = false;
                let _=s.write_all(b"HTTP/1.1 429 Too Many Requests\r\nRetry-After: 0\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
            } else {
                let h = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    data.len()
                );
                let _ = s.write_all(h.as_bytes()).await;
                let _ = s.write_all(&data).await;
            }
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("retry.bin");
    let events = collect(
        DownloadEngine::new(DownloadConfig::default()).unwrap(),
        format!("http://{addr}/"),
        &dest,
    )
    .await;
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Ok(DownloadEvent::Completed { .. })))
    );
    assert!(verify_sha256(&dest, &expected).unwrap());
}

#[tokio::test]
async fn shared_global_speed_limit_is_read_during_transfer() {
    let payload = vec![7; 64 * 1024];
    let url = spawn_test_server(payload, false).await;
    // Start throttled at 16 KiB/s (~4s if limit were cached once at startup).
    let limit = Arc::new(AtomicU64::new(16 * 1024));
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("dynamic.bin");
    let engine = DownloadEngine::new(DownloadConfig {
        parallelism: 1,
        global_speed_limit: Some(limit.clone()),
        ..Default::default()
    })
    .unwrap();
    let started = std::time::Instant::now();
    let (_h, mut rx) = engine.start(url, &dest);
    tokio::time::sleep(std::time::Duration::from_millis(250)).await;
    // Lift the limit mid-transfer; if the AtomicU64 is read dynamically it finishes quickly.
    limit.store(0, Ordering::Relaxed);
    while let Some(e) = rx.recv().await {
        if matches!(e.unwrap(), DownloadEvent::Completed { .. }) {
            break;
        }
    }
    let elapsed = started.elapsed();
    assert!(elapsed >= std::time::Duration::from_millis(200));
    assert!(elapsed < std::time::Duration::from_millis(2500));
}

#[tokio::test]
async fn persistent_partial_with_changed_etag_is_discarded_and_restarted() {
    let payload = b"fresh remote bytes".to_vec();
    let expected = hex::encode(Sha256::digest(&payload));
    let total_len = payload.len();
    let data = payload.clone();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((mut s, _)) = listener.accept().await {
            let mut b = [0; 2048];
            let n = s.read(&mut b).await.unwrap_or(0);
            let req = String::from_utf8_lossy(&b[..n]);
            let range = req
                .lines()
                .find(|l| l.to_ascii_lowercase().starts_with("range:"))
                .and_then(|l| l.split_once(':'))
                .map(|x| x.1.trim());
            if let Some(r) = range.and_then(|x| x.strip_prefix("bytes=")) {
                if r == "0-0" {
                    let h = format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: 1\r\nContent-Range: bytes 0-0/{}\r\nETag: \"new\"\r\nConnection: close\r\n\r\n",
                        data.len()
                    );
                    let _ = s.write_all(h.as_bytes()).await;
                    let _ = s.write_all(&data[..1]).await;
                } else {
                    let start = r.split('-').next().unwrap().parse::<usize>().unwrap_or(0);
                    let slice = &data[start..];
                    let h = format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/{}\r\nETag: \"new\"\r\nConnection: close\r\n\r\n",
                        slice.len(),
                        start,
                        data.len() - 1,
                        data.len()
                    );
                    let _ = s.write_all(h.as_bytes()).await;
                    let _ = s.write_all(slice).await;
                }
            } else {
                let h = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nETag: \"new\"\r\nConnection: close\r\n\r\n",
                    data.len()
                );
                let _ = s.write_all(h.as_bytes()).await;
                let _ = s.write_all(&data).await;
            }
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("persist.bin");
    let part = std::path::PathBuf::from(format!("{}.aurex-part", dest.display()));
    std::fs::write(&part, b"old data").unwrap();
    let meta = serde_json::json!({"url":format!("http://{addr}/"),"etag":"\"old\"","last_modified":null,"total_bytes":total_len,"downloaded_bytes":8});
    std::fs::write(format!("{}.meta.json", part.display()), meta.to_string()).unwrap();
    let events = collect(
        DownloadEngine::new(DownloadConfig {
            parallelism: 1,
            ..Default::default()
        })
        .unwrap(),
        format!("http://{addr}/"),
        &dest,
    )
    .await;
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Ok(DownloadEvent::Completed { .. })))
    );
    assert!(verify_sha256(&dest, &expected).unwrap());
    assert!(!std::path::PathBuf::from(format!("{}.meta.json", part.display())).exists());
}

async fn spawn_test_server(payload: Vec<u8>, support_range: bool) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                break;
            };
            let data = payload.clone();
            tokio::spawn(async move {
                let mut buf = [0_u8; 4096];
                let Ok(n) = socket.read(&mut buf).await else {
                    return;
                };
                if n == 0 {
                    return;
                }
                let req = String::from_utf8_lossy(&buf[..n]);
                let range_line = req
                    .lines()
                    .find(|l| l.to_ascii_lowercase().starts_with("range:"))
                    .and_then(|l| l.split(':').nth(1))
                    .map(str::trim);

                if support_range
                    && let Some(range) = range_line.and_then(|r| r.strip_prefix("bytes="))
                    && let Some((s, e)) = range.split_once('-')
                    && let (Ok(start), Ok(end)) = (s.parse::<usize>(), e.parse::<usize>())
                {
                    let end = end.min(data.len().saturating_sub(1));
                    let slice = &data[start..=end];
                    let header = format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/{}\r\nConnection: close\r\n\r\n",
                        slice.len(),
                        start,
                        end,
                        data.len()
                    );
                    let _ = socket.write_all(header.as_bytes()).await;
                    let _ = socket.write_all(slice).await;
                    return;
                }

                let header = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    data.len()
                );
                let _ = socket.write_all(header.as_bytes()).await;
                let _ = socket.write_all(&data).await;
            });
        }
    });

    format!("http://{addr}/payload.bin")
}

#[tokio::test]
async fn parallel_range_download_matches_sha256() {
    let payload: Vec<u8> = (0..(128 * 1024)).map(|i| (i % 251) as u8).collect();
    let expected = hex::encode(Sha256::digest(&payload));
    let url = spawn_test_server(payload, true).await;

    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("parallel.bin");
    let engine = DownloadEngine::new(DownloadConfig {
        parallelism: 4,
        ..Default::default()
    })
    .unwrap();

    let (_handle, mut rx) = engine.start(url, &dest);
    let mut completed = false;
    let mut saw_parallel_flag = false;
    while let Some(evt) = rx.recv().await {
        match evt.unwrap() {
            DownloadEvent::Started { parallel, .. } => saw_parallel_flag = parallel,
            DownloadEvent::Completed { .. } => {
                completed = true;
                break;
            }
            _ => {}
        }
    }
    assert!(completed);
    assert!(saw_parallel_flag);
    assert!(verify_sha256(&dest, &expected).unwrap());
}

#[tokio::test]
async fn non_range_server_falls_back_to_single_stream() {
    let payload: Vec<u8> = (0..(64 * 1024)).map(|i| ((i * 7) % 253) as u8).collect();
    let expected = hex::encode(Sha256::digest(&payload));
    let url = spawn_test_server(payload, false).await;

    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("stream.bin");
    let engine = DownloadEngine::new(DownloadConfig::default()).unwrap();

    let (_handle, mut rx) = engine.start(url, &dest);
    let mut saw_parallel = true;
    let mut completed = false;
    while let Some(evt) = rx.recv().await {
        match evt.unwrap() {
            DownloadEvent::Started { parallel, .. } => saw_parallel = parallel,
            DownloadEvent::Completed { .. } => {
                completed = true;
                break;
            }
            _ => {}
        }
    }
    assert!(!saw_parallel);
    assert!(completed);
    assert!(verify_sha256(&dest, &expected).unwrap());
}

#[tokio::test]
async fn rejects_unsupported_url_scheme() {
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("bad.bin");
    let engine = DownloadEngine::new(DownloadConfig::default()).unwrap();
    let (_handle, mut rx) = engine.start("file:///etc/passwd", &dest);
    let first = rx.recv().await.unwrap();
    assert!(matches!(first, Err(DownloadError::Url(_))));
}

#[tokio::test]
async fn speed_limit_caps_single_stream_rate() {
    let payload = vec![42; 24 * 1024];
    let url = spawn_test_server(payload, false).await;
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("limited.bin");
    let engine = DownloadEngine::new(DownloadConfig {
        speed_limit: Some(24 * 1024),
        ..Default::default()
    })
    .unwrap();

    let started = std::time::Instant::now();
    let (_handle, mut rx) = engine.start(url, &dest);
    while let Some(event) = rx.recv().await {
        if matches!(event.unwrap(), DownloadEvent::Completed { .. }) {
            break;
        }
    }
    assert!(started.elapsed() >= std::time::Duration::from_millis(800));
}

async fn collect(
    engine: DownloadEngine,
    url: String,
    dest: &std::path::Path,
) -> Vec<Result<DownloadEvent, DownloadError>> {
    let (_handle, mut rx) = engine.start(url, dest);
    let mut events = Vec::new();
    while let Some(event) = rx.recv().await {
        let done = matches!(event, Ok(DownloadEvent::Completed { .. }) | Err(_));
        events.push(event);
        if done {
            break;
        }
    }
    events
}

#[tokio::test]
async fn redirect_302_downloads_target_and_matches_sha256() {
    let payload = b"redirected payload";
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let data = payload.to_vec();
    tokio::spawn(async move {
        for _ in 0..4 {
            if let Ok((mut socket, _)) = listener.accept().await {
                let mut buf = [0_u8; 1024];
                let n = socket.read(&mut buf).await.unwrap_or(0);
                let request = String::from_utf8_lossy(&buf[..n]);
                let response = if request.contains("/start ") {
                    format!(
                        "HTTP/1.1 302 Found\r\nLocation: http://{addr}/target\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    )
                } else {
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        data.len()
                    )
                };
                let _ = socket.write_all(response.as_bytes()).await;
                if request.contains("/target ") {
                    let _ = socket.write_all(&data).await;
                }
            }
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("redirect.bin");
    let events = collect(
        DownloadEngine::new(DownloadConfig::default()).unwrap(),
        format!("http://{addr}/start"),
        &dest,
    )
    .await;
    assert!(
        events
            .iter()
            .any(|event| matches!(event, Ok(DownloadEvent::Completed { .. })))
    );
    assert!(verify_sha256(&dest, &hex::encode(Sha256::digest(payload))).unwrap());
}

#[tokio::test]
async fn flaky_503_retries_and_succeeds() {
    let payload = b"retry payload".to_vec();
    let data = payload.clone();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let mut count = 0;
        while let Ok((mut socket, _)) = listener.accept().await {
            count += 1;
            let mut buf = [0; 1024];
            let _ = socket.read(&mut buf).await;
            if count == 1 {
                let _ = socket.write_all(b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
            } else {
                let header = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    data.len()
                );
                let _ = socket.write_all(header.as_bytes()).await;
                let _ = socket.write_all(&data).await;
                break;
            }
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("flaky.bin");
    let events = collect(
        DownloadEngine::new(DownloadConfig {
            parallelism: 1,
            ..Default::default()
        })
        .unwrap(),
        format!("http://{addr}/"),
        &dest,
    )
    .await;
    assert!(
        events
            .iter()
            .any(|event| matches!(event, Ok(DownloadEvent::Completed { .. })))
    );
    assert!(verify_sha256(&dest, &hex::encode(Sha256::digest(payload))).unwrap());
}

#[tokio::test]
async fn too_many_requests_without_retry_after_backs_off_and_succeeds() {
    let payload = b"429 retry payload".to_vec();
    let expected = hex::encode(Sha256::digest(&payload));
    let data = payload.clone();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let mut count = 0;
        while let Ok((mut socket, _)) = listener.accept().await {
            count += 1;
            let mut buf = [0; 1024];
            let _ = socket.read(&mut buf).await;
            if count == 1 {
                let _ = socket.write_all(b"HTTP/1.1 429 Too Many Requests\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
            } else {
                let header = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    data.len()
                );
                let _ = socket.write_all(header.as_bytes()).await;
                let _ = socket.write_all(&data).await;
                break;
            }
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("429-retry.bin");
    let started = std::time::Instant::now();
    let events = collect(
        DownloadEngine::new(DownloadConfig {
            parallelism: 1,
            ..Default::default()
        })
        .unwrap(),
        format!("http://{addr}/"),
        &dest,
    )
    .await;
    assert!(started.elapsed() >= std::time::Duration::from_millis(900));
    assert!(
        events
            .iter()
            .any(|event| matches!(event, Ok(DownloadEvent::Completed { .. })))
    );
    assert!(verify_sha256(&dest, &expected).unwrap());
}

#[tokio::test]
async fn parallel_429_falls_back_to_single_connection_and_succeeds() {
    let payload = vec![37_u8; 9 * 1024 * 1024];
    let expected = hex::encode(Sha256::digest(&payload));
    let data = Arc::new(payload);
    let active = Arc::new(AtomicUsize::new(0));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server_data = data.clone();
    let server_active = active.clone();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let data = server_data.clone();
            let active = server_active.clone();
            tokio::spawn(async move {
                let mut buf = [0_u8; 4096];
                let n = socket.read(&mut buf).await.unwrap_or(0);
                let request = String::from_utf8_lossy(&buf[..n]);
                let range = request
                    .lines()
                    .find_map(|line| {
                        line.strip_prefix("Range: ")
                            .or_else(|| line.strip_prefix("range: "))
                    })
                    .unwrap_or("")
                    .trim();
                let Some(range) = range.strip_prefix("bytes=") else {
                    let _ = socket.write_all(b"HTTP/1.1 416 Range Not Satisfiable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
                    return;
                };
                let (start, end) = range.split_once('-').unwrap();
                let start: usize = start.parse().unwrap();
                let end = end.parse::<usize>().unwrap().min(data.len() - 1);
                let probe = start == 0 && end == 0;
                let concurrent = if probe {
                    false
                } else {
                    active.fetch_add(1, Ordering::SeqCst);
                    tokio::time::sleep(std::time::Duration::from_millis(25)).await;
                    active.load(Ordering::SeqCst) > 1
                };
                if concurrent {
                    let _ = socket.write_all(b"HTTP/1.1 429 Too Many Requests\r\nRetry-After: 0\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
                } else {
                    let body = &data[start..=end];
                    let header = format!(
                        "HTTP/1.1 206 Partial Content\r\nAccept-Ranges: bytes\r\nContent-Range: bytes {start}-{end}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        data.len(),
                        body.len()
                    );
                    let _ = socket.write_all(header.as_bytes()).await;
                    let _ = socket.write_all(body).await;
                }
                if !probe {
                    active.fetch_sub(1, Ordering::SeqCst);
                }
            });
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("parallel-429.bin");
    let events = collect(
        DownloadEngine::new(DownloadConfig {
            parallelism: 8,
            max_retries: 1,
            ..Default::default()
        })
        .unwrap(),
        format!("http://{addr}/"),
        &dest,
    )
    .await;
    assert!(
        events
            .iter()
            .any(|event| matches!(event, Ok(DownloadEvent::Completed { .. })))
    );
    assert!(verify_sha256(&dest, &expected).unwrap());
}

#[tokio::test]
async fn changed_etag_rejects_range_mismatch() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let mut buf = [0; 1024];
            let n = socket.read(&mut buf).await.unwrap_or(0);
            let request = String::from_utf8_lossy(&buf[..n]);
            let range = request
                .lines()
                .find(|line| line.to_ascii_lowercase().starts_with("range:"));
            let response = if range.is_some() {
                "HTTP/1.1 206 Partial Content\r\nContent-Length: 1\r\nContent-Range: bytes 0-0/2\r\nETag: \"changed\"\r\nConnection: close\r\n\r\nx"
            } else {
                "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nETag: \"stable\"\r\nConnection: close\r\n\r\nxy"
            };
            let _ = socket.write_all(response.as_bytes()).await;
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("etag.bin");
    let events = collect(
        DownloadEngine::new(DownloadConfig {
            parallelism: 2,
            ..Default::default()
        })
        .unwrap(),
        format!("http://{addr}/"),
        &dest,
    )
    .await;
    assert!(
        events
            .iter()
            .any(|event| matches!(event, Err(DownloadError::InvalidRange)))
    );
}

#[tokio::test]
async fn pause_and_resume_completes_with_matching_sha256() {
    let payload = vec![11_u8; 512 * 1024];
    let expected = hex::encode(Sha256::digest(&payload));
    let url = spawn_test_server(payload, false).await;
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("resume.bin");
    let engine = DownloadEngine::new(DownloadConfig {
        speed_limit: Some(256 * 1024),
        ..Default::default()
    })
    .unwrap();
    let (handle, mut rx) = engine.start(url, &dest);
    handle.pause();
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    handle.resume();
    let mut completed = false;
    while let Some(event) = rx.recv().await {
        if matches!(event.unwrap(), DownloadEvent::Completed { .. }) {
            completed = true;
            break;
        }
    }
    assert!(completed);
    assert!(verify_sha256(&dest, &expected).unwrap());
}

#[tokio::test]
async fn cancel_removes_partial_file() {
    let payload = vec![3_u8; 2 * 1024 * 1024];
    let url = spawn_test_server(payload, false).await;
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("cancel.bin");
    let (handle, mut rx) = DownloadEngine::new(DownloadConfig::default())
        .unwrap()
        .start(url, &dest);
    handle.cancel();
    while let Some(event) = rx.recv().await {
        if matches!(event, Err(DownloadError::Cancelled)) {
            break;
        }
    }
    assert!(!dest.exists());
    assert!(!std::path::PathBuf::from(format!("{}.aurex-part", dest.display())).exists());
}

#[tokio::test]
async fn unknown_content_length_stream_succeeds() {
    let payload = b"close delimited".to_vec();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let response_body = payload.clone();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let body = response_body.clone();
            tokio::spawn(async move {
                let mut buf = [0_u8; 4096];
                let _ = socket.read(&mut buf).await;
                let _ = socket
                    .write_all(b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n")
                    .await;
                let _ = socket.write_all(&body).await;
            });
        }
    });
    let url = format!("http://{addr}/unknown.bin");
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("unknown.bin");
    let events = collect(
        DownloadEngine::new(DownloadConfig::default()).unwrap(),
        url,
        &dest,
    )
    .await;
    assert!(
        events
            .iter()
            .any(|event| matches!(event, Ok(DownloadEvent::Completed { .. })))
    );
    assert!(verify_sha256(&dest, &hex::encode(Sha256::digest(&payload))).unwrap());
}

#[tokio::test]
async fn rejects_range_response_with_wrong_total() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let mut request = [0; 1024];
            let _ = socket.read(&mut request).await;
            let text = String::from_utf8_lossy(&request);
            let response = if text.to_ascii_lowercase().contains("range: bytes=0-0") {
                "HTTP/1.1 206 Partial Content\r\nContent-Length: 1\r\nContent-Range: bytes 0-0/4\r\nConnection: close\r\n\r\na"
            } else {
                "HTTP/1.1 206 Partial Content\r\nContent-Length: 4\r\nContent-Range: bytes 0-3/5\r\nConnection: close\r\n\r\nabcd"
            };
            let _ = socket.write_all(response.as_bytes()).await;
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("bad-range.bin");
    let events = collect(
        DownloadEngine::new(DownloadConfig {
            parallelism: 4,
            ..Default::default()
        })
        .unwrap(),
        format!("http://{addr}/"),
        &dest,
    )
    .await;
    assert!(
        events
            .iter()
            .any(|event| matches!(event, Err(DownloadError::InvalidRange)))
    );
}

#[tokio::test]
async fn validator_free_partial_is_preserved_and_not_reused() {
    let payload = b"new bytes".to_vec();
    let expected = hex::encode(Sha256::digest(&payload));
    let url = spawn_test_server(payload, true).await;
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("fresh.bin");
    let part = std::path::PathBuf::from(format!("{}.aurex-part", dest.display()));
    std::fs::write(&part, b"OLD BYTES").unwrap();
    std::fs::write(format!("{}.meta.json", part.display()), serde_json::json!({"url":url,"etag":null,"last_modified":null,"total_bytes":9,"downloaded_bytes":9}).to_string()).unwrap();
    let events = collect(
        DownloadEngine::new(DownloadConfig {
            parallelism: 1,
            ..Default::default()
        })
        .unwrap(),
        url,
        &dest,
    )
    .await;
    assert!(
        events
            .iter()
            .any(|event| matches!(event, Ok(DownloadEvent::Completed { .. })))
    );
    assert!(verify_sha256(&dest, &expected).unwrap());
    assert!(std::fs::read_dir(dir.path()).unwrap().any(|entry| {
        entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .contains(".stale-")
    }));
}

#[tokio::test]
async fn collision_at_commit_preserves_existing_destination() {
    let payload = vec![4_u8; 128 * 1024];
    let url = spawn_test_server(payload.clone(), false).await;
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("collision.bin");
    let (handle, mut rx) = DownloadEngine::new(DownloadConfig {
        parallelism: 1,
        ..Default::default()
    })
    .unwrap()
    .start(url, &dest);
    let mut inserted = false;
    let mut completed = None;
    while let Some(event) = rx.recv().await {
        match event.unwrap() {
            DownloadEvent::Started { .. } if !inserted => {
                std::fs::write(&dest, b"keep me").unwrap();
                inserted = true;
            }
            DownloadEvent::Completed { path, .. } => {
                completed = Some(path);
                break;
            }
            _ => {}
        }
    }
    assert_eq!(std::fs::read(&dest).unwrap(), b"keep me");
    let alternate = completed.unwrap();
    assert_ne!(alternate, dest);
    assert!(verify_sha256(alternate, &hex::encode(Sha256::digest(&payload))).unwrap());
    drop(handle);
}

#[tokio::test]
async fn oversized_retry_after_can_be_cancelled() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (requested_tx, mut requested_rx) = tokio::sync::oneshot::channel();
    tokio::spawn(async move {
        let Ok((mut socket, _)) = listener.accept().await else {
            return;
        };
        let mut req = [0; 1024];
        let _ = socket.read(&mut req).await;
        let _ = requested_tx.send(());
        let _ = socket.write_all(b"HTTP/1.1 429 Too Many Requests\r\nRetry-After: 999999999\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
    });
    let dir = tempfile::tempdir().unwrap();
    let (handle, mut rx) = DownloadEngine::new(DownloadConfig::default())
        .unwrap()
        .start(
            format!("http://{addr}/"),
            dir.path().join("cancel-retry.bin"),
        );
    let _ = tokio::time::timeout(std::time::Duration::from_secs(2), &mut requested_rx)
        .await
        .unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    handle.cancel();
    let cancelled = tokio::time::timeout(std::time::Duration::from_secs(2), async {
        while let Some(event) = rx.recv().await {
            if matches!(event, Err(DownloadError::Cancelled)) {
                return true;
            }
        }
        false
    })
    .await
    .unwrap();
    assert!(cancelled);
}

#[tokio::test]
async fn preflight_body_stream_exceeding_header_timeout_completes_with_sha256() {
    use aurex::db::Database;
    use aurex::service::{AppService, ServiceEvent};

    // Streams chunked response with NO Content-Length over ~4.4 seconds (exceeding
    // preflight's 4-second header timeout) and ignores Range headers — matching codeload.github.com.
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let chunks: Vec<&[u8]> = vec![b"chunk-1-", b"chunk-2-", b"chunk-3-", b"chunk-4-end"];
    let mut expected_bytes = Vec::new();
    for c in &chunks {
        expected_bytes.extend_from_slice(c);
    }
    let expected_sha = hex::encode(Sha256::digest(&expected_bytes));
    tokio::spawn(async move {
        if let Ok((mut socket, _)) = listener.accept().await {
            let mut buf = [0u8; 2048];
            let _ = socket.read(&mut buf).await;
            let _ = socket
                .write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Type: application/zip\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n",
                )
                .await;
            for (i, c) in [
                b"chunk-1-" as &[u8],
                b"chunk-2-",
                b"chunk-3-",
                b"chunk-4-end",
            ]
            .into_iter()
            .enumerate()
            {
                if i > 0 {
                    tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
                }
                let frame = format!("{:x}\r\n", c.len());
                let _ = socket.write_all(frame.as_bytes()).await;
                let _ = socket.write_all(c).await;
                let _ = socket.write_all(b"\r\n").await;
            }
            let _ = socket.write_all(b"0\r\n\r\n").await;
        }
    });

    let dir = tempfile::tempdir().unwrap();
    let service =
        AppService::new(Database::in_memory().unwrap(), DownloadConfig::default()).unwrap();
    let mut events = service.take_events().unwrap();
    let url = format!("http://{addr}/repo-main.zip");
    let pf = service
        .preflight_browser_download(&url, None, None, Some("repo-main.zip"))
        .await
        .unwrap();
    assert!(pf.total_bytes.is_none());
    let id = service
        .start_from_browser_preflight(
            url,
            dir.path().to_path_buf(),
            "repo-main.zip".into(),
            "Archives".into(),
            8,
            None,
            None,
            None,
            pf,
        )
        .await
        .unwrap();

    let mut completed = false;
    while let Some(ev) = events.recv().await {
        match ev {
            ServiceEvent::Completed { id: cid, .. } if cid == id => {
                completed = true;
                break;
            }
            ServiceEvent::Failed { id: fid, error } if fid == id => {
                panic!("slow chunked preflight stream failed: {error}");
            }
            _ => {}
        }
    }
    assert!(completed);
    assert!(verify_sha256(dir.path().join("repo-main.zip"), &expected_sha).unwrap());
}

#[tokio::test]
async fn chunked_unknown_length_non_range_stream_completes_cleanly() {
    let payload = b"dynamic-zip-bytes-without-content-length".to_vec();
    let expected = hex::encode(Sha256::digest(&payload));
    let data = payload.clone();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        if let Ok((mut socket, _)) = listener.accept().await {
            let mut buf = [0u8; 2048];
            let _ = socket.read(&mut buf).await;
            let _ = socket
                .write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Type: application/zip\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n",
                )
                .await;
            let frame = format!("{:x}\r\n", data.len());
            let _ = socket.write_all(frame.as_bytes()).await;
            let _ = socket.write_all(&data).await;
            let _ = socket.write_all(b"\r\n0\r\n\r\n").await;
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("codeload.zip");
    let events = collect(
        DownloadEngine::new(DownloadConfig::default()).unwrap(),
        format!("http://{addr}/codeload.zip"),
        &dest,
    )
    .await;
    assert!(events.iter().any(|e| matches!(
        e,
        Ok(DownloadEvent::Completed { total_bytes, .. }) if *total_bytes == payload.len() as u64
    )));
    assert!(verify_sha256(dest, &expected).unwrap());
}
