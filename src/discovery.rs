use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;

use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HWND, MAX_PATH};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_BITMAP_PROPERTIES, ID2D1Bitmap, ID2D1HwndRenderTarget,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, CreateCompatibleDC, DIB_RGB_COLORS,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED, STGM_READ,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER,
    HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_64KEY,
};
use windows::Win32::System::SystemInformation::GetWindowsDirectoryW;
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows::Win32::UI::Shell::{
    IShellLinkW, SHGetFileInfoW, SHGetSpecialFolderPathW, ShellLink, CSIDL_COMMON_PROGRAMS,
    CSIDL_PROGRAMS, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SLGP_RAWPATH,
};
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, ICONINFO, PostMessageW, WM_APP};

use crate::config::{current_exe_normalized, normalize_exe_display};

pub const WM_DISCOVERY_DONE: u32 = WM_APP + 1;

#[derive(Debug, Clone)]
pub struct DiscoveredApp {
    pub name: String,
    pub path: String,
    pub path_lower: String,
    pub is_system: bool,
    pub is_running: bool,
    pub initial: char,
}

pub fn spawn_discovery(hwnd: isize, extra_paths: Vec<String>) {
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let apps = discover_all(&extra_paths);
        unsafe {
            CoUninitialize();
        }
        let boxed = Box::new(apps);
        let ptr = Box::into_raw(boxed) as isize;
        unsafe {
            let _ = PostMessageW(
                HWND(hwnd as *mut _),
                WM_DISCOVERY_DONE,
                windows::Win32::Foundation::WPARAM(0),
                windows::Win32::Foundation::LPARAM(ptr),
            );
        }
    });
}

pub fn discover_all(extra_paths: &[String]) -> Vec<DiscoveredApp> {
    let win_dir = get_windows_dir_lower();
    let self_exe = current_exe_normalized();
    let running_list = scan_running_processes();
    let running_set: HashSet<String> = running_list
        .iter()
        .filter_map(|p| normalize_exe_display(p).map(|c| c.to_lowercase()))
        .collect();

    let mut map: HashMap<String, DiscoveredApp> = HashMap::new();

    let mut insert_candidate = |raw_path: &str, preferred_name: Option<String>| {
        let Some(clean) = normalize_exe_display(raw_path) else {
            return;
        };
        let lower = clean.to_lowercase();
        if self_exe.as_deref() == Some(lower.as_str()) {
            return;
        }
        if !Path::new(&clean).exists() {
            return;
        }
        if let Some(existing) = map.get_mut(&lower) {
            if let Some(name) = preferred_name {
                if !name.is_empty() && existing.name.eq_ignore_ascii_case(&exe_stem(&clean)) {
                    existing.name = name;
                }
            }
            return;
        }
        let name = preferred_name
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| exe_stem(&clean));
        let is_system = is_system_path(&lower, &win_dir);
        let is_running = running_set.contains(&lower);
        let initial = name
            .chars()
            .find(|c| c.is_alphanumeric())
            .unwrap_or('A')
            .to_ascii_uppercase();
        map.insert(
            lower.clone(),
            DiscoveredApp {
                name,
                path: clean,
                path_lower: lower,
                is_system,
                is_running,
                initial,
            },
        );
    };

    // 1. Extra paths (e.g. from saved blocked/history list or manual + Add .exe)
    for p in extra_paths {
        insert_candidate(p, None);
    }

    // 2. Running processes
    for p in &running_list {
        insert_candidate(p, None);
    }

    // 3. Start Menu shortcuts
    for (p, name) in scan_start_menu() {
        insert_candidate(&p, Some(name));
    }

    // 4. Registry Uninstall keys
    for (p, name) in scan_registry_uninstall() {
        insert_candidate(&p, Some(name));
    }

    // 5. Common install directories (Program Files, Program Files (x86),
    //    %LOCALAPPDATA%, %LOCALAPPDATA%\Programs, %USERPROFILE%\.gemini\bin)
    for p in scan_install_dirs() {
        insert_candidate(&p, None);
    }

    let mut list: Vec<DiscoveredApp> = map.into_values().collect();
    list.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    list
}

