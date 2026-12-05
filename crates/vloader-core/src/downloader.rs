use std::path::{Path, PathBuf};
use std::sync::Arc;

use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::{mpsc, Semaphore};
use tokio_util::sync::CancellationToken;

use crate::binaries::{detect_hw_encoder, resolve_tool_path};
use crate::inspect::append_cookie_and_js_args;
use crate::process::{spawn_hidden_command, JobObjectGuard};
use crate::storage::{is_safe_media_url, sanitize_filename, unique_output_path};
use crate::system::{check_disk_space_mb, is_metered_connection};
use crate::types::{
    AppSettings, DownloadProgress, DownloadRequest, DownloadState, MeteredPolicy,
    PlaylistAudioMode, PlaylistGlobalConfig, PlaylistItemInfo, PlaylistMode, PlaylistSubMode,
    VideoOverride,
};

pub struct DownloadCoordinator {
    network_pool: Arc<Semaphore>,
    youtube_pool: Arc<Semaphore>,
    ffmpeg_pool: Arc<Semaphore>,
}

impl DownloadCoordinator {
    pub fn new(max_concurrent: u8) -> Self {
        let cap = (max_concurrent.clamp(1, 5)) as usize;
        Self {
            network_pool: Arc::new(Semaphore::new(cap)),
            // Hard domain-level cap: max 2 simultaneous youtube.com / youtu.be jobs
            youtube_pool: Arc::new(Semaphore::new(2)),
            // Stage 2 local FFmpeg post-processing pool
            ffmpeg_pool: Arc::new(Semaphore::new(2)),
        }
    }

    pub fn spawn_job(
        &self,
        req: DownloadRequest,
        settings: AppSettings,
        cancel: CancellationToken,
        tx: mpsc::UnboundedSender<DownloadProgress>,
    ) {
        let net_pool = self.network_pool.clone();
        let yt_pool = self.youtube_pool.clone();
        let ff_pool = self.ffmpeg_pool.clone();

        tokio::spawn(async move {
            run_download_job(req, settings, cancel, net_pool, yt_pool, ff_pool, tx).await;
        });
    }
}

pub fn is_youtube_url(url: &str) -> bool {
    let low = url.to_ascii_lowercase();
    low.contains("youtube.com") || low.contains("youtu.be")
}

