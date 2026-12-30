#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::env;
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

const CREATE_NO_WINDOW: u32 = 0x08000000;
const APP_NAME: &str = "NetLock PC";
const APP_VERSION: &str = "1.0.0";
const EXE_NAME: &str = "NetLockPC.exe";
const UNINSTALL_KEY: &str = r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\NetLockPC";
const TASK_NAME: &str = "NetLock Firewall";

const PAYLOAD_EXE: &[u8] = include_bytes!("../../NetLockPC.exe");

#[link(name = "user32")]
extern "system" {
    fn MessageBoxW(hwnd: *mut core::ffi::c_void, text: *const u16, caption: *const u16, utype: u32) -> i32;
}

const MB_OK: u32 = 0x0;
const MB_YESNO: u32 = 0x4;
const MB_ICONINFORMATION: u32 = 0x40;
const MB_ICONQUESTION: u32 = 0x20;
const MB_ICONERROR: u32 = 0x10;
const IDYES: i32 = 6;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn msg_box(text: &str, title: &str, flags: u32) -> i32 {
    let t = wide(text);
    let c = wide(title);
    unsafe { MessageBoxW(std::ptr::null_mut(), t.as_ptr(), c.as_ptr(), flags) }
}

fn install_dir() -> PathBuf {
    let pf = env::var_os("ProgramFiles").unwrap_or_else(|| r"C:\Program Files".into());
    PathBuf::from(pf).join(APP_NAME)
}

fn desktop_shortcut() -> PathBuf {
    let pub_dir = env::var_os("PUBLIC").unwrap_or_else(|| r"C:\Users\Public".into());
    PathBuf::from(pub_dir).join("Desktop").join("NetLock PC.lnk")
}

fn start_menu_shortcut() -> PathBuf {
    let pd = env::var_os("ProgramData").unwrap_or_else(|| r"C:\ProgramData".into());
    PathBuf::from(pd)
        .join("Microsoft")
        .join("Windows")
        .join("Start Menu")
        .join("Programs")
        .join("NetLock PC.lnk")
}

fn create_shortcut(lnk: &Path, target: &Path, work_dir: &Path) {
    let ps = format!(
        "$ws = New-Object -ComObject WScript.Shell; \
         $s = $ws.CreateShortcut('{}'); \
         $s.TargetPath = '{}'; \
         $s.WorkingDirectory = '{}'; \
         $s.IconLocation = '{},0'; \
         $s.Description = 'NetLock PC - Offline Per-App Windows Firewall'; \
         $s.Save()",
        lnk.display().to_string().replace('\'', "''"),
        target.display().to_string().replace('\'', "''"),
        work_dir.display().to_string().replace('\'', "''"),
        target.display().to_string().replace('\'', "''"),
    );
    let _ = Command::new("powershell.exe")
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps])
        .creation_flags(CREATE_NO_WINDOW)
        .status();
}

fn reg_add_sz(name: &str, value: &str) {
    let _ = Command::new("reg.exe")
        .args(["add", UNINSTALL_KEY, "/v", name, "/t", "REG_SZ", "/d", value, "/f"])
        .creation_flags(CREATE_NO_WINDOW)
        .status();
}

fn reg_add_dword(name: &str, value: u32) {
    let v = value.to_string();
    let _ = Command::new("reg.exe")
        .args(["add", UNINSTALL_KEY, "/v", name, "/t", "REG_DWORD", "/d", &v, "/f"])
        .creation_flags(CREATE_NO_WINDOW)
        .status();
}

