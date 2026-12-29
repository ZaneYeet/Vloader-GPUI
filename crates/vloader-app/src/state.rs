use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use gpui_kit::{Context, FocusHandle, Pixels, Point, RenderImage, ScrollHandle};
use tokio_util::sync::CancellationToken;
use vloader_core::{
    binaries::probe_binaries,
    downloader::DownloadCoordinator,
    storage::{load_history, load_settings, save_history, save_settings},
    types::{
        AppSettings, BinaryStatus, DownloadProgress, DownloadRequest, DownloadState, HistoryEntry,
        MediaInfo, PlaylistGlobalConfig, SearchFilter, SearchItem, Spatial3DMode, VideoOverride,
    },
    updater::{check_for_update, download_and_launch_updater, UpdateCheckResult, UpdateInfo},
    win32::reduced_motion_os_enabled,
};
use vloader_glass::{bgra_to_render_image, rgba_to_bgra, Spring, SpringConfig, WgpuGlassEngine};

use crate::tray::TrayState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppPage {
    Search = 0,
    Downloads = 1,
    Library = 2,
    Settings = 3,
}

impl AppPage {
    pub fn index(self) -> usize {
        self as usize
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Search => "SEARCH",
            Self::Downloads => "DOWNLOADS",
            Self::Library => "LIBRARY",
            Self::Settings => "SETTINGS",
        }
    }
}

#[derive(Clone)]
pub struct DownloadJobView {
    pub id: String,
    pub title: String,
    pub url: String,
    pub thumbnail_url: String,
    pub channel: String,
    pub state: DownloadState,
    pub percent: f32,
    pub high_water_percent: f32,
    pub resume_floor_percent: f32,
    pub display_percent: Spring,
    pub speed_bps: f64,
    pub eta_sec: Option<u64>,
    pub status_line: String,
    pub output_path: Option<String>,
    pub error_message: Option<String>,
    pub error_hint: Option<String>,
    pub logs: Vec<String>,
    pub cancel: CancellationToken,
    pub request: DownloadRequest,
}

pub struct OverrideTarget {
    pub playlist_item_id: String,
    pub selected_count: usize,
}

pub struct SingleInspector {
    pub info: MediaInfo,
    pub editable_title: String,
    pub title_shake: Spring,
    pub audio_only: bool,
    pub audio_switch_spring: Spring,
    pub selected_video_format_id: Option<String>,
    pub selected_audio_ids: Vec<String>,
    pub selected_subtitles: Vec<String>,
    pub embed_all_subs: bool,
    pub recode_compatible: bool,
    pub download_thumbnail: bool,
    pub embed_chapters: bool,
    pub sponsorblock: bool,
    pub skip_intro: bool,
    pub skip_outro: bool,
    pub separate_mp3: bool,
    pub custom_flags: String,
    pub format_drawer_open: bool,
    pub format_drawer_spring: Spring,
    pub modal_scale: Spring,
    pub transcript_menu_open: bool,
    pub embed_subs_menu_open: bool,
    pub transcript_lang: String,
    pub transcript_format: String,
    pub transcript_strip_timecodes: bool,
    pub transcript_extracting: bool,
    pub override_target: Option<OverrideTarget>,
}

pub struct PlaylistInspector {
    pub info: MediaInfo,
    pub selected_ids: HashSet<String>,
    pub global: PlaylistGlobalConfig,
    pub overrides: HashMap<String, VideoOverride>,
    pub more_options_open: bool,
    pub audio_lang_input: String,
    pub sub_lang_input: String,
    pub active_text_field: Option<PlaylistTextField>,
    pub filter_or_range: String,
    pub last_interacted_index: Option<usize>,
    pub focused_row_index: Option<usize>,
    pub drag_paint_state: Option<bool>,
    pub modal_scale: Spring,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaylistTextField {
    FilterOrRange,
    AudioLangs,
    SubLangs,
    CustomFlags,
}

pub enum InspectorState {
    Single(SingleInspector),
    Playlist(PlaylistInspector),
}

pub struct ToastState {
    pub message: String,
    pub created_at: Instant,
    pub pop_spring: Spring,
}

pub enum AppEvent {
    BinariesProbed(BinaryStatus),
    SearchResult {
        items: Vec<SearchItem>,
        continuation: Option<String>,
        append: bool,
    },
    SearchError(String),
    InspectSuccess(MediaInfo),
    InspectError(String),
    DownloadProgress(DownloadProgress),
    ThumbnailReady {
        url: String,
        bgra: Vec<u8>,
        w: u32,
        h: u32,
    },
    ThumbnailFailed(String),
    ThumbnailSaved(String),
    TranscriptSaved(String),
    TranscriptError(String),
    UpdateChecked {
        res: Result<UpdateCheckResult, String>,
        manual: bool,
    },
    UpdateProgress {
        percent: f32,
        status: String,
    },
    UpdateReadyToRelaunch,
    UpdateError(String),
}

#[derive(Clone)]
pub enum AppUpdateState {
    Idle,
    Checking,
    UpToDate(String),
    Available(UpdateInfo),
    Downloading { percent: f32, status: String },
    Error(String),
}

pub struct VloaderApp {
    pub tokio_rt: tokio::runtime::Runtime,
    pub coordinator: DownloadCoordinator,
    pub settings: AppSettings,
    pub history: Vec<HistoryEntry>,
    pub binary_status: BinaryStatus,
    pub active_page: AppPage,
    pub page_transition: Spring,
    pub dock_halo_spring: Spring,

    pub search_query: String,
    pub search_focused: bool,
    pub search_filter: SearchFilter,
    pub search_items: Vec<SearchItem>,
    pub seen_ids: HashSet<String>,
    pub continuation_token: Option<String>,
    pub is_searching: bool,
    pub is_loading_more: bool,
    pub search_error: Option<String>,
    pub last_entered_video: Option<MediaInfo>,
    pub scroll_handle: ScrollHandle,
    pub library_scroll_handle: ScrollHandle,
    pub downloads_scroll_handle: ScrollHandle,

    pub thumbs: HashMap<String, Arc<RenderImage>>,
    pub retired_images: Vec<Arc<RenderImage>>,
    pub thumb_loading: HashSet<String>,
    pub last_thumb_sync_key: (AppPage, i32, usize, usize, usize, usize, usize, bool),
    pub ambient_bgra: Option<(u32, u32, Vec<u8>)>,
    pub ambient_image: Option<Arc<RenderImage>>,
    pub hero_sculpture: Option<Arc<RenderImage>>,
    pub hero_last_render: Instant,
    pub worked_trim_done: bool,
    pub hero_fade: Spring,
    pub time_sec: f32,
    pub last_frame: Instant,
    pub pointer_uv: [f32; 2],
    pub last_mouse_pos: Option<Point<Pixels>>,

