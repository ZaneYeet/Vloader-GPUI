use std::path::Path;

#[cfg(windows)]
use windows::{
    core::HSTRING,
    Networking::Connectivity::{NetworkCostType, NetworkInformation},
    Win32::Storage::FileSystem::GetDiskFreeSpaceExW,
};

pub const MIN_REQUIRED_FREE_MB: u64 = 80;

pub fn check_disk_space_mb(target_dir: &Path) -> Result<u64, String> {
    #[cfg(windows)]
    unsafe {
        let mut probe = target_dir.to_path_buf();
        while !probe.exists() {
            if let Some(parent) = probe.parent() {
                probe = parent.to_path_buf();
            } else {
                break;
            }
        }
        let dir_h = HSTRING::from(probe.to_string_lossy().as_ref());
        let mut free_bytes_to_caller: u64 = 0;
        let mut total_bytes: u64 = 0;
        let mut total_free_bytes: u64 = 0;
        GetDiskFreeSpaceExW(
            &dir_h,
            Some(&mut free_bytes_to_caller),
            Some(&mut total_bytes),
            Some(&mut total_free_bytes),
        )
        .map_err(|e| format!("GetDiskFreeSpaceExW failed: {e}"))?;
        let free_mb = free_bytes_to_caller / (1024 * 1024);
        if free_mb < MIN_REQUIRED_FREE_MB {
            return Err(format!(
                "Insufficient disk space: {free_mb} MB free, need at least {MIN_REQUIRED_FREE_MB} MB"
            ));
        }
        Ok(free_mb)
    }
    #[cfg(not(windows))]
    {
        let _ = target_dir;
        Ok(10_000)
    }
}

pub fn is_metered_connection() -> bool {
    #[cfg(windows)]
    {
        if let Ok(profile) = NetworkInformation::GetInternetConnectionProfile() {
            if let Ok(cost) = profile.GetConnectionCost() {
                if let Ok(cost_type) = cost.NetworkCostType() {
                    return matches!(cost_type, NetworkCostType::Fixed | NetworkCostType::Variable);
                }
            }
        }
        false
    }
    #[cfg(not(windows))]
    false
}
