#![cfg(windows)]

use aurex::{
    db::Database,
    engine::DownloadConfig,
    ipc,
    native_host::{HostRequest, HostResponse},
    service::{AppService, ServiceCommand},
};
use sha2::{Digest, Sha256};
use std::{
    sync::atomic::{AtomicUsize, Ordering},
    time::Duration,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

static NEXT: AtomicUsize = AtomicUsize::new(0);

#[tokio::test]
async fn named_pipe_download_completes_and_duplicate_is_rejected() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let body = b"AUREX named pipe integration payload".to_vec();
    let served_body = body.clone();
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let body = served_body.clone();
            tokio::spawn(async move {
                let mut request = [0; 2048];
                let _ = stream.read(&mut request).await;
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(head.as_bytes()).await;
                let _ = stream.write_all(&body).await;
            });
        }
    });
    let dir = std::env::temp_dir().join(format!(
        "aurex-ipc-test-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    tokio::fs::create_dir_all(&dir).await.unwrap();
    let service = std::sync::Arc::new(
        AppService::new(Database::in_memory().unwrap(), DownloadConfig::default()).unwrap(),
    );
    let (stop_tx, stop_rx) = tokio::sync::watch::channel(false);
    let pipe = format!(
        r"\\.\pipe\aurex-ipc-test-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    );
    let handler_service = service.clone();
    let handler_dir = dir.clone();
    let handler = move |req: HostRequest| {
        let service = handler_service.clone();
        let dir = handler_dir.clone();
        async move {
            if req.command != "add_download" {
                return HostResponse::failure(req.id, "unsupported");
            }
            let url = req.payload["url"].as_str().unwrap().to_owned();
            let referer = req
                .payload
                .get("referer")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned);
            let cookie = req
                .payload
                .get("cookie")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned);
            match service
                .execute(ServiceCommand::StartWithHeaders {
                    url,
                    destination_dir: dir,
                    filename: "payload.bin".into(),
                    category: String::new(),
                    connections: 1,
                    speed_limit_bps: None,
                    referer,
                    cookie,
                })
                .await
            {
                Ok(Some(id)) => HostResponse::success(req.id, serde_json::json!({"id": id})),
                Err(e) => HostResponse::failure(req.id, e.to_string()),
                Ok(None) => HostResponse::failure(req.id, "not started"),
            }
        }
    };
    let server_pipe = pipe.clone();
    let server = tokio::spawn(async move { ipc::serve(&server_pipe, stop_rx, handler).await });
    tokio::time::sleep(Duration::from_millis(100)).await;
    let req = HostRequest {
        id: "first".into(),
        command: "add_download".into(),
        payload: serde_json::json!({
            "url": format!("http://{addr}/payload"),
            "referer": "https://example.org/source",
            "cookie": "session=test-value"
        }),
    };
    let first = ipc::send_request(&pipe, &req).await.unwrap();
    assert!(first.ok, "{:?}", first.error);
    let retry = ipc::send_request(&pipe, &req).await.unwrap();
    assert!(retry.ok, "{:?}", retry.error);
    assert_eq!(
        retry, first,
        "same request ID should replay its accepted response"
    );
    let duplicate = ipc::send_request(
        &pipe,
        &HostRequest {
            id: "dup".into(),
            ..req.clone()
        },
    )
    .await
    .unwrap();
    assert!(!duplicate.ok);
    assert!(duplicate.error.unwrap().contains("duplicate"));
    let path = dir.join("payload.bin");
    for _ in 0..100 {
        if path.exists() && tokio::fs::metadata(&path).await.unwrap().len() == body.len() as u64 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let downloaded = tokio::fs::read(&path).await.unwrap();
    assert_eq!(
        format!("{:x}", Sha256::digest(downloaded)),
        format!("{:x}", Sha256::digest(body))
    );
    stop_tx.send(true).unwrap();
    let _ = tokio::time::timeout(Duration::from_secs(1), server).await;
    let _ = tokio::fs::remove_dir_all(dir).await;
}