    pub hovered_card_id: Option<String>,
    pub card_hover_lift: HashMap<String, Spring>,
    pub hovered_del_id: Option<String>,
    pub del_hover_springs: HashMap<String, Spring>,
    pub hovered_dl_id: Option<String>,
    pub dl_hover_springs: HashMap<String, Spring>,
    pub saving_thumb_url: Option<String>,

    pub jobs: Vec<DownloadJobView>,
    pub cancelled_jobs: Vec<DownloadJobView>,
    pub show_cancelled: bool,
    pub hovered_btn_tip: Option<String>,
    pub log_modal_job_id: Option<String>,

    pub library_filter: String,
    pub delete_confirm_id: Option<String>,

    pub inspector: Option<InspectorState>,
    pub stashed_playlist: Option<PlaylistInspector>,
    pub pending_override_item_id: Option<String>,
    pub pending_inspect_url: Option<String>,
    pub inspect_cache: HashMap<String, MediaInfo>,
    pub inspect_cache_order: VecDeque<String>,
    pub inspecting_url: bool,
    pub inspect_cancel: Option<CancellationToken>,
    pub gathering_pill_spring: Spring,
    pub close_confirm_open: bool,
    pub toast: Option<ToastState>,
    pub tray: Option<TrayState>,

    pub window_revealed: bool,
    pub hwnd: Option<isize>,
    pub auto_minimized_for_download: bool,
    pub focus_handle: FocusHandle,
    pub dock_hovered_tab: Option<AppPage>,
    pub dock_hover_started: Option<Instant>,

    pub update_state: AppUpdateState,
    pub should_quit_for_update: bool,

    pub tx_events: mpsc::Sender<AppEvent>,
    pub rx_events: mpsc::Receiver<AppEvent>,
}

impl VloaderApp {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let tokio_rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .thread_stack_size(1024 * 1024)
            .enable_all()
            .build()
            .expect("tokio runtime");

        let mut settings = load_settings();
        if reduced_motion_os_enabled() {
            settings.reduced_motion = true;
        }
        let history = load_history();
        let coordinator = DownloadCoordinator::new(settings.max_concurrent_downloads);
        let (tx_events, rx_events) = mpsc::channel();

        let adapter_name = {
            let eng = WgpuGlassEngine::global().lock().unwrap();
            if !eng.is_hardware() && settings.spatial_3d_mode == Spatial3DMode::Full {
                settings.spatial_3d_mode = Spatial3DMode::Off;
            }
            eng.adapter_name().to_string()
        };

        let tx_probe = tx_events.clone();
        let adapter_clone = adapter_name.clone();
        tokio_rt.spawn(async move {
            vloader_core::binaries::auto_update_tools().await;
            let status = probe_binaries(adapter_clone).await;
            let _ = tx_probe.send(AppEvent::BinariesProbed(status));
        });

        let tx_upd = tx_events.clone();
        tokio_rt.spawn(async move {
            let res = check_for_update().await;
            let _ = tx_upd.send(AppEvent::UpdateChecked { res, manual: false });
        });

        Self {
            tokio_rt,
            coordinator,
            settings,
            history,
            binary_status: BinaryStatus {
                wgpu_adapter: adapter_name,
                ..Default::default()
            },
            active_page: AppPage::Search,
            page_transition: Spring::new(1.0, SpringConfig::SNAPPY),
            dock_halo_spring: Spring::new(0.0, SpringConfig::LIQUID),

            search_query: String::new(),
            search_focused: true,
            search_filter: SearchFilter::Videos,
            search_items: Vec::new(),
            seen_ids: HashSet::new(),
            continuation_token: None,
            is_searching: false,
            is_loading_more: false,
            search_error: None,
            last_entered_video: None,
            scroll_handle: ScrollHandle::new(),
            library_scroll_handle: ScrollHandle::new(),
            downloads_scroll_handle: ScrollHandle::new(),

            thumbs: HashMap::new(),
            retired_images: Vec::new(),
            thumb_loading: HashSet::new(),
            last_thumb_sync_key: (AppPage::Search, -1, 0, 0, 0, 0, 0, false),
            ambient_bgra: None,
            ambient_image: None,
            hero_sculpture: None,
            hero_last_render: Instant::now() - Duration::from_secs(1),
            worked_trim_done: false,
            hero_fade: Spring::new(1.0, SpringConfig::GENTLE),
            time_sec: 0.0,
            last_frame: Instant::now(),
            pointer_uv: [0.5, 0.5],
            last_mouse_pos: None,

            hovered_card_id: None,
            card_hover_lift: HashMap::new(),
            hovered_del_id: None,
            del_hover_springs: HashMap::new(),
            hovered_dl_id: None,
            dl_hover_springs: HashMap::new(),
            saving_thumb_url: None,

            jobs: Vec::new(),
            cancelled_jobs: Vec::new(),
            show_cancelled: false,
            hovered_btn_tip: None,
            log_modal_job_id: None,

            library_filter: String::new(),
            delete_confirm_id: None,

            inspector: None,
            stashed_playlist: None,
            pending_override_item_id: None,
            pending_inspect_url: None,
            inspect_cache: HashMap::new(),
            inspect_cache_order: VecDeque::new(),
            inspecting_url: false,
            inspect_cancel: None,
            gathering_pill_spring: Spring::new(0.0, SpringConfig::SNAPPY),
            close_confirm_open: false,
            toast: None,
            tray: crate::tray::create_tray_icon(),

            window_revealed: false,
            hwnd: None,
            auto_minimized_for_download: false,
            focus_handle: cx.focus_handle(),
            dock_hovered_tab: None,
            dock_hover_started: None,

            update_state: AppUpdateState::Idle,
            should_quit_for_update: false,

            tx_events,
            rx_events,
        }
    }

    pub fn check_for_updates(&mut self, manual: bool) {
        if matches!(
            self.update_state,
            AppUpdateState::Checking | AppUpdateState::Downloading { .. }
        ) {
            return;
        }
        self.update_state = AppUpdateState::Checking;
        let tx = self.tx_events.clone();
        self.tokio_rt.spawn(async move {
            let res = check_for_update().await;
            let _ = tx.send(AppEvent::UpdateChecked { res, manual });
        });
    }

