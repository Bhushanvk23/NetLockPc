use windows::core::PCWSTR;
use windows::Win32::Graphics::Direct2D::Common::{D2D_POINT_2F, D2D_RECT_F};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Bitmap, ID2D1Factory, ID2D1HwndRenderTarget, ID2D1SolidColorBrush, D2D1_ELLIPSE,
    D2D1_ROUNDED_RECT, D2D1_DRAW_TEXT_OPTIONS_CLIP,
};
use windows::Win32::Graphics::DirectWrite::IDWriteTextFormat;

use crate::discovery::DiscoveredApp;
use crate::icons;
use crate::theme::{AMOLED_BLACK, Brushes, TextFormats};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    AllApps,
    Blocked,
    History,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitId {
    None,
    ThemeToggle,
    AddExe,
    SearchToggle,
    HelpBtn,
    SearchClear,
    MasterSwitch,
    SetupGuideLink,
    TabAll,
    TabBlocked,
    TabHistory,
    SystemChip,
    BannerGuide,
    BannerDismiss,
    RowToggle(usize),
    GuideStartWithWindows,
    GuideRefresh,
    GuideOpenFirewall,
    GuideDone,
    GuideBackdrop,
}

#[derive(Debug, Clone, Copy)]
pub struct Rect {
    pub l: f32,
    pub t: f32,
    pub r: f32,
    pub b: f32,
}

impl Rect {
    pub const fn new(l: f32, t: f32, r: f32, b: f32) -> Self {
        Self { l, t, r, b }
    }
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.l && x <= self.r && y >= self.t && y <= self.b
    }
    pub fn d2d(&self) -> D2D_RECT_F {
        D2D_RECT_F {
            left: self.l,
            top: self.t,
            right: self.r,
            bottom: self.b,
        }
    }
    pub fn rounded(&self, rx: f32) -> D2D1_ROUNDED_RECT {
        D2D1_ROUNDED_RECT {
            rect: self.d2d(),
            radiusX: rx,
            radiusY: rx,
        }
    }
}

pub struct PaintContext<'a> {
    pub rt: &'a ID2D1HwndRenderTarget,
    pub d2d: &'a ID2D1Factory,
    pub brushes: &'a Brushes,
    pub fmt: &'a TextFormats,
    pub hover: HitId,
}

pub fn draw_text(
    rt: &ID2D1HwndRenderTarget,
    text: &str,
    fmt: &IDWriteTextFormat,
    rect: Rect,
    brush: &ID2D1SolidColorBrush,
) {
    let wide: Vec<u16> = text.encode_utf16().collect();
    unsafe {
        rt.DrawText(
            &wide,
            fmt,
            &rect.d2d(),
            brush,
            D2D1_DRAW_TEXT_OPTIONS_CLIP,
            windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
        );
    }
}

pub fn draw_pill_switch(
    ctx: &PaintContext,
    rect: Rect,
    on: bool,
    red_mode: bool,
) {
    let h = rect.b - rect.t;
    let r = h * 0.5;
    let rr = rect.rounded(r);
    unsafe {
        if on {
            let track = if red_mode {
                &ctx.brushes.red
            } else {
                &ctx.brushes.sky_blue
            };
            ctx.rt.FillRoundedRectangle(&rr, track);
            let thumb_r = r - 3.5;
            let cx = rect.r - r;
            let cy = rect.t + r;
            ctx.rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: D2D_POINT_2F { x: cx, y: cy },
                    radiusX: thumb_r,
                    radiusY: thumb_r,
                },
                &ctx.brushes.switch_on_thumb,
            );
        } else {
            ctx.rt.FillRoundedRectangle(&rr, &ctx.brushes.switch_off_track);
            ctx.rt
                .DrawRoundedRectangle(&rr, &ctx.brushes.switch_off_stroke, 1.4, None);
            let thumb_r = r - 4.5;
            let cx = rect.l + r;
            let cy = rect.t + r;
            ctx.rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: D2D_POINT_2F { x: cx, y: cy },
                    radiusX: thumb_r,
                    radiusY: thumb_r,
                },
                &ctx.brushes.switch_off_thumb,
            );
        }
    }
}

