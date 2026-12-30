use windows::core::w;
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyIcon, DestroyMenu, GetCursorPos, SetForegroundWindow,
    TrackPopupMenu, HICON, MF_SEPARATOR, MF_STRING, TPM_BOTTOMALIGN, TPM_LEFTALIGN, WM_APP,
};

use crate::icons::create_tray_hicon;

pub const WM_TRAY_ICON: u32 = WM_APP + 2;
pub const CMD_TRAY_OPEN: usize = 1001;
pub const CMD_TRAY_TOGGLE: usize = 1002;
pub const CMD_TRAY_ALLOW_ALL: usize = 1003;
pub const CMD_TRAY_EXIT: usize = 1004;

pub struct TrayIcon {
    hwnd: HWND,
    hicon: HICON,
    added: bool,
}

impl TrayIcon {
    pub fn new(hwnd: HWND, active: bool, blocked_count: usize) -> Self {
        let hicon = create_tray_hicon(active);
        let mut tray = Self {
            hwnd,
            hicon,
            added: false,
        };
        tray.add_or_update(active, blocked_count);
        tray
    }

    pub fn re_add(&mut self, active: bool, blocked_count: usize) {
        self.added = false;
        self.add_or_update(active, blocked_count);
    }

    pub fn add_or_update(&mut self, active: bool, blocked_count: usize) {
        let new_icon = create_tray_hicon(active);
        if !self.hicon.is_invalid() {
            unsafe {
                let _ = DestroyIcon(self.hicon);
            }
        }
        self.hicon = new_icon;

        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: WM_TRAY_ICON,
            hIcon: self.hicon,
            ..Default::default()
        };

        let tip = if active {
            if blocked_count == 1 {
                "NetLock PC • Active (1 app blocked)".to_string()
            } else {
                format!("NetLock PC • Active ({blocked_count} apps blocked)")
            }
        } else {
            "NetLock PC • Inactive".to_string()
        };
        let wide: Vec<u16> = tip.encode_utf16().collect();
        let len = wide.len().min(nid.szTip.len() - 1);
        nid.szTip[..len].copy_from_slice(&wide[..len]);

        unsafe {
            if !self.added {
                self.added = Shell_NotifyIconW(NIM_ADD, &nid).as_bool();
            } else {
                let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
            }
        }
    }

    pub fn show_context_menu(&self, active: bool) {
        unsafe {
            let Ok(menu) = CreatePopupMenu() else {
                return;
            };
            let _ = AppendMenuW(menu, MF_STRING, CMD_TRAY_OPEN, w!("Open NetLock"));
            let toggle_label = if active {
                w!("Firewall: Active (Turn Off & Exit)")
            } else {
                w!("Firewall: Inactive (Enable)")
            };
            let _ = AppendMenuW(menu, MF_STRING, CMD_TRAY_TOGGLE, toggle_label);
            let _ = AppendMenuW(menu, MF_STRING, CMD_TRAY_ALLOW_ALL, w!("Allow All (Clear Rules)"));
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            let _ = AppendMenuW(menu, MF_STRING, CMD_TRAY_EXIT, w!("Exit"));

            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(self.hwnd);
            let _ = TrackPopupMenu(menu, TPM_LEFTALIGN | TPM_BOTTOMALIGN, pt.x, pt.y, 0, self.hwnd, None);
            let _ = DestroyMenu(menu);
        }
    }

    pub fn remove(&mut self) {
        if self.added {
            let nid = NOTIFYICONDATAW {
                cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: self.hwnd,
                uID: 1,
                ..Default::default()
            };
            unsafe {
                let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            }
            self.added = false;
        }
        if !self.hicon.is_invalid() {
            unsafe {
                let _ = DestroyIcon(self.hicon);
            }
            self.hicon = HICON::default();
        }
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        self.remove();
    }
}