    pub fn install_update(&mut self) {
        let info = match &self.update_state {
            AppUpdateState::Available(info) => info.clone(),
            _ => return,
        };
        self.update_state = AppUpdateState::Downloading {
            percent: 0.0,
            status: "Starting update...".to_string(),
        };
        let tx = self.tx_events.clone();
        self.tokio_rt.spawn(async move {
            let tx_prog = tx.clone();
            match download_and_launch_updater(&info, move |percent, status| {
                let _ = tx_prog.send(AppEvent::UpdateProgress {
                    percent,
                    status: status.to_string(),
                });
            })
            .await
            {
                Ok(()) => {
                    let _ = tx.send(AppEvent::UpdateReadyToRelaunch);
                }
                Err(e) => {
                    let _ = tx.send(AppEvent::UpdateError(e));
                }
            }
        });
    }

    pub fn effective_3d_mode(&self) -> Spatial3DMode {
        if self.settings.reduced_motion {
            Spatial3DMode::Off
        } else {
            self.settings.spatial_3d_mode
        }
    }

    pub fn active_download_count(&self) -> usize {
        self.jobs
            .iter()
            .filter(|j| {
                matches!(
                    j.state,
                    DownloadState::Queued
                        | DownloadState::Downloading
                        | DownloadState::PostProcessing
                )
            })
            .count()
    }

    pub fn switch_page(&mut self, page: AppPage) {
        if self.active_page != page {
            self.active_page = page;
            self.dock_halo_spring.set_target(page.index() as f32);
            if !self.settings.reduced_motion {
                self.page_transition.snap(0.0);
                self.page_transition.set_target(1.0);
            } else {
                self.page_transition.snap(1.0);
            }
            self.sync_visible_thumbnails();
        }
    }

    pub fn persist_settings(&self) {
        let _ = save_settings(&self.settings);
    }

    pub fn persist_history(&self) {
        let _ = save_history(&self.history);
    }

    pub fn request_thumbnail(&mut self, url: &str) {
        if url.is_empty() || self.thumbs.contains_key(url) || self.thumb_loading.contains(url) {
            return;
        }
        self.thumb_loading.insert(url.to_string());
        let url_owned = url.to_string();
        let tx = self.tx_events.clone();
        self.tokio_rt.spawn(async move {
            // Prefer higher-resolution YouTube thumbnails (hq720 -> maxresdefault -> original)
            let mut candidates = Vec::new();
            if url_owned.contains("i.ytimg.com/vi/") && url_owned.contains("hqdefault") {
                candidates.push(url_owned.replace("hqdefault", "hq720"));
            }
            candidates.push(url_owned.clone());

            let mut loaded_bytes = None;
            for cand in candidates {
                if let Ok(resp) = reqwest::get(&cand).await {
                    if resp.status().is_success() {
                        if let Ok(b) = resp.bytes().await {
                            if b.len() > 2048 {
                                loaded_bytes = Some(b);
                                break;
                            }
                        }
                    }
                }
            }
            let Some(bytes) = loaded_bytes else {
                let _ = tx.send(AppEvent::ThumbnailFailed(url_owned));
                return;
            };
            if let Ok(img) = image::load_from_memory(&bytes) {
                let thumb = img.resize(426, 240, image::imageops::FilterType::Lanczos3);
                let rgba = thumb.to_rgba8();
                let (w, h) = rgba.dimensions();
                let bgra = rgba_to_bgra(rgba.as_raw());
                let _ = tx.send(AppEvent::ThumbnailReady {
                    url: url_owned,
                    bgra,
                    w,
                    h,
                });
            } else {
                let _ = tx.send(AppEvent::ThumbnailFailed(url_owned));
            }
        });
    }

    fn visible_grid_range(
        handle: &ScrollHandle,
        total: usize,
        header_h: f32,
        card_w: f32,
        card_h: f32,
        gap: f32,
    ) -> (usize, usize) {
        if total == 0 {
            return (0, 0);
        }
        let offset_y = f32::from(handle.offset().y).abs();
        let bounds = handle.bounds();
        let vh = f32::from(bounds.size.height).max(760.0);
        let vw = f32::from(bounds.size.width).max(960.0);
        let content_w = (vw - 64.0).min(960.0).max(card_w);
        let cols = ((content_w + gap) / (card_w + gap)).floor().max(1.0) as usize;
        let row_h = card_h + gap;
        let grid_top = (offset_y - header_h).max(0.0);
        let first_row = (grid_top / row_h).floor() as usize;
        let buffered_first_row = first_row.saturating_sub(1);
        let grid_bottom = (offset_y + vh - header_h).max(0.0);
        let last_row = (grid_bottom / row_h).ceil() as usize + 1;
        let start = (buffered_first_row * cols).min(total);
        let end = ((last_row + 1) * cols).min(total);
        (start, end)
    }

    pub fn visible_thumbnail_urls(&self) -> HashSet<String> {
        let mut visible = HashSet::new();

        match &self.inspector {
            Some(InspectorState::Single(s)) => {
                if !s.info.thumbnail_url.is_empty() {
                    visible.insert(s.info.thumbnail_url.clone());
                }
            }
            Some(InspectorState::Playlist(p)) => {
                if !p.info.thumbnail_url.is_empty() {
                    visible.insert(p.info.thumbnail_url.clone());
                }
            }
            None => {}
        }

        if let Some(v) = &self.last_entered_video {
            if !v.thumbnail_url.is_empty() {
                visible.insert(v.thumbnail_url.clone());
            }
        }

        // Keep thumbnails for active/docked jobs
        for j in &self.jobs {
            if j.state != DownloadState::Completed && !j.thumbnail_url.is_empty() {
                visible.insert(j.thumbnail_url.clone());
            }
        }

        match self.active_page {
            AppPage::Search => {
                let header_h = if self.last_entered_video.is_some() {
                    320.0
                } else {
                    120.0
                };
                let (start, end) = Self::visible_grid_range(
                    &self.scroll_handle,
                    self.search_items.len(),
                    header_h,
                    296.0,
                    240.0,
                    16.0,
                );
                for it in &self.search_items[start..end] {
                    if !it.thumbnail_url.is_empty() {
                        visible.insert(it.thumbnail_url.clone());
                    }
                }
            }
            AppPage::Library => {
                let filter = self.library_filter.to_ascii_lowercase();
                let filtered: Vec<&HistoryEntry> = self
                    .history
                    .iter()
                    .filter(|e| filter.is_empty() || e.title.to_ascii_lowercase().contains(&filter))
                    .collect();
                let (start, end) = Self::visible_grid_range(
                    &self.library_scroll_handle,
                    filtered.len(),
                    80.0,
                    296.0,
                    240.0,
                    16.0,
                );
                for entry in &filtered[start..end] {
                    if !entry.thumbnail_url.is_empty() {
                        visible.insert(entry.thumbnail_url.clone());
                    }
                }
            }
            AppPage::Downloads => {
                let offset_y = f32::from(self.downloads_scroll_handle.offset().y).abs();
                if self.show_cancelled {
                    let cancelled_h = self.cancelled_jobs.len() as f32 * 70.0 + 200.0;
                    if offset_y < cancelled_h {
                        for cj in &self.cancelled_jobs {
                            if !cj.thumbnail_url.is_empty() {
                                visible.insert(cj.thumbnail_url.clone());
                            }
                        }
                    }
                }
                let (start, end) = Self::visible_grid_range(
                    &self.downloads_scroll_handle,
                    self.jobs.len(),
                    80.0,
                    296.0,
                    240.0,
                    16.0,
                );
                for job in &self.jobs[start..end] {
                    if !job.thumbnail_url.is_empty() {
                        visible.insert(job.thumbnail_url.clone());
                    }
                }
            }
            AppPage::Settings => {}
        }

        visible
    }

