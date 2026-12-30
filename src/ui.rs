use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_U;
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Bitmap, ID2D1Factory, ID2D1HwndRenderTarget,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_HWND_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_PROPERTIES,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, DWRITE_FACTORY_TYPE_SHARED,
};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWINDOWATTRIBUTE};
use windows::Win32::Graphics::Gdi::{
    CreateFontW, CreateSolidBrush, DeleteObject, InvalidateRect, SetBkColor, SetTextColor,
    ValidateRect, HBRUSH, HDC, HFONT,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetWindowLongPtrW,
    GetWindowTextLengthW, GetWindowTextW, LoadCursorW, PostQuitMessage, RegisterClassW,
    SetCursor, SetTimer, SetWindowLongPtrW, SetWindowPos, SetWindowTextW, ShowWindow,
    CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, EN_CHANGE, ES_AUTOHSCROLL, GWLP_USERDATA,
    HTCLIENT, IDC_ARROW, IDC_HAND, MINMAXINFO, SWP_NOMOVE, SWP_NOZORDER, SW_HIDE, SW_SHOW,
    WM_APP, WM_CLOSE, WM_COMMAND, WM_CREATE, WM_CTLCOLOREDIT, WM_DESTROY, WM_DPICHANGED,
    WM_GETMINMAXINFO, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT,
    WM_SETCURSOR, WM_SETICON, WM_SIZE, WM_TIMER, WNDCLASSW, WS_CHILD, WS_EX_APPWINDOW,
    WS_OVERLAPPEDWINDOW, ICON_BIG, ICON_SMALL, DestroyIcon,
};

use crate::config::AppConfig;
use crate::discovery::{
    extract_d2d_icon, pick_exe_dialog, spawn_discovery, DiscoveredApp, WM_DISCOVERY_DONE,
};
use crate::firewall;
use crate::icons;
use crate::startup;
use crate::theme::{Brushes, TextFormats};
use crate::tray::{
    TrayIcon, CMD_TRAY_ALLOW_ALL, CMD_TRAY_EXIT, CMD_TRAY_OPEN, CMD_TRAY_TOGGLE, WM_TRAY_ICON,
};
use crate::ui_paint::{
    draw_app_row, draw_filter_row, draw_master_card, draw_setup_modal, draw_text, draw_top_bar,
    HitId, PaintContext, Rect, Tab,
};

const WM_FIREWALL_RESULT: u32 = WM_APP + 3;
const WM_MOUSELEAVE: u32 = 0x02A3;
const EM_SETCUEBANNER: u32 = 0x1501;
const TIMER_SEARCH_DEBOUNCE: usize = 1;
const TIMER_FIREWALL_DEBOUNCE: usize = 2;
const TIMER_TOAST: usize = 3;

const DWMWA_USE_IMMERSIVE_DARK_MODE: DWMWINDOWATTRIBUTE = DWMWINDOWATTRIBUTE(20);
const DWMWA_CAPTION_COLOR: DWMWINDOWATTRIBUTE = DWMWINDOWATTRIBUTE(35);

pub struct AppState {
    pub hwnd: HWND,
    pub dpi: u32,
    pub width_dip: f32,
    pub height_dip: f32,
    pub config: AppConfig,
    pub all_apps: Vec<DiscoveredApp>,
    pub filtered_indices: Vec<usize>,
    pub scanning: bool,
    pub active_tab: Tab,
    pub search_open: bool,
    pub search_query: String,
    pub show_guide: bool,
    pub scroll_y: f32,
    pub max_scroll: f32,
    pub hover: HitId,
    pub toast: Option<String>,
    pub fw_status: Option<String>,
    pub edit_hwnd: HWND,
    pub edit_brush: HBRUSH,
    pub edit_font: HFONT,
    pub tray: Option<TrayIcon>,
    pub taskbar_created_msg: u32,
    pub exit_after_sync: bool,
    pub force_exit: bool,
    pub d2d: ID2D1Factory,
    pub rt: Option<ID2D1HwndRenderTarget>,
    pub brushes: Option<Brushes>,
    pub fmt: TextFormats,
    pub icon_cache: HashMap<String, Option<ID2D1Bitmap>>,
    pub list_top: f32,
    pub modal_bounds: Rect,
}

impl AppState {
    pub fn scale(&self) -> f32 {
        self.dpi as f32 / 96.0
    }

    pub fn dip_to_px(&self, dip: f32) -> i32 {
        (dip * self.scale()).round() as i32
    }

    pub fn content_bounds(&self) -> (f32, f32) {
        let max_w = 640.0_f32;
        let pad = 16.0_f32;
        let usable = (self.width_dip - pad * 2.0).min(max_w);
        let left = (self.width_dip - usable) * 0.5;
        (left, left + usable)
    }

    pub fn refilter(&mut self) {
        let q = self.search_query.trim().to_lowercase();
        self.filtered_indices = filter_app_indices(
            &self.all_apps,
            self.active_tab,
            self.config.show_system_apps,
            &q,
            |path| self.config.is_blocked(path),
            |path| self.config.is_in_history(path),
        );
        self.clamp_scroll();
    }

    pub fn clamp_scroll(&mut self) {
        let row_h = 70.0;
        let total = self.filtered_indices.len() as f32 * row_h;
        let view_h = (self.height_dip - self.list_top - 14.0).max(0.0);
        self.max_scroll = (total - view_h).max(0.0);
        if self.scroll_y > self.max_scroll {
            self.scroll_y = self.max_scroll;
        }
        if self.scroll_y < 0.0 {
            self.scroll_y = 0.0;
        }
    }

    pub fn show_toast(&mut self, msg: impl Into<String>) {
        self.toast = Some(msg.into());
        unsafe {
            let _ = SetTimer(self.hwnd, TIMER_TOAST, 2500, None);
        }
        self.invalidate();
    }

    pub fn schedule_firewall_sync(&self) {
        unsafe {
            let _ = SetTimer(self.hwnd, TIMER_FIREWALL_DEBOUNCE, 120, None);
        }
    }