fn install() -> Result<(), String> {
    let dir = install_dir();
    let target_exe = dir.join(EXE_NAME);
    let uninst_exe = dir.join("Uninstall.exe");

    // Stop any running instance so files can be replaced cleanly
    let _ = Command::new("taskkill.exe")
        .args(["/F", "/IM", EXE_NAME])
        .creation_flags(CREATE_NO_WINDOW)
        .status();

    fs::create_dir_all(&dir).map_err(|e| format!("Failed to create folder {}: {e}", dir.display()))?;
    fs::write(&target_exe, PAYLOAD_EXE)
        .map_err(|e| format!("Failed to write {}: {e}", target_exe.display()))?;

    if let Ok(self_exe) = env::current_exe() {
        let _ = fs::copy(&self_exe, &uninst_exe);
    }

    create_shortcut(&desktop_shortcut(), &target_exe, &dir);
    create_shortcut(&start_menu_shortcut(), &target_exe, &dir);

    let uninst_cmd = format!("\"{}\" --uninstall", uninst_exe.display());
    reg_add_sz("DisplayName", APP_NAME);
    reg_add_sz("DisplayVersion", APP_VERSION);
    reg_add_sz("Publisher", "NetLock PC");
    reg_add_sz("InstallLocation", &dir.to_string_lossy());
    reg_add_sz("DisplayIcon", &format!("{},0", target_exe.display()));
    reg_add_sz("UninstallString", &uninst_cmd);
    reg_add_dword("NoModify", 1);
    reg_add_dword("NoRepair", 1);
    reg_add_dword("EstimatedSize", (PAYLOAD_EXE.len() / 1024).max(1) as u32);

    let choice = msg_box(
        "NetLock PC has been installed to C:\\Program Files\\NetLock PC.\n\nDesktop and Start Menu shortcuts were created.\n\nLaunch NetLock PC now?",
        "NetLock PC Setup",
        MB_YESNO | MB_ICONINFORMATION,
    );
    if choice == IDYES {
        let _ = Command::new(&target_exe).current_dir(&dir).spawn();
    }
    Ok(())
}

fn uninstall() -> Result<(), String> {
    let dir = install_dir();
    let target_exe = dir.join(EXE_NAME);

    let _ = Command::new("taskkill.exe")
        .args(["/F", "/IM", EXE_NAME])
        .creation_flags(CREATE_NO_WINDOW)
        .status();

    if target_exe.exists() {
        let _ = Command::new(&target_exe)
            .arg("--panic-reset")
            .creation_flags(CREATE_NO_WINDOW)
            .status();
    }

    let _ = Command::new("schtasks.exe")
        .args(["/Delete", "/TN", TASK_NAME, "/F"])
        .creation_flags(CREATE_NO_WINDOW)
        .status();

    let _ = fs::remove_file(desktop_shortcut());
    let _ = fs::remove_file(start_menu_shortcut());
    let _ = Command::new("reg.exe")
        .args(["delete", UNINSTALL_KEY, "/f"])
        .creation_flags(CREATE_NO_WINDOW)
        .status();

    let _ = fs::remove_file(&target_exe);
    // Remove Uninstall.exe and folder after process exits
    let cleanup = format!(
        "ping -n 2 127.0.0.1 >nul & rmdir /S /Q \"{}\"",
        dir.display()
    );
    let _ = Command::new("cmd.exe")
        .args(["/C", &cleanup])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();

    msg_box(
        "NetLock PC has been uninstalled and all NetLock firewall rules were removed.",
        "NetLock PC Uninstall",
        MB_OK | MB_ICONINFORMATION,
    );
    Ok(())
}

fn main() -> ExitCode {
    if env::args().any(|a| a == "--uninstall") {
        let confirm = msg_box(
            "Uninstall NetLock PC and clear all NetLock firewall rules?",
            "NetLock PC Uninstall",
            MB_YESNO | MB_ICONQUESTION,
        );
        if confirm != IDYES {
            return ExitCode::SUCCESS;
        }
        return match uninstall() {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                msg_box(&e, "NetLock PC Uninstall Error", MB_OK | MB_ICONERROR);
                ExitCode::FAILURE
            }
        };
    }

    let confirm = msg_box(
        "Install NetLock PC v1.0.0?\n\nLocation: C:\\Program Files\\NetLock PC\nShortcuts: Desktop & Start Menu",
        "NetLock PC Setup",
        MB_YESNO | MB_ICONQUESTION,
    );
    if confirm != IDYES {
        return ExitCode::SUCCESS;
    }

    match install() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            msg_box(&e, "NetLock PC Setup Error", MB_OK | MB_ICONERROR);
            ExitCode::FAILURE
        }
    }
}
