#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoQuality {
    Uhd4k,
    Qhd2k,
    FullHd1080,
    Hd720,
}

impl VideoQuality {
    pub const ALL: [Self; 4] = [Self::Uhd4k, Self::Qhd2k, Self::FullHd1080, Self::Hd720];
}

impl std::fmt::Display for VideoQuality {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Uhd4k => write!(f, "2160p (4K HDR)"),
            Self::Qhd2k => write!(f, "1440p (2K)"),
            Self::FullHd1080 => write!(f, "1080p Full HD"),
            Self::Hd720 => write!(f, "720p HD"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoFormat {
    Mkv,
    Mp4,
    Webm,
}

impl VideoFormat {
    pub const ALL: [Self; 3] = [Self::Mkv, Self::Mp4, Self::Webm];
}

impl std::fmt::Display for VideoFormat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Mkv => write!(f, "MKV"),
            Self::Mp4 => write!(f, "MP4"),
            Self::Webm => write!(f, "WEBM"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VideoAnalysisState {
    Idle,
    Loading,
    Ready {
        title: String,
        duration: String,
        estimated_gb: String,
    },
}

#[derive(Debug, Clone)]
pub struct VideoDownloaderState {
    pub url_input: String,
    pub quality: VideoQuality,
    pub format: VideoFormat,
    pub audio_only: bool,
    pub include_subtitles: bool,
    pub analysis: VideoAnalysisState,
}