    pub fn sync_visible_thumbnails(&mut self) {
        let visible = self.visible_thumbnail_urls();
        let to_load: Vec<String> = visible
            .iter()
            .filter(|u| !u.is_empty() && !self.thumbs.contains_key(*u) && !self.thumb_loading.contains(*u))
            .cloned()
            .collect();
        for url in to_load {
            self.request_thumbnail(&url);
        }

        let offscreen: Vec<String> = self
            .thumbs
            .keys()
            .filter(|u| !visible.contains(*u))
            .cloned()
            .collect();
        for url in offscreen {
            if let Some(old) = self.thumbs.remove(&url) {
                self.retired_images.push(old);
            }
        }
    }

    pub fn submit_search_or_url(&mut self) {
        let q = self.search_query.trim().to_string();
        if q.is_empty() {
            return;
        }
        self.search_error = None;
        if q.starts_with("http://") || q.starts_with("https://") {
            self.inspect_url(q);
            return;
        }

        self.settings.recent_searches.retain(|s| s != &q);
        self.settings.recent_searches.insert(0, q.clone());
        self.settings.recent_searches.truncate(6);
        self.persist_settings();

        self.is_searching = true;
        self.is_loading_more = false;
        self.search_items.clear();
        self.seen_ids.clear();
        self.continuation_token = None;
        self.hero_fade.set_target(0.0);

        let filter = self.search_filter;
        let tx = self.tx_events.clone();
        self.tokio_rt.spawn(async move {
            let mut seen = HashSet::new();
            match vloader_core::search::search_initial(&q, filter, &mut seen).await {
                Ok((items, token)) => {
                    let _ = tx.send(AppEvent::SearchResult {
                        items,
                        continuation: token,
                        append: false,
                    });
                }
                Err(e) => {
                    let _ = tx.send(AppEvent::SearchError(e));
                }
            }
        });
    }

    pub fn load_more_search(&mut self) {
        if self.is_loading_more || self.is_searching {
            return;
        }
        let Some(token) = self.continuation_token.clone() else {
            return;
        };
        self.is_loading_more = true;
        let filter = self.search_filter;
        let mut seen = self.seen_ids.clone();
        let tx = self.tx_events.clone();
        self.tokio_rt.spawn(async move {
            match vloader_core::search::search_more(&token, filter, &mut seen).await {
                Ok((items, next_token)) => {
                    let _ = tx.send(AppEvent::SearchResult {
                        items,
                        continuation: next_token,
                        append: true,
                    });
                }
                Err(_) => {
                    let _ = tx.send(AppEvent::SearchResult {
                        items: Vec::new(),
                        continuation: None,
                        append: true,
                    });
                }
            }
        });
    }

    pub fn inspect_url(&mut self, url: String) {
        self.inspect_url_with_override(url, None);
    }

    pub fn inspect_playlist_item(&mut self, item_id: String, url: String) {
        if let Some(InspectorState::Playlist(pl)) = self.inspector.take() {
            self.stashed_playlist = Some(pl);
        }
        self.inspect_url_with_override(url, Some(item_id));
    }

    pub fn cancel_active_inspect(&mut self) {
        if let Some(tok) = self.inspect_cancel.take() {
            tok.cancel();
        }
        self.inspecting_url = false;
        self.gathering_pill_spring.set_target(0.0);
        if self.pending_override_item_id.take().is_some() {
            if let Some(pl) = self.stashed_playlist.take() {
                self.inspector = Some(InspectorState::Playlist(pl));
            }
        }
    }