fn scan_install_dirs() -> Vec<String> {
    let mut out = Vec::new();
    let mut roots: Vec<(PathBuf, usize)> = Vec::new();

    if let Some(pf) = env::var_os("ProgramFiles") {
        roots.push((PathBuf::from(pf), 3));
    }
    if let Some(pf86) = env::var_os("ProgramFiles(x86)") {
        roots.push((PathBuf::from(pf86), 3));
    }
    if let Some(local) = env::var_os("LOCALAPPDATA") {
        let local_path = PathBuf::from(local);
        roots.push((local_path.join("Programs"), 4));
        roots.push((local_path, 3));
    }
    if let Some(profile) = env::var_os("USERPROFILE") {
        roots.push((PathBuf::from(profile).join(".gemini").join("bin"), 3));
    }

    for (root, max_depth) in roots {
        if root.is_dir() {
            walk_exe_dir(&root, 0, max_depth, &mut out);
        }
    }
    out
}

fn walk_exe_dir(dir: &Path, depth: usize, max_depth: usize, out: &mut Vec<String>) {
    if depth > max_depth {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                if is_ignored_dir_name(name) {
                    continue;
                }
            }
            walk_exe_dir(&p, depth + 1, max_depth, out);
        } else if p
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("exe"))
            .unwrap_or(false)
        {
            let s = p.to_string_lossy();
            if !is_ignored_exe_path(&s) {
                out.push(s.to_string());
            }
        }
    }
}

pub fn is_ignored_dir_name(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    matches!(
        n.as_str(),
        "temp"
            | "tmp"
            | "cache"
            | "caches"
            | "crashpad"
            | "crashreports"
            | "logs"
            | "log"
            | "updater"
            | "updates"
            | "node_modules"
            | "locales"
            | "resources"
            | "swiftshader"
            | "gpucache"
            | "code cache"
            | "d3dscache"
            | "packages"
            | "windowsapps"
            | "microsoft"
            | "pip"
    )
}

pub fn is_ignored_exe_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    if lower.contains("\\temp\\") || lower.contains("\\tmp\\") {
        return true;
    }
    let stem = Path::new(&lower)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    stem.starts_with("unins")
        || stem.contains("uninstall")
        || stem.starts_with("vc_redist")
        || stem.starts_with("crashpad")
        || stem.starts_with("createdump")
        || stem.ends_with("setup")
        || stem == "squirrel"
        || stem == "update"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignored_dirs_and_exes_filter_noise() {
        assert!(is_ignored_dir_name("Temp"));
        assert!(is_ignored_dir_name("node_modules"));
        assert!(is_ignored_dir_name("CrashReports"));
        assert!(!is_ignored_dir_name("Vivaldi"));
        assert!(!is_ignored_dir_name("Microsoft VS Code"));

        assert!(is_ignored_exe_path(
            "C:\\Users\\Me\\AppData\\Local\\Temp\\setup.exe"
        ));
        assert!(is_ignored_exe_path(
            "C:\\Program Files\\Foo\\unins000.exe"
        ));
        assert!(is_ignored_exe_path(
            "C:\\Users\\Me\\AppData\\Local\\Programs\\App\\Update.exe"
        ));
        assert!(!is_ignored_exe_path(
            "C:\\Users\\Me\\AppData\\Local\\Vivaldi\\Application\\vivaldi.exe"
        ));
        assert!(!is_ignored_exe_path(
            "C:\\Users\\Me\\AppData\\Local\\Programs\\Microsoft VS Code\\Code.exe"
        ));
    }
}

fn exe_stem(path: &str) -> String {
    Path::new(path)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| path.to_string())
}