pub fn tokenize_flags(raw: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut chars = raw.chars().peekable();

    while let Some(c) = chars.next() {
        match c {
            '\\' if !in_single => {
                if let Some(next) = chars.next() {
                    current.push(next);
                }
            }
            '\'' if !in_double => {
                in_single = !in_single;
            }
            '"' if !in_single => {
                in_double = !in_double;
            }
            c if c.is_whitespace() && !in_single && !in_double => {
                if !current.is_empty() {
                    tokens.push(std::mem::take(&mut current));
                }
            }
            _ => current.push(c),
        }
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    tokens
}

pub fn build_ytdlp_args(
    req: &DownloadRequest,
    settings: &AppSettings,
    output_template: &Path,
    has_aria2c: bool,
) -> Vec<String> {
    let mut args = vec![
        "--newline".to_string(),
        "--no-warnings".to_string(),
        "--progress".to_string(),
        "-o".to_string(),
        output_template.to_string_lossy().to_string(),
    ];

    if let Some(ffmpeg) = resolve_tool_path("ffmpeg") {
        if let Some(parent) = ffmpeg.parent() {
            args.push("--ffmpeg-location".to_string());
            args.push(parent.to_string_lossy().to_string());
        }
    }

    // Format selection
    if req.audio_only {
        args.push("-x".to_string());
        args.push("--audio-format".to_string());
        args.push(req.audio_only_format.clone());
    } else if let Some(custom_f) = &req.format_selector_override {
        if req.audio_multistreams {
            args.push("--audio-multistreams".to_string());
        }
        args.push("-f".to_string());
        args.push(custom_f.clone());
        if let Some(sort_s) = &req.format_sort_override {
            args.push("-S".to_string());
            args.push(sort_s.clone());
        }
        args.push("--merge-output-format".to_string());
        args.push(req.container.clone());
    } else {
        let mut container = req.container.clone();
        if req.audio_format_ids.len() > 1 || !req.subtitles.is_empty() || req.embed_all_subs {
            container = "mkv".to_string();
        }
        let default_chain = if container.eq_ignore_ascii_case("mp4") {
            "bv*[ext=mp4]+ba[ext=m4a]/b[ext=mp4]/bv*+ba/b"
        } else {
            "bv*+ba/b"
        };
        if let Some(vid) = &req.video_format_id {
            if !req.audio_format_ids.is_empty() {
                let audios = req.audio_format_ids.join("+");
                args.push("-f".to_string());
                args.push(format!("{vid}+{audios}/{vid}+ba/{default_chain}"));
            } else {
                args.push("-f".to_string());
                args.push(format!("{vid}+ba/{vid}/{default_chain}"));
            }
        } else {
            args.push("-f".to_string());
            args.push(default_chain.to_string());
        }
        args.push("--merge-output-format".to_string());
        args.push(container);
    }

    let effective_subs: Vec<String> = if !req.subtitles.is_empty() {
        req.subtitles.clone()
    } else if req.embed_all_subs {
        vec!["en.*".to_string()]
    } else {
        Vec::new()
    };
    if !effective_subs.is_empty() {
        args.push("--write-subs".to_string());
        if req.include_auto_subs_fallback {
            args.push("--write-auto-subs".to_string());
        }
        args.push("--sub-langs".to_string());
        args.push(effective_subs.join(","));
        args.push("--embed-subs".to_string());
    }

    if req.download_thumbnail {
        args.push("--write-thumbnail".to_string());
        args.push("--embed-thumbnail".to_string());
    }

    if req.embed_chapters {
        args.push("--embed-chapters".to_string());
    }

    let mut sb_cats = Vec::new();
    if req.sponsorblock {
        sb_cats.extend(["sponsor", "selfpromo", "interaction", "preview", "filler"]);
    }
    if req.skip_intro {
        sb_cats.push("intro");
    }
    if req.skip_outro {
        sb_cats.push("outro");
    }
    if !sb_cats.is_empty() {
        args.push("--sponsorblock-remove".to_string());
        args.push(sb_cats.join(","));
    }

    if req.is_live {
        args.push("--live-from-start".to_string());
    }

    append_cookie_and_js_args(&mut args, settings);

    // Parse user custom flags from both preset and request so we know what user overrode
    let mut user_tokens = tokenize_flags(&settings.custom_preset_flags);
    user_tokens.extend(tokenize_flags(&req.custom_flags));

    let has_user_flag = |flag: &str| user_tokens.iter().any(|t| t == flag);

    // Smart throughput & anti-throttle flags (unless overridden by user custom flags)
    if !has_user_flag("--concurrent-fragments") && !has_user_flag("-N") {
        args.push("--concurrent-fragments".to_string());
        args.push(settings.concurrent_fragments.clamp(1, 8).to_string());
    }
    if !has_user_flag("--http-chunk-size") {
        args.push("--http-chunk-size".to_string());
        args.push("10M".to_string());
    }
    if !has_user_flag("--throttled-rate") {
        args.push("--throttled-rate".to_string());
        args.push("150K".to_string());
    }
    if !has_user_flag("--retries") && !has_user_flag("-R") {
        args.push("--retries".to_string());
        args.push("10".to_string());
    }
    if !has_user_flag("--fragment-retries") {
        args.push("--fragment-retries".to_string());
        args.push("10".to_string());
    }
    if settings.force_ipv4 && !has_user_flag("--force-ipv4") && !has_user_flag("-4") {
        args.push("--force-ipv4".to_string());
    }
    if req.is_batch && !has_user_flag("--sleep-requests") {
        args.push("--sleep-requests".to_string());
        args.push("1".to_string());
        args.push("--min-sleep-interval".to_string());
        args.push("2".to_string());
        args.push("--max-sleep-interval".to_string());
        args.push("5".to_string());
    }
    if settings.use_aria2c
        && has_aria2c
        && !req.is_hls_or_dash
        && !has_user_flag("--downloader")
    {
        args.push("--downloader".to_string());
        args.push("aria2c".to_string());
        args.push("--downloader-args".to_string());
        args.push("aria2c:-x 8 -s 8 -k 1M --min-split-size=1M".to_string());
    }

    // User custom flags appended last so they take precedence
    args.extend(user_tokens);
    args.push("--".to_string());
    args.push(req.url.clone());
    args
}

async fn run_download_job(
    req: DownloadRequest,
    settings: AppSettings,
    cancel: CancellationToken,
    net_pool: Arc<Semaphore>,
    yt_pool: Arc<Semaphore>,
    ff_pool: Arc<Semaphore>,
    tx: mpsc::UnboundedSender<DownloadProgress>,
) {
    let emit = |state: DownloadState,
                percent: f32,
                speed_bps: f64,
                eta_sec: Option<u64>,
                downloaded_bytes: u64,
                total_bytes: Option<u64>,
                status_line: String,
                output_path: Option<String>,
                error_message: Option<String>,
                error_hint: Option<String>,
                log_line: Option<String>| {
        let _ = tx.send(DownloadProgress {
            job_id: req.id.clone(),
            state,
            percent,
            speed_bps,
            eta_sec,
            downloaded_bytes,
            total_bytes,
            status_line,
            output_path,
            error_message,
            error_hint,
            log_line,
        });
    };

    if !is_safe_media_url(&req.url) {
        emit(
            DownloadState::Failed,
            0.0,
            0.0,
            None,
            0,
            None,
            "Invalid media URL".to_string(),
            None,
            Some("Only http:// and https:// URLs are allowed".to_string()),
            None,
            None,
        );
        return;
    }

    let out_dir = PathBuf::from(&req.output_dir);
    if let Err(e) = std::fs::create_dir_all(&out_dir) {
        emit(
            DownloadState::Failed,
            0.0,
            0.0,
            None,
            0,
            None,
            "Failed to create output folder".to_string(),
            None,
            Some(e.to_string()),
            None,
            Some(e.to_string()),
        );
        return;
    }

    if let Err(e) = check_disk_space_mb(&out_dir) {
        emit(
            DownloadState::Failed,
            0.0,
            0.0,
            None,
            0,
            None,
            "Disk space check failed".to_string(),
            None,
            Some(e.clone()),
            Some("Free up at least 80 MB on the target drive and retry.".to_string()),
            Some(e),
        );
        return;
    }

    if is_metered_connection() && settings.metered_policy == MeteredPolicy::PauseAutomatically {
        emit(
            DownloadState::Paused,
            0.0,
            0.0,
            None,
            0,
            None,
            "Paused on metered network".to_string(),
            None,
            None,
            Some("Switch Metered Policy in Settings to Allow or resume manually.".to_string()),
            None,
        );
        return;
    }

    let Some(yt_dlp) = resolve_tool_path("yt-dlp") else {
        emit(
            DownloadState::Failed,
            0.0,
            0.0,
            None,
            0,
            None,
            "yt-dlp.exe not found".to_string(),
            None,
            Some("yt-dlp.exe missing".to_string()),
            Some("Check Diagnostics in Settings.".to_string()),
            None,
        );
        return;
    };

    // Acquire Stage 1 Network Permits
    let _yt_permit = if is_youtube_url(&req.url) {
        match yt_pool.acquire().await {
            Ok(p) => Some(p),
            Err(_) => return,
        }
    } else {
        None
    };

    let net_permit = match net_pool.acquire().await {
        Ok(p) => p,
        Err(_) => return,
    };

    let ext = if req.audio_only {
        req.audio_only_format.clone()
    } else if req.audio_format_ids.len() > 1 {
        "mkv".to_string()
    } else {
        req.container.clone()
    };

    let safe_stem = sanitize_filename(&req.title);
    let target_path = unique_output_path(&out_dir, &safe_stem, &ext);
    let target_stem = target_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(&safe_stem)
        .to_string();
    let template_path = target_path.with_extension("%(ext)s");
    let has_aria2c = resolve_tool_path("aria2c").is_some();

    let mut args = build_ytdlp_args(&req, &settings, &template_path, has_aria2c);

    let (ok, last_err) = run_ytdlp_once(
        &yt_dlp,
        &args,
        &req,
        &settings,
        &cancel,
        &tx,
    )
    .await;

    // Auto-retry without -f constraint if yt-dlp reports "Requested format is not available"
    let (ok, last_err) = if !ok
        && !cancel.is_cancelled()
        && last_err
            .to_ascii_lowercase()
            .contains("requested format is not available")
    {
        emit(
            DownloadState::Downloading,
            0.0,
            0.0,
            None,
            0,
            None,
            "Retrying with automatic best format...".to_string(),
            None,
            None,
            None,
            Some("Format unavailable; retrying without -f constraint".to_string()),
        );
        // Strip -f <expr> and fallback to android_vr,tv,web player clients
        let mut fallback_args = Vec::with_capacity(args.len() + 2);
        let mut skip_next = false;
        let url_last = args.pop();
        for a in args.drain(..) {
            if skip_next {
                skip_next = false;
                continue;
            }
            if a == "-f" {
                skip_next = true;
                continue;
            }
            fallback_args.push(a);
        }
        if crate::downloader::is_youtube_url(&req.url) {
            fallback_args.push("--extractor-args".to_string());
            fallback_args.push("youtube:player_client=android_vr,tv,web".to_string());
        }
        if let Some(u) = url_last {
            fallback_args.push(u);
        }
        run_ytdlp_once(&yt_dlp, &fallback_args, &req, &settings, &cancel, &tx).await
    } else {
        (ok, last_err)
    };

    // Immediately release Stage 1 network permit before Stage 2 FFmpeg post-processing
    drop(net_permit);
    drop(_yt_permit);

    if cancel.is_cancelled() {
        cleanup_failed_or_cancelled_files(&out_dir, &target_stem);
        return;
    }

    if !ok {
        cleanup_failed_or_cancelled_files(&out_dir, &target_stem);
        let hint = if last_err.to_ascii_lowercase().contains("sign in")
            || last_err.to_ascii_lowercase().contains("429")
        {
            Some("Enable browser cookies (Zen/Chrome/Firefox) in Settings to bypass anti-bot/429 limits.".to_string())
        } else {
            None
        };
        emit(
            DownloadState::Failed,
            0.0,
            0.0,
            None,
            0,
            None,
            "Download failed".to_string(),
            None,
            Some(if last_err.is_empty() {
                "yt-dlp exited with non-zero status".to_string()
            } else {
                last_err
            }),
            hint,
            None,
        );
        return;
    }

    let final_path = if target_path.exists() {
        target_path.clone()
    } else {
        find_produced_file(&out_dir, &safe_stem, &ext).unwrap_or(target_path.clone())
    };

    // Stage 2: FFmpeg Post-Processing Pool (compatibility recode / AAC / separate MP3)
    if (req.recode_compatible || req.needs_aac_transcode || req.separate_mp3) && !req.audio_only {
        if let Some(ffmpeg) = resolve_tool_path("ffmpeg") {
            let _ff_permit = ff_pool.acquire().await;
            emit(
                DownloadState::PostProcessing,
                99.0,
                0.0,
                Some(0),
                0,
                None,
                "Merging & optimizing with FFmpeg...".to_string(),
                None,
                None,
                None,
                Some("Stage 2: FFmpeg optimization started".to_string()),
            );

            if req.recode_compatible || req.needs_aac_transcode {
                let opt_path = final_path.with_extension(format!("opt.{ext}"));
                let mut ff_args = vec![
                    "-y".to_string(),
                    "-i".to_string(),
                    final_path.to_string_lossy().to_string(),
                ];
                if req.recode_compatible {
                    let enc = detect_hw_encoder(Some(&ffmpeg)).await;
                    ff_args.extend(["-c:v".to_string(), enc, "-c:a".to_string(), "aac".to_string(), "-b:a".to_string(), "192k".to_string()]);
                } else {
                    ff_args.extend(["-c:v".to_string(), "copy".to_string(), "-c:a".to_string(), "aac".to_string(), "-b:a".to_string(), "192k".to_string()]);
                }
                ff_args.push(opt_path.to_string_lossy().to_string());

                let mut ff_cmd = spawn_hidden_command(&ffmpeg);
                ff_cmd.args(&ff_args);
                if let Ok(ff_child) = ff_cmd.spawn() {
                    JobObjectGuard::global().assign_child(&ff_child);
                    if let Ok(out) = ff_child.wait_with_output().await {
                        if out.status.success() && opt_path.exists() {
                            let _ = std::fs::remove_file(&final_path);
                            let _ = std::fs::rename(&opt_path, &final_path);
                        } else if opt_path.exists() {
                            let _ = std::fs::remove_file(&opt_path);
                        }
                    } else if opt_path.exists() {
                        let _ = std::fs::remove_file(&opt_path);
                    }
                }
            }

            if req.separate_mp3 {
                let mp3_path = final_path.with_extension("mp3");
                let mut mp3_cmd = spawn_hidden_command(&ffmpeg);
                mp3_cmd.args([
                    "-y",
                    "-i",
                    &final_path.to_string_lossy(),
                    "-vn",
                    "-acodec",
                    "libmp3lame",
                    "-b:a",
                    "192k",
                    &mp3_path.to_string_lossy(),
                ]);
                if let Ok(c) = mp3_cmd.spawn() {
                    JobObjectGuard::global().assign_child(&c);
                    let _ = c.wait_with_output().await;
                }
            }
        }
    }

    // Delete embedded-only sidecar files (thumbnails, subtitles) left behind after embedding
    cleanup_embedded_sidecars(&out_dir, &target_stem, &final_path);

    let size_bytes = std::fs::metadata(&final_path).map(|m| m.len()).unwrap_or(0);
    emit(
        DownloadState::Completed,
        100.0,
        0.0,
        Some(0),
        size_bytes,
        Some(size_bytes),
        "Completed".to_string(),
        Some(final_path.to_string_lossy().to_string()),
        None,
        None,
        Some(format!("Saved to {}", final_path.display())),
    );
}

async fn run_ytdlp_once(
    yt_dlp: &Path,
    args: &[String],
    req: &DownloadRequest,
    settings: &AppSettings,
    cancel: &CancellationToken,
    tx: &mpsc::UnboundedSender<DownloadProgress>,
) -> (bool, String) {
    let _ = tx.send(DownloadProgress {
        job_id: req.id.clone(),
        state: DownloadState::Downloading,
        percent: 0.0,
        speed_bps: 0.0,
        eta_sec: None,
        downloaded_bytes: 0,
        total_bytes: None,
        status_line: format!("Downloading fragments ({}x)...", settings.concurrent_fragments),
        output_path: None,
        error_message: None,
        error_hint: None,
        log_line: Some(format!("> yt-dlp {}", args.join(" "))),
    });

    let mut cmd = spawn_hidden_command(yt_dlp);
    cmd.args(args)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return (false, e.to_string()),
    };
    JobObjectGuard::global().assign_child(&child);

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let tx_err = tx.clone();
    let id_err = req.id.clone();
    let err_task = tokio::spawn(async move {
        let mut last_err = String::new();
        if let Some(se) = stderr {
            let mut reader = BufReader::new(se).lines();
            while let Ok(Some(line)) = reader.next_line().await {
                last_err = line.clone();
                let _ = tx_err.send(DownloadProgress {
                    job_id: id_err.clone(),
                    state: DownloadState::Downloading,
                    percent: -1.0,
                    speed_bps: 0.0,
                    eta_sec: None,
                    downloaded_bytes: 0,
                    total_bytes: None,
                    status_line: String::new(),
                    output_path: None,
                    error_message: None,
                    error_hint: None,
                    log_line: Some(line),
                });
            }
        }
        last_err
    });

    if let Some(so) = stdout {
        let mut reader = BufReader::new(so).lines();
        loop {
            tokio::select! {
                _ = cancel.cancelled() => {
                    let _ = child.kill().await;
                    let _ = child.wait().await;
                    let _ = tx.send(DownloadProgress {
                        job_id: req.id.clone(),
                        state: DownloadState::Cancelled,
                        percent: 0.0,
                        speed_bps: 0.0,
                        eta_sec: None,
                        downloaded_bytes: 0,
                        total_bytes: None,
                        status_line: "Cancelled".to_string(),
                        output_path: None,
                        error_message: None,
                        error_hint: None,
                        log_line: Some("Cancelled by user".to_string()),
                    });
                    return (false, "Cancelled".to_string());
                }
                line = reader.next_line() => {
                    match line {
                        Ok(Some(l)) => {
                            let (pct, speed, eta, status) = parse_ytdlp_progress(&l, settings.concurrent_fragments);
                            let _ = tx.send(DownloadProgress {
                                job_id: req.id.clone(),
                                state: DownloadState::Downloading,
                                percent: pct,
                                speed_bps: speed,
                                eta_sec: eta,
                                downloaded_bytes: 0,
                                total_bytes: None,
                                status_line: status,
                                output_path: None,
                                error_message: None,
                                error_hint: None,
                                log_line: Some(l),
                            });
                        }
                        Ok(None) => break,
                        Err(_) => break,
                    }
                }
            }
        }
    }

    let status = child.wait().await;
    let last_err = err_task.await.unwrap_or_default();
    let ok = matches!(status, Ok(s) if s.success());
    (ok, last_err)
}

