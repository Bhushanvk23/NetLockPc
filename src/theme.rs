use windows::core::{Interface, Result, w};
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::Graphics::Direct2D::{
    ID2D1Factory, ID2D1HwndRenderTarget, ID2D1RenderTarget, ID2D1SolidColorBrush,
    ID2D1StrokeStyle, D2D1_CAP_STYLE_ROUND, D2D1_LINE_JOIN_ROUND, D2D1_STROKE_STYLE_PROPERTIES,
};
use windows::Win32::Graphics::DirectWrite::{
    IDWriteFactory, IDWriteTextFormat, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL,
    DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TRIMMING,
    DWRITE_TRIMMING_GRANULARITY_CHARACTER,
};

pub const fn rgb(hex: u32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: ((hex >> 16) & 0xFF) as f32 / 255.0,
        g: ((hex >> 8) & 0xFF) as f32 / 255.0,
        b: (hex & 0xFF) as f32 / 255.0,
        a: 1.0,
    }
}

pub const fn argb(hex: u32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: ((hex >> 16) & 0xFF) as f32 / 255.0,
        g: ((hex >> 8) & 0xFF) as f32 / 255.0,
        b: (hex & 0xFF) as f32 / 255.0,
        a: ((hex >> 24) & 0xFF) as f32 / 255.0,
    }
}

pub const AMOLED_BLACK: D2D1_COLOR_F = rgb(0x000000);
pub const LIGHT_BG: D2D1_COLOR_F = rgb(0xF2F2F7);
pub const CARD: D2D1_COLOR_F = rgb(0x1C1C1E);
pub const INNER_SURFACE: D2D1_COLOR_F = rgb(0x26262A);
pub const CARD_BORDER: D2D1_COLOR_F = rgb(0x2E2E33);
pub const PILL_BG: D2D1_COLOR_F = rgb(0x2C2C30);
pub const SKY_BLUE: D2D1_COLOR_F = rgb(0x5BA4F5);
pub const SKY_BLUE_SOFT: D2D1_COLOR_F = rgb(0x15263B);
pub const SKY_BLUE_BORDER: D2D1_COLOR_F = argb(0x665BA4F5);
pub const RED: D2D1_COLOR_F = rgb(0xEF5350);
pub const RED_SOFT: D2D1_COLOR_F = rgb(0x351A1A);
pub const RED_BORDER: D2D1_COLOR_F = argb(0x77EF5350);
pub const TEXT_PRIMARY: D2D1_COLOR_F = rgb(0xFFFFFF);
pub const TEXT_BODY: D2D1_COLOR_F = rgb(0xE5E5EA);
pub const TEXT_SECONDARY: D2D1_COLOR_F = rgb(0xA0A0A5);
pub const SWITCH_OFF_TRACK: D2D1_COLOR_F = rgb(0x2C2C30);
pub const SWITCH_OFF_STROKE: D2D1_COLOR_F = rgb(0x636368);
pub const SWITCH_OFF_THUMB: D2D1_COLOR_F = rgb(0xB5B5BC);
pub const HOVER_BG: D2D1_COLOR_F = argb(0x1AFFFFFF);
pub const SCRIM_BG: D2D1_COLOR_F = argb(0xCC000000);
pub const TOAST_BG: D2D1_COLOR_F = rgb(0x222226);

pub struct Brushes {
    pub bg: D2D1_COLOR_F,
    pub card: ID2D1SolidColorBrush,
    pub inner_surface: ID2D1SolidColorBrush,
    pub card_border: ID2D1SolidColorBrush,
    pub pill_bg: ID2D1SolidColorBrush,
    pub sky_blue: ID2D1SolidColorBrush,
    pub sky_blue_soft: ID2D1SolidColorBrush,
    pub sky_blue_border: ID2D1SolidColorBrush,
    pub red: ID2D1SolidColorBrush,
    pub red_soft: ID2D1SolidColorBrush,
    pub red_border: ID2D1SolidColorBrush,
    pub text_primary: ID2D1SolidColorBrush,
    pub text_body: ID2D1SolidColorBrush,
    pub text_secondary: ID2D1SolidColorBrush,
    pub black: ID2D1SolidColorBrush,
    pub switch_off_track: ID2D1SolidColorBrush,
    pub switch_off_stroke: ID2D1SolidColorBrush,
    pub switch_off_thumb: ID2D1SolidColorBrush,
    pub switch_on_thumb: ID2D1SolidColorBrush,
    pub hover_bg: ID2D1SolidColorBrush,
    pub scrim: ID2D1SolidColorBrush,
    pub toast_bg: ID2D1SolidColorBrush,
    pub toast_text: ID2D1SolidColorBrush,
}

