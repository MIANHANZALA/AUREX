use aurex::{
    db::{Database, Queue},
    engine::DownloadConfig,
    service::{AppService, ServiceCommand, ServiceEvent},
};
use sha2::{Digest, Sha256};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};

async fn serve(body: Vec<u8>) -> (String, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let task = tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            let body = body.clone();
            tokio::spawn(async move {
                let mut req = [0; 2048];
                let _ = stream.read(&mut req).await;
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(head.as_bytes()).await;
                let _ = stream.write_all(&body).await;
            });
        }
    });
    (format!("http://{addr}/payload"), task)
}

#[tokio::test]
async fn queue_download_persists_queue_and_checksum() {
    let body = (0..128 * 1024).map(|i| (i % 251) as u8).collect::<Vec<_>>();
    let expected = format!("{:x}", Sha256::digest(&body));
    let (url, server) = serve(body.clone()).await;
    let file = tempfile::NamedTempFile::new().unwrap();
    let db = Database::open(file.path()).unwrap();
    db.upsert_queue(&Queue {
        id: 7,
        name: "work".into(),
        priority: 4,
        state: "running".into(),
        max_concurrent: 1,
        speed_limit_bps: None,
    })
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let service = AppService::new(db.clone(), DownloadConfig::default()).unwrap();
    let mut events = service.take_events().unwrap();
    let id = service
        .execute(ServiceCommand::StartInQueue {
            url,
            destination_dir: dir.path().into(),
            filename: "one.bin".into(),
            category: "test".into(),
            connections: 1,
            speed_limit_bps: None,
            queue_id: 7,
            referer: None,
            cookie: None,
        })
        .await
        .unwrap()
        .unwrap();
    loop {
        if let Some(ServiceEvent::Completed { id: done, .. }) = events.recv().await
            && done == id
        {
            break;
        }
    }
    let record = db.get_download(id).unwrap().unwrap();
    assert_eq!(record.queue_id, 7);
    assert_eq!(record.status, "Completed");
    assert_eq!(record.checksum_sha256.as_deref(), Some(expected.as_str()));
    drop(db);
    let reopened = Database::open(file.path()).unwrap();
    assert_eq!(reopened.get_download(id).unwrap().unwrap().queue_id, 7);
    server.abort();
}

#[tokio::test]
async fn max_concurrent_one_auto_advances_three_queued_downloads_in_order() {
    let body = (0..64 * 1024).map(|i| (i % 241) as u8).collect::<Vec<_>>();
    let expected = format!("{:x}", Sha256::digest(&body));
    let (url, server) = serve(body).await;
    let db = Database::in_memory().unwrap();
    db.upsert_queue(&Queue {
        id: 3,
        name: "serial".into(),
        priority: 10,
        state: "running".into(),
        max_concurrent: 1,
        speed_limit_bps: None,
    })
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let service = AppService::new(db.clone(), DownloadConfig::default()).unwrap();
    let mut events = service.take_events().unwrap();
    let mut ids = Vec::new();
    for name in ["s1.bin", "s2.bin", "s3.bin"] {
        ids.push(
            service
                .execute(ServiceCommand::StartInQueue {
                    url: url.clone(),
                    destination_dir: dir.path().into(),
                    filename: name.into(),
                    category: "test".into(),
                    connections: 1,
                    speed_limit_bps: None,
                    queue_id: 3,
                    referer: None,
                    cookie: None,
                })
                .await
                .unwrap()
                .unwrap(),
        );
    }
    let mut completed = Vec::new();
    let wait = tokio::time::timeout(std::time::Duration::from_secs(15), async {
        while completed.len() < 3 {
            if let Some(ServiceEvent::Completed { id, .. }) = events.recv().await {
                completed.push(id);
            }
        }
    })
    .await;
    assert!(
        wait.is_ok(),
        "timed out waiting for serial queue: {completed:?}"
    );
    assert_eq!(completed, ids);
    for id in ids {
        let r = db.get_download(id).unwrap().unwrap();
        assert_eq!(r.status, "Completed");
        assert_eq!(r.checksum_sha256.as_deref(), Some(expected.as_str()));
    }
    server.abort();
}

