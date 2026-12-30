use windows::core::PCWSTR;
use windows::Win32::Foundation::HINSTANCE;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_BEZIER_SEGMENT, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_BEGIN_HOLLOW,
    D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN, D2D_POINT_2F, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Factory, ID2D1HwndRenderTarget, ID2D1SolidColorBrush, ID2D1StrokeStyle, D2D1_ELLIPSE,
    D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::Gdi::{
    CreateBitmap, CreateDIBSection, DeleteObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIconIndirect, LoadImageW, HICON, ICONINFO, IMAGE_ICON, LR_DEFAULTCOLOR,
};

#[inline]
fn pt(x: f32, y: f32) -> D2D_POINT_2F {
    D2D_POINT_2F { x, y }
}

/// Shield-with-lock vector icon inside rect (cx, cy, size).
pub fn draw_shield_lock(
    rt: &ID2D1HwndRenderTarget,
    d2d: &ID2D1Factory,
    brush: &ID2D1SolidColorBrush,
    inner_brush: &ID2D1SolidColorBrush,
    stroke: &ID2D1StrokeStyle,
    cx: f32,
    cy: f32,
    size: f32,
) {
    let s = size * 0.5;
    if let Ok(geo) = unsafe { d2d.CreatePathGeometry() } {
        if let Ok(sink) = unsafe { geo.Open() } {
            unsafe {
                sink.BeginFigure(pt(cx, cy - s * 0.92), D2D1_FIGURE_BEGIN_FILLED);
                sink.AddLine(pt(cx + s * 0.78, cy - s * 0.62));
                sink.AddLine(pt(cx + s * 0.78, cy + s * 0.05));
                sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                    point1: pt(cx + s * 0.75, cy + s * 0.52),
                    point2: pt(cx + s * 0.36, cy + s * 0.80),
                    point3: pt(cx, cy + s * 0.95),
                });
                sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                    point1: pt(cx - s * 0.36, cy + s * 0.80),
                    point2: pt(cx - s * 0.75, cy + s * 0.52),
                    point3: pt(cx - s * 0.78, cy + s * 0.05),
                });
                sink.AddLine(pt(cx - s * 0.78, cy - s * 0.62));
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                let _ = sink.Close();
                rt.FillGeometry(&geo, brush, None);
            }
        }
    }

    // Lock body + shackle in inner_brush
    let lw = s * 0.54;
    let lh = s * 0.44;
    let body = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: cx - lw * 0.5,
            top: cy - s * 0.05,
            right: cx + lw * 0.5,
            bottom: cy - s * 0.05 + lh,
        },
        radiusX: 1.5,
        radiusY: 1.5,
    };
    unsafe {
        rt.FillRoundedRectangle(&body, inner_brush);
    }

    if let Ok(shackle) = unsafe { d2d.CreatePathGeometry() } {
        if let Ok(sink) = unsafe { shackle.Open() } {
            unsafe {
                let r = lw * 0.30;
                sink.BeginFigure(pt(cx - r, cy - s * 0.04), D2D1_FIGURE_BEGIN_HOLLOW);
                sink.AddLine(pt(cx - r, cy - s * 0.24));
                sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                    point1: pt(cx - r, cy - s * 0.42),
                    point2: pt(cx + r, cy - s * 0.42),
                    point3: pt(cx + r, cy - s * 0.24),
                });
                sink.AddLine(pt(cx + r, cy - s * 0.04));
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
                let _ = sink.Close();
                rt.DrawGeometry(&shackle, inner_brush, (size * 0.10).max(1.4), stroke);
            }
        }
    }
}

pub fn draw_search(
    rt: &ID2D1HwndRenderTarget,
    brush: &ID2D1SolidColorBrush,
    stroke: &ID2D1StrokeStyle,
    cx: f32,
    cy: f32,
    size: f32,
) {
    let r = size * 0.30;
    let c = pt(cx - size * 0.08, cy - size * 0.08);
    let ellipse = D2D1_ELLIPSE {
        point: c,
        radiusX: r,
        radiusY: r,
    };
    unsafe {
        rt.DrawEllipse(&ellipse, brush, 1.7, stroke);
        rt.DrawLine(
            pt(c.x + r * 0.72, c.y + r * 0.72),
            pt(cx + size * 0.36, cy + size * 0.36),
            brush,
            1.9,
            stroke,
        );
    }
}