fn get_windows_dir_lower() -> String {
    let mut buf = [0u16; MAX_PATH as usize];
    let len = unsafe { GetWindowsDirectoryW(Some(&mut buf)) };
    if len == 0 {
        return "c:\\windows\\".to_string();
    }
    let mut s = String::from_utf16_lossy(&buf[..len as usize]).to_lowercase();
    if !s.ends_with('\\') {
        s.push('\\');
    }
    s
}

pub fn is_system_path(lower_path: &str, win_dir_lower: &str) -> bool {
    lower_path.starts_with(win_dir_lower)
        || lower_path.contains("\\windows\\system32\\")
        || lower_path.contains("\\windows\\syswow64\\")
        || lower_path.contains("\\windows\\winsxs\\")
}

fn scan_running_processes() -> Vec<String> {
    let mut out = Vec::new();
    let Ok(snap) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return out;
    };
    let mut pe = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut ok = unsafe { Process32FirstW(snap, &mut pe) }.is_ok();
    let mut path_buf = [0u16; 1024];
    while ok {
        if pe.th32ProcessID > 4 {
            if let Ok(proc_h) =
                unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pe.th32ProcessID) }
            {
                let mut len = path_buf.len() as u32;
                if unsafe {
                    QueryFullProcessImageNameW(
                        proc_h,
                        PROCESS_NAME_WIN32,
                        PWSTR(path_buf.as_mut_ptr()),
                        &mut len,
                    )
                }
                .is_ok()
                {
                    out.push(String::from_utf16_lossy(&path_buf[..len as usize]));
                }
                unsafe {
                    let _ = CloseHandle(proc_h);
                }
            }
        }
        ok = unsafe { Process32NextW(snap, &mut pe) }.is_ok();
    }
    unsafe {
        let _ = CloseHandle(snap);
    }
    out
}

fn scan_start_menu() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for csidl in [CSIDL_COMMON_PROGRAMS as i32, CSIDL_PROGRAMS as i32] {
        let mut buf = [0u16; MAX_PATH as usize];
        if unsafe { SHGetSpecialFolderPathW(None, &mut buf, csidl, false) }.as_bool() {
            let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            let dir = PathBuf::from(String::from_utf16_lossy(&buf[..end]));
            walk_lnk_dir(&dir, 0, &mut out);
        }
    }
    out
}

fn walk_lnk_dir(dir: &Path, depth: usize, out: &mut Vec<(String, String)>) {
    if depth > 4 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            walk_lnk_dir(&p, depth + 1, out);
        } else if p
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("lnk"))
            .unwrap_or(false)
        {
            if let Some(target) = resolve_lnk(&p) {
                let name = p
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_default();
                if !name.to_lowercase().contains("uninstall") {
                    out.push((target, name));
                }
            }
        }
    }
}

fn resolve_lnk(lnk_path: &Path) -> Option<String> {
    use windows::core::Interface;
    let link: IShellLinkW =
        unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()? };
    let persist: IPersistFile = link.cast().ok()?;
    let wide: Vec<u16> = lnk_path
        .as_os_str()
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        persist.Load(PCWSTR(wide.as_ptr()), STGM_READ).ok()?;
        let mut target = [0u16; MAX_PATH as usize];
        link.GetPath(&mut target, null_mut(), SLGP_RAWPATH.0 as u32)
            .ok()?;
        let end = target.iter().position(|&c| c == 0).unwrap_or(target.len());
        let s = String::from_utf16_lossy(&target[..end]);
        if s.to_ascii_lowercase().ends_with(".exe") {
            Some(s)
        } else {
            None
        }
    }
}

fn scan_registry_uninstall() -> Vec<(String, String)> {
    let mut out = Vec::new();
    let subkey = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall";
    let wow_subkey = "SOFTWARE\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall";
    scan_uninstall_hive(HKEY_LOCAL_MACHINE, subkey, &mut out);
    scan_uninstall_hive(HKEY_LOCAL_MACHINE, wow_subkey, &mut out);
    scan_uninstall_hive(HKEY_CURRENT_USER, subkey, &mut out);
    out
}

