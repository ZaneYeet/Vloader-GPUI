use std::path::{Path, PathBuf};

#[cfg(windows)]
use windows::{
    core::{Interface, HSTRING, PCWSTR},
    Win32::Foundation::{BOOL, COLORREF, ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM},
    Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWINDOWATTRIBUTE, DWMWA_USE_IMMERSIVE_DARK_MODE,
        DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    },
    Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED,
    },
    Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
        KEY_WRITE, REG_DWORD, REG_OPTION_NON_VOLATILE, REG_SZ,
    },
    Win32::System::Memory::{SetProcessWorkingSetSizeEx, SETPROCESSWORKINGSETSIZEEX_FLAGS},
    Win32::System::Threading::{CreateMutexW, GetCurrentProcess, GetCurrentProcessId},
    Win32::UI::Shell::{IShellLinkW, ShellExecuteW, ShellLink},
    Win32::UI::WindowsAndMessaging::{
        CreateIcon, EnumWindows, GetWindowLongW, GetWindowTextW, GetWindowThreadProcessId,
        SendMessageW, SetForegroundWindow, SetLayeredWindowAttributes, SetWindowLongW, ShowWindow,
        GWL_EXSTYLE, ICON_BIG, ICON_SMALL, LWA_ALPHA, SPI_GETCLIENTAREAANIMATION, SW_HIDE,
        SW_RESTORE, SW_SHOW, SW_SHOWNORMAL, SystemParametersInfoW, WM_SETICON, WS_EX_LAYERED,
    },
};

pub fn apply_dark_chrome(hwnd_raw: isize) {
    #[cfg(windows)]
    unsafe {
        let hwnd = HWND(hwnd_raw as *mut std::ffi::c_void);
        let dark: BOOL = BOOL(1);
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark as *const _ as *const _,
            std::mem::size_of::<BOOL>() as u32,
        );

        let caption_color: u32 = 0x00000000;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWINDOWATTRIBUTE(35),
            &caption_color as *const _ as *const _,
            std::mem::size_of::<u32>() as u32,
        );

        let border_color: u32 = 0x001a1a1a;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWATTRIBUTE_BORDER_COLOR,
            &border_color as *const _ as *const _,
            std::mem::size_of::<u32>() as u32,
        );

        let corner = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const _ as *const _,
            std::mem::size_of_val(&corner) as u32,
        );
    }
    #[cfg(not(windows))]
    let _ = hwnd_raw;
}

#[cfg(windows)]
const DWMWATTRIBUTE_BORDER_COLOR: DWMWINDOWATTRIBUTE = DWMWINDOWATTRIBUTE(34);

pub fn reveal_window(hwnd_raw: isize) {
    #[cfg(windows)]
    unsafe {
        let hwnd = HWND(hwnd_raw as *mut std::ffi::c_void);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = ShowWindow(hwnd, SW_RESTORE);
        let _ = SetForegroundWindow(hwnd);
    }
    #[cfg(not(windows))]
    let _ = hwnd_raw;
}

pub fn ensure_single_instance(mutex_name: &str, window_title: &str) -> bool {
    #[cfg(windows)]
    unsafe {
        let name_h = HSTRING::from(mutex_name);
        let already_exists = match CreateMutexW(None, true, PCWSTR(name_h.as_ptr())) {
            Ok(h) => {
                let exists = GetLastError() == ERROR_ALREADY_EXISTS;
                let _ = h;
                exists
            }
            Err(e) => e.code() == ERROR_ALREADY_EXISTS.into(),
        };
        if already_exists {
            // Bring existing instance window to front
            struct FindExisting {
                title: String,
                found: Option<HWND>,
            }
            unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
                let st = &mut *(lparam.0 as *mut FindExisting);
                let mut buf = [0u16; 256];
                let len = GetWindowTextW(hwnd, &mut buf);
                if len > 0 {
                    let t = String::from_utf16_lossy(&buf[..len as usize]);
                    if t == st.title {
                        st.found = Some(hwnd);
                        return BOOL(0);
                    }
                }
                BOOL(1)
            }
            let mut state = FindExisting {
                title: window_title.to_string(),
                found: None,
            };
            let _ = EnumWindows(Some(enum_cb), LPARAM(&mut state as *mut _ as isize));
            if let Some(hwnd) = state.found {
                let _ = ShowWindow(hwnd, SW_SHOW);
                let _ = ShowWindow(hwnd, SW_RESTORE);
                let _ = SetForegroundWindow(hwnd);
            }
            return false;
        }
        true
    }
    #[cfg(not(windows))]
    {
        let _ = (mutex_name, window_title);
        true
    }
}

