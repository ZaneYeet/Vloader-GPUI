use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum NavPosition {
    #[default]
    Left,
    Right,
    Top,
    Bottom,
}

impl NavPosition {
    pub fn is_vertical(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Left => "LEFT",
            Self::Right => "RIGHT",
            Self::Top => "TOP",
            Self::Bottom => "BOTTOM",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Spatial3DMode {
    #[default]
    Full,
    Lite,
    Off,
}

impl Spatial3DMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Full => "FULL",
            Self::Lite => "LITE",
            Self::Off => "OFF",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum MeteredPolicy {
    #[default]
    Ask,
    PauseAutomatically,
    Allow,
}

impl MeteredPolicy {
    pub fn label(self) -> &'static str {
        match self {
            Self::Ask => "Ask",
            Self::PauseAutomatically => "Pause Automatically",
            Self::Allow => "Allow",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub nav_position: NavPosition,
    pub max_concurrent_downloads: u8,
    pub concurrent_fragments: u8,
    pub force_ipv4: bool,
    pub use_aria2c: bool,
    pub spatial_3d_mode: Spatial3DMode,
    pub reduced_motion: bool,
    pub glass_dispersion: f32,
    pub download_dir: String,
    pub default_video_container: String,
    pub default_audio_format: String,
    pub default_subtitle_lang: String,
    pub cookie_browser: String,
    pub metered_policy: MeteredPolicy,
    pub custom_preset_flags: String,
    pub recent_searches: Vec<String>,
}

impl Default for AppSettings {
    fn default() -> Self {
        let dl = dirs::download_dir()
            .unwrap_or_else(|| std::path::PathBuf::from("C:\\Downloads"))
            .join("Vloader");
        Self {
            nav_position: NavPosition::Left,
            max_concurrent_downloads: 3,
            concurrent_fragments: 6,
            force_ipv4: true,
            use_aria2c: false,
            spatial_3d_mode: Spatial3DMode::Full,
            reduced_motion: false,
            glass_dispersion: 0.35,
            download_dir: dl.to_string_lossy().to_string(),
            default_video_container: "mp4".to_string(),
            default_audio_format: "mp3".to_string(),
            default_subtitle_lang: "en".to_string(),
            cookie_browser: "None".to_string(),
            metered_policy: MeteredPolicy::Ask,
            custom_preset_flags: String::new(),
            recent_searches: Vec::new(),
        }
    }
}

impl AppSettings {
    pub fn normalized(mut self) -> Self {
        self.max_concurrent_downloads = self.max_concurrent_downloads.clamp(1, 5);
        self.concurrent_fragments = self.concurrent_fragments.clamp(1, 8);
        self.glass_dispersion = self.glass_dispersion.clamp(0.0, 1.0);
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct HistoryEntry {
    pub id: String,
    pub title: String,
    pub url: String,
    pub file_path: String,
    pub thumbnail_url: String,
    pub format_label: String,
    pub size_bytes: u64,
    pub completed_at_unix: u64,
    pub duration_sec: u64,
    pub channel: String,
}

impl Default for HistoryEntry {
    fn default() -> Self {
        Self {
            id: String::new(),
            title: String::new(),
            url: String::new(),
            file_path: String::new(),
            thumbnail_url: String::new(),
            format_label: String::new(),
            size_bytes: 0,
            completed_at_unix: 0,
            duration_sec: 0,
            channel: String::new(),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct BinaryStatus {
    pub yt_dlp: Option<String>,
    pub ffmpeg: Option<String>,
    pub ffprobe: Option<String>,
    pub aria2c: Option<String>,
    pub js_runtime: Option<String>,
    pub hw_encoder: String,
    pub wgpu_adapter: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchFilter {
    All,
    Videos,
    Live,
    Shorts,
}

impl SearchFilter {
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "ALL",
            Self::Videos => "VIDEOS",
            Self::Live => "LIVE",
            Self::Shorts => "SHORTS",
        }
    }
}

#[derive(Debug, Clone)]
pub struct SearchItem {
    pub id: String,
    pub title: String,
    pub url: String,
    pub thumbnail_url: String,
    pub duration_text: String,
    pub duration_sec: u64,
    pub channel: String,
    pub views_text: String,
    pub is_live: bool,
    pub is_short: bool,
}

#[derive(Debug, Clone)]
pub struct StreamFormat {
    pub format_id: String,
    pub ext: String,
    pub resolution: String,
    pub width: u32,
    pub height: u32,
    pub fps: f32,
    pub vcodec: String,
    pub acodec: String,
    pub tbr_kbps: f64,
    pub size_bytes: Option<u64>,
    pub is_estimated: bool,
    pub has_video: bool,
    pub has_audio: bool,
    pub is_hls_or_dash: bool,
    pub format_note: String,
}

impl StreamFormat {
    pub fn size_display(&self) -> String {
        match self.size_bytes {
            Some(bytes) => {
                let prefix = if self.is_estimated { "~" } else { "" };
                format!("{prefix}{}", format_bytes(bytes))
            }
            None => "Unknown".to_string(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct AudioTrack {
    pub language: String,
    pub language_code: String,
    pub format_id: String,
    pub label: String,
}

#[derive(Debug, Clone)]
pub struct SubtitleTrack {
    pub language: String,
    pub language_code: String,
    pub is_auto: bool,
}

#[derive(Debug, Clone)]
pub struct PlaylistItemInfo {
    pub id: String,
    pub index: usize,
    pub title: String,
    pub url: String,
    pub thumbnail_url: String,
    pub duration_sec: u64,
    pub channel: String,
    pub is_unavailable: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaylistMode {
    VideoAudio,
    AudioOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaylistQuality {
    Best,
    Max2160p,
    Max1440p,
    Max1080p,
    Max720p,
    Max480p,
}

impl PlaylistQuality {
    pub fn label(self) -> &'static str {
        match self {
            Self::Best => "Best",
            Self::Max2160p => "4K",
            Self::Max1440p => "1440p",
            Self::Max1080p => "1080p",
            Self::Max720p => "720p",
            Self::Max480p => "480p",
        }
    }

    pub fn res_cap(self) -> Option<u32> {
        match self {
            Self::Best => None,
            Self::Max2160p => Some(2160),
            Self::Max1440p => Some(1440),
            Self::Max1080p => Some(1080),
            Self::Max720p => Some(720),
            Self::Max480p => Some(480),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaylistAudioMode {
    DefaultBest,
    AllAvailable,
    PreferredLanguages(Vec<String>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaylistSubMode {
    None,
    EmbedAll,
    English,
    PreferredLanguages(Vec<String>),
}

#[derive(Debug, Clone)]
pub struct PlaylistGlobalConfig {
    pub mode: PlaylistMode,
    pub quality: PlaylistQuality,
    pub container: String,
    pub audio_format: String,
    pub audio_tracks: PlaylistAudioMode,
    pub subtitles: PlaylistSubMode,
    pub include_auto_subs_fallback: bool,
    pub recode_compatible: bool,
    pub download_thumbnail: bool,
    pub embed_chapters: bool,
    pub sponsorblock: bool,
    pub skip_intro: bool,
    pub skip_outro: bool,
    pub separate_mp3: bool,
    pub custom_flags: String,
}

impl PlaylistGlobalConfig {
    pub fn from_settings(settings: &AppSettings) -> Self {
        Self {
            mode: PlaylistMode::VideoAudio,
            quality: PlaylistQuality::Best,
            container: settings.default_video_container.clone(),
            audio_format: settings.default_audio_format.clone(),
            audio_tracks: PlaylistAudioMode::DefaultBest,
            subtitles: PlaylistSubMode::English,
            include_auto_subs_fallback: true,
            recode_compatible: false,
            download_thumbnail: true,
            embed_chapters: true,
            sponsorblock: false,
            skip_intro: false,
            skip_outro: false,
            separate_mp3: false,
            custom_flags: String::new(),
        }
    }

    pub fn is_multi_audio(&self) -> bool {
        match &self.audio_tracks {
            PlaylistAudioMode::AllAvailable => true,
            PlaylistAudioMode::PreferredLanguages(v) => v.len() > 1,
            PlaylistAudioMode::DefaultBest => false,
        }
    }

    pub fn effective_container(&self) -> String {
        if self.mode == PlaylistMode::AudioOnly {
            return self.audio_format.clone();
        }
        if self.is_multi_audio() || self.subtitles != PlaylistSubMode::None {
            return "mkv".to_string();
        }
        self.container.clone()
    }

    pub fn summary_badge(&self) -> String {
        if self.mode == PlaylistMode::AudioOnly {
            return format!("Global · Audio · {}", self.audio_format.to_uppercase());
        }
        let q = if self.quality == PlaylistQuality::Best {
            "Best".to_string()
        } else {
            format!("{} (Auto)", self.quality.label())
        };
        let aud = match &self.audio_tracks {
            PlaylistAudioMode::DefaultBest => String::new(),
            PlaylistAudioMode::AllAvailable => " · Multi-Audio".to_string(),
            PlaylistAudioMode::PreferredLanguages(v) if !v.is_empty() => {
                format!(" · Audio({})", v.join(","))
            }
            _ => String::new(),
        };
        format!(
            "Global · {q}{aud} · {}",
            self.effective_container().to_uppercase()
        )
    }
}

#[derive(Debug, Clone)]
pub struct VideoOverride {
    pub title: String,
    pub audio_only: bool,
    pub video_format_id: Option<String>,
    pub resolution_label: String,
    pub audio_format_ids: Vec<String>,
    pub container: String,
    pub subtitles: Vec<String>,
    pub embed_all_subs: bool,
    pub recode_compatible: bool,
    pub download_thumbnail: bool,
    pub embed_chapters: bool,
    pub sponsorblock: bool,
    pub skip_intro: bool,
    pub skip_outro: bool,
    pub separate_mp3: bool,
    pub custom_flags: String,
}

impl VideoOverride {
    pub fn summary_badge(&self) -> String {
        if self.audio_only {
            format!("Custom · Audio {}", self.container.to_uppercase())
        } else {
            format!(
                "Custom · {} {}",
                self.resolution_label,
                self.container.to_uppercase()
            )
        }
    }
}

#[derive(Debug, Clone)]
pub struct MediaInfo {
    pub id: String,
    pub title: String,
    pub url: String,
    pub thumbnail_url: String,
    pub duration_sec: u64,
    pub channel: String,
    pub is_live: bool,
    pub is_playlist: bool,
    pub formats: Vec<StreamFormat>,
    pub audio_tracks: Vec<AudioTrack>,
    pub subtitles: Vec<SubtitleTrack>,
    pub playlist_items: Vec<PlaylistItemInfo>,
}

#[derive(Debug, Clone)]
pub struct DownloadRequest {
    pub id: String,
    pub title: String,
    pub url: String,
    pub thumbnail_url: String,
    pub channel: String,
    pub duration_sec: u64,
    pub output_dir: String,
    pub video_format_id: Option<String>,
    pub audio_format_ids: Vec<String>,
    pub container: String,
    pub audio_only: bool,
    pub audio_only_format: String,
    pub subtitles: Vec<String>,
    pub embed_all_subs: bool,
    pub recode_compatible: bool,
    pub download_thumbnail: bool,
    pub embed_chapters: bool,
    pub sponsorblock: bool,
    pub skip_intro: bool,
    pub skip_outro: bool,
    pub separate_mp3: bool,
    pub custom_flags: String,
    pub is_batch: bool,
    pub is_live: bool,
    pub is_hls_or_dash: bool,
    pub needs_aac_transcode: bool,
    pub format_selector_override: Option<String>,
    pub format_sort_override: Option<String>,
    pub audio_multistreams: bool,
    pub include_auto_subs_fallback: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadState {
    Queued,
    Downloading,
    PostProcessing,
    Paused,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone)]
pub struct DownloadProgress {
    pub job_id: String,
    pub state: DownloadState,
    pub percent: f32,
    pub speed_bps: f64,
    pub eta_sec: Option<u64>,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub status_line: String,
    pub output_path: Option<String>,
    pub error_message: Option<String>,
    pub error_hint: Option<String>,
    pub log_line: Option<String>,
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

pub fn format_duration(sec: u64) -> String {
    let h = sec / 3600;
    let m = (sec % 3600) / 60;
    let s = sec % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}
