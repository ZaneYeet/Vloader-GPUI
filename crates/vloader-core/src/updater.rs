use std::path::{Path, PathBuf};

use serde::Deserialize;

const GITHUB_RELEASES_API: &str =
    "https://api.github.com/repos/ZaneYeet/Vloader-GPUI/releases/latest";

#[derive(Debug, Clone)]
pub struct UpdateInfo {
    pub version: String,
    pub tag_name: String,
    pub release_notes: String,
    pub asset_name: String,
    pub download_url: String,
    pub asset_size: u64,
}

#[derive(Debug, Clone)]
pub enum UpdateCheckResult {
    UpToDate { current_version: String },
    UpdateAvailable(UpdateInfo),
}

#[derive(Debug, Deserialize)]
struct GithubRelease {
    tag_name: String,
    body: Option<String>,
    assets: Vec<GithubAsset>,
}

#[derive(Debug, Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
    size: u64,
}

pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

fn parse_semver(v: &str) -> Option<(u64, u64, u64)> {
    let clean = v.trim().trim_start_matches(['v', 'V']);
    let core = clean.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer_version(current: &str, latest: &str) -> bool {
    match (parse_semver(current), parse_semver(latest)) {
        (Some(c), Some(l)) => l > c,
        _ => latest.trim_start_matches(['v', 'V']) != current.trim_start_matches(['v', 'V']),
    }
}

fn pick_release_asset(assets: &[GithubAsset]) -> Option<&GithubAsset> {
    // Prefer the Windows x64 zip bundle (standard Vloader-GPUI release asset)
    assets
        .iter()
        .find(|a| {
            let n = a.name.to_ascii_lowercase();
            n.ends_with(".zip") && n.contains("windows")
        })
        .or_else(|| {
            assets
                .iter()
                .find(|a| a.name.to_ascii_lowercase().ends_with("-setup.exe"))
        })
        .or_else(|| {
            assets
                .iter()
                .find(|a| a.name.to_ascii_lowercase().ends_with(".exe"))
        })
        .or_else(|| {
            assets
                .iter()
                .find(|a| a.name.to_ascii_lowercase().ends_with(".zip"))
        })
}

pub async fn check_for_update() -> Result<UpdateCheckResult, String> {
    let client = reqwest::Client::builder()
        .user_agent(format!("Vloader-GPUI/{}", current_version()))
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(|e| format!("Failed to create HTTP client: {e}"))?;

    let resp = client
        .get(GITHUB_RELEASES_API)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("Network error checking for updates: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("GitHub API returned status {}", resp.status()));
    }

    let release: GithubRelease = resp
        .json()
        .await
        .map_err(|e| format!("Failed to parse release metadata: {e}"))?;

    let cur = current_version();
    if !is_newer_version(cur, &release.tag_name) {
        return Ok(UpdateCheckResult::UpToDate {
            current_version: cur.to_string(),
        });
    }

    let asset = pick_release_asset(&release.assets)
        .ok_or_else(|| format!("Release {} has no Windows download asset", release.tag_name))?;

    Ok(UpdateCheckResult::UpdateAvailable(UpdateInfo {
        version: release.tag_name.trim_start_matches(['v', 'V']).to_string(),
        tag_name: release.tag_name,
        release_notes: release.body.unwrap_or_default(),
        asset_name: asset.name.clone(),
        download_url: asset.browser_download_url.clone(),
        asset_size: asset.size,
    }))
}

pub async fn download_and_launch_updater<F>(
    info: &UpdateInfo,
    mut on_progress: F,
) -> Result<(), String>
where
    F: FnMut(f32, &str),
{
    on_progress(2.0, "Connecting to GitHub Releases...");

    let client = reqwest::Client::builder()
        .user_agent(format!("Vloader-GPUI/{}", current_version()))
        .timeout(std::time::Duration::from_secs(300))
        .build()
        .map_err(|e| format!("Failed to create HTTP client: {e}"))?;

    let mut resp = client
        .get(&info.download_url)
        .send()
        .await
        .map_err(|e| format!("Failed to download update: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("Download failed with status {}", resp.status()));
    }

    let total_bytes = resp.content_length().unwrap_or(info.asset_size).max(1);
    let stage_dir = std::env::temp_dir().join("vloader-gpui-update");
    let _ = std::fs::remove_dir_all(&stage_dir);
    std::fs::create_dir_all(&stage_dir)
        .map_err(|e| format!("Failed to create temp update folder: {e}"))?;

    let asset_path = stage_dir.join(&info.asset_name);
    let mut file = tokio::fs::File::create(&asset_path)
        .await
        .map_err(|e| format!("Failed to create update file: {e}"))?;

    let mut downloaded: u64 = 0;
    let mut last_reported: f32 = 0.0;
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("Download interrupted: {e}"))?
    {
        use tokio::io::AsyncWriteExt;
        file.write_all(&chunk)
            .await
            .map_err(|e| format!("Failed writing update file: {e}"))?;
        downloaded += chunk.len() as u64;
        let pct = ((downloaded as f64 / total_bytes as f64) * 85.0).min(85.0) as f32;
        if pct - last_reported >= 2.0 || pct >= 85.0 {
            last_reported = pct;
            let mb_done = downloaded as f64 / (1024.0 * 1024.0);
            let mb_total = total_bytes as f64 / (1024.0 * 1024.0);
            on_progress(
                pct,
                &format!("Downloading {mb_done:.1} / {mb_total:.1} MB..."),
            );
        }
    }
    drop(file);

    on_progress(88.0, "Preparing update...");

    let cur_exe = std::env::current_exe()
        .map_err(|e| format!("Cannot locate current Vloader.exe: {e}"))?;
    let install_dir = cur_exe
        .parent()
        .ok_or_else(|| "Cannot determine install directory".to_string())?
        .to_path_buf();

    let lower_name = info.asset_name.to_ascii_lowercase();
    if lower_name.ends_with(".zip") {
        let extract_dir = stage_dir.join("extracted");
        std::fs::create_dir_all(&extract_dir)
            .map_err(|e| format!("Failed to create extract directory: {e}"))?;

        on_progress(92.0, "Extracting update archive...");
        expand_zip_archive(&asset_path, &extract_dir).await?;

        let payload_root = find_payload_root(&extract_dir)
            .ok_or_else(|| "Vloader.exe not found inside update archive".to_string())?;

        on_progress(97.0, "Restarting Vloader to apply update...");
        spawn_replace_and_relaunch_ps(&stage_dir, &payload_root, &install_dir, &cur_exe)?;
    } else if lower_name.ends_with(".exe") {
        on_progress(97.0, "Launching installer & restarting...");
        spawn_exe_updater(&stage_dir, &asset_path, &install_dir, &cur_exe)?;
    } else {
        return Err(format!("Unsupported update asset: {}", info.asset_name));
    }

    Ok(())
}

async fn expand_zip_archive(zip_path: &Path, dest_dir: &Path) -> Result<(), String> {
    let zip_s = zip_path.to_string_lossy().replace('\'', "''");
    let dest_s = dest_dir.to_string_lossy().replace('\'', "''");
    let cmd = format!(
        "Expand-Archive -LiteralPath '{zip_s}' -DestinationPath '{dest_s}' -Force"
    );
    let mut proc = tokio::process::Command::new("powershell");
    proc.args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &cmd]);
    #[cfg(windows)]
    {
        proc.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    let out = proc
        .output()
        .await
        .map_err(|e| format!("Failed to run PowerShell Expand-Archive: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("Archive extraction failed: {}", err.trim()));
    }
    Ok(())
}

fn find_payload_root(dir: &Path) -> Option<PathBuf> {
    if dir.join("Vloader.exe").is_file() {
        return Some(dir.to_path_buf());
    }
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() && p.join("Vloader.exe").is_file() {
                return Some(p);
            }
        }
    }
    None
}