pub fn hide_window(hwnd_raw: isize) {
    #[cfg(windows)]
    unsafe {
        let hwnd = HWND(hwnd_raw as *mut std::ffi::c_void);
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
    #[cfg(not(windows))]
    let _ = hwnd_raw;
}

pub fn trim_working_set() {
    #[cfg(windows)]
    unsafe {
        let _ = SetProcessWorkingSetSizeEx(
            GetCurrentProcess(),
            usize::MAX,
            usize::MAX,
            SETPROCESSWORKINGSETSIZEEX_FLAGS(0),
        );
    }
}

pub fn set_window_alpha(hwnd_raw: isize, alpha: u8) {
    #[cfg(windows)]
    unsafe {
        let hwnd = HWND(hwnd_raw as *mut std::ffi::c_void);
        let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE);
        if (ex_style as u32 & WS_EX_LAYERED.0) == 0 {
            SetWindowLongW(hwnd, GWL_EXSTYLE, ex_style | WS_EX_LAYERED.0 as i32);
        }
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), alpha, LWA_ALPHA);
    }
    #[cfg(not(windows))]
    let _ = (hwnd_raw, alpha);
}

pub fn find_current_process_window(title_hint: &str) -> Option<isize> {
    #[cfg(windows)]
    unsafe {
        struct SearchState {
            pid: u32,
            hint: String,
            found: Option<isize>,
        }

        unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
            let state = &mut *(lparam.0 as *mut SearchState);
            let mut win_pid: u32 = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut win_pid));
            if win_pid == state.pid {
                let mut buf = [0u16; 256];
                let len = GetWindowTextW(hwnd, &mut buf);
                if len > 0 {
                    let title = String::from_utf16_lossy(&buf[..len as usize]);
                    if state.hint.is_empty() || title.contains(&state.hint) {
                        state.found = Some(hwnd.0 as isize);
                        return BOOL(0);
                    }
                }
            }
            BOOL(1)
        }

        let mut state = SearchState {
            pid: GetCurrentProcessId(),
            hint: title_hint.to_string(),
            found: None,
        };
        let _ = EnumWindows(Some(enum_cb), LPARAM(&mut state as *mut _ as isize));
        state.found
    }
    #[cfg(not(windows))]
    {
        let _ = title_hint;
        None
    }
}

pub fn reduced_motion_os_enabled() -> bool {
    #[cfg(windows)]
    unsafe {
        let mut anim_enabled: BOOL = BOOL(1);
        let ok = SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(&mut anim_enabled as *mut _ as *mut _),
            Default::default(),
        );
        if ok.is_ok() {
            return !anim_enabled.as_bool();
        }
        false
    }
    #[cfg(not(windows))]
    false
}

pub fn pick_folder(initial: Option<&Path>) -> Option<PathBuf> {
    let mut dlg = rfd::FileDialog::new();
    if let Some(dir) = initial {
        if dir.exists() {
            dlg = dlg.set_directory(dir);
        }
    }
    dlg.pick_folder()
}

pub fn reveal_in_explorer(path: &Path) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let clean = path.to_string_lossy().replace("\\\\?\\", "");
        let clean_path = Path::new(&clean);
        if clean_path.is_file() {
            let _ = std::process::Command::new("explorer.exe")
                .raw_arg(format!("/select,\"{}\"", clean))
                .creation_flags(0x08000000)
                .spawn();
        } else {
            let dir = if clean_path.is_dir() {
                clean_path
            } else {
                clean_path.parent().unwrap_or(clean_path)
            };
            let _ = std::process::Command::new("explorer.exe")
                .raw_arg(format!("\"{}\"", dir.display()))
                .creation_flags(0x08000000)
                .spawn();
        }
    }
    #[cfg(not(windows))]
    let _ = path;
}

