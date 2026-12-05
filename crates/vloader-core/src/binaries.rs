use std::path::{Path, PathBuf};

use crate::process::spawn_hidden_command;
use crate::types::BinaryStatus;

pub fn resolve_tool_path(name: &str) -> Option<PathBuf> {
    let exe_name = if name.ends_with(".exe") {
        name.to_string()
    } else {
        format!("{name}.exe")
    };

    if let Ok(cur_exe) = std::env::current_exe() {
        if let Some(dir) = cur_exe.parent() {
            let bundled = dir.join("resources").join("bin").join(&exe_name);
            if bundled.is_file() {
                return Some(bundled);
            }
            let sibling = dir.join(&exe_name);
            if sibling.is_file() {
                return Some(sibling);
            }
        }
    }

    // Also check workspace resources/bin for dev runs
    let dev_bundled = PathBuf::from("resources").join("bin").join(&exe_name);
    if dev_bundled.is_file() {
        return Some(dev_bundled);
    }

    which::which(&exe_name).ok().or_else(|| which::which(name).ok())
}

pub fn detect_js_runtime_spec() -> Option<(String, PathBuf)> {
    for rt in ["deno", "node", "bun", "quickjs", "qjs"] {
        if let Ok(path) = which::which(rt) {
            let name = if rt == "qjs" { "quickjs" } else { rt };
            return Some((name.to_string(), path));
        }
    }
    None
}

pub fn detect_js_runtime() -> Option<String> {
    detect_js_runtime_spec().map(|(name, _)| name)
}

pub async fn detect_hw_encoder(ffmpeg_path: Option<&Path>) -> String {
    let Some(ffmpeg) = ffmpeg_path else {
        return "libx264".to_string();
    };
    let mut cmd = spawn_hidden_command(ffmpeg);
    cmd.args(["-hide_banner", "-encoders"]);
    if let Ok(out) = cmd.output().await {
        let text = String::from_utf8_lossy(&out.stdout);
        for candidate in ["h264_nvenc", "h264_amf", "h264_qsv"] {
            if text.contains(candidate) {
                return candidate.to_string();
            }
        }
    }
    "libx264".to_string()
}

pub async fn probe_binaries(wgpu_adapter: String) -> BinaryStatus {
    let yt_dlp = resolve_tool_path("yt-dlp");
    let ffmpeg = resolve_tool_path("ffmpeg");
    let ffprobe = resolve_tool_path("ffprobe");
    let aria2c = resolve_tool_path("aria2c");
    let js_runtime = detect_js_runtime();
    let hw_encoder = detect_hw_encoder(ffmpeg.as_deref()).await;

    BinaryStatus {
        yt_dlp: yt_dlp.map(|p| p.to_string_lossy().to_string()),
        ffmpeg: ffmpeg.map(|p| p.to_string_lossy().to_string()),
        ffprobe: ffprobe.map(|p| p.to_string_lossy().to_string()),
        aria2c: aria2c.map(|p| p.to_string_lossy().to_string()),
        js_runtime,
        hw_encoder,
        wgpu_adapter,
    }
}

pub async fn auto_update_tools() {
    if let Some(yt_dlp) = resolve_tool_path("yt-dlp") {
        let mut cmd = spawn_hidden_command(&yt_dlp);
        cmd.arg("-U");
        let _ = cmd.output().await;
    }
    if let Ok(winget) = which::which("winget") {
        let mut cmd = spawn_hidden_command(&winget);
        cmd.args([
            "upgrade",
            "Gyan.FFmpeg",
            "--silent",
            "--accept-source-agreements",
            "--accept-package-agreements",
        ]);
        let _ = cmd.output().await;
    }
}

pub fn resolve_zen_profile() -> Option<PathBuf> {
    let appdata = dirs::config_dir()?;
    let profiles_dir = appdata.join("zen").join("Profiles");
    if !profiles_dir.is_dir() {
        return None;
    }
    let entries = std::fs::read_dir(&profiles_dir).ok()?;
    let mut fallback: Option<PathBuf> = None;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if name.contains("default") || name.contains("Default") {
                return Some(path);
            }
            if fallback.is_none() {
                fallback = Some(path);
            }
        }
    }
    fallback
}
