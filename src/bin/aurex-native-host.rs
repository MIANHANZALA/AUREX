use aurex::native_host::{HostRequest, HostResponse, read_message, write_message};
use std::io::{self, BufReader, BufWriter};

async fn handle(req: HostRequest) -> HostResponse {
    if !matches!(req.command.as_str(), "ping" | "add_download") {
        return HostResponse::failure(req.id, format!("unsupported command: {}", req.command));
    }
    #[cfg(windows)]
    {
        let pipe = aurex::ipc::default_pipe_name();
        match aurex::ipc::send_request(&pipe, &req).await {
            Ok(response) => response,
            Err(first) if req.command == "add_download" => {
                use std::os::windows::process::CommandExt;
                if let Ok(exe) = std::env::current_exe()
                    && let Some(dir) = exe.parent()
                {
                    let _ = std::process::Command::new(dir.join("aurex.exe"))
                        .current_dir(dir)
                        .creation_flags(0x00000008 | 0x00000200)
                        .spawn();
                }
                for _ in 0..10 {
                    tokio::time::sleep(std::time::Duration::from_millis(250)).await;
                    if let Ok(response) = aurex::ipc::send_request(&pipe, &req).await {
                        return response;
                    }
                }
                HostResponse::failure(
                    req.id,
                    format!("AUREX desktop did not accept the request: {first}"),
                )
            }
            Err(error) => {
                HostResponse::failure(req.id, format!("AUREX desktop pipe unavailable: {error}"))
            }
        }
    }
    #[cfg(not(windows))]
    {
        HostResponse::failure(req.id, "Named pipe IPC is only available on Windows")
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = BufReader::new(stdin.lock());
    let mut writer = BufWriter::new(stdout.lock());
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    while let Some(req) = read_message::<_, HostRequest>(&mut reader)? {
        let resp = runtime.block_on(handle(req));
        write_message(&mut writer, &resp)?;
    }
    Ok(())
}