fn spawn_replace_and_relaunch_ps(
    stage_dir: &Path,
    payload_root: &Path,
    install_dir: &Path,
    cur_exe: &Path,
) -> Result<(), String> {
    let pid = std::process::id();
    let script_path = stage_dir.join("apply_update.ps1");
    let src_s = payload_root.to_string_lossy().replace('\'', "''");
    let dst_s = install_dir.to_string_lossy().replace('\'', "''");
    let exe_s = cur_exe.to_string_lossy().replace('\'', "''");
    let stage_s = stage_dir.to_string_lossy().replace('\'', "''");

    let script = format!(
        "$ErrorActionPreference = 'SilentlyContinue'\r\n\
         $pidToWait = {pid}\r\n\
         for ($i = 0; $i -lt 60; $i++) {{\r\n\
             if (-not (Get-Process -Id $pidToWait -ErrorAction SilentlyContinue)) {{ break }}\r\n\
             Start-Sleep -Milliseconds 250\r\n\
         }}\r\n\
         if (Get-Process -Id $pidToWait -ErrorAction SilentlyContinue) {{\r\n\
             Stop-Process -Id $pidToWait -Force -ErrorAction SilentlyContinue\r\n\
             Start-Sleep -Milliseconds 400\r\n\
         }}\r\n\
         $src = '{src_s}'\r\n\
         $dst = '{dst_s}'\r\n\
         for ($try = 0; $try -lt 10; $try++) {{\r\n\
             try {{\r\n\
                 Copy-Item -Path (Join-Path $src '*') -Destination $dst -Recurse -Force -ErrorAction Stop\r\n\
                 break\r\n\
             }} catch {{\r\n\
                 Start-Sleep -Milliseconds 400\r\n\
             }}\r\n\
         }}\r\n\
         Start-Process -FilePath '{exe_s}' -WorkingDirectory $dst\r\n\
         Start-Sleep -Seconds 2\r\n\
         Remove-Item -Path '{stage_s}' -Recurse -Force -ErrorAction SilentlyContinue\r\n"
    );

    std::fs::write(&script_path, script)
        .map_err(|e| format!("Failed to write update script: {e}"))?;

    let mut cmd = std::process::Command::new("powershell");
    cmd.args([
        "-NoProfile",
        "-WindowStyle",
        "Hidden",
        "-ExecutionPolicy",
        "Bypass",
        "-File",
        &script_path.to_string_lossy(),
    ]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000 | 0x00000008); // CREATE_NO_WINDOW | DETACHED_PROCESS
    }
    cmd.spawn()
        .map_err(|e| format!("Failed to launch updater script: {e}"))?;
    Ok(())
}