fn cleanup_failed_or_cancelled_files(dir: &Path, target_stem: &str) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let prefix = format!("{target_stem}.");
    for e in entries.flatten() {
        let p = e.path();
        if !p.is_file() {
            continue;
        }
        let Some(fname) = p.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if !fname.starts_with(&prefix) {
            continue;
        }
        for attempt in 0..3 {
            if std::fs::remove_file(&p).is_ok() {
                break;
            }
            if attempt < 2 {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        }
    }
}

fn cleanup_embedded_sidecars(dir: &Path, stem: &str, final_path: &Path) {
    let sidecar_exts = ["jpg", "jpeg", "webp", "png", "srt", "vtt", "ass", "lrc"];
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p == final_path || !p.is_file() {
            continue;
        }
        let Some(fname) = p.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if !fname.starts_with(stem) {
            continue;
        }
        if let Some(ext) = p.extension().and_then(|s| s.to_str()) {
            if sidecar_exts.iter().any(|x| ext.eq_ignore_ascii_case(x)) {
                let _ = std::fs::remove_file(&p);
            }
        }
    }
}

fn find_produced_file(dir: &Path, stem: &str, preferred_ext: &str) -> Option<PathBuf> {
    let preferred = dir.join(format!("{stem}.{preferred_ext}"));
    if preferred.exists() {
        return Some(preferred);
    }
    let entries = std::fs::read_dir(dir).ok()?;
    for e in entries.flatten() {
        let p = e.path();
        if let Some(name) = p.file_stem().and_then(|s| s.to_str()) {
            if name.starts_with(stem) {
                return Some(p);
            }
        }
    }
    None
}