pub fn generate_vloader_icon_rgba(size: usize) -> Vec<u8> {
    let mut rgba = vec![0u8; size * size * 4];
    let dist_seg = |px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32| -> f32 {
        let vx = bx - ax;
        let vy = by - ay;
        let wx = px - ax;
        let wy = py - ay;
        let len2 = (vx * vx + vy * vy).max(1e-6);
        let t = ((wx * vx + wy * vy) / len2).clamp(0.0, 1.0);
        let dx = px - (ax + vx * t);
        let dy = py - (ay + vy * t);
        (dx * dx + dy * dy).sqrt()
    };

    let stroke = 0.085;
    for y in 0..size {
        for x in 0..size {
            let fx = x as f32 / (size - 1) as f32;
            let fy = y as f32 / (size - 1) as f32;

            // Upper 'V'
            let dv1 = dist_seg(fx, fy, 0.22, 0.14, 0.50, 0.62);
            let dv2 = dist_seg(fx, fy, 0.78, 0.14, 0.50, 0.62);
            // Lower 'L' rotated 90 degrees left (CCW): horizontal base + upward right tip
            let dl1 = dist_seg(fx, fy, 0.24, 0.84, 0.76, 0.84);
            let dl2 = dist_seg(fx, fy, 0.76, 0.84, 0.76, 0.67);

            let d = dv1.min(dv2).min(dl1).min(dl2);
            let cov = ((stroke - d) / 0.045 + 0.5).clamp(0.0, 1.0);
            let idx = (y * size + x) * 4;
            if cov > 0.01 {
                rgba[idx] = 255;
                rgba[idx + 1] = 255;
                rgba[idx + 2] = 255;
                rgba[idx + 3] = (cov * 255.0).round() as u8;
            } else {
                // Soft dark rounded tile backdrop
                let cx = (fx - 0.5).abs();
                let cy = (fy - 0.5).abs();
                let box_d = (cx.max(cy) - 0.46).max(0.0);
                if box_d < 0.02 {
                    rgba[idx] = 12;
                    rgba[idx + 1] = 12;
                    rgba[idx + 2] = 12;
                    rgba[idx + 3] = 240;
                }
            }
        }
    }
    rgba
}

pub fn set_window_icon_rgba(hwnd_raw: isize, size: usize, rgba: &[u8]) {
    #[cfg(windows)]
    unsafe {
        if rgba.len() < size * size * 4 {
            return;
        }
        let mut bgra = rgba[..size * size * 4].to_vec();
        for px in bgra.chunks_exact_mut(4) {
            px.swap(0, 2);
        }
        let and_mask = vec![0u8; (size * size) / 8];
        if let Ok(hicon) = CreateIcon(
            None,
            size as i32,
            size as i32,
            1,
            32,
            and_mask.as_ptr(),
            bgra.as_ptr(),
        ) {
            let hwnd = HWND(hwnd_raw as *mut std::ffi::c_void);
            let _ = SendMessageW(
                hwnd,
                WM_SETICON,
                windows::Win32::Foundation::WPARAM(ICON_BIG as usize),
                windows::Win32::Foundation::LPARAM(hicon.0 as isize),
            );
            let _ = SendMessageW(
                hwnd,
                WM_SETICON,
                windows::Win32::Foundation::WPARAM(ICON_SMALL as usize),
                windows::Win32::Foundation::LPARAM(hicon.0 as isize),
            );
        }
    }
    #[cfg(not(windows))]
    let _ = (hwnd_raw, size, rgba);
}

pub fn set_window_vloader_icon(hwnd_raw: isize) {
    let rgba = generate_vloader_icon_rgba(32);
    set_window_icon_rgba(hwnd_raw, 32, &rgba);
}

pub fn open_file_default(path: &Path) {
    #[cfg(windows)]
    unsafe {
        let verb = HSTRING::from("open");
        let file = HSTRING::from(path.as_os_str());
        let _ = ShellExecuteW(None, &verb, &file, None, None, SW_SHOWNORMAL);
    }
    #[cfg(not(windows))]
    let _ = path;
}

pub fn create_shortcut(
    target_exe: &Path,
    lnk_path: &Path,
    args: &str,
    description: &str,
) -> Result<(), String> {
    #[cfg(windows)]
    unsafe {
        if let Some(parent) = lnk_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let should_uninit = hr.is_ok();
        let res = (|| -> Result<(), String> {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| format!("CoCreateInstance ShellLink failed: {e}"))?;
            let target_h = HSTRING::from(target_exe.to_string_lossy().as_ref());
            link.SetPath(&target_h)
                .map_err(|e| format!("SetPath failed: {e}"))?;
            if let Some(work_dir) = target_exe.parent() {
                let wd_h = HSTRING::from(work_dir.to_string_lossy().as_ref());
                link.SetWorkingDirectory(&wd_h)
                    .map_err(|e| format!("SetWorkingDirectory failed: {e}"))?;
            }
            if !args.is_empty() {
                let args_h = HSTRING::from(args);
                link.SetArguments(&args_h)
                    .map_err(|e| format!("SetArguments failed: {e}"))?;
            }
            if !description.is_empty() {
                let desc_h = HSTRING::from(description);
                link.SetDescription(&desc_h)
                    .map_err(|e| format!("SetDescription failed: {e}"))?;
            }
            link.SetIconLocation(&target_h, 0)
                .map_err(|e| format!("SetIconLocation failed: {e}"))?;

            let persist: IPersistFile = link
                .cast()
                .map_err(|e| format!("Cast IPersistFile failed: {e}"))?;
            let lnk_h = HSTRING::from(lnk_path.to_string_lossy().as_ref());
            persist
                .Save(&lnk_h, true)
                .map_err(|e| format!("IPersistFile::Save failed: {e}"))?;
            Ok(())
        })();
        if should_uninit {
            CoUninitialize();
        }
        res
    }
    #[cfg(not(windows))]
    {
        let _ = (target_exe, lnk_path, args, description);
        Ok(())
    }
}