fn spawn_exe_updater(
    stage_dir: &Path,
    exe_path: &Path,
    install_dir: &Path,
    cur_exe: &Path,
) -> Result<(), String> {
    let pid = std::process::id();
    let script_path = stage_dir.join("apply_exe_update.ps1");
    let installer_s = exe_path.to_string_lossy().replace('\'', "''");
    let dst_s = install_dir.to_string_lossy().replace('\'', "''");
    let cur_s = cur_exe.to_string_lossy().replace('\'', "''");

    let script = format!(
        "$ErrorActionPreference = 'SilentlyContinue'\r\n\
         $pidToWait = {pid}\r\n\
         for ($i = 0; $i -lt 60; $i++) {{\r\n\
             if (-not (Get-Process -Id $pidToWait -ErrorAction SilentlyContinue)) {{ break }}\r\n\
             Start-Sleep -Milliseconds 250\r\n\
         }}\r\n\
         $name = [System.IO.Path]::GetFileName('{installer_s}').ToLowerInvariant()\r\n\
         if ($name -like '*setup*') {{\r\n\
             Start-Process -FilePath '{installer_s}' -ArgumentList '--silent' -Wait\r\n\
         }} else {{\r\n\
             Copy-Item -LiteralPath '{installer_s}' -Destination '{cur_s}' -Force\r\n\
         }}\r\n\
         Start-Process -FilePath '{cur_s}' -WorkingDirectory '{dst_s}'\r\n"
    );

    std::fs::write(&script_path, script)
        .map_err(|e| format!("Failed to write exe update script: {e}"))?;

    let mut cmd = std::process::Command::new("powershell");
    cmd.args([
        "-NoProfile",
        "-WindowStyle",
        "Hidden",
        "-ExecutionPolicy",
        "Bypass",
        "-File",
        &script_path.to_string_lossy(),
    ]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000 | 0x00000008);
    }
    cmd.spawn()
        .map_err(|e| format!("Failed to launch exe updater: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_works() {
        assert!(is_newer_version("1.0.0", "v1.0.1"));
        assert!(is_newer_version("1.0.1", "v1.1.0"));
        assert!(!is_newer_version("1.1.0", "v1.1.0"));
        assert!(!is_newer_version("1.1.0", "v1.0.9"));
    }
}