    fn open_inspector_with_info(&mut self, info: MediaInfo, override_id: Option<String>) {
        self.request_thumbnail(&info.thumbnail_url);
        self.last_entered_video = Some(info.clone());
        if info.is_playlist && override_id.is_none() {
            let selected_ids = info
                .playlist_items
                .iter()
                .filter(|i| !i.is_unavailable)
                .map(|i| i.id.clone())
                .collect();
            self.inspector = Some(InspectorState::Playlist(PlaylistInspector {
                info,
                selected_ids,
                global: PlaylistGlobalConfig::from_settings(&self.settings),
                overrides: HashMap::new(),
                more_options_open: false,
                audio_lang_input: String::new(),
                sub_lang_input: String::new(),
                active_text_field: Some(PlaylistTextField::FilterOrRange),
                filter_or_range: String::new(),
                last_interacted_index: None,
                focused_row_index: Some(0),
                drag_paint_state: None,
                modal_scale: Spring::new(0.94, SpringConfig::SNAPPY),
            }));
            if let Some(InspectorState::Playlist(p)) = &mut self.inspector {
                p.modal_scale.set_target(1.0);
            }
        } else {
            let best_vid = info
                .formats
                .iter()
                .find(|f| f.has_video)
                .map(|f| f.format_id.clone());
            let editable_title = info.title.clone();
            let default_sub = info
                .subtitles
                .iter()
                .find(|s| {
                    let c = s.language_code.to_ascii_lowercase();
                    c == "en" || c.starts_with("en-")
                })
                .or_else(|| info.subtitles.first())
                .map(|s| s.language_code.clone())
                .unwrap_or_else(|| self.settings.default_subtitle_lang.clone());
            let default_selected_subs = info
                .subtitles
                .iter()
                .find(|s| {
                    let c = s.language_code.to_ascii_lowercase();
                    c == "en" || c.starts_with("en-")
                })
                .map(|s| vec![s.language_code.clone()])
                .unwrap_or_default();
            let override_target = override_id.map(|pid| OverrideTarget {
                playlist_item_id: pid,
                selected_count: self
                    .stashed_playlist
                    .as_ref()
                    .map(|pl| pl.selected_ids.len())
                    .unwrap_or(0),
            });
            let mut single = SingleInspector {
                info,
                editable_title,
                title_shake: Spring::new(0.0, SpringConfig::SNAPPY),
                audio_only: false,
                audio_switch_spring: Spring::new(0.0, SpringConfig::LIQUID),
                selected_video_format_id: best_vid,
                selected_audio_ids: Vec::new(),
                selected_subtitles: default_selected_subs,
                embed_all_subs: false,
                recode_compatible: false,
                download_thumbnail: true,
                embed_chapters: true,
                sponsorblock: false,
                skip_intro: false,
                skip_outro: false,
                separate_mp3: false,
                custom_flags: String::new(),
                format_drawer_open: false,
                format_drawer_spring: Spring::new(0.0, SpringConfig::SNAPPY),
                modal_scale: Spring::new(0.94, SpringConfig::SNAPPY),
                transcript_menu_open: false,
                embed_subs_menu_open: false,
                transcript_lang: default_sub,
                transcript_format: "srt".to_string(),
                transcript_strip_timecodes: false,
                transcript_extracting: false,
                override_target,
            };
            single.modal_scale.set_target(1.0);
            self.inspector = Some(InspectorState::Single(single));
        }
        self.sync_visible_thumbnails();
    }

    fn inspect_url_with_override(&mut self, url: String, override_item_id: Option<String>) {
        if let Some(prev) = self.inspect_cancel.take() {
            prev.cancel();
        }
        let key = url.trim().to_string();
        if let Some(cached) = self.inspect_cache.get(&key).cloned() {
            self.inspect_cache_order.retain(|u| u != &key);
            self.inspect_cache_order.push_back(key);
            self.pending_override_item_id = None;
            self.pending_inspect_url = None;
            self.inspecting_url = false;
            self.gathering_pill_spring.set_target(0.0);
            self.search_error = None;
            self.hero_fade.set_target(0.0);
            self.open_inspector_with_info(cached, override_item_id);
            return;
        }
        let cancel = CancellationToken::new();
        self.inspect_cancel = Some(cancel.clone());
        self.pending_override_item_id = override_item_id;
        self.pending_inspect_url = Some(key);
        self.inspecting_url = true;
        self.gathering_pill_spring.set_target(1.0);
        self.search_error = None;
        self.last_entered_video = None;
        self.hero_fade.set_target(0.0);
        let settings = self.settings.clone();
        let tx = self.tx_events.clone();
        self.tokio_rt.spawn(async move {
            match vloader_core::inspect::inspect_url_cancellable(&url, &settings, cancel).await {
                Ok(info) => {
                    let _ = tx.send(AppEvent::InspectSuccess(info));
                }
                Err(e) => {
                    let _ = tx.send(AppEvent::InspectError(e));
                }
            }
        });
    }

    #[allow(dead_code)]
    pub fn quick_download_item(&mut self, item: &SearchItem) {
        let req = DownloadRequest {
            id: uuid::Uuid::new_v4().to_string(),
            title: item.title.clone(),
            url: item.url.clone(),
            thumbnail_url: item.thumbnail_url.clone(),
            channel: item.channel.clone(),
            duration_sec: item.duration_sec,
            output_dir: self.settings.download_dir.clone(),
            video_format_id: None,
            audio_format_ids: Vec::new(),
            container: self.settings.default_video_container.clone(),
            audio_only: false,
            audio_only_format: self.settings.default_audio_format.clone(),
            subtitles: Vec::new(),
            embed_all_subs: false,
            recode_compatible: false,
            download_thumbnail: true,
            embed_chapters: true,
            sponsorblock: false,
            skip_intro: false,
            skip_outro: false,
            separate_mp3: false,
            custom_flags: String::new(),
            is_batch: false,
            is_live: item.is_live,
            is_hls_or_dash: false,
            needs_aac_transcode: false,
            format_selector_override: None,
            format_sort_override: None,
            audio_multistreams: false,
            include_auto_subs_fallback: true,
        };
        self.enqueue_download(req);
    }

    pub fn download_thumbnail_now(&mut self, title: &str, thumb_url: &str) {
        if thumb_url.is_empty() {
            return;
        }
        self.saving_thumb_url = Some(thumb_url.to_string());
        let url = thumb_url.to_string();
        let dir = std::path::PathBuf::from(&self.settings.download_dir);
        let safe_title = vloader_core::storage::sanitize_filename(title);
        let tx = self.tx_events.clone();
        self.tokio_rt.spawn(async move {
            let _ = std::fs::create_dir_all(&dir);
            let Ok(resp) = reqwest::get(&url).await else {
                return;
            };
            let Ok(bytes) = resp.bytes().await else {
                return;
            };
            let out_path = vloader_core::storage::unique_output_path(&dir, &safe_title, "jpg");
            if std::fs::write(&out_path, &bytes).is_ok() {
                let _ = tx.send(AppEvent::ThumbnailSaved(safe_title));
            }
        });
    }

    pub fn pause_job(&mut self, job_id: &str) {
        if let Some(job) = self.jobs.iter_mut().find(|j| j.id == job_id) {
            job.state = DownloadState::Paused;
            job.status_line = "Paused".to_string();
            job.cancel.cancel();
        }
    }

    pub fn cancel_job(&mut self, job_id: &str) {
        if let Some(idx) = self.jobs.iter().position(|j| j.id == job_id) {
            let mut job = self.jobs.remove(idx);
            job.cancel.cancel();
            job.state = DownloadState::Cancelled;
            job.status_line = "Cancelled".to_string();
            self.cancelled_jobs.insert(0, job);
        }
    }

    pub fn retry_cancelled(&mut self, job_id: &str) {
        if let Some(idx) = self.cancelled_jobs.iter().position(|j| j.id == job_id) {
            let mut req = self.cancelled_jobs.remove(idx).request;
            req.id = uuid::Uuid::new_v4().to_string();
            self.enqueue_download(req);
        }
    }