fn parse_speed_str(s: &str) -> Option<f64> {
    let s = s.trim();
    let (num_str, mult) = if let Some(n) = s.strip_suffix("GiB/s") {
        (n, 1024.0 * 1024.0 * 1024.0)
    } else if let Some(n) = s.strip_suffix("MiB/s") {
        (n, 1024.0 * 1024.0)
    } else if let Some(n) = s.strip_suffix("KiB/s") {
        (n, 1024.0)
    } else if let Some(n) = s.strip_suffix("GB/s") {
        (n, 1_000_000_000.0)
    } else if let Some(n) = s.strip_suffix("MB/s") {
        (n, 1_000_000.0)
    } else if let Some(n) = s.strip_suffix("KB/s") {
        (n, 1_000.0)
    } else if let Some(n) = s.strip_suffix("B/s") {
        (n, 1.0)
    } else {
        return None;
    };
    num_str.trim().parse::<f64>().ok().map(|v| v * mult)
}

fn parse_eta_str(s: &str) -> Option<u64> {
    let parts: Vec<u64> = s
        .trim()
        .split(':')
        .filter_map(|p| p.parse::<u64>().ok())
        .collect();
    match parts.as_slice() {
        [m, s] => Some(m * 60 + s),
        [h, m, s] => Some(h * 3600 + m * 60 + s),
        _ => None,
    }
}

