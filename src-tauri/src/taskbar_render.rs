//! Pure 32-bit premultiplied BGRA rendering, rounded-pill backdrop, vector
//! icons, and color/text helpers for the native taskbar battery strip.

#![allow(dead_code)]

use crate::taskbar_dock::horizontal_strip_width;
use crate::taskbar_widget::TaskbarBatteryItem;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

pub const COLOR_TEXT_DARK_TASKBAR: Rgb = Rgb { r: 0xF3, g: 0xF3, b: 0xF3 };
pub const COLOR_TEXT_LIGHT_TASKBAR: Rgb = Rgb { r: 0x1A, g: 0x1A, b: 0x1A };
pub const COLOR_LOW: Rgb = Rgb { r: 0xF5, g: 0x9E, b: 0x0B };
pub const COLOR_CHARGING_DARK: Rgb = Rgb { r: 0x5E, g: 0xEA, b: 0xD4 };
pub const COLOR_CHARGING_LIGHT: Rgb = Rgb { r: 0x0D, g: 0x94, b: 0x88 };

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PillStyle {
    pub fill: Rgb,
    pub fill_alpha: u8,
    pub border: Rgb,
    pub border_alpha: u8,
}

pub fn pill_style(light_taskbar: bool) -> PillStyle {
    if light_taskbar {
        PillStyle {
            fill: Rgb { r: 0xF6, g: 0xF6, b: 0xF8 },
            fill_alpha: 222,
            border: Rgb { r: 0x00, g: 0x00, b: 0x00 },
            border_alpha: 28,
        }
    } else {
        PillStyle {
            fill: Rgb { r: 0x18, g: 0x18, b: 0x1C },
            fill_alpha: 205,
            border: Rgb { r: 0xFF, g: 0xFF, b: 0xFF },
            border_alpha: 36,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconKind {
    Headset,
    Mouse,
    Keyboard,
    Controller,
    Other,
}

pub fn icon_kind(kind: &str) -> IconKind {
    if kind.eq_ignore_ascii_case("headset") {
        IconKind::Headset
    } else if kind.eq_ignore_ascii_case("mouse") {
        IconKind::Mouse
    } else if kind.eq_ignore_ascii_case("keyboard") {
        IconKind::Keyboard
    } else if kind.eq_ignore_ascii_case("controller") {
        IconKind::Controller
    } else {
        IconKind::Other
    }
}

pub fn charging_color(light_taskbar: bool) -> Rgb {
    if light_taskbar {
        COLOR_CHARGING_LIGHT
    } else {
        COLOR_CHARGING_DARK
    }
}

pub fn item_color(item: &TaskbarBatteryItem, light_taskbar: bool) -> Rgb {
    if item.charging {
        charging_color(light_taskbar)
    } else if item.low {
        COLOR_LOW
    } else if light_taskbar {
        COLOR_TEXT_LIGHT_TASKBAR
    } else {
        COLOR_TEXT_DARK_TASKBAR
    }
}

pub fn format_percent(percent: i32) -> String {
    format!("{}%", percent.clamp(0, 100))
}

pub fn estimate_text_width(text: &str, font_px: i32) -> i32 {
    let font_px = font_px.max(1);
    let mut tenths = 0i32;
    for ch in text.chars() {
        tenths += match ch {
            '0'..='9' => 55,
            '%' => 85,
            ' ' | '.' | ',' => 28,
            '-' => 35,
            _ => 55,
        };
    }
    (tenths * font_px + 50) / 100
}

pub fn strip_width(
    text_widths: &[i32],
    icon_px: i32,
    icon_text_gap: i32,
    item_gap: i32,
    pad: i32,
) -> i32 {
    horizontal_strip_width(text_widths, icon_px, icon_text_gap, item_gap, pad)
}

pub fn summary_text(items: &[TaskbarBatteryItem]) -> String {
    let mut parts = Vec::with_capacity(items.len());
    for item in items {
        let name = match icon_kind(&item.kind) {
            IconKind::Headset => "Headset",
            IconKind::Mouse => "Mouse",
            IconKind::Keyboard => "Keyboard",
            IconKind::Controller => "Controller",
            IconKind::Other => "Device",
        };
        parts.push(format!("{name} {}%", item.percent.clamp(0, 100)));
    }
    format!("Battery: {}", parts.join(", "))
}

pub struct Mask {
    pub width: i32,
    pub height: i32,
    pub alpha: Vec<u8>,
}

pub struct Canvas {
    pub width: i32,
    pub height: i32,
    /// 0xAARRGGBB, premultiplied.
    pub pixels: Vec<u32>,
}

impl Canvas {
    pub fn new(width: i32, height: i32) -> Self {
        // Alpha 1 keeps the strip hit-testable while visually transparent.
        Self {
            width,
            height,
            pixels: vec![0x0100_0000; (width * height) as usize],
        }
    }

    pub fn blend(&mut self, x: i32, y: i32, color: Rgb, alpha: u8) {
        if x < 0 || y < 0 || x >= self.width || y >= self.height || alpha == 0 {
            return;
        }
        let index = (y * self.width + x) as usize;
        let destination = self.pixels[index];
        let inverse = 255 - alpha as u32;
        let destination_alpha = destination >> 24;
        let destination_red = (destination >> 16) & 0xFF;
        let destination_green = (destination >> 8) & 0xFF;
        let destination_blue = destination & 0xFF;
        let out_alpha = alpha as u32 + destination_alpha * inverse / 255;
        let out_red = color.r as u32 * alpha as u32 / 255 + destination_red * inverse / 255;
        let out_green = color.g as u32 * alpha as u32 / 255 + destination_green * inverse / 255;
        let out_blue = color.b as u32 * alpha as u32 / 255 + destination_blue * inverse / 255;
        self.pixels[index] =
            (out_alpha << 24) | (out_red << 16) | (out_green << 8) | out_blue;
    }

    pub fn fill_rounded_pill(
        &mut self,
        left: f32,
        top: f32,
        right: f32,
        bottom: f32,
        radius: f32,
        style: PillStyle,
    ) {
        let half_w = ((right - left) * 0.5).max(0.5);
        let half_h = ((bottom - top) * 0.5).max(0.5);
        let r = radius.min(half_w).min(half_h).max(0.0);
        let cx = (left + right) * 0.5;
        let cy = (top + bottom) * 0.5;
        let bx = half_w - r;
        let by = half_h - r;

        let min_x = (left.floor() as i32 - 1).max(0);
        let max_x = (right.ceil() as i32 + 1).min(self.width - 1);
        let min_y = (top.floor() as i32 - 1).max(0);
        let max_y = (bottom.ceil() as i32 + 1).min(self.height - 1);

        for py in min_y..=max_y {
            for px in min_x..=max_x {
                let dx = (px as f32 + 0.5 - cx).abs() - bx;
                let dy = (py as f32 + 0.5 - cy).abs() - by;
                let dist = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - r;
                let fill_cov = (0.5 - dist).clamp(0.0, 1.0);
                if fill_cov > 0.0 {
                    let a = (fill_cov * style.fill_alpha as f32).round() as u8;
                    self.blend(px, py, style.fill, a);
                }
                let border_cov = (0.5 - (dist + 0.5).abs()).clamp(0.0, 1.0);
                if border_cov > 0.0 {
                    let a = (border_cov * style.border_alpha as f32).round() as u8;
                    self.blend(px, py, style.border, a);
                }
            }
        }
    }

    pub fn draw_mask(&mut self, mask: &Mask, x: i32, y: i32, color: Rgb) {
        for row in 0..mask.height {
            for column in 0..mask.width {
                let coverage = mask.alpha[(row * mask.width + column) as usize];
                if coverage > 0 {
                    self.blend(x + column, y + row, color, coverage);
                }
            }
        }
    }

    pub fn stroke_path(&mut self, points: &[(f32, f32)], width: f32, color: Rgb) {
        if points.len() < 2 {
            return;
        }
        let half = (width / 2.0).max(0.35);
        for pair in points.windows(2) {
            self.stroke_segment(pair[0], pair[1], half, color);
        }
    }

    fn stroke_segment(&mut self, start: (f32, f32), end: (f32, f32), half: f32, color: Rgb) {
        let (x0, y0) = start;
        let (x1, y1) = end;
        let min_x = (x0.min(x1) - half - 1.0).floor() as i32;
        let max_x = (x0.max(x1) + half + 1.0).ceil() as i32;
        let min_y = (y0.min(y1) - half - 1.0).floor() as i32;
        let max_y = (y0.max(y1) + half + 1.0).ceil() as i32;
        let dx = x1 - x0;
        let dy = y1 - y0;
        let length_squared = dx * dx + dy * dy;
        for py in min_y..=max_y {
            for px in min_x..=max_x {
                let sample_x = px as f32 + 0.5;
                let sample_y = py as f32 + 0.5;
                let t = if length_squared > 0.0 {
                    (((sample_x - x0) * dx + (sample_y - y0) * dy) / length_squared)
                        .clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let nearest_x = x0 + t * dx;
                let nearest_y = y0 + t * dy;
                let distance =
                    ((sample_x - nearest_x).powi(2) + (sample_y - nearest_y).powi(2)).sqrt();
                let coverage = (half + 0.5 - distance).clamp(0.0, 1.0);
                if coverage > 0.0 {
                    self.blend(px, py, color, (coverage * 255.0) as u8);
                }
            }
        }
    }

    pub fn dot(&mut self, cx: f32, cy: f32, radius: f32, color: Rgb) {
        let min_x = (cx - radius - 1.0).floor() as i32;
        let max_x = (cx + radius + 1.0).ceil() as i32;
        let min_y = (cy - radius - 1.0).floor() as i32;
        let max_y = (cy + radius + 1.0).ceil() as i32;
        for py in min_y..=max_y {
            for px in min_x..=max_x {
                let dx = px as f32 + 0.5 - cx;
                let dy = py as f32 + 0.5 - cy;
                let coverage = (radius + 0.5 - (dx * dx + dy * dy).sqrt()).clamp(0.0, 1.0);
                if coverage > 0.0 {
                    self.blend(px, py, color, (coverage * 255.0) as u8);
                }
            }
        }
    }
}

pub fn draw_icon(canvas: &mut Canvas, kind: IconKind, x: i32, y: i32, size: i32, color: Rgb) {
    let scale = size as f32 / 16.0;
    let px = |value: f32| x as f32 + value * scale;
    let py = |value: f32| y as f32 + value * scale;
    let stroke = |value: f32| value * scale;

    match kind {
        IconKind::Headset => {
            let center_x = px(8.0);
            let center_y = py(9.4);
            let radius = 5.6 * scale;
            let mut band = Vec::with_capacity(25);
            for step in 0..=24 {
                let angle = std::f32::consts::PI + std::f32::consts::PI * step as f32 / 24.0;
                band.push((center_x + radius * angle.cos(), center_y + radius * angle.sin()));
            }
            canvas.stroke_path(&band, stroke(1.7), color);
            canvas.stroke_path(&[(px(2.9), py(9.5)), (px(2.9), py(12.2))], stroke(2.8), color);
            canvas.stroke_path(&[(px(13.1), py(9.5)), (px(13.1), py(12.2))], stroke(2.8), color);
        }
        IconKind::Mouse => {
            rounded_rect(
                canvas,
                px(4.6),
                py(2.2),
                px(11.4),
                py(13.8),
                3.4 * scale,
                stroke(1.6),
                color,
            );
            canvas.stroke_path(&[(px(8.0), py(4.6)), (px(8.0), py(7.2))], stroke(1.4), color);
        }
        IconKind::Keyboard => {
            rounded_rect(
                canvas,
                px(1.8),
                py(5.0),
                px(14.2),
                py(11.6),
                1.9 * scale,
                stroke(1.4),
                color,
            );
            for key in [4.6f32, 6.5, 8.4, 10.3] {
                canvas.dot(px(key), py(7.5), 0.55 * scale, color);
            }
            canvas.stroke_path(&[(px(5.6), py(9.6)), (px(10.4), py(9.6))], stroke(1.2), color);
        }
        IconKind::Controller => {
            rounded_rect(
                canvas,
                px(1.6),
                py(5.0),
                px(14.4),
                py(11.9),
                3.2 * scale,
                stroke(1.5),
                color,
            );
            canvas.stroke_path(&[(px(4.6), py(8.4)), (px(6.8), py(8.4))], stroke(1.2), color);
            canvas.stroke_path(&[(px(5.7), py(7.3)), (px(5.7), py(9.5))], stroke(1.2), color);
            canvas.dot(px(10.5), py(7.9), 0.65 * scale, color);
            canvas.dot(px(11.7), py(9.1), 0.65 * scale, color);
        }
        IconKind::Other => {
            rounded_rect(
                canvas,
                px(3.4),
                py(3.4),
                px(12.6),
                py(12.6),
                2.4 * scale,
                stroke(1.5),
                color,
            );
            canvas.dot(px(8.0), py(8.0), 1.4 * scale, color);
        }
    }
}

fn rounded_rect(
    canvas: &mut Canvas,
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
    radius: f32,
    width: f32,
    color: Rgb,
) {
    let radius = radius.min((right - left) / 2.0).min((bottom - top) / 2.0);
    let mut points = Vec::with_capacity(32);
    let steps = 6;
    let mut corner = |cx: f32, cy: f32, from: f32, to: f32| {
        for step in 0..=steps {
            let angle = from + (to - from) * step as f32 / steps as f32;
            points.push((cx + radius * angle.cos(), cy + radius * angle.sin()));
        }
    };
    let pi = std::f32::consts::PI;
    corner(left + radius, top + radius, pi, 1.5 * pi);
    corner(right - radius, top + radius, 1.5 * pi, 2.0 * pi);
    corner(right - radius, bottom - radius, 0.0, 0.5 * pi);
    corner(left + radius, bottom - radius, 0.5 * pi, pi);
    points.push(points[0]);
    canvas.stroke_path(&points, width, color);
}

#[cfg(windows)]
pub mod gdi {
    #![allow(non_snake_case, non_camel_case_types)]

    use std::ffi::c_void;

    use crate::taskbar_dock::{win as dock_win, StripMetrics, StripOrientation, StripPlacement};
    use crate::taskbar_widget::{TaskbarBatteryItem, TaskbarWidgetOptions};

    use super::{
        draw_icon, format_percent, icon_kind, item_color, pill_style, strip_width, summary_text,
        Canvas, IconKind, Mask, Rgb,
    };

    type HWND = isize;
    type HDC = isize;
    type HBITMAP = isize;
    type HGDIOBJ = isize;
    type HFONT = isize;

    const BI_RGB: u32 = 0;
    const DIB_RGB_COLORS: u32 = 0;
    const TRANSPARENT: i32 = 1;
    const FW_NORMAL: i32 = 400;
    const DEFAULT_CHARSET: u32 = 1;
    const ANTIALIASED_QUALITY: u32 = 4;
    const DEFAULT_PITCH: u32 = 0;
    const ULW_ALPHA: u32 = 0x0000_0002;
    const AC_SRC_OVER: u8 = 0x00;
    const AC_SRC_ALPHA: u8 = 0x01;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct POINT {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct SIZE {
        cx: i32,
        cy: i32,
    }

    #[repr(C)]
    struct BITMAPINFOHEADER {
        bi_size: u32,
        bi_width: i32,
        bi_height: i32,
        bi_planes: u16,
        bi_bit_count: u16,
        bi_compression: u32,
        bi_size_image: u32,
        bi_x_pels_per_meter: i32,
        bi_y_pels_per_meter: i32,
        bi_clr_used: u32,
        bi_clr_important: u32,
    }

    #[repr(C)]
    struct BITMAPINFO {
        bmi_header: BITMAPINFOHEADER,
        bmi_colors: [u32; 1],
    }

    #[repr(C)]
    struct BLENDFUNCTION {
        blend_op: u8,
        blend_flags: u8,
        source_constant_alpha: u8,
        alpha_format: u8,
    }

    #[link(name = "user32")]
    extern "system" {
        fn GetDC(hwnd: HWND) -> HDC;
        fn ReleaseDC(hwnd: HWND, dc: HDC) -> i32;
        fn SetWindowTextW(hwnd: HWND, text: *const u16) -> i32;
        fn UpdateLayeredWindow(
            hwnd: HWND,
            dst: HDC,
            dst_pos: *const POINT,
            size: *const SIZE,
            src: HDC,
            src_pos: *const POINT,
            key: u32,
            blend: *const BLENDFUNCTION,
            flags: u32,
        ) -> i32;
    }

    #[link(name = "gdi32")]
    extern "system" {
        fn CreateCompatibleDC(dc: HDC) -> HDC;
        fn DeleteDC(dc: HDC) -> i32;
        fn CreateDIBSection(
            dc: HDC,
            bmi: *const BITMAPINFO,
            usage: u32,
            bits: *mut *mut c_void,
            section: isize,
            offset: u32,
        ) -> HBITMAP;
        fn SelectObject(dc: HDC, object: HGDIOBJ) -> HGDIOBJ;
        fn DeleteObject(object: HGDIOBJ) -> i32;
        #[allow(clippy::too_many_arguments)]
        fn CreateFontW(
            height: i32,
            width: i32,
            escapement: i32,
            orientation: i32,
            weight: i32,
            italic: u32,
            underline: u32,
            strike_out: u32,
            charset: u32,
            out_precision: u32,
            clip_precision: u32,
            quality: u32,
            pitch: u32,
            face: *const u16,
        ) -> HFONT;
        fn SetBkMode(dc: HDC, mode: i32) -> i32;
        fn SetTextColor(dc: HDC, color: u32) -> u32;
        fn TextOutW(dc: HDC, x: i32, y: i32, text: *const u16, len: i32) -> i32;
        fn GetTextExtentPoint32W(dc: HDC, text: *const u16, len: i32, size: *mut SIZE) -> i32;
        fn GdiFlush() -> i32;
    }

    pub struct MeasuredItem {
        pub kind: IconKind,
        pub text: String,
        pub text_width: i32,
        pub text_height: i32,
        pub color: Rgb,
    }

    pub struct PaintContext {
        screen: HDC,
        mem: HDC,
        font: HFONT,
        old_font: HGDIOBJ,
    }

    impl PaintContext {
        pub unsafe fn new(font_px: i32) -> Result<Self, String> {
            let screen = GetDC(0);
            if screen == 0 {
                return Err("GetDC(NULL) failed".to_owned());
            }
            let mem = CreateCompatibleDC(screen);
            if mem == 0 {
                ReleaseDC(0, screen);
                return Err("CreateCompatibleDC failed".to_owned());
            }
            let face = dock_win::wstr("Segoe UI");
            let font = CreateFontW(
                -font_px,
                0,
                0,
                0,
                FW_NORMAL,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                0,
                0,
                ANTIALIASED_QUALITY,
                DEFAULT_PITCH,
                face.as_ptr(),
            );
            if font == 0 {
                DeleteDC(mem);
                ReleaseDC(0, screen);
                return Err("CreateFontW failed".to_owned());
            }
            let old_font = SelectObject(mem, font);
            SetBkMode(mem, TRANSPARENT);
            Ok(Self {
                screen,
                mem,
                font,
                old_font,
            })
        }

        pub unsafe fn measure(
            &self,
            items: &[TaskbarBatteryItem],
            light: bool,
            font_px: i32,
        ) -> Vec<MeasuredItem> {
            let mut measured = Vec::with_capacity(items.len());
            for item in items {
                let text = format_percent(item.percent);
                let wide = dock_win::wstr(&text);
                let mut size = SIZE::default();
                if GetTextExtentPoint32W(
                    self.mem,
                    wide.as_ptr(),
                    (wide.len() - 1) as i32,
                    &mut size,
                ) == 0
                {
                    size.cx = 1;
                    size.cy = font_px;
                }
                measured.push(MeasuredItem {
                    kind: icon_kind(&item.kind),
                    text,
                    text_width: size.cx.max(1),
                    text_height: size.cy.max(font_px),
                    color: item_color(item, light),
                });
            }
            measured
        }

        pub unsafe fn render_and_upload(
            &self,
            hwnd: HWND,
            items: &[TaskbarBatteryItem],
            measured: &[MeasuredItem],
            placement: StripPlacement,
            metrics: StripMetrics,
            light: bool,
            options: TaskbarWidgetOptions,
            vertical_row_h: i32,
            stacked_narrow: bool,
        ) -> Result<(), String> {
            let horizontal = placement.orientation == StripOrientation::Horizontal;
            let mut canvas = Canvas::new(placement.width, placement.height);
            if options.background {
                let style = pill_style(light);
                let inset_x = if horizontal { 1.0 } else { metrics.pill_inset.min(4) as f32 };
                let inset_y = if horizontal {
                    (metrics.pill_inset as f32).min((placement.height as f32 - 18.0).max(1.0) * 0.5)
                } else {
                    1.0
                };
                canvas.fill_rounded_pill(
                    inset_x,
                    inset_y,
                    placement.width as f32 - inset_x,
                    placement.height as f32 - inset_y,
                    metrics.pill_radius as f32,
                    style,
                );
            }

            if horizontal {
                let mut x = metrics.pad_x;
                for item in measured {
                    draw_icon(
                        &mut canvas,
                        item.kind,
                        x,
                        (placement.height - metrics.icon_px) / 2,
                        metrics.icon_px,
                        item.color,
                    );
                    if let Some(mask) = render_text_mask(self.mem, &item.text) {
                        let text_x = x + metrics.icon_px + metrics.icon_text_gap;
                        let text_y = (placement.height - mask.height) / 2;
                        canvas.draw_mask(&mask, text_x, text_y, item.color);
                    }
                    x += metrics.icon_px + metrics.icon_text_gap + item.text_width + metrics.item_gap;
                }
            } else {
                let mut y = metrics.pad_y;
                for item in measured {
                    if stacked_narrow {
                        let icon_x = (placement.width - metrics.icon_px) / 2;
                        draw_icon(&mut canvas, item.kind, icon_x, y, metrics.icon_px, item.color);
                        if let Some(mask) = render_text_mask(self.mem, &item.text) {
                            let text_x = (placement.width - mask.width) / 2;
                            let text_y = y + metrics.icon_px + 2;
                            canvas.draw_mask(&mask, text_x, text_y, item.color);
                        }
                    } else {
                        let total_row_w = metrics.icon_px + metrics.icon_text_gap + item.text_width;
                        let start_x = (placement.width - total_row_w) / 2;
                        draw_icon(
                            &mut canvas,
                            item.kind,
                            start_x,
                            y + (vertical_row_h - metrics.icon_px) / 2,
                            metrics.icon_px,
                            item.color,
                        );
                        if let Some(mask) = render_text_mask(self.mem, &item.text) {
                            let text_x = start_x + metrics.icon_px + metrics.icon_text_gap;
                            let text_y = y + (vertical_row_h - mask.height) / 2;
                            canvas.draw_mask(&mask, text_x, text_y, item.color);
                        }
                    }
                    y += vertical_row_h + metrics.item_gap;
                }
            }

            let summary = summary_text(items);
            let summary_wide = dock_win::wstr(&summary);
            SetWindowTextW(hwnd, summary_wide.as_ptr());

            let bmi = BITMAPINFO {
                bmi_header: BITMAPINFOHEADER {
                    bi_size: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    bi_width: placement.width,
                    bi_height: -placement.height,
                    bi_planes: 1,
                    bi_bit_count: 32,
                    bi_compression: BI_RGB,
                    bi_size_image: 0,
                    bi_x_pels_per_meter: 0,
                    bi_y_pels_per_meter: 0,
                    bi_clr_used: 0,
                    bi_clr_important: 0,
                },
                bmi_colors: [0],
            };
            let mut bits: *mut c_void = std::ptr::null_mut();
            let bitmap = CreateDIBSection(self.mem, &bmi, DIB_RGB_COLORS, &mut bits, 0, 0);
            if bitmap == 0 || bits.is_null() {
                return Err("CreateDIBSection failed".to_owned());
            }
            std::ptr::copy_nonoverlapping(
                canvas.pixels.as_ptr(),
                bits as *mut u32,
                canvas.pixels.len(),
            );
            let old_bitmap = SelectObject(self.mem, bitmap);
            let destination = POINT {
                x: placement.x,
                y: placement.y,
            };
            let size = SIZE {
                cx: placement.width,
                cy: placement.height,
            };
            let source = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                blend_op: AC_SRC_OVER,
                blend_flags: 0,
                source_constant_alpha: 255,
                alpha_format: AC_SRC_ALPHA,
            };
            let updated = UpdateLayeredWindow(
                hwnd,
                self.screen,
                &destination,
                &size,
                self.mem,
                &source,
                0,
                &blend,
                ULW_ALPHA,
            );
            SelectObject(self.mem, old_bitmap);
            DeleteObject(bitmap);
            if updated == 0 {
                return Err("UpdateLayeredWindow failed".to_owned());
            }
            Ok(())
        }
    }

    impl Drop for PaintContext {
        fn drop(&mut self) {
            unsafe {
                SelectObject(self.mem, self.old_font);
                DeleteObject(self.font);
                DeleteDC(self.mem);
                ReleaseDC(0, self.screen);
            }
        }
    }

    pub fn horizontal_width(
        measured: &[MeasuredItem],
        metrics: StripMetrics,
    ) -> i32 {
        let widths: Vec<i32> = measured.iter().map(|i| i.text_width).collect();
        strip_width(
            &widths,
            metrics.icon_px,
            metrics.icon_text_gap,
            metrics.item_gap,
            metrics.pad_x,
        )
    }

    unsafe fn render_text_mask(dc: HDC, text: &str) -> Option<Mask> {
        let wide: Vec<u16> = text.encode_utf16().collect();
        let mut extent = SIZE::default();
        if GetTextExtentPoint32W(dc, wide.as_ptr(), wide.len() as i32, &mut extent) == 0 {
            return None;
        }
        let width = extent.cx + 8;
        let height = extent.cy + 8;
        if width <= 8 || height <= 8 {
            return None;
        }
        let bmi = BITMAPINFO {
            bmi_header: BITMAPINFOHEADER {
                bi_size: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                bi_width: width,
                bi_height: -height,
                bi_planes: 1,
                bi_bit_count: 32,
                bi_compression: BI_RGB,
                bi_size_image: 0,
                bi_x_pels_per_meter: 0,
                bi_y_pels_per_meter: 0,
                bi_clr_used: 0,
                bi_clr_important: 0,
            },
            bmi_colors: [0],
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let bitmap = CreateDIBSection(dc, &bmi, DIB_RGB_COLORS, &mut bits, 0, 0);
        if bitmap == 0 || bits.is_null() {
            return None;
        }
        let previous = SelectObject(dc, bitmap);
        std::ptr::write_bytes(bits as *mut u8, 0, (width * height * 4) as usize);
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, 0x00FF_FFFF);
        TextOutW(dc, 4, 4, wide.as_ptr(), wide.len() as i32);
        GdiFlush();

        let pixels = bits as *const u32;
        let mut min_x = width;
        let mut min_y = height;
        let mut max_x = -1;
        let mut max_y = -1;
        for row in 0..height {
            for column in 0..width {
                let value = *pixels.add((row * width + column) as usize);
                let coverage =
                    ((value & 0xFF) + ((value >> 8) & 0xFF) + ((value >> 16) & 0xFF)) / 3;
                if coverage > 0 {
                    min_x = min_x.min(column);
                    max_x = max_x.max(column);
                    min_y = min_y.min(row);
                    max_y = max_y.max(row);
                }
            }
        }

        let mask = if max_x >= min_x && max_y >= min_y {
            let mask_width = max_x - min_x + 1;
            let mask_height = max_y - min_y + 1;
            let mut alpha = vec![0u8; (mask_width * mask_height) as usize];
            for row in 0..mask_height {
                for column in 0..mask_width {
                    let value =
                        *pixels.add(((min_y + row) * width + min_x + column) as usize);
                    alpha[(row * mask_width + column) as usize] = (((value & 0xFF)
                        + ((value >> 8) & 0xFF)
                        + ((value >> 16) & 0xFF))
                        / 3) as u8;
                }
            }
            Some(Mask {
                width: mask_width,
                height: mask_height,
                alpha,
            })
        } else {
            None
        };

        SelectObject(dc, previous);
        DeleteObject(bitmap);
        mask
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::taskbar_dock::scale_px;

    fn item(kind: &str, percent: i32, charging: bool, low: bool) -> TaskbarBatteryItem {
        TaskbarBatteryItem {
            kind: kind.to_owned(),
            percent,
            charging,
            low,
        }
    }

    #[test]
    fn kinds_are_mapped_case_insensitively() {
        assert_eq!(icon_kind("headset"), IconKind::Headset);
        assert_eq!(icon_kind("MOUSE"), IconKind::Mouse);
        assert_eq!(icon_kind("Keyboard"), IconKind::Keyboard);
        assert_eq!(icon_kind("controller"), IconKind::Controller);
        assert_eq!(icon_kind("speaker"), IconKind::Other);
    }

    #[test]
    fn percent_is_clamped_and_formatted() {
        assert_eq!(format_percent(21), "21%");
        assert_eq!(format_percent(0), "0%");
        assert_eq!(format_percent(100), "100%");
        assert_eq!(format_percent(-5), "0%");
        assert_eq!(format_percent(105), "100%");
    }

    #[test]
    fn colors_follow_theme_low_and_charging() {
        let normal = item("mouse", 80, false, false);
        assert_eq!(item_color(&normal, false), COLOR_TEXT_DARK_TASKBAR);
        assert_eq!(item_color(&normal, true), COLOR_TEXT_LIGHT_TASKBAR);

        let low = item("mouse", 12, false, true);
        assert_eq!(item_color(&low, false), COLOR_LOW);
        assert_eq!(item_color(&low, true), COLOR_LOW);

        let charging_low = item("mouse", 12, true, true);
        assert_eq!(item_color(&charging_low, false), charging_color(false));
        assert_eq!(item_color(&charging_low, true), charging_color(true));
        assert_ne!(item_color(&charging_low, false), COLOR_LOW);
    }

    #[test]
    fn strip_width_adds_padding_gaps_icons_and_text() {
        assert_eq!(strip_width(&[26, 24], 16, 4, 8, 8), 114);
        assert_eq!(strip_width(&[30], 16, 4, 8, 8), 66);
        assert_eq!(strip_width(&[], 16, 4, 8, 8), 0);
    }

    #[test]
    fn pill_canvas_paints_translucent_interior_and_transparent_corners() {
        let mut canvas = Canvas::new(60, 32);
        canvas.fill_rounded_pill(1.0, 2.0, 59.0, 30.0, 9.0, pill_style(false));
        let corner_alpha = canvas.pixels[0] >> 24;
        let center_alpha = canvas.pixels[(16 * 60 + 30) as usize] >> 24;
        assert_eq!(corner_alpha, 1);
        assert!(center_alpha >= 190);
    }

    #[test]
    fn estimated_width_and_dpi_scaling() {
        assert_eq!(estimate_text_width("21%", 100), 195);
        assert_eq!(scale_px(16, 144, 12), 24);
        assert_eq!(scale_px(16, 0, 12), 16);
    }
}