pub fn draw_top_bar(
    ctx: &PaintContext,
    left: f32,
    _right: f32,
    top: f32,
    theme_rect: Rect,
    add_rect: Rect,
    search_rect: Rect,
    help_rect: Rect,
    search_open: bool,
    dark_mode: bool,
) {
    // Shield badge
    let badge = Rect::new(left, top + 6.0, left + 38.0, top + 44.0);
    unsafe {
        ctx.rt
            .FillRoundedRectangle(&badge.rounded(11.0), &ctx.brushes.sky_blue_soft);
        ctx.rt
            .DrawRoundedRectangle(&badge.rounded(11.0), &ctx.brushes.sky_blue_border, 1.0, None);
    }
    icons::draw_shield_lock(
        ctx.rt,
        ctx.d2d,
        &ctx.brushes.sky_blue,
        &ctx.brushes.sky_blue_soft,
        &ctx.fmt.round_stroke,
        left + 19.0,
        top + 25.0,
        20.0,
    );

    draw_text(
        ctx.rt,
        "NetLock",
        &ctx.fmt.title,
        Rect::new(left + 48.0, top + 5.0, theme_rect.l - 6.0, top + 29.0),
        &ctx.brushes.text_primary,
    );
    draw_text(
        ctx.rt,
        "100% Offline",
        &ctx.fmt.subtitle_blue,
        Rect::new(left + 48.0, top + 28.0, theme_rect.l - 6.0, top + 44.0),
        &ctx.brushes.sky_blue,
    );

    // Icon buttons
    for (rect, id, active) in [
        (theme_rect, HitId::ThemeToggle, false),
        (add_rect, HitId::AddExe, false),
        (search_rect, HitId::SearchToggle, search_open),
        (help_rect, HitId::HelpBtn, false),
    ] {
        if active {
            unsafe {
                ctx.rt
                    .FillRoundedRectangle(&rect.rounded(10.0), &ctx.brushes.sky_blue_soft);
                ctx.rt
                    .DrawRoundedRectangle(&rect.rounded(10.0), &ctx.brushes.sky_blue_border, 1.0, None);
            }
        } else if ctx.hover == id {
            unsafe {
                ctx.rt
                    .FillRoundedRectangle(&rect.rounded(10.0), &ctx.brushes.hover_bg);
            }
        }
        let cx = (rect.l + rect.r) * 0.5;
        let cy = (rect.t + rect.b) * 0.5;
        let brush = if active {
            &ctx.brushes.sky_blue
        } else {
            &ctx.brushes.text_body
        };
        match id {
            HitId::ThemeToggle => {
                if dark_mode {
                    icons::draw_sun(ctx.rt, brush, &ctx.fmt.round_stroke, cx, cy, 18.0);
                } else {
                    icons::draw_moon(ctx.rt, brush, &ctx.brushes.black, cx, cy, 16.0);
                }
            }
            HitId::AddExe => {
                icons::draw_plus(ctx.rt, brush, &ctx.fmt.round_stroke, cx, cy, 18.0);
            }
            HitId::SearchToggle => {
                icons::draw_search(ctx.rt, brush, &ctx.fmt.round_stroke, cx, cy, 18.0);
            }
            HitId::HelpBtn => {
                icons::draw_help(ctx.rt, brush, &ctx.fmt.round_stroke, cx, cy, 19.0);
            }
            _ => {}
        }
    }
}