fn parse_ytdlp_progress(line: &str, frags: u8) -> (f32, f64, Option<u64>, String) {
    if line.contains("[youtube]") && line.contains("Solving") {
        return (-1.0, 0.0, None, "[JS] Solving player challenge...".to_string());
    }
    if line.contains("[Merger]") || line.contains("[ExtractAudio]") || line.contains("Merging") {
        return (98.0, 0.0, Some(0), "Merging & optimizing with FFmpeg...".to_string());
    }
    if line.starts_with("[download]") && line.contains('%') {
        let mut pct = -1.0f32;
        let mut speed = 0.0f64;
        let mut eta: Option<u64> = None;
        let tokens: Vec<&str> = line.split_whitespace().collect();
        for (i, part) in tokens.iter().enumerate() {
            if pct < 0.0 {
                if let Some(stripped) = part.strip_suffix('%') {
                    if let Ok(v) = stripped.parse::<f32>() {
                        pct = v.clamp(0.0, 100.0);
                    }
                }
            }
            if *part == "at" {
                if let Some(sp) = tokens.get(i + 1) {
                    if let Some(bps) = parse_speed_str(sp) {
                        speed = bps;
                    }
                }
            }
            if *part == "ETA" {
                if let Some(et) = tokens.get(i + 1) {
                    eta = parse_eta_str(et);
                }
            }
        }
        return (
            pct,
            speed,
            eta,
            format!("Downloading fragments ({frags}x)..."),
        );
    }
    (-1.0, 0.0, None, String::new())
}

