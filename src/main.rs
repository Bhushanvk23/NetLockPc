#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod discovery;
mod firewall;
mod icons;
mod startup;
mod theme;
mod tray;
mod ui;
mod ui_paint;

use std::env;
use std::process::ExitCode;

use windows::core::w;
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, SetForegroundWindow, ShowWindow, SW_RESTORE,
};

struct MutexGuard(HANDLE);

impl Drop for MutexGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

fn main() -> ExitCode {
    if env::args().any(|a| a == "--panic-reset") {
        let _ = firewall::remove_all_rules();
        return ExitCode::SUCCESS;
    }

    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }

    // Enforce single-instance
    let mutex_handle = unsafe {
        CreateMutexW(None, false, w!("Local\\NetLockFirewallSingleInstance"))
    };
    let Ok(mutex) = mutex_handle else {
        unsafe { CoUninitialize() };
        return ExitCode::FAILURE;
    };
    let _guard = MutexGuard(mutex);

    let start_hidden = env::args().any(|a| a == "--background" || a == "--tray");

    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        if !start_hidden {
            unsafe {
                if let Ok(existing) = FindWindowW(w!("NetLockPCMainWindow"), None) {
                    if !existing.is_invalid() {
                        let _ = ShowWindow(existing, SW_RESTORE);
                        let _ = SetForegroundWindow(existing);
                    }
                }
            }
        }
        unsafe {
            CoUninitialize();
        }
        return ExitCode::SUCCESS;
    }

    let hinstance = unsafe { GetModuleHandleW(None).unwrap_or_default().into() };
    let res = ui::run_window(hinstance, start_hidden);

    unsafe {
        CoUninitialize();
    }

    if res.is_ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