pub fn draw_master_card(
    ctx: &PaintContext,
    card: Rect,
    switch_rect: Rect,
    guide_rect: Rect,
    enabled: bool,
    blocked_count: usize,
    rule_status: Option<&str>,
) {
    let border = if enabled {
        &ctx.brushes.sky_blue_border
    } else {
        &ctx.brushes.card_border
    };
    unsafe {
        ctx.rt
            .FillRoundedRectangle(&card.rounded(16.0), &ctx.brushes.card);
        ctx.rt.DrawRoundedRectangle(&card.rounded(16.0), border, 1.1, None);
    }

    // Circular badge
    let badge_cx = card.l + 32.0;
    let badge_cy = card.t + 36.0;
    let badge_bg = if enabled {
        &ctx.brushes.sky_blue_soft
    } else {
        &ctx.brushes.inner_surface
    };
    let shield_fg = if enabled {
        &ctx.brushes.sky_blue
    } else {
        &ctx.brushes.text_secondary
    };
    unsafe {
        ctx.rt.FillEllipse(
            &D2D1_ELLIPSE {
                point: D2D_POINT_2F {
                    x: badge_cx,
                    y: badge_cy,
                },
                radiusX: 19.0,
                radiusY: 19.0,
            },
            badge_bg,
        );
    }
    icons::draw_shield_lock(
        ctx.rt,
        ctx.d2d,
        shield_fg,
        badge_bg,
        &ctx.fmt.round_stroke,
        badge_cx,
        badge_cy,
        20.0,
    );

    let headline = if !enabled {
        "Inactive".to_string()
    } else if blocked_count == 1 {
        "Active • 1 app strictly blocked".to_string()
    } else {
        format!("Active • {blocked_count} apps strictly blocked")
    };
    draw_text(
        ctx.rt,
        &headline,
        &ctx.fmt.card_headline,
        Rect::new(card.l + 62.0, card.t + 16.0, switch_rect.l - 10.0, card.t + 38.0),
        &ctx.brushes.text_primary,
    );
    let subtitle = if let Some(status) = rule_status {
        status
    } else if enabled {
        "Windows Firewall IN/OUT rules • Syncing..."
    } else {
        "Windows Firewall rules • Zero internet access"
    };
    draw_text(
        ctx.rt,
        subtitle,
        &ctx.fmt.small,
        Rect::new(card.l + 62.0, card.t + 38.0, switch_rect.l - 10.0, card.t + 56.0),
        &ctx.brushes.text_secondary,
    );

    draw_pill_switch(ctx, switch_rect, enabled, false);

    // Hairline divider
    let div_y = card.t + 72.0;
    unsafe {
        ctx.rt.DrawLine(
            D2D_POINT_2F {
                x: card.l + 14.0,
                y: div_y,
            },
            D2D_POINT_2F {
                x: card.r - 14.0,
                y: div_y,
            },
            &ctx.brushes.card_border,
            1.0,
            None,
        );
    }

    draw_text(
        ctx.rt,
        "Setup Guide →",
        &ctx.fmt.small,
        guide_rect,
        &ctx.brushes.sky_blue,
    );
}

pub fn draw_filter_row(
    ctx: &PaintContext,
    sys_chip: Rect,
    pill_box: Rect,
    tab_all: Rect,
    tab_blocked: Rect,
    tab_history: Rect,
    active_tab: Tab,
    blocked_count: usize,
    show_system: bool,
) {
    // System chip on the left
    unsafe {
        if show_system {
            ctx.rt
                .FillRoundedRectangle(&sys_chip.rounded(16.0), &ctx.brushes.sky_blue_soft);
            ctx.rt.DrawRoundedRectangle(
                &sys_chip.rounded(16.0),
                &ctx.brushes.sky_blue_border,
                1.0,
                None,
            );
        } else {
            ctx.rt
                .FillRoundedRectangle(&sys_chip.rounded(16.0), &ctx.brushes.card);
            ctx.rt
                .DrawRoundedRectangle(&sys_chip.rounded(16.0), &ctx.brushes.card_border, 1.0, None);
        }
    }
    let chip_fg = if show_system {
        &ctx.brushes.sky_blue
    } else {
        &ctx.brushes.text_secondary
    };
    icons::draw_chip(
        ctx.rt,
        chip_fg,
        &ctx.fmt.round_stroke,
        sys_chip.l + 16.0,
        (sys_chip.t + sys_chip.b) * 0.5,
        15.0,
    );
    draw_text(
        ctx.rt,
        "System Only",
        &ctx.fmt.small,
        Rect::new(sys_chip.l + 28.0, sys_chip.t, sys_chip.r - 6.0, sys_chip.b),
        chip_fg,
    );

    // Segmented tabs on the right: Installed | Blocked (N) | History
    unsafe {
        ctx.rt
            .FillRoundedRectangle(&pill_box.rounded(18.0), &ctx.brushes.card);
        ctx.rt
            .DrawRoundedRectangle(&pill_box.rounded(18.0), &ctx.brushes.card_border, 1.0, None);

        match active_tab {
            Tab::AllApps => {
                if !show_system {
                    ctx.rt
                        .FillRoundedRectangle(&tab_all.rounded(15.0), &ctx.brushes.sky_blue);
                }
            }
            Tab::Blocked => {
                ctx.rt
                    .FillRoundedRectangle(&tab_blocked.rounded(15.0), &ctx.brushes.red_soft);
                ctx.rt.DrawRoundedRectangle(
                    &tab_blocked.rounded(15.0),
                    &ctx.brushes.red_border,
                    1.0,
                    None,
                );
            }
            Tab::History => {
                ctx.rt
                    .FillRoundedRectangle(&tab_history.rounded(15.0), &ctx.brushes.sky_blue_soft);
                ctx.rt.DrawRoundedRectangle(
                    &tab_history.rounded(15.0),
                    &ctx.brushes.sky_blue_border,
                    1.0,
                    None,
                );
            }
        }
    }

    draw_text(
        ctx.rt,
        "Installed",
        &ctx.fmt.small_center,
        tab_all,
        if active_tab == Tab::AllApps && !show_system {
            &ctx.brushes.black
        } else {
            &ctx.brushes.text_secondary
        },
    );
    let blocked_lbl = format!("Blocked ({blocked_count})");
    draw_text(
        ctx.rt,
        &blocked_lbl,
        &ctx.fmt.small_center,
        tab_blocked,
        if active_tab == Tab::Blocked {
            &ctx.brushes.red
        } else {
            &ctx.brushes.text_secondary
        },
    );
    draw_text(
        ctx.rt,
        "History",
        &ctx.fmt.small_center,
        tab_history,
        if active_tab == Tab::History {
            &ctx.brushes.sky_blue
        } else {
            &ctx.brushes.text_secondary
        },
    );
}