    pub fn sync_tray(&mut self) {
        if let Some(tray) = &mut self.tray {
            tray.add_or_update(self.config.firewall_enabled, self.config.blocked_count());
        }
    }

    pub fn invalidate(&self) {
        unsafe {
            let _ = InvalidateRect(self.hwnd, None, false);
        }
    }

    pub fn ensure_rt(&mut self) -> windows::core::Result<()> {
        if self.rt.is_some() {
            return Ok(());
        }
        let mut rc = RECT::default();
        unsafe { GetClientRect(self.hwnd, &mut rc)? };
        let w = (rc.right - rc.left).max(1) as u32;
        let h = (rc.bottom - rc.top).max(1) as u32;
        let props = D2D1_RENDER_TARGET_PROPERTIES {
            dpiX: self.dpi as f32,
            dpiY: self.dpi as f32,
            ..Default::default()
        };
        let hwnd_props = D2D1_HWND_RENDER_TARGET_PROPERTIES {
            hwnd: self.hwnd,
            pixelSize: D2D_SIZE_U { width: w, height: h },
            ..Default::default()
        };
        let rt = unsafe { self.d2d.CreateHwndRenderTarget(&props, &hwnd_props)? };
        let brushes = Brushes::create(&rt, self.config.dark_mode)?;
        self.rt = Some(rt);
        self.brushes = Some(brushes);
        self.icon_cache.clear();
        Ok(())
    }

    pub fn apply_theme(&mut self) {
        let dark = self.config.dark_mode;
        let dark_val: i32 = if dark { 1 } else { 0 };
        let caption_color: u32 = if dark { 0x00000000 } else { 0x00F7F2F2 }; // BGR #F2F2F7
        unsafe {
            let _ = DwmSetWindowAttribute(
                self.hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                &dark_val as *const _ as *const _,
                4,
            );
            let _ = DwmSetWindowAttribute(
                self.hwnd,
                DWMWA_CAPTION_COLOR,
                &caption_color as *const _ as *const _,
                4,
            );
            if !self.edit_brush.is_invalid() {
                let _ = DeleteObject(self.edit_brush);
            }
            let bg_ref = if dark { 0x001E1C1C } else { 0x00FFFFFF };
            self.edit_brush = CreateSolidBrush(COLORREF(bg_ref));
        }
        if let Some(rt) = &self.rt {
            if let Ok(brushes) = Brushes::create(rt, dark) {
                self.brushes = Some(brushes);
            }
        }
        self.invalidate();
    }

    pub fn layout_search_edit(&self) {
        if self.edit_hwnd.is_invalid() {
            return;
        }
        if self.search_open && !self.show_guide {
            let (left, right) = self.content_bounds();
            let x = self.dip_to_px(left + 38.0);
            let y = self.dip_to_px(70.0);
            let w = self.dip_to_px((right - left) - 76.0).max(40);
            let h = self.dip_to_px(22.0);
            unsafe {
                let _ = SetWindowPos(
                    self.edit_hwnd,
                    None,
                    x,
                    y,
                    w,
                    h,
                    SWP_NOZORDER,
                );
                let _ = ShowWindow(self.edit_hwnd, SW_SHOW);
                let _ = InvalidateRect(self.edit_hwnd, None, true);
            }
        } else {
            unsafe {
                let _ = ShowWindow(self.edit_hwnd, SW_HIDE);
            }
        }
    }
}

pub fn filter_app_indices<F, H>(
    apps: &[DiscoveredApp],
    tab: Tab,
    show_system: bool,
    query_lower: &str,
    is_blocked: F,
    is_in_history: H,
) -> Vec<usize>
where
    F: Fn(&str) -> bool,
    H: Fn(&str) -> bool,
{
    apps.iter()
        .enumerate()
        .filter(|(_, app)| {
            let blocked = is_blocked(&app.path);
            match tab {
                Tab::Blocked => {
                    if !blocked {
                        return false;
                    }
                }
                Tab::History => {
                    // Only show apps blocked earlier that are currently unblocked.
                    if !is_in_history(&app.path) || blocked {
                        return false;
                    }
                }
                Tab::AllApps => {
                    // show_system == true -> System Only; false -> Installed (user apps) only.
                    if show_system != app.is_system {
                        return false;
                    }
                }
            }
            if !query_lower.is_empty() {
                let name_hit = app.name.to_lowercase().contains(query_lower);
                let path_hit = app.path_lower.contains(query_lower);
                if !name_hit && !path_hit {
                    return false;
                }
            }
            true
        })
        .map(|(i, _)| i)
        .collect()
}