fn scan_uninstall_hive(root: HKEY, subkey: &str, out: &mut Vec<(String, String)>) {
    let wide_sub: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
    let mut hkey = HKEY::default();
    if unsafe {
        RegOpenKeyExW(
            root,
            PCWSTR(wide_sub.as_ptr()),
            0,
            KEY_READ | KEY_WOW64_64KEY,
            &mut hkey,
        )
    }
    .is_err()
    {
        return;
    }

    let mut idx = 0u32;
    let mut name_buf = [0u16; 256];
    loop {
        let mut name_len = name_buf.len() as u32;
        if unsafe {
            RegEnumKeyExW(
                hkey,
                idx,
                PWSTR(name_buf.as_mut_ptr()),
                &mut name_len,
                None,
                PWSTR::null(),
                None,
                None,
            )
        }
        .is_err()
        {
            break;
        }
        idx += 1;

        let mut app_key = HKEY::default();
        if unsafe {
            RegOpenKeyExW(
                hkey,
                PCWSTR(name_buf.as_ptr()),
                0,
                KEY_READ | KEY_WOW64_64KEY,
                &mut app_key,
            )
        }
        .is_ok()
        {
            let display_name = reg_read_string(app_key, "DisplayName");
            let display_icon = reg_read_string(app_key, "DisplayIcon");
            let install_loc = reg_read_string(app_key, "InstallLocation");

            if let Some(dname) = display_name {
                if !dname.to_lowercase().contains("update") {
                    if let Some(icon_exe) =
                        display_icon.as_deref().and_then(extract_exe_from_icon_str)
                    {
                        out.push((icon_exe, dname.clone()));
                    } else if let Some(loc) = install_loc {
                        if let Some(found) = find_main_exe_in_dir(Path::new(&loc), &dname) {
                            out.push((found, dname));
                        }
                    }
                }
            }
            unsafe {
                let _ = RegCloseKey(app_key);
            }
        }
    }

    unsafe {
        let _ = RegCloseKey(hkey);
    }
}

fn reg_read_string(key: HKEY, value_name: &str) -> Option<String> {
    let wide: Vec<u16> = value_name.encode_utf16().chain(std::iter::once(0)).collect();
    let mut buf = [0u16; 512];
    let mut bytes = (buf.len() * 2) as u32;
    let status = unsafe {
        RegQueryValueExW(
            key,
            PCWSTR(wide.as_ptr()),
            None,
            None,
            Some(buf.as_mut_ptr() as *mut u8),
            Some(&mut bytes),
        )
    };
    if status.is_err() || bytes < 2 {
        return None;
    }
    let chars = (bytes as usize) / 2;
    let slice = &buf[..chars.min(buf.len())];
    let end = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
    let s = String::from_utf16_lossy(&slice[..end]).trim().to_string();
    if s.is_empty() { None } else { Some(s) }
}

fn extract_exe_from_icon_str(raw: &str) -> Option<String> {
    let before_comma = raw.split(',').next()?.trim().trim_matches('"');
    if before_comma.to_ascii_lowercase().ends_with(".exe") {
        Some(before_comma.to_string())
    } else {
        None
    }
}

fn find_main_exe_in_dir(dir: &Path, display_name: &str) -> Option<String> {
    let entries = fs::read_dir(dir).ok()?;
    let lower_name = display_name.to_lowercase();
    let mut fallback = None;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("exe"))
            .unwrap_or(false)
        {
            let stem = p
                .file_stem()
                .map(|s| s.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            if stem.contains("unins") || stem.contains("setup") || stem.contains("crash") {
                continue;
            }
            if lower_name.contains(&stem) || stem.contains(&lower_name) {
                return Some(p.to_string_lossy().to_string());
            }
            if fallback.is_none() {
                fallback = Some(p.to_string_lossy().to_string());
            }
        }
    }
    fallback
}