    pub fn remove_cancelled(&mut self, job_id: &str) {
        self.cancelled_jobs.retain(|j| j.id != job_id);
    }

    pub fn resume_job(&mut self, job_id: &str) {
        if let Some(idx) = self.jobs.iter().position(|j| j.id == job_id) {
            let new_id = uuid::Uuid::new_v4().to_string();
            let new_cancel = CancellationToken::new();
            let (tx_prog, mut rx_prog) = tokio::sync::mpsc::unbounded_channel();

            let req = {
                let job = &mut self.jobs[idx];
                job.id = new_id.clone();
                job.state = DownloadState::Downloading;
                job.resume_floor_percent = job.high_water_percent;
                job.status_line = "Resuming...".to_string();
                job.cancel = new_cancel.clone();
                job.request.id = new_id;
                job.request.clone()
            };

            let tx_app = self.tx_events.clone();
            self.tokio_rt.spawn(async move {
                while let Some(prog) = rx_prog.recv().await {
                    let _ = tx_app.send(AppEvent::DownloadProgress(prog));
                }
            });

            let _rt_guard = self.tokio_rt.enter();
            self.coordinator
                .spawn_job(req, self.settings.clone(), new_cancel, tx_prog);
        }
    }

    pub fn extract_transcript_now(
        &mut self,
        url: String,
        title: String,
        lang: String,
        format: String,
        strip_timecodes: bool,
    ) {
        let out_dir = self.settings.download_dir.clone();
        let settings = self.settings.clone();
        let tx = self.tx_events.clone();
        if let Some(InspectorState::Single(s)) = &mut self.inspector {
            s.transcript_extracting = true;
        }
        self.tokio_rt.spawn(async move {
            match vloader_core::downloader::extract_transcript(
                &url,
                &title,
                &lang,
                &format,
                strip_timecodes,
                &out_dir,
                &settings,
            )
            .await
            {
                Ok(path) => {
                    let name = path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("transcript")
                        .to_string();
                    let _ = tx.send(AppEvent::TranscriptSaved(name));
                }
                Err(e) => {
                    let _ = tx.send(AppEvent::TranscriptError(e));
                }
            }
        });
    }

    pub fn enqueue_download(&mut self, req: DownloadRequest) {
        let cancel = CancellationToken::new();
        let (tx_prog, mut rx_prog) = tokio::sync::mpsc::unbounded_channel();

        let job = DownloadJobView {
            id: req.id.clone(),
            title: req.title.clone(),
            url: req.url.clone(),
            thumbnail_url: req.thumbnail_url.clone(),
            channel: req.channel.clone(),
            state: DownloadState::Queued,
            percent: 0.0,
            high_water_percent: 0.0,
            resume_floor_percent: 0.0,
            display_percent: Spring::new(0.0, SpringConfig::GENTLE),
            speed_bps: 0.0,
            eta_sec: None,
            status_line: "Queued...".to_string(),
            output_path: None,
            error_message: None,
            error_hint: None,
            logs: Vec::new(),
            cancel: cancel.clone(),
            request: req.clone(),
        };
        self.request_thumbnail(&req.thumbnail_url);
        self.jobs.insert(0, job);

        let tx_app = self.tx_events.clone();
        self.tokio_rt.spawn(async move {
            while let Some(prog) = rx_prog.recv().await {
                let _ = tx_app.send(AppEvent::DownloadProgress(prog));
            }
        });

        let _rt_guard = self.tokio_rt.enter();
        self.coordinator
            .spawn_job(req, self.settings.clone(), cancel, tx_prog);
    }