pub fn draw_app_row(
    ctx: &PaintContext,
    card: Rect,
    app: &DiscoveredApp,
    blocked: bool,
    icon: Option<&ID2D1Bitmap>,
    toggle_rect: Rect,
) {
    let border = if blocked {
        &ctx.brushes.red_border
    } else {
        &ctx.brushes.card_border
    };
    unsafe {
        ctx.rt
            .FillRoundedRectangle(&card.rounded(14.0), &ctx.brushes.card);
        ctx.rt
            .DrawRoundedRectangle(&card.rounded(14.0), border, 1.0, None);
    }

    let icon_rect = Rect::new(card.l + 12.0, card.t + 14.0, card.l + 44.0, card.t + 46.0);
    if let Some(bmp) = icon {
        unsafe {
            ctx.rt.DrawBitmap(
                bmp,
                Some(&icon_rect.d2d()),
                1.0,
                windows::Win32::Graphics::Direct2D::D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                None,
            );
        }
    } else {
        unsafe {
            ctx.rt
                .FillRoundedRectangle(&icon_rect.rounded(8.0), &ctx.brushes.inner_surface);
        }
        let init_str = app.initial.to_string();
        draw_text(
            ctx.rt,
            &init_str,
            &ctx.fmt.small_center,
            icon_rect,
            &ctx.brushes.sky_blue,
        );
    }

    // Name + optional badges
    let mut name_right = toggle_rect.l - 10.0;
    if blocked {
        let b_rect = Rect::new(name_right - 56.0, card.t + 13.0, name_right, card.t + 29.0);
        unsafe {
            ctx.rt
                .FillRoundedRectangle(&b_rect.rounded(4.0), &ctx.brushes.red_soft);
            ctx.rt
                .DrawRoundedRectangle(&b_rect.rounded(4.0), &ctx.brushes.red_border, 0.8, None);
        }
        draw_text(ctx.rt, "BLOCKED", &ctx.fmt.badge, b_rect, &ctx.brushes.red);
        name_right -= 62.0;
    }
    if app.is_system {
        let s_rect = Rect::new(name_right - 34.0, card.t + 13.0, name_right, card.t + 29.0);
        unsafe {
            ctx.rt
                .FillRoundedRectangle(&s_rect.rounded(4.0), &ctx.brushes.pill_bg);
        }
        draw_text(
            ctx.rt,
            "SYS",
            &ctx.fmt.badge,
            s_rect,
            &ctx.brushes.text_secondary,
        );
        name_right -= 40.0;
    }
    if app.is_running {
        let r_rect = Rect::new(name_right - 52.0, card.t + 13.0, name_right, card.t + 29.0);
        unsafe {
            ctx.rt
                .FillRoundedRectangle(&r_rect.rounded(4.0), &ctx.brushes.sky_blue_soft);
            ctx.rt
                .DrawRoundedRectangle(&r_rect.rounded(4.0), &ctx.brushes.sky_blue_border, 0.8, None);
        }
        draw_text(
            ctx.rt,
            "RUNNING",
            &ctx.fmt.badge,
            r_rect,
            &ctx.brushes.sky_blue,
        );
        name_right -= 58.0;
    }

    draw_text(
        ctx.rt,
        &app.name,
        &ctx.fmt.body_bold,
        Rect::new(card.l + 56.0, card.t + 11.0, name_right, card.t + 31.0),
        &ctx.brushes.text_primary,
    );
    draw_text(
        ctx.rt,
        &app.path,
        &ctx.fmt.small,
        Rect::new(card.l + 56.0, card.t + 31.0, toggle_rect.l - 10.0, card.t + 49.0),
        &ctx.brushes.text_secondary,
    );

    draw_pill_switch(ctx, toggle_rect, blocked, true);
}

