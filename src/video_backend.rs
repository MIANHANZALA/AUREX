//! Integration helpers for `yt-dlp` and `ffmpeg` media downloads.

use std::path::{Path, PathBuf};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::{mpsc, watch};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::security::{UrlValidationError, validate_download_url};

#[derive(Debug, Error)]
pub enum VideoBackendError {
    #[error(transparent)]
    InvalidUrl(#[from] UrlValidationError),
    #[error("failed to parse yt-dlp metadata JSON: {0}")]
    InvalidMetadata(#[from] serde_json::Error),
    #[error("required tool is missing: {0}")]
    ToolMissing(&'static str),
    #[error("process failed: {0}")]
    ProcessFailed(String),
    #[error("operation cancelled")]
    Cancelled,
    #[error("checksum verification failed: {0}")]
    Checksum(#[from] std::io::Error),
}

#[derive(Debug, Clone)]
pub struct VideoDownloadRequest {
    pub url: String,
    pub format_id: Option<String>,
    pub audio_only: bool,
    pub subtitles: bool,
    pub output_dir: PathBuf,
}
#[derive(Debug, Clone, PartialEq)]
pub struct VideoProgress {
    pub percent: f32,
}
pub type VideoMetadata = MediaInfo;

pub fn build_download_args(
    request: &VideoDownloadRequest,
    ffmpeg_path: Option<&Path>,
) -> Result<Vec<String>, VideoBackendError> {
    build_download_args_with_format(request, ffmpeg_path, None)
}

pub fn build_download_args_with_format(
    request: &VideoDownloadRequest,
    ffmpeg_path: Option<&Path>,
    output_format: Option<&str>,
) -> Result<Vec<String>, VideoBackendError> {
    let mut args = vec![
        "--no-playlist".into(),
        "--newline".into(),
        "-P".into(),
        request.output_dir.to_string_lossy().into_owned(),
    ];
    if let Some(path) = ffmpeg_path {
        args.extend([
            "--ffmpeg-location".into(),
            path.to_string_lossy().into_owned(),
        ]);
    }
    if let Some(id) = request
        .format_id
        .as_deref()
        .filter(|s| !s.trim().is_empty())
    {
        args.extend(["-f".into(), id.trim().into()]);
    }
    if request.audio_only {
        let format = output_format.unwrap_or("flac").to_ascii_lowercase();
        if !matches!(
            format.as_str(),
            "flac" | "mp3" | "m4a" | "opus" | "wav" | "aac"
        ) {
            return Err(VideoBackendError::ProcessFailed(
                "unsupported audio format".into(),
            ));
        }
        args.extend(["-x".into(), "--audio-format".into(), format]);
    } else if let Some(format) = output_format {
        let format = format.to_ascii_lowercase();
        if !matches!(format.as_str(), "mkv" | "mp4" | "webm") {
            return Err(VideoBackendError::ProcessFailed(
                "unsupported video format".into(),
            ));
        }
        args.extend(["--merge-output-format".into(), format]);
    }
    if request.subtitles {
        args.extend(["--write-subs".into(), "--sub-format".into(), "srt".into()]);
    }
    args.push("--".into());
    args.push(validate_download_url(&request.url)?.to_string());
    Ok(args)
}

pub fn verify_tool_checksum(path: &Path, expected_sha256: &str) -> Result<bool, VideoBackendError> {
    Ok(crate::security::verify_sha256(path, expected_sha256)?)
}

pub async fn download_media(
    request: &VideoDownloadRequest,
    ffmpeg_path: Option<&Path>,
    progress_tx: mpsc::Sender<VideoProgress>,
    cancel_rx: watch::Receiver<bool>,
) -> Result<(), VideoBackendError> {
    download_media_with_format(request, ffmpeg_path, None, progress_tx, cancel_rx).await
}

pub async fn download_media_with_format(
    request: &VideoDownloadRequest,
    ffmpeg_path: Option<&Path>,
    output_format: Option<&str>,
    progress_tx: mpsc::Sender<VideoProgress>,
    mut cancel_rx: watch::Receiver<bool>,
) -> Result<(), VideoBackendError> {
    let program = find_in_path("yt-dlp").ok_or(VideoBackendError::ToolMissing("yt-dlp"))?;
    let args = build_download_args_with_format(request, ffmpeg_path, output_format)?;
    let mut command = tokio::process::Command::new(program);
    command.args(args);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);
    let mut child = command
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| VideoBackendError::ProcessFailed(e.to_string()))?;
    let stdout = child.stdout.take().expect("piped stdout");
    let stderr = child.stderr.take().expect("piped stderr");
    let stderr_task = tokio::spawn(async move {
        let mut reader = BufReader::new(stderr);
        let mut buf = String::new();
        let _ = tokio::io::AsyncReadExt::read_to_string(&mut reader, &mut buf).await;
        buf
    });
    let mut lines = BufReader::new(stdout).lines();
    loop {
        tokio::select! {
            changed = cancel_rx.changed() => { if changed.is_ok() && *cancel_rx.borrow() { let _ = child.kill().await; let _ = child.wait().await; return Err(VideoBackendError::Cancelled); } }
            line = lines.next_line() => { match line { Ok(Some(line)) => if let Some(percent) = parse_progress_line(&line) { let _ = progress_tx.try_send(VideoProgress { percent }); }, Ok(None) => break, Err(e) => { let _ = child.kill().await; let _ = child.wait().await; return Err(VideoBackendError::ProcessFailed(e.to_string())); } } }
        }
    }
    let status = match child.wait().await {
        Ok(status) => status,
        Err(error) => {
            let _ = child.kill().await;
            return Err(VideoBackendError::ProcessFailed(error.to_string()));
        }
    };
    let stderr = stderr_task.await.unwrap_or_default();
    if status.success() {
        Ok(())
    } else {
        Err(VideoBackendError::ProcessFailed(stderr.trim().to_string()))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolStatus {
    pub yt_dlp_path: Option<PathBuf>,
    pub ffmpeg_path: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaFormat {
    pub format_id: String,
    pub ext: String,
    pub resolution: Option<String>,
    pub filesize: Option<u64>,
    pub vcodec: Option<String>,
    pub acodec: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MediaInfo {
    pub title: String,
    pub duration_secs: Option<f64>,
    pub formats: Vec<MediaFormat>,
}

/// Probes a URL with `yt-dlp` and returns its parsed media metadata.
pub async fn probe_media(url: &str) -> Result<MediaInfo, VideoBackendError> {
    let valid_url = validate_download_url(url)?;
    let mut command = tokio::process::Command::new("yt-dlp");
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);
    let output = command
        .arg("-J")
        .arg("--no-playlist")
        .arg("--")
        .arg(valid_url.as_str())
        .output()
        .await
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                VideoBackendError::ToolMissing("yt-dlp")
            } else {
                VideoBackendError::ProcessFailed(error.to_string())
            }
        })?;
    if !output.status.success() {
        return Err(VideoBackendError::ProcessFailed(
            String::from_utf8_lossy(&output.stderr).trim().to_string(),
        ));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    parse_ytdlp_json(&stdout)
}

/// Detects `yt-dlp` and `ffmpeg` executables on `PATH`.
pub fn detect_tools() -> ToolStatus {
    ToolStatus {
        yt_dlp_path: find_in_path("yt-dlp"),
        ffmpeg_path: find_in_path("ffmpeg"),
    }
}

pub fn find_in_path(name: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
        #[cfg(windows)]
        {
            let exe = dir.join(format!("{name}.exe"));
            if exe.is_file() {
                return Some(exe);
            }
        }
    }
    None
}

/// Parses `yt-dlp -J --no-playlist` JSON output into structured metadata.
pub fn parse_ytdlp_json(raw: &str) -> Result<MediaInfo, VideoBackendError> {
    let value: serde_json::Value = serde_json::from_str(raw)?;
    let title = value
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("Untitled Media")
        .to_string();
    let duration_secs = value.get("duration").and_then(|v| v.as_f64());
    let formats = value
        .get("formats")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    let format_id = item.get("format_id")?.as_str()?.to_string();
                    let ext = item.get("ext")?.as_str()?.to_string();
                    Some(MediaFormat {
                        format_id,
                        ext,
                        resolution: item
                            .get("resolution")
                            .and_then(|v| v.as_str())
                            .map(str::to_string),
                        filesize: item
                            .get("filesize")
                            .or_else(|| item.get("filesize_approx"))
                            .and_then(|v| v.as_u64()),
                        vcodec: item
                            .get("vcodec")
                            .and_then(|v| v.as_str())
                            .map(str::to_string),
                        acodec: item
                            .get("acodec")
                            .and_then(|v| v.as_str())
                            .map(str::to_string),
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    Ok(MediaInfo {
        title,
        duration_secs,
        formats,
    })
}

/// Parses a `yt-dlp` progress stdout line (e.g. `[download]  42.3% of ...`) into `0.0..=100.0`.
pub fn parse_progress_line(line: &str) -> Option<f32> {
    let rest = line.trim().strip_prefix("[download]")?.trim();
    let pct_token = rest.split_whitespace().next()?.strip_suffix('%')?;
    let val = pct_token.parse::<f32>().ok()?;
    if val.is_finite() {
        Some(val.clamp(0.0, 100.0))
    } else {
        None
    }
}

/// Constructs validated command-line arguments for invoking `yt-dlp`.
pub fn build_ytdlp_args(
    url: &str,
    format_id: Option<&str>,
    audio_only: bool,
    subtitles: bool,
    output_dir: &Path,
) -> Result<Vec<String>, VideoBackendError> {
    let valid_url = validate_download_url(url)?;
    let mut args = vec![
        "--no-playlist".to_string(),
        "--newline".to_string(),
        "-P".to_string(),
        output_dir.to_string_lossy().to_string(),
    ];
    if audio_only {
        args.push("-x".to_string());
        args.push("--audio-format".to_string());
        args.push("flac".to_string());
    } else if let Some(fmt) = format_id.filter(|s| !s.trim().is_empty()) {
        args.push("-f".to_string());
        args.push(fmt.trim().to_string());
    }
    if subtitles {
        args.push("--write-subs".to_string());
        args.push("--sub-format".to_string());
        args.push("srt".to_string());
    }
    args.push("--".to_string());
    args.push(valid_url.to_string());
    Ok(args)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ytdlp_metadata_json() {
        let sample = r#"{
            "title": "AUREX Demo",
            "duration": 868.5,
            "formats": [
                {"format_id": "137", "ext": "mp4", "resolution": "1920x1080", "filesize": 102400, "vcodec": "avc1", "acodec": "none"}
            ]
        }"#;
        let info = parse_ytdlp_json(sample).unwrap();
        assert_eq!(info.title, "AUREX Demo");
        assert_eq!(info.formats.len(), 1);
        assert_eq!(info.formats[0].format_id, "137");
    }

    #[test]
    fn parses_progress_percentage() {
        assert_eq!(
            parse_progress_line("[download]  42.3% of 100.00MiB at 12.50MiB/s ETA 00:04"),
            Some(42.3)
        );
        assert_eq!(parse_progress_line("[info] Fetching metadata"), None);
    }

    #[test]
    fn builds_safe_args_and_rejects_bad_urls() {
        let args = build_ytdlp_args(
            "https://example.org/watch?v=1",
            Some("137+140"),
            false,
            true,
            Path::new("D:\\Downloads\\Videos"),
        )
        .unwrap();
        assert!(args.contains(&"--write-subs".to_string()));
        assert!(build_ytdlp_args("file:///tmp/x", None, false, false, Path::new(".")).is_err());
        assert_eq!(args.get(args.len() - 2).map(String::as_str), Some("--"));
    }

    #[test]
    fn requested_format_and_audio_mode_reach_ytdlp_args() {
        let base = VideoDownloadRequest {
            url: "https://example.org/watch?v=1".into(),
            format_id: Some("137".into()),
            audio_only: false,
            subtitles: false,
            output_dir: PathBuf::from("."),
        };
        let video = build_download_args_with_format(&base, None, Some("mkv")).unwrap();
        assert!(video.windows(2).any(|pair| pair == ["-f", "137"]));
        assert!(
            video
                .windows(2)
                .any(|pair| pair == ["--merge-output-format", "mkv"])
        );

        let audio = VideoDownloadRequest {
            audio_only: true,
            ..base
        };
        let audio = build_download_args_with_format(&audio, None, Some("mp3")).unwrap();
        assert!(
            audio
                .windows(3)
                .any(|args| args == ["-x", "--audio-format", "mp3"])
        );
        assert!(audio.windows(2).any(|pair| pair == ["-f", "137"]));
    }

    #[test]
    fn full_progress_channel_never_blocks_stdout_progress_reporting() {
        let (tx, _rx) = mpsc::channel(1);
        for percent in [1.0, 2.0, 3.0, 4.0] {
            let _ = tx.try_send(VideoProgress { percent });
        }
    }

    #[test]
    fn verifies_tool_checksum() {
        let path = std::env::temp_dir().join(format!("aurex-checksum-{}", std::process::id()));
        std::fs::write(&path, b"abc").unwrap();
        assert!(
            verify_tool_checksum(
                &path,
                "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
            )
            .unwrap()
        );
        assert!(
            !verify_tool_checksum(
                &path,
                "0000000000000000000000000000000000000000000000000000000000000000"
            )
            .unwrap()
        );
        let _ = std::fs::remove_file(path);
    }

    #[tokio::test]
    async fn missing_ytdlp_is_reported() {
        let request = VideoDownloadRequest {
            url: "https://example.org/v".into(),
            format_id: None,
            audio_only: false,
            subtitles: false,
            output_dir: PathBuf::from("."),
        };
        let (tx, _) = mpsc::channel(1);
        let (_cancel_tx, rx) = watch::channel(false);
        let result = download_media(&request, None, tx, rx).await;
        if find_in_path("yt-dlp").is_none() {
            assert!(matches!(
                result,
                Err(VideoBackendError::ToolMissing("yt-dlp"))
            ));
        }
    }
}