    pub fn tick(&mut self) -> bool {
        let now = Instant::now();
        let dt = (now - self.last_frame).as_secs_f32().clamp(0.001, 0.05);
        self.last_frame = now;
        self.time_sec += dt;
        let mut changed = false;

        while let Ok(ev) = self.rx_events.try_recv() {
            changed = true;
            match ev {
                AppEvent::BinariesProbed(status) => self.binary_status = status,
                AppEvent::SearchResult {
                    items,
                    continuation,
                    append,
                } => {
                    self.is_searching = false;
                    self.is_loading_more = false;
                    self.continuation_token = continuation;
                    if !append {
                        self.search_items.clear();
                    }
                    for it in items {
                        if self.seen_ids.insert(it.id.clone()) {
                            self.search_items.push(it);
                        }
                    }
                    self.sync_visible_thumbnails();
                }
                AppEvent::SearchError(e) => {
                    self.is_searching = false;
                    self.is_loading_more = false;
                    self.search_error = Some(e);
                }
                AppEvent::InspectSuccess(info) => {
                    self.inspecting_url = false;
                    self.inspect_cancel = None;
                    self.gathering_pill_spring.set_target(0.0);
                    let req_key = self
                        .pending_inspect_url
                        .take()
                        .unwrap_or_else(|| info.url.trim().to_string());
                    if !info.is_playlist {
                        self.inspect_cache_order.retain(|u| u != &req_key);
                        self.inspect_cache_order.push_back(req_key.clone());
                        self.inspect_cache.insert(req_key, info.clone());
                        while self.inspect_cache_order.len() > 20 {
                            if let Some(oldest) = self.inspect_cache_order.pop_front() {
                                self.inspect_cache.remove(&oldest);
                            }
                        }
                    }
                    let override_id = self.pending_override_item_id.take();
                    self.open_inspector_with_info(info, override_id);
                }
                AppEvent::InspectError(e) => {
                    self.inspecting_url = false;
                    self.inspect_cancel = None;
                    self.gathering_pill_spring.set_target(0.0);
                    if self.pending_override_item_id.take().is_some() {
                        if let Some(pl) = self.stashed_playlist.take() {
                            self.inspector = Some(InspectorState::Playlist(pl));
                        }
                    }
                    if e != "Inspection cancelled" {
                        self.search_error = Some(e);
                    }
                }
                AppEvent::DownloadProgress(p) => {
                    if let Some(idx) = self.jobs.iter().position(|j| j.id == p.job_id) {
                        let job = &mut self.jobs[idx];
                        if let Some(line) = p.log_line {
                            job.logs.push(line);
                            if job.logs.len() > 500 {
                                job.logs.remove(0);
                            }
                        }
                        if job.state == DownloadState::Paused {
                            continue;
                        }
                        if p.percent >= 0.0 {
                            if job.resume_floor_percent > 0.0 {
                                if p.percent >= job.resume_floor_percent {
                                    job.resume_floor_percent = 0.0;
                                    job.percent = p.percent;
                                    job.high_water_percent = job.high_water_percent.max(p.percent);
                                    job.display_percent.set_target(p.percent);
                                }
                            } else {
                                job.percent = p.percent;
                                job.high_water_percent = job.high_water_percent.max(p.percent);
                                job.display_percent.set_target(p.percent);
                            }
                        }
                        if !p.status_line.is_empty() {
                            if job.resume_floor_percent > 0.0
                                && p.percent >= 0.0
                                && p.percent < job.resume_floor_percent
                            {
                                job.status_line = format!(
                                    "Catching up ({:.0}% / {:.0}%)...",
                                    p.percent, job.resume_floor_percent
                                );
                            } else {
                                job.status_line = p.status_line;
                            }
                        }
                        job.state = p.state;
                        if p.speed_bps > 0.0 {
                            job.speed_bps = p.speed_bps;
                        }
                        if p.eta_sec.is_some() {
                            job.eta_sec = p.eta_sec;
                        }
                        if p.output_path.is_some() {
                            job.output_path = p.output_path.clone();
                        }
                        if p.error_message.is_some() {
                            job.error_message = p.error_message;
                        }
                        if p.error_hint.is_some() {
                            job.error_hint = p.error_hint;
                        }

                        if p.state == DownloadState::Cancelled && job.state != DownloadState::Paused
                        {
                            self.jobs.remove(idx);
                        } else if p.state == DownloadState::Completed {
                            let finished = self.jobs.remove(idx);
                            if let Some(path) = &finished.output_path {
                                let size_bytes =
                                    std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
                                let unix = std::time::SystemTime::now()
                                    .duration_since(std::time::UNIX_EPOCH)
                                    .map(|d| d.as_secs())
                                    .unwrap_or(0);
                                let fmt_label = if finished.request.audio_only {
                                    finished.request.audio_only_format.to_uppercase()
                                } else {
                                    finished.request.container.to_uppercase()
                                };
                                let quality_label = finished
                                    .request
                                    .video_format_id
                                    .clone()
                                    .unwrap_or_else(|| {
                                        if finished.request.audio_only {
                                            "Audio".to_string()
                                        } else {
                                            "Best".to_string()
                                        }
                                    });
                                self.history.insert(
                                    0,
                                    HistoryEntry {
                                        id: finished.id.clone(),
                                        title: finished.title.clone(),
                                        url: finished.url.clone(),
                                        file_path: path.clone(),
                                        thumbnail_url: finished.thumbnail_url.clone(),
                                        format_label: fmt_label.clone(),
                                        size_bytes,
                                        completed_at_unix: unix,
                                        duration_sec: finished.request.duration_sec,
                                        channel: finished.channel.clone(),
                                    },
                                );
                                self.persist_history();
                                vloader_core::win32::send_windows_toast(
                                    "Vloader — Download Complete",
                                    &format!(
                                        "{}\nFormat: {} · Quality: {}",
                                        finished.title, fmt_label, quality_label
                                    ),
                                );
                                self.toast = Some(ToastState {
                                    message: format!("Saved {}", finished.title),
                                    created_at: Instant::now(),
                                    pop_spring: {
                                        let mut s = Spring::new(0.0, SpringConfig::SNAPPY);
                                        s.set_target(1.0);
                                        s
                                    },
                                });
                                if self.active_download_count() == 0
                                    && !self.jobs.iter().any(|j| j.state == DownloadState::Failed)
                                {
                                    self.switch_page(AppPage::Library);
                                }
                            }
                        }
                    }
                }
                AppEvent::ThumbnailReady { url, bgra, w, h } => {
                    self.thumb_loading.remove(&url);
                    if self.ambient_bgra.is_none()
                        || self
                            .last_entered_video
                            .as_ref()
                            .map(|v| v.thumbnail_url == url)
                            .unwrap_or(false)
                    {
                        self.ambient_bgra = Some((w, h, bgra.clone()));
                        let eng = WgpuGlassEngine::global().lock().unwrap();
                        if let Some(old) = self.ambient_image.take() {
                            self.retired_images.push(old);
                        }
                        self.ambient_image = eng
                            .render_ambient_backdrop(213, 120, (w, h, &bgra))
                            .or_else(|| bgra_to_render_image(w, h, bgra.clone()));
                    }
                    if let Some(img) = bgra_to_render_image(w, h, bgra) {
                        if let Some(old) = self.thumbs.insert(url, img) {
                            self.retired_images.push(old);
                        }
                        self.sync_visible_thumbnails();
                    }
                }
                AppEvent::ThumbnailFailed(url) => {
                    self.thumb_loading.remove(&url);
                }
                AppEvent::ThumbnailSaved(title) => {
                    self.saving_thumb_url = None;
                    self.toast = Some(ToastState {
                        message: format!("Saved thumbnail: {title}.jpg"),
                        created_at: Instant::now(),
                        pop_spring: {
                            let mut s = Spring::new(0.0, SpringConfig::SNAPPY);
                            s.set_target(1.0);
                            s
                        },
                    });
                }
                AppEvent::TranscriptSaved(name) => {
                    if let Some(InspectorState::Single(s)) = &mut self.inspector {
                        s.transcript_extracting = false;
                        s.transcript_menu_open = false;
                    }
                    self.toast = Some(ToastState {
                        message: format!("Saved transcript: {name}"),
                        created_at: Instant::now(),
                        pop_spring: {
                            let mut s = Spring::new(0.0, SpringConfig::SNAPPY);
                            s.set_target(1.0);
                            s
                        },
                    });
                }
                AppEvent::TranscriptError(e) => {
                    if let Some(InspectorState::Single(s)) = &mut self.inspector {
                        s.transcript_extracting = false;
                    }
                    self.search_error = Some(e);
                }
                AppEvent::UpdateChecked { res, manual } => match res {
                    Ok(UpdateCheckResult::UpToDate { current_version }) => {
                        self.update_state = AppUpdateState::UpToDate(current_version);
                    }
                    Ok(UpdateCheckResult::UpdateAvailable(info)) => {
                        let ver = info.version.clone();
                        self.update_state = AppUpdateState::Available(info);
                        self.toast = Some(ToastState {
                            message: format!("Update v{ver} available in Settings"),
                            created_at: Instant::now(),
                            pop_spring: {
                                let mut s = Spring::new(0.0, SpringConfig::SNAPPY);
                                s.set_target(1.0);
                                s
                            },
                        });
                    }
                    Err(e) => {
                        if manual {
                            self.update_state = AppUpdateState::Error(e);
                        } else {
                            self.update_state = AppUpdateState::Idle;
                        }
                    }
                },
                AppEvent::UpdateProgress { percent, status } => {
                    self.update_state = AppUpdateState::Downloading { percent, status };
                }
                AppEvent::UpdateReadyToRelaunch => {
                    self.should_quit_for_update = true;
                }
                AppEvent::UpdateError(e) => {
                    self.update_state = AppUpdateState::Error(e);
                }
            }
        }

        self.page_transition.step(dt);
        self.dock_halo_spring.step(dt);
        self.hero_fade.step(dt);
        self.gathering_pill_spring.step(dt);
        for (id, sp) in &mut self.card_hover_lift {
            let target = if self.hovered_card_id.as_ref() == Some(id) {
                -6.0
            } else {
                0.0
            };
            sp.set_target(target);
            sp.step(dt);
        }
        self.card_hover_lift
            .retain(|id, sp| self.hovered_card_id.as_ref() == Some(id) || sp.value.abs() > 0.05);

        for (id, sp) in &mut self.del_hover_springs {
            let target = if self.hovered_del_id.as_ref() == Some(id) {
                1.0
            } else {
                0.0
            };
            sp.set_target(target);
            sp.step(dt);
        }
        self.del_hover_springs
            .retain(|id, sp| self.hovered_del_id.as_ref() == Some(id) || sp.value > 0.01);

        for (id, sp) in &mut self.dl_hover_springs {
            let target = if self.hovered_dl_id.as_ref() == Some(id) {
                1.0
            } else {
                0.0
            };
            sp.set_target(target);
            sp.step(dt);
        }
        self.dl_hover_springs
            .retain(|id, sp| self.hovered_dl_id.as_ref() == Some(id) || sp.value > 0.01);

        for job in &mut self.jobs {
            job.display_percent.step(dt);
        }
        if let Some(InspectorState::Single(s)) = &mut self.inspector {
            s.modal_scale.step(dt);
            s.audio_switch_spring.step(dt);
            s.format_drawer_spring.step(dt);
            s.title_shake.step(dt);
        } else if let Some(InspectorState::Playlist(p)) = &mut self.inspector {
            p.modal_scale.step(dt);
        }

        if let Some(t) = &mut self.toast {
            t.pop_spring.step(dt);
            if t.created_at.elapsed() > Duration::from_secs(4) {
                self.toast = None;
            }
        }

        if self.active_page == AppPage::Search
            && self.hero_fade.value > 0.02
            && self.effective_3d_mode() != Spatial3DMode::Off
            && self.hero_last_render.elapsed() >= Duration::from_millis(33)
        {
            self.hero_last_render = Instant::now();
            let mut eng = WgpuGlassEngine::global().lock().unwrap();
            let amb = self
                .ambient_bgra
                .as_ref()
                .map(|(w, h, b)| (*w, *h, b.as_slice()));
            let energy = if self.is_searching { 0.85 } else { 0.15 };
            if let Some(old) = self.hero_sculpture.take() {
                self.retired_images.push(old);
            }
            self.hero_sculpture = eng.render_spatial_sculpture(
                192,
                192,
                self.time_sec,
                self.pointer_uv,
                energy,
                0.0,
                self.settings.glass_dispersion,
                amb,
            );
            if !self.worked_trim_done {
                self.worked_trim_done = true;
            }
        } else {
            if self.hero_fade.value <= 0.02 {
                if let Some(old) = self.hero_sculpture.take() {
                    self.retired_images.push(old);
                }
            }
            if !self.worked_trim_done && self.time_sec > 0.5 {
                self.worked_trim_done = true;
            }
        }

        let active_scroll_bucket = match self.active_page {
            AppPage::Search => (f32::from(self.scroll_handle.offset().y).abs() / 40.0) as i32,
            AppPage::Library => {
                (f32::from(self.library_scroll_handle.offset().y).abs() / 40.0) as i32
            }
            AppPage::Downloads => {
                (f32::from(self.downloads_scroll_handle.offset().y).abs() / 40.0) as i32
            }
            AppPage::Settings => 0,
        };
        let sync_key = (
            self.active_page,
            active_scroll_bucket,
            self.search_items.len(),
            self.history.len(),
            self.jobs.len(),
            self.cancelled_jobs.len(),
            self.library_filter.len(),
            self.show_cancelled || self.inspector.is_some(),
        );
        if sync_key != self.last_thumb_sync_key {
            self.last_thumb_sync_key = sync_key;
            self.sync_visible_thumbnails();
            changed = true;
        }

        if self.active_page == AppPage::Search
            && self.continuation_token.is_some()
            && !self.is_loading_more
            && !self.is_searching
        {
            let offset_y = f32::from(self.scroll_handle.offset().y).abs();
            let max_y = f32::from(self.scroll_handle.max_offset().y).abs();
            if max_y > 100.0 && (max_y - offset_y) < 350.0 {
                self.load_more_search();
                changed = true;
            }
        }
        changed
    }

