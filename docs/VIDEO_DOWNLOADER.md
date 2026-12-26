# Video Downloader Setup

AUREX's **Video Downloader** screen uses external command-line tools (**yt-dlp** and **FFmpeg**) to extract metadata, download streams, and merge audio/video for authorized, non-DRM media.

AUREX does **not** bundle these third-party binaries.

## Recommended Official Installation (Windows)

Using `winget` (Windows Package Manager):

```powershell
winget install --id yt-dlp.yt-dlp --exact
winget install --id Gyan.FFmpeg --exact
```

Alternatively, download official releases directly from:
- **yt-dlp:** https://github.com/yt-dlp/yt-dlp/releases
- **FFmpeg:** https://ffmpeg.org/download.html

## Verify Availability

Restart AUREX after installing so it picks up the updated `PATH`, or confirm in PowerShell:

```powershell
yt-dlp --version
ffmpeg -version
ffprobe -version
```

## Responsible Use

Only download media you are legally authorized to save. AUREX does not bypass DRM or access controls.