pub fn draw_close(
    rt: &ID2D1HwndRenderTarget,
    brush: &ID2D1SolidColorBrush,
    stroke: &ID2D1StrokeStyle,
    cx: f32,
    cy: f32,
    size: f32,
) {
    let d = size * 0.30;
    unsafe {
        rt.DrawLine(pt(cx - d, cy - d), pt(cx + d, cy + d), brush, 1.8, stroke);
        rt.DrawLine(pt(cx + d, cy - d), pt(cx - d, cy + d), brush, 1.8, stroke);
    }
}

pub fn draw_plus(
    rt: &ID2D1HwndRenderTarget,
    brush: &ID2D1SolidColorBrush,
    stroke: &ID2D1StrokeStyle,
    cx: f32,
    cy: f32,
    size: f32,
) {
    let d = size * 0.34;
    unsafe {
        rt.DrawLine(pt(cx - d, cy), pt(cx + d, cy), brush, 1.9, stroke);
        rt.DrawLine(pt(cx, cy - d), pt(cx, cy + d), brush, 1.9, stroke);
    }
}

pub fn draw_help(
    rt: &ID2D1HwndRenderTarget,
    brush: &ID2D1SolidColorBrush,
    stroke: &ID2D1StrokeStyle,
    cx: f32,
    cy: f32,
    size: f32,
) {
    let r = size * 0.42;
    let ellipse = D2D1_ELLIPSE {
        point: pt(cx, cy),
        radiusX: r,
        radiusY: r,
    };
    unsafe {
        rt.DrawEllipse(&ellipse, brush, 1.5, stroke);
    }
    // Draw '?' using dot + small arc
    let dot = D2D1_ELLIPSE {
        point: pt(cx, cy + r * 0.45),
        radiusX: 1.1,
        radiusY: 1.1,
    };
    unsafe {
        rt.FillEllipse(&dot, brush);
        rt.DrawLine(
            pt(cx, cy + r * 0.16),
            pt(cx, cy + r * 0.02),
            brush,
            1.5,
            stroke,
        );
        rt.DrawLine(
            pt(cx, cy + r * 0.02),
            pt(cx + r * 0.22, cy - r * 0.18),
            brush,
            1.5,
            stroke,
        );
        rt.DrawLine(
            pt(cx + r * 0.22, cy - r * 0.18),
            pt(cx + r * 0.12, cy - r * 0.38),
            brush,
            1.5,
            stroke,
        );
        rt.DrawLine(
            pt(cx + r * 0.12, cy - r * 0.38),
            pt(cx - r * 0.18, cy - r * 0.34),
            brush,
            1.5,
            stroke,
        );
    }
}

pub fn draw_chip(
    rt: &ID2D1HwndRenderTarget,
    brush: &ID2D1SolidColorBrush,
    stroke: &ID2D1StrokeStyle,
    cx: f32,
    cy: f32,
    size: f32,
) {
    let h = size * 0.28;
    let rect = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: cx - h,
            top: cy - h,
            right: cx + h,
            bottom: cy + h,
        },
        radiusX: 1.5,
        radiusY: 1.5,
    };
    let pin = size * 0.14;
    let off = h * 0.45;
    unsafe {
        rt.DrawRoundedRectangle(&rect, brush, 1.3, stroke);
        // Top/bottom pins
        rt.DrawLine(pt(cx - off, cy - h), pt(cx - off, cy - h - pin), brush, 1.2, stroke);
        rt.DrawLine(pt(cx + off, cy - h), pt(cx + off, cy - h - pin), brush, 1.2, stroke);
        rt.DrawLine(pt(cx - off, cy + h), pt(cx - off, cy + h + pin), brush, 1.2, stroke);
        rt.DrawLine(pt(cx + off, cy + h), pt(cx + off, cy + h + pin), brush, 1.2, stroke);
        // Left/right pins
        rt.DrawLine(pt(cx - h, cy - off), pt(cx - h - pin, cy - off), brush, 1.2, stroke);
        rt.DrawLine(pt(cx - h, cy + off), pt(cx - h - pin, cy + off), brush, 1.2, stroke);
        rt.DrawLine(pt(cx + h, cy - off), pt(cx + h + pin, cy - off), brush, 1.2, stroke);
        rt.DrawLine(pt(cx + h, cy + off), pt(cx + h + pin, cy + off), brush, 1.2, stroke);
    }
}