    pub fn needs_animation_frame(&self) -> bool {
        let hero_active = self.active_page == AppPage::Search
            && self.hero_fade.value > 0.02
            && self.effective_3d_mode() != Spatial3DMode::Off;
        let springs_active = !self.page_transition.is_settled()
            || !self.dock_halo_spring.is_settled()
            || !self.hero_fade.is_settled()
            || !self.gathering_pill_spring.is_settled()
            || self.card_hover_lift.values().any(|s| !s.is_settled())
            || self.del_hover_springs.values().any(|s| !s.is_settled())
            || self.dl_hover_springs.values().any(|s| !s.is_settled())
            || self.jobs.iter().any(|j| !j.display_percent.is_settled());
        let inspector_active = match &self.inspector {
            Some(InspectorState::Single(s)) => {
                !s.modal_scale.is_settled()
                    || !s.audio_switch_spring.is_settled()
                    || !s.format_drawer_spring.is_settled()
                    || !s.title_shake.is_settled()
            }
            Some(InspectorState::Playlist(p)) => !p.modal_scale.is_settled(),
            None => false,
        };
        hero_active
            || springs_active
            || inspector_active
            || self.inspecting_url
            || self.is_searching
            || self.is_loading_more
            || self.active_download_count() > 0
            || self.toast.is_some()
            || !self.retired_images.is_empty()
    }
}