pub fn run_window(hinstance: HINSTANCE, start_hidden: bool) -> windows::core::Result<()> {
    let d2d: ID2D1Factory =
        unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? };
    let dw: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };
    let fmt = TextFormats::create(&dw, &d2d)?;

    let class_name = w!("NetLockPCMainWindow");
    let big_icon = icons::load_app_icon(hinstance, 32, true);
    let small_icon = icons::load_app_icon(hinstance, 16, true);
    let wc = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(wnd_proc),
        hInstance: hinstance,
        hIcon: big_icon,
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW)? },
        lpszClassName: class_name,
        ..Default::default()
    };
    unsafe { RegisterClassW(&wc) };

    let config = AppConfig::load();
    let state = Rc::new(RefCell::new(AppState {
        hwnd: HWND::default(),
        dpi: 96,
        width_dip: 460.0,
        height_dip: 700.0,
        config,
        all_apps: Vec::new(),
        filtered_indices: Vec::new(),
        scanning: true,
        active_tab: Tab::AllApps,
        search_open: false,
        search_query: String::new(),
        show_guide: false,
        scroll_y: 0.0,
        max_scroll: 0.0,
        hover: HitId::None,
        toast: None,
        fw_status: None,
        edit_hwnd: HWND::default(),
        edit_brush: unsafe { CreateSolidBrush(COLORREF(0x001E1C1C)) },
        edit_font: HFONT::default(),
        tray: None,
        taskbar_created_msg: unsafe {
            windows::Win32::UI::WindowsAndMessaging::RegisterWindowMessageW(w!("TaskbarCreated"))
        },
        exit_after_sync: false,
        force_exit: false,
        d2d,
        rt: None,
        brushes: None,
        fmt,
        icon_cache: HashMap::new(),
        list_top: 250.0,
        modal_bounds: Rect::new(0.0, 0.0, 0.0, 0.0),
    }));

    let ptr = Rc::into_raw(state.clone()) as isize;
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_APPWINDOW,
            class_name,
            w!("NetLock PC"),
            WS_OVERLAPPEDWINDOW
                | windows::Win32::UI::WindowsAndMessaging::WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            476,
            740,
            None,
            None,
            hinstance,
            Some(ptr as *const _),
        )?
    };

    let (w_px, h_px, extra) = {
        let mut st = state.borrow_mut();
        st.hwnd = hwnd;
        st.dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
        st.apply_theme();
        let w_px = st.dip_to_px(460.0);
        let h_px = st.dip_to_px(700.0);
        st.tray = Some(TrayIcon::new(
            hwnd,
            st.config.firewall_enabled,
            st.config.blocked_count(),
        ));
        let extra = st.config.all_tracked_paths();
        let fw_enabled = st.config.firewall_enabled && st.config.blocked_count() > 0;
        if fw_enabled {
            st.schedule_firewall_sync();
            if startup::set_start_with_windows(true).is_ok() {
                st.config.start_with_windows = true;
                let _ = st.config.save();
            }
        }
        (w_px, h_px, extra)
    };
    unsafe {
        let _ = windows::Win32::UI::WindowsAndMessaging::SendMessageW(
            hwnd,
            WM_SETICON,
            WPARAM(ICON_BIG as usize),
            LPARAM(big_icon.0 as isize),
        );
        let _ = windows::Win32::UI::WindowsAndMessaging::SendMessageW(
            hwnd,
            WM_SETICON,
            WPARAM(ICON_SMALL as usize),
            LPARAM(small_icon.0 as isize),
        );
        let _ = SetWindowPos(hwnd, None, 0, 0, w_px, h_px, SWP_NOMOVE | SWP_NOZORDER);
        if !start_hidden {
            let _ = ShowWindow(hwnd, SW_SHOW);
        }
    }
    spawn_discovery(hwnd.0 as isize, extra);

    let mut msg = windows::Win32::UI::WindowsAndMessaging::MSG::default();
    unsafe {
        while windows::Win32::UI::WindowsAndMessaging::GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = windows::Win32::UI::WindowsAndMessaging::TranslateMessage(&msg);
            windows::Win32::UI::WindowsAndMessaging::DispatchMessageW(&msg);
        }
        if !big_icon.is_invalid() {
            let _ = DestroyIcon(big_icon);
        }
        if !small_icon.is_invalid() {
            let _ = DestroyIcon(small_icon);
        }
    }
    Ok(())
}

struct Layout {
    theme_btn: Rect,
    add_btn: Rect,
    search_btn: Rect,
    help_btn: Rect,
    search_clear: Rect,
    master_card: Rect,
    master_switch: Rect,
    guide_link: Rect,
    sys_chip: Rect,
    pill_box: Rect,
    tab_all: Rect,
    tab_blocked: Rect,
    tab_history: Rect,
    banner: Option<(Rect, Rect, Rect)>,
    list_top: f32,
    guide_sw: Rect,
    guide_refresh: Rect,
    guide_wf: Rect,
    guide_done: Rect,
}

fn compute_layout(st: &AppState) -> Layout {
    let (left, right) = st.content_bounds();
    let theme_btn = Rect::new(right - 176.0, 10.0, right - 136.0, 50.0);
    let add_btn = Rect::new(right - 132.0, 10.0, right - 92.0, 50.0);
    let search_btn = Rect::new(right - 88.0, 10.0, right - 48.0, 50.0);
    let help_btn = Rect::new(right - 44.0, 10.0, right - 4.0, 50.0);

    let mut y = 60.0;
    let search_clear = Rect::new(right - 34.0, y + 4.0, right - 4.0, y + 36.0);
    if st.search_open {
        y += 48.0;
    }

    let master_card = Rect::new(left, y, right, y + 108.0);
    let master_switch = Rect::new(right - 64.0, y + 22.0, right - 14.0, y + 50.0);
    let guide_link = Rect::new(left + 14.0, y + 76.0, left + 130.0, y + 104.0);
    y += 120.0;

    // System Only chip on LEFT, segmented pill (Installed | Blocked | History) on RIGHT
    let sys_w = 104.0;
    let sys_chip = Rect::new(left, y, left + sys_w, y + 36.0);
    let pill_l = sys_chip.r + 8.0;
    let pill_w = right - pill_l;
    let pill_box = Rect::new(pill_l, y, right, y + 36.0);
    let third = (pill_w - 6.0) / 3.0;
    let tab_all = Rect::new(pill_l + 3.0, y + 3.0, pill_l + 3.0 + third, y + 33.0);
    let tab_blocked = Rect::new(pill_l + 3.0 + third, y + 3.0, pill_l + 3.0 + third * 2.0, y + 33.0);
    let tab_history = Rect::new(pill_l + 3.0 + third * 2.0, y + 3.0, pill_box.r - 3.0, y + 33.0);
    y += 46.0;

    let banner = if !st.config.guide_dismissed {
        let b = Rect::new(left, y, right, y + 66.0);
        let open = Rect::new(left + 14.0, y + 38.0, left + 115.0, y + 62.0);
        let dis = Rect::new(right - 34.0, y + 6.0, right - 6.0, y + 34.0);
        y += 76.0;
        Some((b, open, dis))
    } else {
        None
    };

    let mw = (st.width_dip - 36.0).min(410.0);
    let mh = 370.0;
    let ml = (st.width_dip - mw) * 0.5;
    let mt = (st.height_dip - mh) * 0.5;
    let mr = ml + mw;
    let guide_sw = Rect::new(mr - 80.0, mt + 137.0, mr - 30.0, mt + 165.0);
    let bw = (mw - 56.0) / 3.0;
    let by = mt + 312.0;
    let guide_refresh = Rect::new(ml + 18.0, by, ml + 18.0 + bw, by + 38.0);
    let guide_wf = Rect::new(ml + 28.0 + bw, by, ml + 28.0 + bw * 2.0, by + 38.0);
    let guide_done = Rect::new(ml + 38.0 + bw * 2.0, by, mr - 18.0, by + 38.0);

    Layout {
        theme_btn,
        add_btn,
        search_btn,
        help_btn,
        search_clear,
        master_card,
        master_switch,
        guide_link,
        sys_chip,
        pill_box,
        tab_all,
        tab_blocked,
        tab_history,
        banner,
        list_top: y,
        guide_sw,
        guide_refresh,
        guide_wf,
        guide_done,
    }
}