#[allow(dead_code)]
pub fn draw_bolt(
    rt: &ID2D1HwndRenderTarget,
    d2d: &ID2D1Factory,
    brush: &ID2D1SolidColorBrush,
    cx: f32,
    cy: f32,
    size: f32,
) {
    let s = size * 0.45;
    if let Ok(geo) = unsafe { d2d.CreatePathGeometry() } {
        if let Ok(sink) = unsafe { geo.Open() } {
            unsafe {
                sink.BeginFigure(pt(cx + s * 0.15, cy - s), D2D1_FIGURE_BEGIN_FILLED);
                sink.AddLine(pt(cx - s * 0.55, cy + s * 0.1));
                sink.AddLine(pt(cx - s * 0.05, cy + s * 0.1));
                sink.AddLine(pt(cx - s * 0.2, cy + s));
                sink.AddLine(pt(cx + s * 0.55, cy - s * 0.1));
                sink.AddLine(pt(cx + s * 0.05, cy - s * 0.1));
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                let _ = sink.Close();
                rt.FillGeometry(&geo, brush, None);
            }
        }
    }
}

#[allow(dead_code)]
pub fn draw_warning(
    rt: &ID2D1HwndRenderTarget,
    d2d: &ID2D1Factory,
    brush: &ID2D1SolidColorBrush,
    stroke: &ID2D1StrokeStyle,
    cx: f32,
    cy: f32,
    size: f32,
) {
    let s = size * 0.45;
    if let Ok(geo) = unsafe { d2d.CreatePathGeometry() } {
        if let Ok(sink) = unsafe { geo.Open() } {
            unsafe {
                sink.BeginFigure(pt(cx, cy - s * 0.9), D2D1_FIGURE_BEGIN_HOLLOW);
                sink.AddLine(pt(cx + s, cy + s * 0.8));
                sink.AddLine(pt(cx - s, cy + s * 0.8));
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                let _ = sink.Close();
                rt.DrawGeometry(&geo, brush, 1.5, stroke);
                rt.DrawLine(pt(cx, cy - s * 0.35), pt(cx, cy + s * 0.25), brush, 1.5, stroke);
                let dot = D2D1_ELLIPSE {
                    point: pt(cx, cy + s * 0.52),
                    radiusX: 1.0,
                    radiusY: 1.0,
                };
                rt.FillEllipse(&dot, brush);
            }
        }
    }
}

#[allow(dead_code)]
pub fn draw_check(
    rt: &ID2D1HwndRenderTarget,
    brush: &ID2D1SolidColorBrush,
    stroke: &ID2D1StrokeStyle,
    cx: f32,
    cy: f32,
    size: f32,
) {
    let s = size * 0.38;
    unsafe {
        rt.DrawLine(pt(cx - s, cy), pt(cx - s * 0.25, cy + s * 0.75), brush, 2.0, stroke);
        rt.DrawLine(pt(cx - s * 0.25, cy + s * 0.75), pt(cx + s, cy - s * 0.65), brush, 2.0, stroke);
    }
}

/// Sun icon (used in dark mode to switch to light mode).
pub fn draw_sun(
    rt: &ID2D1HwndRenderTarget,
    brush: &ID2D1SolidColorBrush,
    stroke: &ID2D1StrokeStyle,
    cx: f32,
    cy: f32,
    size: f32,
) {
    let r = size * 0.22;
    let r_in = size * 0.34;
    let r_out = size * 0.48;
    unsafe {
        rt.DrawEllipse(
            &D2D1_ELLIPSE {
                point: pt(cx, cy),
                radiusX: r,
                radiusY: r,
            },
            brush,
            1.6,
            stroke,
        );
        for i in 0..8 {
            let a = (i as f32) * std::f32::consts::FRAC_PI_4;
            let (sin, cos) = a.sin_cos();
            rt.DrawLine(
                pt(cx + cos * r_in, cy + sin * r_in),
                pt(cx + cos * r_out, cy + sin * r_out),
                brush,
                1.5,
                stroke,
            );
        }
    }
}

/// Crescent moon icon (used in light mode to switch to dark mode).
pub fn draw_moon(
    rt: &ID2D1HwndRenderTarget,
    brush: &ID2D1SolidColorBrush,
    cut_brush: &ID2D1SolidColorBrush,
    cx: f32,
    cy: f32,
    size: f32,
) {
    let r = size * 0.38;
    unsafe {
        rt.FillEllipse(
            &D2D1_ELLIPSE {
                point: pt(cx, cy),
                radiusX: r,
                radiusY: r,
            },
            brush,
        );
        rt.FillEllipse(
            &D2D1_ELLIPSE {
                point: pt(cx + r * 0.45, cy - r * 0.30),
                radiusX: r * 0.82,
                radiusY: r * 0.82,
            },
            cut_brush,
        );
    }
}