pub fn strip_subtitle_timecodes(raw: &str) -> String {
    let mut lines = Vec::new();
    let mut prev = String::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed == "WEBVTT"
            || trimmed.starts_with("Kind:")
            || trimmed.starts_with("Language:")
            || trimmed.chars().all(|c| c.is_ascii_digit())
            || trimmed.contains("-->")
        {
            continue;
        }
        let mut clean = String::with_capacity(trimmed.len());
        let mut in_tag = false;
        for ch in trimmed.chars() {
            match ch {
                '<' => in_tag = true,
                '>' => in_tag = false,
                _ if !in_tag => clean.push(ch),
                _ => {}
            }
        }
        let clean = clean.trim().to_string();
        if !clean.is_empty() && clean != prev {
            prev = clean.clone();
            lines.push(clean);
        }
    }
    lines.join("\n")
}

pub async fn extract_transcript(
    url: &str,
    title: &str,
    lang: &str,
    format: &str,
    strip_timecodes: bool,
    output_dir: &str,
    settings: &AppSettings,
) -> Result<PathBuf, String> {
    if !is_safe_media_url(url) {
        return Err("Only http:// and https:// URLs are allowed".to_string());
    }
    let yt_dlp = resolve_tool_path("yt-dlp").ok_or_else(|| "yt-dlp.exe not found".to_string())?;
    let out_dir = PathBuf::from(output_dir);
    std::fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
    let safe_stem = sanitize_filename(title);
    let sub_fmt = if format.eq_ignore_ascii_case("vtt") {
        "vtt"
    } else {
        "srt"
    };
    let tmp_stem = out_dir.join(format!("{safe_stem}.transcript_tmp"));
    let mut args = vec![
        "--skip-download".to_string(),
        "--write-subs".to_string(),
        "--write-auto-subs".to_string(),
        "--sub-langs".to_string(),
        lang.to_string(),
        "--sub-format".to_string(),
        sub_fmt.to_string(),
        "-o".to_string(),
        format!("{}.%(ext)s", tmp_stem.display()),
    ];
    append_cookie_and_js_args(&mut args, settings);
    args.push("--".to_string());
    args.push(url.to_string());

    let mut cmd = spawn_hidden_command(&yt_dlp);
    cmd.args(&args);
    let child = cmd.spawn().map_err(|e| e.to_string())?;
    JobObjectGuard::global().assign_child(&child);
    let out = child.wait_with_output().await.map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).to_string());
    }

    let prefix = format!("{safe_stem}.transcript_tmp");
    let found = std::fs::read_dir(&out_dir)
        .ok()
        .and_then(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .find(|p| {
                    p.file_name()
                        .and_then(|n| n.to_str())
                        .map(|n| n.starts_with(&prefix))
                        .unwrap_or(false)
                })
        })
        .ok_or_else(|| "No transcript/subtitles available for this language".to_string())?;

    let target_ext = if format.eq_ignore_ascii_case("txt") {
        "txt"
    } else {
        sub_fmt
    };
    let final_path = unique_output_path(&out_dir, &format!("{safe_stem} - transcript"), target_ext);
    if strip_timecodes || target_ext == "txt" {
        let raw = std::fs::read_to_string(&found).map_err(|e| e.to_string())?;
        let stripped = strip_subtitle_timecodes(&raw);
        std::fs::write(&final_path, stripped).map_err(|e| e.to_string())?;
        let _ = std::fs::remove_file(&found);
    } else {
        std::fs::rename(&found, &final_path).map_err(|e| e.to_string())?;
    }
    Ok(final_path)
}