impl Brushes {
    pub fn create(rt: &ID2D1HwndRenderTarget, dark_mode: bool) -> Result<Self> {
        let base: ID2D1RenderTarget = rt.cast()?;
        let mk = |c: D2D1_COLOR_F| unsafe { base.CreateSolidColorBrush(&c, None) };
        if dark_mode {
            Ok(Self {
                bg: AMOLED_BLACK,
                card: mk(CARD)?,
                inner_surface: mk(INNER_SURFACE)?,
                card_border: mk(CARD_BORDER)?,
                pill_bg: mk(PILL_BG)?,
                sky_blue: mk(SKY_BLUE)?,
                sky_blue_soft: mk(SKY_BLUE_SOFT)?,
                sky_blue_border: mk(SKY_BLUE_BORDER)?,
                red: mk(RED)?,
                red_soft: mk(RED_SOFT)?,
                red_border: mk(RED_BORDER)?,
                text_primary: mk(TEXT_PRIMARY)?,
                text_body: mk(TEXT_BODY)?,
                text_secondary: mk(TEXT_SECONDARY)?,
                black: mk(AMOLED_BLACK)?,
                switch_off_track: mk(SWITCH_OFF_TRACK)?,
                switch_off_stroke: mk(SWITCH_OFF_STROKE)?,
                switch_off_thumb: mk(SWITCH_OFF_THUMB)?,
                switch_on_thumb: mk(TEXT_PRIMARY)?,
                hover_bg: mk(HOVER_BG)?,
                scrim: mk(SCRIM_BG)?,
                toast_bg: mk(TOAST_BG)?,
                toast_text: mk(TEXT_PRIMARY)?,
            })
        } else {
            Ok(Self {
                bg: LIGHT_BG,
                card: mk(rgb(0xFFFFFF))?,
                inner_surface: mk(rgb(0xEBEBF0))?,
                card_border: mk(rgb(0xD1D1D6))?,
                pill_bg: mk(rgb(0xE5E5EA))?,
                sky_blue: mk(rgb(0x007AFF))?,
                sky_blue_soft: mk(rgb(0xE8F2FF))?,
                sky_blue_border: mk(argb(0x66007AFF))?,
                red: mk(rgb(0xDC3545))?,
                red_soft: mk(rgb(0xFDECEC))?,
                red_border: mk(argb(0x66DC3545))?,
                text_primary: mk(rgb(0x111113))?,
                text_body: mk(rgb(0x2C2C2E))?,
                text_secondary: mk(rgb(0x636366))?,
                black: mk(rgb(0xFFFFFF))?,
                switch_off_track: mk(rgb(0xE5E5EA))?,
                switch_off_stroke: mk(rgb(0xAEAEB2))?,
                switch_off_thumb: mk(rgb(0xFFFFFF))?,
                switch_on_thumb: mk(rgb(0xFFFFFF))?,
                hover_bg: mk(argb(0x14000000))?,
                scrim: mk(argb(0x66000000))?,
                toast_bg: mk(rgb(0x1C1C1E))?,
                toast_text: mk(rgb(0xFFFFFF))?,
            })
        }
    }
}

pub struct TextFormats {
    pub title: IDWriteTextFormat,
    pub subtitle_blue: IDWriteTextFormat,
    pub card_headline: IDWriteTextFormat,
    pub body: IDWriteTextFormat,
    pub body_bold: IDWriteTextFormat,
    pub small: IDWriteTextFormat,
    pub small_center: IDWriteTextFormat,
    pub badge: IDWriteTextFormat,
    pub center_body: IDWriteTextFormat,
    pub round_stroke: ID2D1StrokeStyle,
}

impl TextFormats {
    pub fn create(dw: &IDWriteFactory, d2d: &ID2D1Factory) -> Result<Self> {
        let make_fmt = |size: f32, weight, align, valign, trim: bool| -> Result<IDWriteTextFormat> {
            unsafe {
                let fmt = dw.CreateTextFormat(
                    w!("Segoe UI"),
                    None,
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    w!("en-us"),
                )?;
                fmt.SetTextAlignment(align)?;
                fmt.SetParagraphAlignment(valign)?;
                if trim {
                    let sign = dw.CreateEllipsisTrimmingSign(&fmt)?;
                    let trimming = DWRITE_TRIMMING {
                        granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                        delimiter: 0,
                        delimiterCount: 0,
                    };
                    fmt.SetTrimming(&trimming, &sign)?;
                }
                Ok(fmt)
            }
        };

        let stroke_props = D2D1_STROKE_STYLE_PROPERTIES {
            startCap: D2D1_CAP_STYLE_ROUND,
            endCap: D2D1_CAP_STYLE_ROUND,
            lineJoin: D2D1_LINE_JOIN_ROUND,
            ..Default::default()
        };
        let round_stroke = unsafe { d2d.CreateStrokeStyle(&stroke_props, None)? };

        Ok(Self {
            title: make_fmt(
                18.0,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                false,
            )?,
            subtitle_blue: make_fmt(
                11.0,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                false,
            )?,
            card_headline: make_fmt(
                15.5,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                true,
            )?,
            body: make_fmt(
                13.0,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
                true,
            )?,
            body_bold: make_fmt(
                13.5,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                true,
            )?,
            small: make_fmt(
                11.5,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                true,
            )?,
            small_center: make_fmt(
                12.0,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                false,
            )?,
            badge: make_fmt(
                9.5,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                false,
            )?,
            center_body: make_fmt(
                13.0,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                false,
            )?,
            round_stroke,
        })
    }
}
