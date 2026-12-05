use std::collections::BTreeMap;

use serde_json::Value;
use tokio_util::sync::CancellationToken;

use crate::binaries::{detect_js_runtime_spec, resolve_tool_path, resolve_zen_profile};
use crate::process::{spawn_hidden_command, JobObjectGuard};
use crate::types::{
    AppSettings, AudioTrack, MediaInfo, PlaylistItemInfo, StreamFormat, SubtitleTrack,
};

pub fn resolve_filesize_hierarchical(
    filesize: Option<u64>,
    filesize_approx: Option<u64>,
    tbr_kbps: f64,
    duration_sec: u64,
) -> (Option<u64>, bool) {
    if let Some(exact) = filesize.filter(|&b| b > 0) {
        return (Some(exact), false);
    }
    if let Some(approx) = filesize_approx.filter(|&b| b > 0) {
        return (Some(approx), true);
    }
    if tbr_kbps > 0.0 && duration_sec > 0 {
        let est = ((tbr_kbps * 1000.0 / 8.0) * duration_sec as f64) as u64;
        if est > 0 {
            return (Some(est), true);
        }
    }
    (None, false)
}

pub fn codec_compatibility_rank(vcodec: &str, acodec: &str) -> u8 {
    let v = vcodec.to_ascii_lowercase();
    let a = acodec.to_ascii_lowercase();
    if v.contains("avc1") || v.contains("h264") {
        if a.contains("mp4a") || a.contains("aac") || a == "none" || a.is_empty() {
            return 3;
        }
        return 2;
    }
    if v.contains("vp9") || v.contains("vp09") {
        return 2;
    }
    if v.contains("av01") || v.contains("av1") {
        return 1;
    }
    0
}

pub fn append_cookie_and_js_args(args: &mut Vec<String>, settings: &AppSettings) {
    let browser = settings.cookie_browser.trim();
    if !browser.is_empty() && !browser.eq_ignore_ascii_case("None") {
        if browser.eq_ignore_ascii_case("Zen") {
            if let Some(profile) = resolve_zen_profile() {
                args.push("--cookies-from-browser".to_string());
                args.push(format!("firefox:{}", profile.display()));
            }
        } else {
            args.push("--cookies-from-browser".to_string());
            args.push(browser.to_ascii_lowercase());
        }
    }
    if let Some((rt, path)) = detect_js_runtime_spec() {
        args.push("--js-runtimes".to_string());
        args.push(format!("{rt}:{}", path.display()));
        args.push("--remote-components".to_string());
        args.push("ejs:github".to_string());
    }
}

pub async fn inspect_url(url: &str, settings: &AppSettings) -> Result<MediaInfo, String> {
    inspect_url_cancellable(url, settings, CancellationToken::new()).await
}

pub async fn inspect_url_cancellable(
    url: &str,
    settings: &AppSettings,
    cancel: CancellationToken,
) -> Result<MediaInfo, String> {
    if !crate::storage::is_safe_media_url(url) {
        return Err("Only http:// and https:// URLs are allowed".to_string());
    }
    let yt_dlp = resolve_tool_path("yt-dlp")
        .ok_or_else(|| "yt-dlp.exe not found. Check Diagnostics in Settings.".to_string())?;

    let mut args = vec![
        "--dump-single-json".to_string(),
        "--no-warnings".to_string(),
        "--flat-playlist".to_string(),
    ];
    if settings.force_ipv4 {
        args.push("--force-ipv4".to_string());
    }
    append_cookie_and_js_args(&mut args, settings);
    args.push("--".to_string());
    args.push(url.to_string());

    let mut cmd = spawn_hidden_command(&yt_dlp);
    cmd.args(&args)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());

    let child = cmd
        .spawn()
        .map_err(|e| format!("Failed to spawn yt-dlp: {e}"))?;
    JobObjectGuard::global().assign_child(&child);

    let out = tokio::select! {
        _ = cancel.cancelled() => {
            return Err("Inspection cancelled".to_string());
        }
        res = child.wait_with_output() => {
            res.map_err(|e| format!("yt-dlp inspect failed: {e}"))?
        }
    };

    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(classify_inspect_error(&stderr));
    }

    let val: Value = serde_json::from_slice(&out.stdout)
        .map_err(|_| "This URL contains no video".to_string())?;

    parse_media_info(&val, url)
}