pub fn parse_index_range(input: &str, max_len: usize) -> Option<Vec<usize>> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut indices = Vec::new();
    for part in trimmed.split(',') {
        let p = part.trim();
        if p.is_empty() {
            continue;
        }
        if let Some((a, b)) = p.split_once('-') {
            let start = a.trim().parse::<usize>().ok()?;
            let end = b.trim().parse::<usize>().ok()?;
            if start == 0 || end == 0 {
                return None;
            }
            let (lo, hi) = if start <= end { (start, end) } else { (end, start) };
            for i in lo..=hi {
                if i <= max_len {
                    indices.push(i - 1);
                }
            }
        } else {
            let single = p.parse::<usize>().ok()?;
            if single == 0 {
                return None;
            }
            if single <= max_len {
                indices.push(single - 1);
            }
        }
    }
    if indices.is_empty() {
        None
    } else {
        indices.sort_unstable();
        indices.dedup();
        Some(indices)
    }
}

pub fn compile_playlist_item_request(
    item: &PlaylistItemInfo,
    global: &PlaylistGlobalConfig,
    override_cfg: Option<&VideoOverride>,
    output_dir: &str,
) -> DownloadRequest {
    if let Some(ov) = override_cfg {
        return DownloadRequest {
            id: uuid::Uuid::new_v4().to_string(),
            title: ov.title.clone(),
            url: item.url.clone(),
            thumbnail_url: item.thumbnail_url.clone(),
            channel: item.channel.clone(),
            duration_sec: item.duration_sec,
            output_dir: output_dir.to_string(),
            video_format_id: ov.video_format_id.clone(),
            audio_format_ids: ov.audio_format_ids.clone(),
            container: ov.container.clone(),
            audio_only: ov.audio_only,
            audio_only_format: ov.container.clone(),
            subtitles: ov.subtitles.clone(),
            embed_all_subs: ov.embed_all_subs,
            recode_compatible: ov.recode_compatible,
            download_thumbnail: ov.download_thumbnail,
            embed_chapters: ov.embed_chapters,
            sponsorblock: ov.sponsorblock,
            skip_intro: ov.skip_intro,
            skip_outro: ov.skip_outro,
            separate_mp3: ov.separate_mp3,
            custom_flags: ov.custom_flags.clone(),
            is_batch: true,
            is_live: false,
            is_hls_or_dash: false,
            needs_aac_transcode: false,
            format_selector_override: None,
            format_sort_override: None,
            audio_multistreams: ov.audio_format_ids.len() > 1,
            include_auto_subs_fallback: true,
        };
    }

    let audio_only = global.mode == PlaylistMode::AudioOnly;
    let container = global.effective_container();
    let (format_selector_override, audio_multistreams) = if audio_only {
        (None, false)
    } else {
        match &global.audio_tracks {
            PlaylistAudioMode::DefaultBest => (Some("bv*+ba/b".to_string()), false),
            PlaylistAudioMode::AllAvailable => (
                Some("bv*+mergeall[vcodec=none]/bv*+ba/b".to_string()),
                true,
            ),
            PlaylistAudioMode::PreferredLanguages(langs) if !langs.is_empty() => {
                let re = format!("^({})", langs.join("|"));
                (
                    Some(format!(
                        "bv*+mergeall[vcodec=none][language~={re}]/bv*+ba/b"
                    )),
                    true,
                )
            }
            _ => (Some("bv*+ba/b".to_string()), false),
        }
    };

    let mut sort_parts = Vec::new();
    if let Some(cap) = global.quality.res_cap() {
        sort_parts.push(format!("res:{cap}"));
    }
    if global.recode_compatible {
        sort_parts.push("codec:avc:m4a".to_string());
    }
    let format_sort_override = if sort_parts.is_empty() {
        None
    } else {
        Some(sort_parts.join(","))
    };

    let (embed_all_subs, subtitles) = match &global.subtitles {
        PlaylistSubMode::None => (false, Vec::new()),
        PlaylistSubMode::EmbedAll | PlaylistSubMode::English => (false, vec!["en.*".to_string()]),
        PlaylistSubMode::PreferredLanguages(langs) => (
            false,
            langs.iter().map(|l| format!("{l}.*")).collect(),
        ),
    };

    DownloadRequest {
        id: uuid::Uuid::new_v4().to_string(),
        title: item.title.clone(),
        url: item.url.clone(),
        thumbnail_url: item.thumbnail_url.clone(),
        channel: item.channel.clone(),
        duration_sec: item.duration_sec,
        output_dir: output_dir.to_string(),
        video_format_id: None,
        audio_format_ids: Vec::new(),
        container: container.clone(),
        audio_only,
        audio_only_format: global.audio_format.clone(),
        subtitles,
        embed_all_subs,
        recode_compatible: global.recode_compatible,
        download_thumbnail: global.download_thumbnail,
        embed_chapters: global.embed_chapters,
        sponsorblock: global.sponsorblock,
        skip_intro: global.skip_intro,
        skip_outro: global.skip_outro,
        separate_mp3: global.separate_mp3,
        custom_flags: global.custom_flags.clone(),
        is_batch: true,
        is_live: false,
        is_hls_or_dash: false,
        needs_aac_transcode: false,
        format_selector_override,
        format_sort_override,
        audio_multistreams,
        include_auto_subs_fallback: global.include_auto_subs_fallback,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cli_flag_precedence() {
        let mut settings = AppSettings::default();
        settings.concurrent_fragments = 6;
        settings.force_ipv4 = true;
        settings.custom_preset_flags = "--concurrent-fragments 2".to_string();

        let req = DownloadRequest {
            id: "1".into(),
            title: "Test".into(),
            url: "https://youtube.com/watch?v=123".into(),
            thumbnail_url: "".into(),
            channel: "".into(),
            duration_sec: 10,
            output_dir: ".".into(),
            video_format_id: Some("137".into()),
            audio_format_ids: vec!["140".into()],
            container: "mp4".into(),
            audio_only: false,
            audio_only_format: "mp3".into(),
            subtitles: vec![],
            embed_all_subs: false,
            recode_compatible: false,
            download_thumbnail: true,
            embed_chapters: true,
            sponsorblock: false,
            skip_intro: false,
            skip_outro: false,
            separate_mp3: false,
            custom_flags: "--http-chunk-size \"4M\"".into(),
            is_batch: false,
            is_live: false,
            is_hls_or_dash: false,
            needs_aac_transcode: false,
            format_selector_override: None,
            format_sort_override: None,
            audio_multistreams: false,
            include_auto_subs_fallback: true,
        };

        let args = build_ytdlp_args(&req, &settings, Path::new("out.%(ext)s"), false);
        assert_eq!(
            args.iter().filter(|a| a.as_str() == "--concurrent-fragments").count(),
            1
        );
        assert!(args.windows(2).any(|w| w == ["--concurrent-fragments", "2"]));
        assert_eq!(
            args.iter().filter(|a| a.as_str() == "--http-chunk-size").count(),
            1
        );
        assert!(args.windows(2).any(|w| w == ["--http-chunk-size", "4M"]));
    }

    #[test]
    fn test_parse_ytdlp_speed_and_eta() {
        let line = "[download]  42.3% of ~120.50MiB at  4.82MiB/s ETA 00:14 (frag 12/30)";
        let (pct, speed, eta, _) = parse_ytdlp_progress(line, 6);
        assert!((pct - 42.3).abs() < 0.01);
        assert!((speed - 4.82 * 1024.0 * 1024.0).abs() < 100.0);
        assert_eq!(eta, Some(14));
    }

    #[test]
    fn test_parse_index_range() {
        assert_eq!(parse_index_range("1-3, 5, 8-6", 10), Some(vec![0, 1, 2, 4, 5, 6, 7]));
        assert_eq!(parse_index_range("hello world", 10), None);
        assert_eq!(parse_index_range("0-5", 10), None);
    }

    #[test]
    fn test_playlist_4k_multi_audio_fallback_compilation() {
        let item = PlaylistItemInfo {
            id: "v1".into(),
            index: 1,
            title: "Demo".into(),
            url: "https://youtube.com/watch?v=v1".into(),
            thumbnail_url: "".into(),
            duration_sec: 60,
            channel: "Ch".into(),
            is_unavailable: false,
        };
        let mut global = PlaylistGlobalConfig::from_settings(&AppSettings::default());
        global.quality = crate::types::PlaylistQuality::Max2160p;
        global.audio_tracks = PlaylistAudioMode::PreferredLanguages(vec!["en".into(), "hi".into()]);
        global.recode_compatible = true;

        let req = compile_playlist_item_request(&item, &global, None, ".");
        assert_eq!(req.container, "mkv");
        assert!(req.audio_multistreams);
        assert_eq!(req.format_sort_override.as_deref(), Some("res:2160,codec:avc:m4a"));
        let args = build_ytdlp_args(&req, &AppSettings::default(), Path::new("out.%(ext)s"), false);
        assert!(args.contains(&"--audio-multistreams".to_string()));
        assert!(args.windows(2).any(|w| w == ["-S", "res:2160,codec:avc:m4a"]));
    }

    #[test]
    fn test_cleanup_failed_or_cancelled_files() {
        let dir = std::env::temp_dir().join(format!("vloader_cleanup_test_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let files = [
            "My Video.mp4.part",
            "My Video.f137.mp4",
            "My Video.mp4.ytdl",
            "My Video.en.vtt",
            "My Video.webp",
            "My Video 2.mp4",
            "Other.mp4",
        ];
        for f in &files {
            std::fs::write(dir.join(f), b"test").unwrap();
        }
        cleanup_failed_or_cancelled_files(&dir, "My Video");
        assert!(!dir.join("My Video.mp4.part").exists());
        assert!(!dir.join("My Video.f137.mp4").exists());
        assert!(!dir.join("My Video.mp4.ytdl").exists());
        assert!(!dir.join("My Video.en.vtt").exists());
        assert!(!dir.join("My Video.webp").exists());
        assert!(dir.join("My Video 2.mp4").exists());
        assert!(dir.join("Other.mp4").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