pub fn draw_setup_modal(
    ctx: &PaintContext,
    win_w: f32,
    win_h: f32,
    start_with_windows: bool,
    sw_rect: Rect,
    refresh_rect: Rect,
    wf_rect: Rect,
    done_rect: Rect,
) -> Rect {
    unsafe {
        ctx.rt.FillRectangle(
            &D2D_RECT_F {
                left: 0.0,
                top: 0.0,
                right: win_w,
                bottom: win_h,
            },
            &ctx.brushes.scrim,
        );
    }

    let mw = (win_w - 36.0).min(410.0);
    let mh = 370.0;
    let ml = (win_w - mw) * 0.5;
    let mt = (win_h - mh) * 0.5;
    let modal = Rect::new(ml, mt, ml + mw, mt + mh);

    unsafe {
        ctx.rt
            .FillRoundedRectangle(&modal.rounded(18.0), &ctx.brushes.card);
        ctx.rt
            .DrawRoundedRectangle(&modal.rounded(18.0), &ctx.brushes.card_border, 1.2, None);
    }

    draw_text(
        ctx.rt,
        "NetLock Setup Guide",
        &ctx.fmt.card_headline,
        Rect::new(ml + 20.0, mt + 18.0, modal.r - 20.0, mt + 42.0),
        &ctx.brushes.text_primary,
    );
    draw_text(
        ctx.rt,
        "1. Local Windows Firewall Rules\nNetLock blocks apps using native Windows Firewall outbound & inbound rules. Zero VPN, zero drivers, 100% offline.",
        &ctx.fmt.body,
        Rect::new(ml + 20.0, mt + 52.0, modal.r - 20.0, mt + 114.0),
        &ctx.brushes.text_body,
    );

    // Step 2 card
    let step2 = Rect::new(ml + 18.0, mt + 122.0, modal.r - 18.0, mt + 180.0);
    unsafe {
        ctx.rt
            .FillRoundedRectangle(&step2.rounded(12.0), &ctx.brushes.inner_surface);
    }
    draw_text(
        ctx.rt,
        "2. Start with Windows",
        &ctx.fmt.body_bold,
        Rect::new(step2.l + 12.0, step2.t + 8.0, sw_rect.l - 10.0, step2.t + 28.0),
        &ctx.brushes.text_primary,
    );
    draw_text(
        ctx.rt,
        "Auto-start elevated via Task Scheduler",
        &ctx.fmt.small,
        Rect::new(step2.l + 12.0, step2.t + 29.0, sw_rect.l - 10.0, step2.t + 48.0),
        &ctx.brushes.text_secondary,
    );
    draw_pill_switch(ctx, sw_rect, start_with_windows, false);

    draw_text(
        ctx.rt,
        "3. Emergency Recovery\nRun `netlock_pc.exe --panic-reset` from any admin terminal to immediately clear all NetLock rules.",
        &ctx.fmt.body,
        Rect::new(ml + 20.0, mt + 194.0, modal.r - 20.0, mt + 256.0),
        &ctx.brushes.text_body,
    );

    for (r, label, primary) in [
        (refresh_rect, "Refresh Apps", false),
        (wf_rect, "Windows Firewall", false),
        (done_rect, "Done", true),
    ] {
        unsafe {
            if primary {
                ctx.rt
                    .FillRoundedRectangle(&r.rounded(10.0), &ctx.brushes.sky_blue);
            } else {
                ctx.rt
                    .FillRoundedRectangle(&r.rounded(10.0), &ctx.brushes.inner_surface);
                ctx.rt
                    .DrawRoundedRectangle(&r.rounded(10.0), &ctx.brushes.card_border, 1.0, None);
            }
        }
        draw_text(
            ctx.rt,
            label,
            &ctx.fmt.small_center,
            r,
            if primary {
                &ctx.brushes.black
            } else {
                &ctx.brushes.text_primary
            },
        );
    }

    let _ = AMOLED_BLACK;
    let _ = PCWSTR::null();
    modal
}