/// Opens a Win32 file picker for selecting a custom .exe file.
pub fn pick_exe_dialog(hwnd: HWND) -> Option<String> {
    let mut file_buf = [0u16; MAX_PATH as usize * 2];
    let filter: Vec<u16> = "Executables (*.exe)\0*.exe\0All Files (*.*)\0*.*\0\0"
        .encode_utf16()
        .collect();
    let title: Vec<u16> = "Select Executable to Block\0".encode_utf16().collect();
    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: PWSTR(file_buf.as_mut_ptr()),
        nMaxFile: file_buf.len() as u32,
        lpstrTitle: PCWSTR(title.as_ptr()),
        Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    if unsafe { GetOpenFileNameW(&mut ofn) }.as_bool() {
        let end = file_buf.iter().position(|&c| c == 0).unwrap_or(file_buf.len());
        let path = String::from_utf16_lossy(&file_buf[..end]);
        normalize_exe_display(&path)
    } else {
        None
    }
}

/// Lazily extracts an `.exe` icon via SHGetFileInfoW and uploads it to an ID2D1Bitmap.
pub fn extract_d2d_icon(rt: &ID2D1HwndRenderTarget, exe_path: &str) -> Option<ID2D1Bitmap> {
    let wide: Vec<u16> = exe_path.encode_utf16().chain(std::iter::once(0)).collect();
    let mut shfi = SHFILEINFOW::default();
    let res = unsafe {
        SHGetFileInfoW(
            PCWSTR(wide.as_ptr()),
            windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_NORMAL,
            Some(&mut shfi),
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        )
    };
    if res == 0 || shfi.hIcon.is_invalid() {
        return None;
    }
    let bitmap = hicon_to_d2d_bitmap(rt, shfi.hIcon);
    unsafe {
        let _ = DestroyIcon(shfi.hIcon);
    }
    bitmap
}

fn hicon_to_d2d_bitmap(
    rt: &ID2D1HwndRenderTarget,
    hicon: windows::Win32::UI::WindowsAndMessaging::HICON,
) -> Option<ID2D1Bitmap> {
    let mut info = ICONINFO::default();
    unsafe { GetIconInfo(hicon, &mut info).ok()? };

    const SIZE: i32 = 32;
    let screen_dc = unsafe { GetDC(None) };
    let mem_dc = unsafe { CreateCompatibleDC(screen_dc) };

    let mut bmi = BITMAPINFO::default();
    bmi.bmiHeader = BITMAPINFOHEADER {
        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: SIZE,
        biHeight: -SIZE, // top-down
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB.0,
        ..Default::default()
    };

    let mut pixels = vec![0u8; (SIZE * SIZE * 4) as usize];
    let target_bmp = if !info.hbmColor.is_invalid() {
        info.hbmColor
    } else {
        info.hbmMask
    };

    let rows = unsafe {
        GetDIBits(
            mem_dc,
            target_bmp,
            0,
            SIZE as u32,
            Some(pixels.as_mut_ptr() as *mut _),
            &mut bmi,
            DIB_RGB_COLORS,
        )
    };

    unsafe {
        let _ = DeleteDC(mem_dc);
        ReleaseDC(None, screen_dc);
        if !info.hbmColor.is_invalid() {
            let _ = DeleteObject(info.hbmColor);
        }
        if !info.hbmMask.is_invalid() {
            let _ = DeleteObject(info.hbmMask);
        }
    }

    if rows == 0 {
        return None;
    }

    // Premultiply alpha for Direct2D
    for px in pixels.chunks_exact_mut(4) {
        let a = px[3] as u16;
        if a < 255 {
            px[0] = ((px[0] as u16 * a) / 255) as u8;
            px[1] = ((px[1] as u16 * a) / 255) as u8;
            px[2] = ((px[2] as u16 * a) / 255) as u8;
        }
    }

    let props = D2D1_BITMAP_PROPERTIES {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.0,
        dpiY: 96.0,
    };

    unsafe {
        rt.CreateBitmap(
            windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_U {
                width: SIZE as u32,
                height: SIZE as u32,
            },
            Some(pixels.as_ptr() as *const _),
            (SIZE * 4) as u32,
            &props,
        )
        .ok()
    }
}