/// Loads the embedded resource icon (ID 1 from assets/netlock.ico), falling back to vector HICON.
pub fn load_app_icon(hinstance: HINSTANCE, size: i32, active: bool) -> HICON {
    let loaded = unsafe {
        LoadImageW(
            hinstance,
            PCWSTR(1 as *const u16),
            IMAGE_ICON,
            size,
            size,
            LR_DEFAULTCOLOR,
        )
    };
    if let Ok(h) = loaded {
        if !h.is_invalid() {
            return HICON(h.0);
        }
    }
    create_shield_hicon(size, active)
}

/// Creates a crisp 32-bpp ARGB HICON via CreateIconIndirect matching the NetLock badge logo.
pub fn create_shield_hicon(size: i32, active: bool) -> HICON {
    let w = size.max(16);
    let h = size.max(16);

    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h, // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };

    let mut bits_ptr: *mut std::ffi::c_void = std::ptr::null_mut();
    let Ok(hbm_color) = (unsafe {
        CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits_ptr, None, 0)
    }) else {
        return HICON::default();
    };
    if bits_ptr.is_null() {
        unsafe {
            let _ = DeleteObject(hbm_color);
        }
        return HICON::default();
    }

    let pixels = unsafe { std::slice::from_raw_parts_mut(bits_ptr as *mut u8, (w * h * 4) as usize) };
    let mask_row = ((w + 31) / 32) * 4;
    let mask_bits = vec![0u8; (mask_row * h) as usize];

    for y in 0..h {
        for x in 0..w {
            let fx = (x as f32 + 0.5) / w as f32;
            let fy = (y as f32 + 0.5) / h as f32;
            let dist = ((fx - 0.5).powi(2) + (fy - 0.5).powi(2)).sqrt();
            let idx = ((y * w + x) * 4) as usize;
            if dist > 0.49 {
                continue;
            }

            // Shield SDF inside dark circular badge
            let dx = (fx - 0.5).abs() * 2.0;
            let in_shield = if fy < 0.30 {
                fy >= 0.19 + dx * 0.22 && dx <= 0.54
            } else if fy <= 0.56 {
                dx <= 0.54
            } else {
                let t = (fy - 0.56) / 0.26;
                fy <= 0.82 && dx <= 0.54 * (1.0 - t * t)
            };

            if !in_shield {
                // Dark badge #0F1722 (BGRA)
                pixels[idx] = 0x22;
                pixels[idx + 1] = 0x17;
                pixels[idx + 2] = 0x0F;
                pixels[idx + 3] = 0xFF;
            } else {
                let cx = (fx - 0.5).abs();
                let in_lock_body = cx < 0.13 && fy > 0.45 && fy < 0.67;
                let in_keyhole = ((fx - 0.5).powi(2) + (fy - 0.56).powi(2)).sqrt() < 0.045;
                let in_shackle = cx > 0.05 && cx < 0.105 && fy > 0.32 && fy <= 0.46
                    || (fy > 0.30 && fy <= 0.36 && cx <= 0.105);

                if in_keyhole && active {
                    // Red keyhole dot #EF5350 (BGRA)
                    pixels[idx] = 0x50;
                    pixels[idx + 1] = 0x53;
                    pixels[idx + 2] = 0xEF;
                    pixels[idx + 3] = 0xFF;
                } else if in_lock_body || in_shackle {
                    // Dark lock #0F1722
                    pixels[idx] = 0x22;
                    pixels[idx + 1] = 0x17;
                    pixels[idx + 2] = 0x0F;
                    pixels[idx + 3] = 0xFF;
                } else if active {
                    // Sky blue shield #4EA1F3 (BGRA)
                    pixels[idx] = 0xF3;
                    pixels[idx + 1] = 0xA1;
                    pixels[idx + 2] = 0x4E;
                    pixels[idx + 3] = 0xFF;
                } else {
                    // Muted slate when inactive
                    pixels[idx] = 0x93;
                    pixels[idx + 1] = 0x8E;
                    pixels[idx + 2] = 0x8E;
                    pixels[idx + 3] = 0xFF;
                }
            }
        }
    }

    let hbm_mask = unsafe { CreateBitmap(w, h, 1, 1, Some(mask_bits.as_ptr() as *const _)) };
    let info = ICONINFO {
        fIcon: true.into(),
        xHotspot: 0,
        yHotspot: 0,
        hbmMask: hbm_mask,
        hbmColor: hbm_color,
    };
    let hicon = unsafe { CreateIconIndirect(&info).unwrap_or_default() };
    unsafe {
        let _ = DeleteObject(hbm_color);
        let _ = DeleteObject(hbm_mask);
    }
    hicon
}

/// Creates a crisp 16x16 in-memory HICON for the system tray.
pub fn create_tray_hicon(active: bool) -> HICON {
    create_shield_hicon(16, active)
}