pub fn register_uninstall_entry(
    install_dir: &Path,
    exe_path: &Path,
    uninstaller_path: &Path,
) -> Result<(), String> {
    #[cfg(windows)]
    unsafe {
        let subkey = HSTRING::from("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Vloader");
        let mut hkey = HKEY::default();
        let status = RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            0,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut hkey,
            None,
        );
        if status.is_err() {
            return Err(format!("RegCreateKeyExW failed: {:?}", status));
        }

        let set_sz = |name: &str, val: &str| {
            let n = HSTRING::from(name);
            let mut wide: Vec<u16> = val.encode_utf16().chain(std::iter::once(0)).collect();
            let bytes = std::slice::from_raw_parts(
                wide.as_mut_ptr() as *const u8,
                wide.len() * 2,
            );
            let _ = RegSetValueExW(hkey, PCWSTR(n.as_ptr()), 0, REG_SZ, Some(bytes));
        };

        let set_dword = |name: &str, val: u32| {
            let n = HSTRING::from(name);
            let bytes = val.to_le_bytes();
            let _ = RegSetValueExW(hkey, PCWSTR(n.as_ptr()), 0, REG_DWORD, Some(&bytes));
        };

        set_sz("DisplayName", "Vloader");
        set_sz("DisplayVersion", env!("CARGO_PKG_VERSION"));
        set_sz("Publisher", "Vloader");
        set_sz("InstallLocation", &install_dir.to_string_lossy());
        set_sz("DisplayIcon", &exe_path.to_string_lossy());
        set_sz(
            "UninstallString",
            &format!("\"{}\" --uninstall", uninstaller_path.to_string_lossy()),
        );
        set_dword("NoModify", 1);
        set_dword("NoRepair", 1);

        let _ = RegCloseKey(hkey);
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = (install_dir, exe_path, uninstaller_path);
        Ok(())
    }
}

pub fn remove_uninstall_entry() -> Result<(), String> {
    #[cfg(windows)]
    unsafe {
        let subkey = HSTRING::from("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Vloader");
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(subkey.as_ptr()));
        Ok(())
    }
    #[cfg(not(windows))]
    Ok(())
}

pub fn send_windows_toast(title: &str, body: &str) {
    #[cfg(windows)]
    {
        use windows::Data::Xml::Dom::XmlDocument;
        use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};

        let escape_xml = |s: &str| -> String {
            s.replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;")
                .replace('"', "&quot;")
                .replace('\'', "&apos;")
        };

        let xml_str = format!(
            "<toast><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text></binding></visual></toast>",
            escape_xml(title),
            escape_xml(body)
        );
        if let Ok(doc) = XmlDocument::new() {
            if doc.LoadXml(&HSTRING::from(xml_str)).is_ok() {
                if let Ok(notif) = ToastNotification::CreateToastNotification(&doc) {
                    // Use PowerShell AppUserModelID fallback so unpackaged EXEs always display Windows toasts
                    let aumid = HSTRING::from(
                        "{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\\WindowsPowerShell\\v1.0\\powershell.exe",
                    );
                    if let Ok(notifier) = ToastNotificationManager::CreateToastNotifierWithId(&aumid)
                    {
                        let _ = notifier.Show(&notif);
                    }
                }
            }
        }
    }
    #[cfg(not(windows))]
    let _ = (title, body);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_single_instance_mutex() {
        let name = format!("Local\\VloaderTestMutex_{}", std::process::id());
        assert!(ensure_single_instance(&name, "VloaderNonExistentTitle"));
        assert!(!ensure_single_instance(&name, "VloaderNonExistentTitle"));
    }
}