fn hit_test(st: &AppState, lay: &Layout, x: f32, y: f32) -> HitId {
    if st.show_guide {
        if lay.guide_sw.contains(x, y) {
            return HitId::GuideStartWithWindows;
        }
        if lay.guide_refresh.contains(x, y) {
            return HitId::GuideRefresh;
        }
        if lay.guide_wf.contains(x, y) {
            return HitId::GuideOpenFirewall;
        }
        if lay.guide_done.contains(x, y) {
            return HitId::GuideDone;
        }
        if !st.modal_bounds.contains(x, y) {
            return HitId::GuideBackdrop;
        }
        return HitId::None;
    }

    if lay.theme_btn.contains(x, y) {
        return HitId::ThemeToggle;
    }
    if lay.add_btn.contains(x, y) {
        return HitId::AddExe;
    }
    if lay.search_btn.contains(x, y) {
        return HitId::SearchToggle;
    }
    if lay.help_btn.contains(x, y) {
        return HitId::HelpBtn;
    }
    if st.search_open && lay.search_clear.contains(x, y) {
        return HitId::SearchClear;
    }
    if lay.master_switch.contains(x, y) {
        return HitId::MasterSwitch;
    }
    if lay.guide_link.contains(x, y) {
        return HitId::SetupGuideLink;
    }
    if lay.sys_chip.contains(x, y) {
        return HitId::SystemChip;
    }
    if lay.tab_all.contains(x, y) {
        return HitId::TabAll;
    }
    if lay.tab_blocked.contains(x, y) {
        return HitId::TabBlocked;
    }
    if lay.tab_history.contains(x, y) {
        return HitId::TabHistory;
    }
    if let Some((_, open, dis)) = lay.banner {
        if dis.contains(x, y) {
            return HitId::BannerDismiss;
        }
        if open.contains(x, y) {
            return HitId::BannerGuide;
        }
    }

    if y >= lay.list_top {
        let (_, right) = st.content_bounds();
        let row_h = 70.0;
        let idx_in_filtered = ((y - lay.list_top + st.scroll_y) / row_h).floor() as isize;
        if idx_in_filtered >= 0 && (idx_in_filtered as usize) < st.filtered_indices.len() {
            let row_y = lay.list_top + (idx_in_filtered as f32) * row_h - st.scroll_y;
            let toggle = Rect::new(right - 64.0, row_y + 16.0, right - 14.0, row_y + 44.0);
            if toggle.contains(x, y) {
                return HitId::RowToggle(idx_in_filtered as usize);
            }
        }
    }
    HitId::None
}