pub fn classify_inspect_error(stderr: &str) -> String {
    let low = stderr.to_ascii_lowercase();
    if low.contains("drm")
        || low.contains("private video")
        || low.contains("sign in to confirm")
        || low.contains("members-only")
    {
        return "Can't download with this app (DRM/Private)".to_string();
    }
    if low.contains("unsupported url") || low.contains("no video formats") {
        return "This URL contains no video".to_string();
    }
    let first_line = stderr.lines().find(|l| !l.trim().is_empty()).unwrap_or("Inspection failed");
    first_line.to_string()
}

pub fn parse_media_info(val: &Value, original_url: &str) -> Result<MediaInfo, String> {
    let is_playlist = val.get("_type").and_then(|v| v.as_str()) == Some("playlist")
        || val.get("entries").and_then(|e| e.as_array()).is_some();

    let id = val
        .get("id")
        .and_then(|v| v.as_str())
        .unwrap_or("unknown")
        .to_string();
    let title = val
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("Untitled")
        .to_string();
    let thumbnail_url = val
        .get("thumbnail")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let duration_sec = val
        .get("duration")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0) as u64;
    let channel = val
        .get("uploader")
        .or_else(|| val.get("channel"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let is_live = val
        .get("is_live")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    if is_playlist {
        let mut playlist_items = Vec::new();
        if let Some(entries) = val.get("entries").and_then(|e| e.as_array()) {
            for (idx, e) in entries.iter().enumerate() {
                let item_id = e
                    .get("id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let item_url = e
                    .get("url")
                    .or_else(|| e.get("webpage_url"))
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| format!("https://www.youtube.com/watch?v={item_id}"));
                let item_title = e
                    .get("title")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Untitled")
                    .to_string();
                let item_thumb = e
                    .get("thumbnail")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| format!("https://i.ytimg.com/vi/{item_id}/hqdefault.jpg"));
                let item_dur = e.get("duration").and_then(|v| v.as_f64()).unwrap_or(0.0) as u64;
                let item_ch = e
                    .get("uploader")
                    .or_else(|| e.get("channel"))
                    .and_then(|v| v.as_str())
                    .unwrap_or(&channel)
                    .to_string();
                let is_unavailable = item_title.eq_ignore_ascii_case("[Deleted video]")
                    || item_title.eq_ignore_ascii_case("[Private video]")
                    || item_title.eq_ignore_ascii_case("[Unavailable video]");
                playlist_items.push(PlaylistItemInfo {
                    id: item_id,
                    index: idx + 1,
                    title: item_title,
                    url: item_url,
                    thumbnail_url: item_thumb,
                    duration_sec: item_dur,
                    channel: item_ch,
                    is_unavailable,
                });
            }
        }
        return Ok(MediaInfo {
            id,
            title,
            url: original_url.to_string(),
            thumbnail_url,
            duration_sec,
            channel,
            is_live: false,
            is_playlist: true,
            formats: Vec::new(),
            audio_tracks: Vec::new(),
            subtitles: Vec::new(),
            playlist_items,
        });
    }

    let mut formats = Vec::new();
    let mut audio_map: BTreeMap<String, AudioTrack> = BTreeMap::new();

    if let Some(arr) = val.get("formats").and_then(|f| f.as_array()) {
        for f in arr {
            let format_id = f
                .get("format_id")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if format_id.is_empty() {
                continue;
            }
            let ext = f
                .get("ext")
                .and_then(|v| v.as_str())
                .unwrap_or("mp4")
                .to_string();
            if ext == "mhtml" {
                continue;
            }
            let vcodec = f
                .get("vcodec")
                .and_then(|v| v.as_str())
                .unwrap_or("none")
                .to_string();
            let acodec = f
                .get("acodec")
                .and_then(|v| v.as_str())
                .unwrap_or("none")
                .to_string();
            let format_note = f
                .get("format_note")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if vcodec == "images" || format_note.to_ascii_lowercase().contains("storyboard") {
                continue;
            }
            let has_video = vcodec != "none" && !vcodec.is_empty();
            let has_audio = acodec != "none" && !acodec.is_empty();
            if !has_video && !has_audio {
                continue;
            }

            let width = f.get("width").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            let height = f.get("height").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            let fps = f.get("fps").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
            let tbr_kbps = f.get("tbr").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let filesize = f.get("filesize").and_then(|v| v.as_u64());
            let filesize_approx = f.get("filesize_approx").and_then(|v| v.as_u64());
            let (size_bytes, is_estimated) = if is_live {
                (None, false)
            } else {
                resolve_filesize_hierarchical(filesize, filesize_approx, tbr_kbps, duration_sec)
            };

            let protocol = f.get("protocol").and_then(|v| v.as_str()).unwrap_or("");
            let is_hls_or_dash = protocol.contains("m3u8") || protocol.contains("dash");

            let resolution = if height > 0 {
                format!("{height}p")
            } else if has_video {
                "Video".to_string()
            } else {
                "Audio".to_string()
            };

            if has_audio && !has_video {
                let lang_code = f
                    .get("language")
                    .and_then(|v| v.as_str())
                    .unwrap_or("und")
                    .to_string();
                let lang_name = f
                    .get("language_preference")
                    .and_then(|_| None::<&str>)
                    .unwrap_or(&lang_code);
                audio_map.entry(lang_code.clone()).or_insert(AudioTrack {
                    language: lang_name.to_string(),
                    language_code: lang_code.clone(),
                    format_id: format_id.clone(),
                    label: format!("{} ({ext})", lang_code.to_uppercase()),
                });
            }

            formats.push(StreamFormat {
                format_id,
                ext,
                resolution,
                width,
                height,
                fps,
                vcodec,
                acodec,
                tbr_kbps,
                size_bytes,
                is_estimated,
                has_video,
                has_audio,
                is_hls_or_dash,
                format_note,
            });
        }
    }

    // Sort: Highest Resolution -> Smallest Size -> Most Compatible Codec
    formats.sort_by(|a, b| {
        b.height
            .cmp(&a.height)
            .then_with(|| {
                let sa = a.size_bytes.unwrap_or(u64::MAX);
                let sb = b.size_bytes.unwrap_or(u64::MAX);
                sa.cmp(&sb)
            })
            .then_with(|| {
                codec_compatibility_rank(&b.vcodec, &b.acodec)
                    .cmp(&codec_compatibility_rank(&a.vcodec, &a.acodec))
            })
    });

    let mut subtitles = Vec::new();
    let mut seen_sub_langs = std::collections::HashSet::new();
    if let Some(subs) = val.get("subtitles").and_then(|s| s.as_object()) {
        for lang in subs.keys() {
            if seen_sub_langs.insert(lang.clone()) {
                subtitles.push(SubtitleTrack {
                    language: lang.to_uppercase(),
                    language_code: lang.clone(),
                    is_auto: false,
                });
            }
        }
    }
    if let Some(auto_subs) = val.get("automatic_captions").and_then(|s| s.as_object()) {
        for lang in auto_subs.keys() {
            if seen_sub_langs.insert(lang.clone()) {
                subtitles.push(SubtitleTrack {
                    language: format!("{} (Auto)", lang.to_uppercase()),
                    language_code: lang.clone(),
                    is_auto: true,
                });
            }
        }
    }
    subtitles.sort_by(|a, b| {
        let a_en = {
            let c = a.language_code.to_ascii_lowercase();
            c == "en" || c.starts_with("en-")
        };
        let b_en = {
            let c = b.language_code.to_ascii_lowercase();
            c == "en" || c.starts_with("en-")
        };
        a.is_auto
            .cmp(&b.is_auto)
            .then_with(|| b_en.cmp(&a_en))
            .then_with(|| a.language_code.cmp(&b.language_code))
    });

    Ok(MediaInfo {
        id,
        title,
        url: original_url.to_string(),
        thumbnail_url,
        duration_sec,
        channel,
        is_live,
        is_playlist: false,
        formats,
        audio_tracks: audio_map.into_values().collect(),
        subtitles,
        playlist_items: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_hierarchical_filesize_estimation() {
        assert_eq!(
            resolve_filesize_hierarchical(Some(1024), Some(2048), 500.0, 10),
            (Some(1024), false)
        );
        assert_eq!(
            resolve_filesize_hierarchical(None, Some(2048), 500.0, 10),
            (Some(2048), true)
        );
        // 800 kbps * 1000 / 8 * 10 sec = 1_000_000 bytes
        assert_eq!(
            resolve_filesize_hierarchical(None, None, 800.0, 10),
            (Some(1_000_000), true)
        );
        assert_eq!(resolve_filesize_hierarchical(None, None, 0.0, 10), (None, false));
    }
}