#[tokio::test]
async fn paused_queue_does_not_block_other_running_queue() {
    let body = (0..64 * 1024).map(|i| (i % 199) as u8).collect::<Vec<_>>();
    let expected = format!("{:x}", Sha256::digest(&body));
    let (url, server) = serve(body).await;
    let db = Database::in_memory().unwrap();
    db.upsert_queue(&Queue {
        id: 11,
        name: "paused-q".into(),
        priority: 1,
        state: "paused".into(),
        max_concurrent: 2,
        speed_limit_bps: None,
    })
    .unwrap();
    db.upsert_queue(&Queue {
        id: 12,
        name: "running-q".into(),
        priority: 5,
        state: "running".into(),
        max_concurrent: 2,
        speed_limit_bps: None,
    })
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let service = AppService::new(db.clone(), DownloadConfig::default()).unwrap();
    let mut events = service.take_events().unwrap();
    let paused_id = service
        .execute(ServiceCommand::StartInQueue {
            url: url.clone(),
            destination_dir: dir.path().into(),
            filename: "held.bin".into(),
            category: "test".into(),
            connections: 1,
            speed_limit_bps: None,
            queue_id: 11,
            referer: None,
            cookie: None,
        })
        .await
        .unwrap()
        .unwrap();
    let running_id = service
        .execute(ServiceCommand::StartInQueue {
            url,
            destination_dir: dir.path().into(),
            filename: "go.bin".into(),
            category: "test".into(),
            connections: 1,
            speed_limit_bps: None,
            queue_id: 12,
            referer: None,
            cookie: None,
        })
        .await
        .unwrap()
        .unwrap();
    let wait_running = tokio::time::timeout(std::time::Duration::from_secs(10), async {
        while let Some(ev) = events.recv().await {
            if matches!(ev, ServiceEvent::Completed { id, .. } if id == running_id) {
                break;
            }
        }
    })
    .await;
    assert!(wait_running.is_ok());
    assert_eq!(
        db.get_download(paused_id).unwrap().unwrap().status,
        "Queued"
    );
    service
        .execute(ServiceCommand::SetQueueState {
            queue_id: 11,
            state: "running".into(),
        })
        .await
        .unwrap();
    let wait_paused = tokio::time::timeout(std::time::Duration::from_secs(10), async {
        while let Some(ev) = events.recv().await {
            if matches!(ev, ServiceEvent::Completed { id, .. } if id == paused_id) {
                break;
            }
        }
    })
    .await;
    assert!(wait_paused.is_ok());
    assert_eq!(
        db.get_download(paused_id)
            .unwrap()
            .unwrap()
            .checksum_sha256
            .as_deref(),
        Some(expected.as_str())
    );
    server.abort();
}

#[tokio::test]
async fn queue_and_global_speed_limits_apply_minimum_cap() {
    let body = vec![7_u8; 512 * 1024];
    let (url, server) = serve(body).await;
    let db = Database::in_memory().unwrap();
    db.upsert_queue(&Queue {
        id: 20,
        name: "capped".into(),
        priority: 3,
        state: "running".into(),
        max_concurrent: 1,
        speed_limit_bps: Some(1_000_000),
    })
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let service = AppService::new(db.clone(), DownloadConfig::default()).unwrap();
    service.set_global_speed_limit_bps(400_000);
    let mut events = service.take_events().unwrap();
    let started = std::time::Instant::now();
    let id = service
        .execute(ServiceCommand::StartInQueue {
            url,
            destination_dir: dir.path().into(),
            filename: "capped.bin".into(),
            category: "test".into(),
            connections: 1,
            speed_limit_bps: None,
            queue_id: 20,
            referer: None,
            cookie: None,
        })
        .await
        .unwrap()
        .unwrap();
    let wait = tokio::time::timeout(std::time::Duration::from_secs(15), async {
        while let Some(ev) = events.recv().await {
            if matches!(ev, ServiceEvent::Completed { id: done, .. } if done == id) {
                break;
            }
        }
    })
    .await;
    assert!(wait.is_ok());
    let elapsed = started.elapsed();
    assert!(
        elapsed.as_millis() >= 900,
        "expected global 400 KB/s cap to throttle 512 KiB >900ms, got {elapsed:?}"
    );
    server.abort();
}

#[tokio::test]
async fn database_reorders_and_moves_queue_records() {
    let db = Database::in_memory().unwrap();
    let mut ids = Vec::new();
    for name in ["a", "b", "c"] {
        let r = aurex::db::DownloadRecord {
            id: None,
            name: name.into(),
            url: "http://127.0.0.1/x".into(),
            category: String::new(),
            destination: name.into(),
            total_bytes: None,
            downloaded_bytes: 0,
            status: "Queued".into(),
            checksum_sha256: None,
            created_at: String::new(),
            updated_at: String::new(),
            last_error: None,
            queue_id: 2,
            queue_position: ids.len() as i64,
        };
        ids.push(db.insert_download(&r).unwrap());
    }
    assert!(db.reorder_download_in_queue(ids[2], true).unwrap());
    assert_eq!(
        db.list_downloads_by_queue(2)
            .unwrap()
            .iter()
            .map(|r| r.name.as_str())
            .collect::<Vec<_>>(),
        vec!["a", "c", "b"]
    );
    assert!(db.update_download_queue(ids[0], 9, 0).unwrap());
    assert_eq!(db.get_download(ids[0]).unwrap().unwrap().queue_id, 9);
}
