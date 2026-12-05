use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::types::{AppSettings, HistoryEntry};

pub fn app_data_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Vloader")
}

pub fn settings_path() -> PathBuf {
    app_data_dir().join("settings.json")
}

pub fn history_path() -> PathBuf {
    app_data_dir().join("history.json")
}

pub fn atomic_write_bytes(path: &Path, data: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("create_dir_all failed: {e}"))?;
    }
    let tmp_path = path.with_extension("json.tmp");
    std::fs::write(&tmp_path, data).map_err(|e| format!("write tmp failed: {e}"))?;

    let mut delay_ms = 20u64;
    for attempt in 0..5 {
        match std::fs::rename(&tmp_path, path) {
            Ok(()) => return Ok(()),
            Err(e) if attempt < 4 => {
                // Retry on transient WinError 32 file lock contention
                let _ = e;
                std::thread::sleep(Duration::from_millis(delay_ms));
                delay_ms *= 2;
            }
            Err(e) => {
                let _ = std::fs::remove_file(&tmp_path);
                return Err(format!("atomic rename failed: {e}"));
            }
        }
    }
    Ok(())
}

pub fn load_settings() -> AppSettings {
    let path = settings_path();
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return AppSettings::default();
    };
    serde_json::from_str::<AppSettings>(&raw)
        .unwrap_or_default()
        .normalized()
}

pub fn save_settings(settings: &AppSettings) -> Result<(), String> {
    let normalized = settings.clone().normalized();
    let json = serde_json::to_vec_pretty(&normalized).map_err(|e| e.to_string())?;
    atomic_write_bytes(&settings_path(), &json)
}

pub fn load_history() -> Vec<HistoryEntry> {
    let path = history_path();
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<HistoryEntry>>(&raw).unwrap_or_default()
}

pub fn save_history(entries: &[HistoryEntry]) -> Result<(), String> {
    let json = serde_json::to_vec_pretty(entries).map_err(|e| e.to_string())?;
    atomic_write_bytes(&history_path(), &json)
}

const RESERVED_WINDOWS_NAMES: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

pub fn is_safe_media_url(url: &str) -> bool {
    let u = url.trim();
    if u.is_empty() || u.starts_with('-') || u.chars().any(|c| c.is_control()) {
        return false;
    }
    let low = u.to_ascii_lowercase();
    low.starts_with("https://") || low.starts_with("http://")
}

pub fn has_illegal_filename_chars(name: &str) -> bool {
    name.chars()
        .any(|c| matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || c.is_control())
}

pub fn sanitize_filename(name: &str) -> String {
    let mut cleaned: String = name
        .chars()
        .map(|c| {
            if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || c.is_control()
            {
                '_'
            } else {
                c
            }
        })
        .collect();

    cleaned = cleaned.trim().trim_end_matches(['.', ' ']).to_string();
    if cleaned.is_empty() {
        return "download".to_string();
    }

    let upper = cleaned.to_ascii_uppercase();
    let stem = upper.split('.').next().unwrap_or("");
    if RESERVED_WINDOWS_NAMES.contains(&stem) {
        cleaned = format!("_{cleaned}");
    }
    cleaned
}

pub fn unique_output_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let safe_stem = sanitize_filename(stem);
    let safe_ext = ext.trim_start_matches('.');
    let candidate = dir.join(format!("{safe_stem}.{safe_ext}"));
    if !candidate.exists() {
        return candidate;
    }
    for i in 1..10_000 {
        let numbered = dir.join(format!("{safe_stem} ({i}).{safe_ext}"));
        if !numbered.exists() {
            return numbered;
        }
    }
    dir.join(format!("{safe_stem}_{}.{}", uuid::Uuid::new_v4(), safe_ext))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sanitize_filename_illegal_and_reserved() {
        assert_eq!(sanitize_filename("a<b>c:d/e\\f|g?h*i"), "a_b_c_d_e_f_g_h_i");
        assert_eq!(sanitize_filename("CON"), "_CON");
        assert_eq!(sanitize_filename("lpt1.txt"), "_lpt1.txt");
        assert_eq!(sanitize_filename("  hello world...  "), "hello world");
        assert_eq!(sanitize_filename("   ...  "), "download");
    }

    #[test]
    fn test_unique_output_path_collision() {
        let dir = std::env::temp_dir().join(format!("vloader_test_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let first = unique_output_path(&dir, "video:test", "mp4");
        assert!(first.ends_with("video_test.mp4"));
        std::fs::write(&first, b"1").unwrap();
        let second = unique_output_path(&dir, "video:test", "mp4");
        assert!(second.ends_with("video_test (1).mp4"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_is_safe_media_url() {
        assert!(is_safe_media_url("https://www.youtube.com/watch?v=abc"));
        assert!(is_safe_media_url("http://example.com/video.mp4"));
        assert!(!is_safe_media_url("--exec=calc"));
        assert!(!is_safe_media_url("file:///C:/Windows/win.ini"));
        assert!(!is_safe_media_url("javascript:alert(1)"));
        assert!(!is_safe_media_url("https://example.com/\ncmd"));
        assert!(!is_safe_media_url("   "));
    }
}