fn paint(st: &mut AppState) {
    if st.ensure_rt().is_err() {
        return;
    }
    let lay = compute_layout(st);
    st.list_top = lay.list_top;
    st.clamp_scroll();

    let (left, right) = st.content_bounds();
    let rt = st.rt.as_ref().unwrap().clone();

    // Pre-fetch icons for visible rows only
    let row_h = 70.0;
    let first_vis = (st.scroll_y / row_h).floor().max(0.0) as usize;
    let vis_count = ((st.height_dip - lay.list_top).max(0.0) / row_h).ceil() as usize + 2;
    let end_vis = (first_vis + vis_count).min(st.filtered_indices.len());
    for fi in first_vis..end_vis {
        let app_idx = st.filtered_indices[fi];
        let path_lower = st.all_apps[app_idx].path_lower.clone();
        if !st.icon_cache.contains_key(&path_lower) {
            let bmp = extract_d2d_icon(&rt, &st.all_apps[app_idx].path);
            st.icon_cache.insert(path_lower, bmp);
        }
    }

    let brushes = st.brushes.as_ref().unwrap();
    let ctx = PaintContext {
        rt: &rt,
        d2d: &st.d2d,
        brushes,
        fmt: &st.fmt,
        hover: st.hover,
    };

    unsafe {
        rt.BeginDraw();
        rt.Clear(Some(&brushes.bg));
    }

    draw_top_bar(
        &ctx,
        left,
        right,
        4.0,
        lay.theme_btn,
        lay.add_btn,
        lay.search_btn,
        lay.help_btn,
        st.search_open,
        st.config.dark_mode,
    );

    if st.search_open {
        let box_rect = Rect::new(left, 60.0, right, 100.0);
        unsafe {
            rt.FillRoundedRectangle(&box_rect.rounded(12.0), &brushes.card);
            rt.DrawRoundedRectangle(&box_rect.rounded(12.0), &brushes.sky_blue_border, 1.0, None);
        }
        icons::draw_search(
            &rt,
            &brushes.sky_blue,
            &st.fmt.round_stroke,
            left + 20.0,
            80.0,
            15.0,
        );
        icons::draw_close(
            &rt,
            &brushes.text_secondary,
            &st.fmt.round_stroke,
            right - 19.0,
            80.0,
            13.0,
        );
    }

    draw_master_card(
        &ctx,
        lay.master_card,
        lay.master_switch,
        lay.guide_link,
        st.config.firewall_enabled,
        st.config.blocked_count(),
        st.fw_status.as_deref(),
    );

    draw_filter_row(
        &ctx,
        lay.sys_chip,
        lay.pill_box,
        lay.tab_all,
        lay.tab_blocked,
        lay.tab_history,
        st.active_tab,
        st.config.blocked_count(),
        st.config.show_system_apps,
    );

    if let Some((b_rect, open_rect, dis_rect)) = lay.banner {
        unsafe {
            rt.FillRoundedRectangle(&b_rect.rounded(14.0), &brushes.sky_blue_soft);
            rt.DrawRoundedRectangle(&b_rect.rounded(14.0), &brushes.sky_blue_border, 1.0, None);
        }
        draw_text(
            &rt,
            "Quick Setup Recommended",
            &st.fmt.body_bold,
            Rect::new(b_rect.l + 14.0, b_rect.t + 6.0, dis_rect.l - 8.0, b_rect.t + 24.0),
            &brushes.text_primary,
        );
        draw_text(
            &rt,
            "Enable Start with Windows so NetLock stays ready after reboot.",
            &ctx.fmt.small,
            Rect::new(b_rect.l + 14.0, b_rect.t + 22.0, dis_rect.l - 8.0, b_rect.t + 40.0),
            &brushes.text_body,
        );
        draw_text(&rt, "Open Guide →", &st.fmt.small, open_rect, &brushes.sky_blue);
        icons::draw_close(
            &rt,
            &brushes.text_secondary,
            &st.fmt.round_stroke,
            (dis_rect.l + dis_rect.r) * 0.5,
            (dis_rect.t + dis_rect.b) * 0.5,
            12.0,
        );
    }

    // Virtualized App List
    let list_rect = Rect::new(0.0, lay.list_top, st.width_dip, st.height_dip);
    unsafe {
        rt.PushAxisAlignedClip(&list_rect.d2d(), windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
    }

    if st.filtered_indices.is_empty() {
        let msg = if st.scanning {
            "Scanning installed & running apps..."
        } else if !st.search_query.trim().is_empty() {
            "No matching apps found."
        } else if st.active_tab == Tab::Blocked {
            "No apps are blocked yet.\nToggle a switch in All Apps to block internet access."
        } else if st.active_tab == Tab::History {
            "No unblocked history yet.\nApps you unblock will appear here for quick re-blocking."
        } else if st.config.show_system_apps {
            "No system apps found."
        } else {
            "No installed apps found. Click + to add an .exe manually."
        };
        draw_text(
            &rt,
            msg,
            &st.fmt.center_body,
            Rect::new(left + 16.0, lay.list_top + 40.0, right - 16.0, lay.list_top + 130.0),
            &brushes.text_secondary,
        );
    } else {
        for fi in first_vis..end_vis {
            let app_idx = st.filtered_indices[fi];
            let app = &st.all_apps[app_idx];
            let blocked = st.config.is_blocked(&app.path);
            let row_y = lay.list_top + (fi as f32) * row_h - st.scroll_y;
            let card = Rect::new(left, row_y, right, row_y + 62.0);
            let toggle = Rect::new(right - 64.0, row_y + 16.0, right - 14.0, row_y + 44.0);
            let icon = st.icon_cache.get(&app.path_lower).and_then(|o| o.as_ref());
            draw_app_row(&ctx, card, app, blocked, icon, toggle);
        }
    }

    unsafe {
        rt.PopAxisAlignedClip();
    }

    if st.show_guide {
        st.modal_bounds = draw_setup_modal(
            &ctx,
            st.width_dip,
            st.height_dip,
            st.config.start_with_windows,
            lay.guide_sw,
            lay.guide_refresh,
            lay.guide_wf,
            lay.guide_done,
        );
    }

    if let Some(toast) = &st.toast {
        let tw = (st.width_dip - 40.0).min(380.0);
        let tl = (st.width_dip - tw) * 0.5;
        let t_rect = Rect::new(tl, st.height_dip - 54.0, tl + tw, st.height_dip - 16.0);
        unsafe {
            rt.FillRoundedRectangle(&t_rect.rounded(19.0), &brushes.toast_bg);
            rt.DrawRoundedRectangle(&t_rect.rounded(19.0), &brushes.sky_blue_border, 1.0, None);
        }
        draw_text(&rt, toast, &st.fmt.small_center, t_rect, &brushes.toast_text);
    }

    let hr = unsafe { rt.EndDraw(None, None) };
    if let Err(e) = hr {
        if e.code().0 == -2003238900 {
            // D2DERR_RECREATE_TARGET
            st.rt = None;
            st.brushes = None;
            st.icon_cache.clear();
        }
    }
}

fn handle_click(st: &mut AppState, id: HitId) {
    match id {
        HitId::ThemeToggle => {
            st.config.dark_mode = !st.config.dark_mode;
            let _ = st.config.save();
            st.apply_theme();
        }
        HitId::AddExe => {
            // Handled outside borrow_mut in WM_LBUTTONUP to avoid re-entrancy panic.
        }
        HitId::SearchToggle => {
            st.search_open = !st.search_open;
            if !st.search_open {
                st.search_query.clear();
                unsafe {
                    let _ = SetWindowTextW(st.edit_hwnd, w!(""));
                }
                st.refilter();
            }
            st.layout_search_edit();
            st.invalidate();
        }
        HitId::SearchClear => {
            st.search_query.clear();
            unsafe {
                let _ = SetWindowTextW(st.edit_hwnd, w!(""));
            }
            st.refilter();
            st.invalidate();
        }
        HitId::HelpBtn | HitId::SetupGuideLink | HitId::BannerGuide => {
            st.show_guide = true;
            st.layout_search_edit();
            st.invalidate();
        }
        HitId::GuideDone | HitId::GuideBackdrop => {
            st.show_guide = false;
            st.layout_search_edit();
            st.invalidate();
        }
        HitId::BannerDismiss => {
            st.config.guide_dismissed = true;
            let _ = st.config.save();
            st.invalidate();
        }
        HitId::MasterSwitch => toggle_master_firewall(st),
        HitId::TabAll => {
            st.active_tab = Tab::AllApps;
            st.config.show_system_apps = false;
            let _ = st.config.save();
            st.scroll_y = 0.0;
            st.refilter();
            st.invalidate();
        }
        HitId::TabBlocked => {
            st.active_tab = Tab::Blocked;
            st.scroll_y = 0.0;
            st.refilter();
            st.invalidate();
        }
        HitId::TabHistory => {
            st.active_tab = Tab::History;
            st.scroll_y = 0.0;
            st.refilter();
            st.invalidate();
        }
        HitId::SystemChip => {
            st.active_tab = Tab::AllApps;
            st.config.show_system_apps = !st.config.show_system_apps;
            let _ = st.config.save();
            st.scroll_y = 0.0;
            st.refilter();
            st.invalidate();
        }
        HitId::RowToggle(fi) => {
            if let Some(&app_idx) = st.filtered_indices.get(fi) {
                let path = st.all_apps[app_idx].path.clone();
                let is_running = st.all_apps[app_idx].is_running;
                let app_name = st.all_apps[app_idx].name.clone();
                if st.config.is_blocked(&path) {
                    let was_enabled = st.config.firewall_enabled;
                    st.config.remove_blocked(&path);
                    if was_enabled && st.config.blocked_count() == 0 {
                        st.show_toast("No apps blocked • Firewall paused for safety.");
                    }
                } else {
                    st.config.add_blocked(&path);
                    if is_running {
                        st.show_toast(format!(
                            "{app_name} is running — restart it to drop open connections."
                        ));
                    }
                }
                let _ = st.config.save();
                st.sync_tray();
                st.refilter();
                st.schedule_firewall_sync();
                st.invalidate();
            }
        }
        HitId::GuideStartWithWindows => {
            let next = !st.config.start_with_windows;
            match startup::set_start_with_windows(next) {
                Ok(()) => {
                    st.config.start_with_windows = next;
                    let _ = st.config.save();
                    st.show_toast(if next {
                        "Start with Windows enabled."
                    } else {
                        "Start with Windows disabled."
                    });
                }
                Err(_) => st.show_toast("Could not update Task Scheduler."),
            }
            st.invalidate();
        }
        HitId::GuideRefresh => {
            st.scanning = true;
            spawn_discovery(st.hwnd.0 as isize, st.config.all_tracked_paths());
            st.show_toast("Refreshing app list...");
        }
        HitId::GuideOpenFirewall => {
            let _ = std::process::Command::new("mmc.exe").arg("wf.msc").spawn();
        }
        HitId::None => {}
    }
}

fn toggle_master_firewall(st: &mut AppState) {
    let next = !st.config.firewall_enabled;
    if !st.config.set_firewall_enabled(next) {
        st.show_toast("Block at least 1 app first before turning on the firewall.");
        return;
    }
    if next && startup::set_start_with_windows(true).is_ok() {
        st.config.start_with_windows = true;
    }
    let _ = st.config.save();
    st.sync_tray();
    st.schedule_firewall_sync();
    st.invalidate();
}

fn allow_all_apps(st: &mut AppState) {
    st.config.clear_blocked();
    let _ = st.config.save();
    st.sync_tray();
    st.refilter();
    st.schedule_firewall_sync();
    st.show_toast("No apps blocked • Firewall paused for safety.");
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_CREATE {
        let cs = &*(lparam.0 as *const windows::Win32::UI::WindowsAndMessaging::CREATESTRUCTW);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);

        // Dark titlebar + black caption
        let dark: i32 = 1;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark as *const _ as *const _,
            4,
        );
        let black: u32 = 0x00000000;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_CAPTION_COLOR,
            &black as *const _ as *const _,
            4,
        );

        let st_ptr = cs.lpCreateParams as *const RefCell<AppState>;
        if let Some(st_ref) = st_ptr.as_ref() {
            st_ref.borrow_mut().hwnd = hwnd;
            let edit = CreateWindowExW(
                Default::default(),
                w!("EDIT"),
                w!(""),
                WS_CHILD | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                0,
                0,
                100,
                22,
                hwnd,
                None,
                None,
                None,
            )
            .unwrap_or_default();
            let font = CreateFontW(
                -14,
                0,
                0,
                0,
                400,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                w!("Segoe UI"),
            );
            let _ = windows::Win32::UI::WindowsAndMessaging::SendMessageW(
                edit,
                windows::Win32::UI::WindowsAndMessaging::WM_SETFONT,
                WPARAM(font.0 as usize),
                LPARAM(1),
            );
            let cue = w!("Search apps or path...");
            let _ = windows::Win32::UI::WindowsAndMessaging::SendMessageW(
                edit,
                EM_SETCUEBANNER,
                WPARAM(1),
                LPARAM(cue.as_ptr() as isize),
            );
            let mut st = st_ref.borrow_mut();
            st.edit_hwnd = edit;
            st.edit_font = font;
        }
        return LRESULT(0);
    }

    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<AppState>;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let st_ref = &*ptr;

    match msg {
        WM_SIZE => {
            let w = (lparam.0 & 0xFFFF) as u32;
            let h = ((lparam.0 >> 16) & 0xFFFF) as u32;
            let mut st = st_ref.borrow_mut();
            let s = st.scale();
            st.width_dip = w as f32 / s;
            st.height_dip = h as f32 / s;
            if let Some(rt) = &st.rt {
                let _ = rt.Resize(&D2D_SIZE_U {
                    width: w.max(1),
                    height: h.max(1),
                });
            }
            st.layout_search_edit();
            st.invalidate();
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let new_dpi = (wparam.0 & 0xFFFF) as u32;
            let suggested = &*(lparam.0 as *const RECT);
            {
                let mut st = st_ref.borrow_mut();
                st.dpi = new_dpi.max(96);
                if let Some(rt) = &st.rt {
                    rt.SetDpi(st.dpi as f32, st.dpi as f32);
                }
            }
            let _ = SetWindowPos(
                hwnd,
                None,
                suggested.left,
                suggested.top,
                suggested.right - suggested.left,
                suggested.bottom - suggested.top,
                SWP_NOZORDER,
            );
            LRESULT(0)
        }
        WM_GETMINMAXINFO => {
            let mmi = &mut *(lparam.0 as *mut MINMAXINFO);
            let st = st_ref.borrow();
            mmi.ptMinTrackSize.x = st.dip_to_px(380.0);
            mmi.ptMinTrackSize.y = st.dip_to_px(520.0);
            LRESULT(0)
        }
        WM_PAINT => {
            let mut st = st_ref.borrow_mut();
            paint(&mut st);
            let _ = ValidateRect(hwnd, None);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let mut st = st_ref.borrow_mut();
            let s = st.scale();
            let x = ((lparam.0 & 0xFFFF) as i16) as f32 / s;
            let y = (((lparam.0 >> 16) & 0xFFFF) as i16) as f32 / s;
            let lay = compute_layout(&st);
            let hit = hit_test(&st, &lay, x, y);
            if hit != st.hover {
                st.hover = hit;
                st.invalidate();
            }
            let mut tme = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            let _ = TrackMouseEvent(&mut tme);
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            let mut st = st_ref.borrow_mut();
            if st.hover != HitId::None {
                st.hover = HitId::None;
                st.invalidate();
            }
            LRESULT(0)
        }
        WM_SETCURSOR => {
            if (lparam.0 & 0xFFFF) as u32 == HTCLIENT {
                let st = st_ref.borrow();
                let cursor = if st.hover != HitId::None {
                    IDC_HAND
                } else {
                    IDC_ARROW
                };
                if let Ok(hc) = LoadCursorW(None, cursor) {
                    SetCursor(hc);
                }
                return LRESULT(1);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_LBUTTONUP => {
            let hit = {
                let st = st_ref.borrow();
                let s = st.scale();
                let x = ((lparam.0 & 0xFFFF) as i16) as f32 / s;
                let y = (((lparam.0 >> 16) & 0xFFFF) as i16) as f32 / s;
                let lay = compute_layout(&st);
                hit_test(&st, &lay, x, y)
            };
            if hit == HitId::AddExe {
                if let Some(path) = pick_exe_dialog(hwnd) {
                    let mut st = st_ref.borrow_mut();
                    if st.config.add_blocked(&path) {
                        let _ = st.config.save();
                        let extra = st.config.all_tracked_paths();
                        spawn_discovery(hwnd.0 as isize, extra);
                        if st.config.firewall_enabled {
                            st.schedule_firewall_sync();
                        }
                        st.sync_tray();
                        st.refilter();
                        st.show_toast("Added executable to blocked list.");
                    } else {
                        st.show_toast("Cannot block NetLock itself or invalid file.");
                    }
                }
            } else {
                let focus_edit = {
                    let mut st = st_ref.borrow_mut();
                    handle_click(&mut st, hit);
                    if hit == HitId::SearchToggle && st.search_open && !st.show_guide {
                        Some(st.edit_hwnd)
                    } else {
                        None
                    }
                };
                if let Some(edit_hwnd) = focus_edit {
                    if !edit_hwnd.is_invalid() {
                        unsafe {
                            let _ =
                                windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(edit_hwnd);
                        }
                    }
                }
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let mut st = st_ref.borrow_mut();
            if !st.show_guide {
                let delta = ((wparam.0 >> 16) as i16) as f32 / 120.0;
                st.scroll_y -= delta * 48.0;
                st.clamp_scroll();
                st.invalidate();
            }
            LRESULT(0)
        }
        WM_CTLCOLOREDIT => {
            let hdc = HDC(wparam.0 as *mut _);
            if let Ok(st) = st_ref.try_borrow() {
                if st.config.dark_mode {
                    SetTextColor(hdc, COLORREF(0x00FFFFFF));
                    SetBkColor(hdc, COLORREF(0x001E1C1C));
                } else {
                    SetTextColor(hdc, COLORREF(0x00131111));
                    SetBkColor(hdc, COLORREF(0x00FFFFFF));
                }
                return LRESULT(st.edit_brush.0 as isize);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_COMMAND => {
            let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
            let id = wparam.0 & 0xFFFF;
            if code == EN_CHANGE && lparam.0 != 0 {
                let _ = SetTimer(hwnd, TIMER_SEARCH_DEBOUNCE, 100, None);
            } else {
                match id {
                    CMD_TRAY_OPEN => {
                        let _ = ShowWindow(hwnd, SW_SHOW);
                        let _ = windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow(hwnd);
                    }
                    CMD_TRAY_TOGGLE => {
                        let mut st = st_ref.borrow_mut();
                        let was_active = st.config.firewall_enabled;
                        toggle_master_firewall(&mut st);
                        // If switched from Active -> Inactive via tray menu, exit cleanly after clearing rules.
                        if was_active && !st.config.firewall_enabled {
                            st.exit_after_sync = true;
                        }
                    }
                    CMD_TRAY_ALLOW_ALL => {
                        let mut st = st_ref.borrow_mut();
                        allow_all_apps(&mut st);
                    }
                    CMD_TRAY_EXIT => {
                        st_ref.borrow_mut().force_exit = true;
                        let _ = DestroyWindow(hwnd);
                    }
                    _ => {}
                }
            }
            LRESULT(0)
        }
        WM_TIMER => {
            let _ = windows::Win32::UI::WindowsAndMessaging::KillTimer(hwnd, wparam.0);
            let mut st = st_ref.borrow_mut();
            match wparam.0 {
                TIMER_SEARCH_DEBOUNCE => {
                    let len = GetWindowTextLengthW(st.edit_hwnd);
                    let mut buf = vec![0u16; (len + 1) as usize];
                    let read = GetWindowTextW(st.edit_hwnd, &mut buf);
                    st.search_query = String::from_utf16_lossy(&buf[..read as usize]);
                    st.scroll_y = 0.0;
                    st.refilter();
                    st.invalidate();
                }
                TIMER_FIREWALL_DEBOUNCE => {
                    let paths = st.config.blocked_paths();
                    let enabled = st.config.firewall_enabled;
                    let raw_hwnd = hwnd.0 as isize;
                    std::thread::spawn(move || {
                        let (ok, total_rules) = match firewall::apply_rules(&paths, enabled) {
                            Ok(res) => (1usize, res.out_rules + res.in_rules),
                            Err(_) => (0usize, 0usize),
                        };
                        let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                            HWND(raw_hwnd as *mut _),
                            WM_FIREWALL_RESULT,
                            WPARAM(ok),
                            LPARAM(total_rules as isize),
                        );
                    });
                }
                TIMER_TOAST => {
                    st.toast = None;
                    st.invalidate();
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_DISCOVERY_DONE => {
            let apps = Box::from_raw(lparam.0 as *mut Vec<DiscoveredApp>);
            let mut st = st_ref.borrow_mut();
            st.all_apps = *apps;
            st.scanning = false;
            st.refilter();
            st.invalidate();
            LRESULT(0)
        }
        WM_FIREWALL_RESULT => {
            let should_exit = {
                let mut st = st_ref.borrow_mut();
                if wparam.0 == 0 {
                    st.fw_status =
                        Some("Error: Could not update Windows Firewall rules".to_string());
                    st.show_toast("Could not update Windows Firewall rules.");
                } else {
                    let total_rules = lparam.0.max(0) as usize;
                    let pair_rules = total_rules / 2;
                    st.fw_status = if st.config.firewall_enabled && total_rules > 0 {
                        Some(format!(
                            "{pair_rules} OUT + {pair_rules} IN rules active (block • profile=any)"
                        ))
                    } else {
                        Some("Windows Firewall rules • 0 active".to_string())
                    };
                    st.sync_tray();
                    st.invalidate();
                }
                let exit = st.exit_after_sync;
                st.exit_after_sync = false;
                if exit {
                    st.force_exit = true;
                }
                exit
            };
            if should_exit {
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_TRAY_ICON => {
            let event = (lparam.0 & 0xFFFF) as u32;
            if event == windows::Win32::UI::WindowsAndMessaging::WM_LBUTTONDBLCLK
                || event == windows::Win32::UI::WindowsAndMessaging::WM_LBUTTONUP
            {
                let _ = ShowWindow(hwnd, SW_SHOW);
                let _ = windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow(hwnd);
            } else if event == windows::Win32::UI::WindowsAndMessaging::WM_RBUTTONUP {
                let st = st_ref.borrow();
                if let Some(tray) = &st.tray {
                    tray.show_context_menu(st.config.firewall_enabled);
                }
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            // Active -> keep running in background (system tray) even when window is closed.
            // Inactive -> stop working and exit cleanly when window is closed.
            let hide_to_tray = {
                let st = st_ref.borrow();
                st.config.firewall_enabled && !st.force_exit
            };
            if hide_to_tray {
                let _ = ShowWindow(hwnd, SW_HIDE);
                return LRESULT(0);
            }
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            let mut st = st_ref.borrow_mut();
            if let Some(tray) = &mut st.tray {
                tray.remove();
            }
            if !st.edit_brush.is_invalid() {
                let _ = DeleteObject(st.edit_brush);
            }
            if !st.edit_font.is_invalid() {
                let _ = DeleteObject(st.edit_font);
            }
            drop(st);
            let _ = Rc::from_raw(ptr);
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => {
            let taskbar_msg = st_ref.try_borrow().map(|st| st.taskbar_created_msg).unwrap_or(0);
            if taskbar_msg != 0 && msg == taskbar_msg {
                if let Ok(mut st) = st_ref.try_borrow_mut() {
                    let active = st.config.firewall_enabled;
                    let count = st.config.blocked_count();
                    if let Some(tray) = &mut st.tray {
                        tray.re_add(active, count);
                    }
                }
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_and_tab_filtering_logic() {
        let apps = vec![
            DiscoveredApp {
                name: "Mozilla Firefox".into(),
                path: "C:\\Program Files\\Mozilla Firefox\\firefox.exe".into(),
                path_lower: "c:\\program files\\mozilla firefox\\firefox.exe".into(),
                is_system: false,
                is_running: true,
                initial: 'M',
            },
            DiscoveredApp {
                name: "curl".into(),
                path: "C:\\Windows\\System32\\curl.exe".into(),
                path_lower: "c:\\windows\\system32\\curl.exe".into(),
                is_system: true,
                is_running: false,
                initial: 'C',
            },
        ];

        // Installed (show_system=false) -> only non-system apps (Firefox)
        let installed_only =
            filter_app_indices(&apps, Tab::AllApps, false, "", |_| false, |_| false);
        assert_eq!(installed_only, vec![0]);

        // System Only (show_system=true) -> only system apps (curl)
        let system_only = filter_app_indices(&apps, Tab::AllApps, true, "", |_| false, |_| false);
        assert_eq!(system_only, vec![1]);

        // Blocked tab when curl is blocked -> only curl
        let blocked_only = filter_app_indices(
            &apps,
            Tab::Blocked,
            false,
            "",
            |p| p.ends_with("curl.exe"),
            |p| p.ends_with("curl.exe"),
        );
        assert_eq!(blocked_only, vec![1]);

        // History tab hides actively blocked apps
        let history_when_blocked = filter_app_indices(
            &apps,
            Tab::History,
            false,
            "",
            |p| p.ends_with("curl.exe"),
            |p| p.ends_with("curl.exe"),
        );
        assert!(history_when_blocked.is_empty());

        // History tab shows previously blocked apps once unblocked
        let history_when_unblocked = filter_app_indices(
            &apps,
            Tab::History,
            false,
            "",
            |_| false,
            |p| p.ends_with("curl.exe"),
        );
        assert_eq!(history_when_unblocked, vec![1]);

        // Search by path substring
        let search_sys32 =
            filter_app_indices(&apps, Tab::AllApps, true, "system32", |_| false, |_| false);
        assert_eq!(search_sys32, vec![1]);
    }
}
