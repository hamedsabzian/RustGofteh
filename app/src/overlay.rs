//! The live text: while the hotkey is held, a dark rounded box above the bottom of the screen shows the words as
//! they are recognized. It lies above every other window, takes no room in the task bar, lets clicks through and
//! never takes the focus (the text goes into the window that had it). It is drawn here pixel by pixel and put on
//! screen with UpdateLayeredWindow: so it has soft edges and a shadow, and it fades in and out.
//!
//! The window belongs to the main thread alone. The other threads hand it commands, which the main thread carries
//! out between its messages.

use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, CreateFontIndirectW, DeleteDC, DeleteObject, DrawTextW,
    GetMonitorInfoW, MonitorFromPoint, SelectObject, SetBkMode, SetTextColor, AC_SRC_ALPHA,
    AC_SRC_OVER, ANTIALIASED_QUALITY, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION,
    DIB_RGB_COLORS, DT_CALCRECT, DT_LEFT, DT_NOPREFIX, DT_RIGHT, DT_RTLREADING, DT_WORDBREAK,
    FW_NORMAL, HBITMAP, HDC, HFONT, HGDIOBJ, LOGFONTW, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetCursorPos,
    GetSystemMetrics, KillTimer, PeekMessageW, RegisterClassExW, SetTimer, ShowWindow,
    SystemParametersInfoW, TranslateMessage, UpdateLayeredWindow, MA_NOACTIVATE, MSG,
    NONCLIENTMETRICSW, PM_REMOVE, SM_CXSCREEN, SM_CYSCREEN, SPI_GETNONCLIENTMETRICS, SW_HIDE,
    SW_SHOWNOACTIVATE, ULW_ALPHA, WM_MOUSEACTIVATE, WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

use crate::win;

/// What the other threads want from the live text window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// The hotkey was pressed.
    Show,
    /// The words recognized so far.
    Text(String),
    /// The hotkey was released.
    Hide,
}

// Sizes in pixels at 100% scale; they grow with the scale of the display.
const PAD_X: f32 = 16.0;
const PAD_Y: f32 = 10.0;
const RADIUS: f32 = 14.0;
/// Between the status line and the text.
const GAP: f32 = 4.0;
const MIN_WIDTH: f32 = 300.0;
const MAX_TEXT_WIDTH: f32 = 600.0;
/// With more lines than these, the first ones leave the window (the last ones are being said).
const MAX_LINES: usize = 5;
/// Between the box and the task bar.
const BOTTOM_GAP: f32 = 14.0;
const SHADOW_BLUR: f32 = 14.0;
const SHADOW_LIFT: f32 = 5.0;
/// Room around the box for its shadow.
const MARGIN: f32 = SHADOW_BLUR + 8.0;
const SURFACE_WIDTH: f32 = MAX_TEXT_WIDTH + 2.0 * (PAD_X + MARGIN);
const SURFACE_HEIGHT: f32 = 290.0;
const BODY_PX: f32 = 17.0;
const HEADER_PX: f32 = 12.0;
const DOT_RADIUS: f32 = 4.0;
const DOT_GAP: f32 = 7.0;

// Colors, each channel 0..1.
const BOX: [f32; 3] = [23.0 / 255.0, 23.0 / 255.0, 27.0 / 255.0];
const BOX_ALPHA: f32 = 0.96;
/// A thin lighter line just inside the edge of the box.
const EDGE_ALPHA: f32 = 0.14;
const SHADOW_ALPHA: f32 = 0.42;
const TEXT: [f32; 3] = [243.0 / 255.0, 244.0 / 255.0, 248.0 / 255.0];
const STATUS: [f32; 3] = [205.0 / 255.0, 207.0 / 255.0, 215.0 / 255.0];
const HINT: [f32; 3] = [140.0 / 255.0, 143.0 / 255.0, 152.0 / 255.0];
const DOT: [f32; 3] = [224.0 / 255.0, 69.0 / 255.0, 60.0 / 255.0];
const STATUS_TEXT: &str = "در حال شنیدن";
const HINT_TEXT: &str = "Esc: دور ریختن";

const TICK_MS: u32 = 30;
/// How far the opacity moves per tick.
const FADE_IN: f32 = 0.1;
const FADE_OUT: f32 = 0.15;
/// The dot changes every so many ticks.
const PULSE_EVERY: u32 = 3;

pub struct Overlay {
    hwnd: HWND,
    /// On screen, also while it fades out.
    shown: bool,
    text: String,
    /// How opaque the window is now, and where that is going (0: gone, 1: fully there).
    alpha: f32,
    towards: f32,
    ticks: u32,
    since: Instant,
    /// Pixels per unit of the sizes above (1 at 100% scale).
    scale: f32,
    face: Vec<u16>,
    body: HFONT,
    header: HFONT,
    status: Vec<u16>,
    hint: Vec<u16>,
    surface: Surface,
    mask: Surface,
    /// The part of the screen the box is placed in: the monitor's area without the task bar.
    work: RECT,
    problem: Option<String>,
}

/// A bitmap of this program's own: rows of BGRA from the top, drawn on and shown as it is.
struct Surface {
    dc: HDC,
    bitmap: HBITMAP,
    was: HGDIOBJ,
    pixels: *mut u32,
    width: usize,
    height: usize,
}

impl Surface {
    fn create(width: usize, height: usize) -> Result<Surface, String> {
        // SAFETY: every handle is checked before it is used; the bitmap lives as long as the rows cut out of it.
        unsafe {
            let dc = CreateCompatibleDC(std::ptr::null_mut());
            if dc.is_null() {
                return Err("no canvas for the live text".to_string());
            }
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = width as i32;
            info.bmiHeader.biHeight = -(height as i32); // negative: the first row in memory is the top one
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            info.bmiHeader.biCompression = BI_RGB;
            let mut pixels: *mut core::ffi::c_void = std::ptr::null_mut();
            let bitmap = CreateDIBSection(
                dc,
                &info,
                DIB_RGB_COLORS,
                &mut pixels,
                std::ptr::null_mut(),
                0,
            );
            if bitmap.is_null() || pixels.is_null() {
                DeleteDC(dc);
                return Err("no bitmap for the live text".to_string());
            }
            let was = SelectObject(dc, bitmap);
            Ok(Surface {
                dc,
                bitmap,
                was,
                pixels: pixels as *mut u32,
                width,
                height,
            })
        }
    }

    /// One row of the bitmap.
    ///
    /// SAFETY: `y` is below the height. One row is held at a time, so two of these never overlap.
    unsafe fn row(&mut self, y: usize) -> &mut [u32] {
        std::slice::from_raw_parts_mut(self.pixels.add(y * self.width), self.width)
    }

    /// Puts `font` into the surface's canvas, for measuring and drawing.
    fn use_font(&mut self, font: HFONT) {
        // SAFETY: both handles were made by this program.
        unsafe { SelectObject(self.dc, font) };
    }

    fn destroy(self) {
        // SAFETY: the handles were made by `create` and are used once here.
        unsafe {
            SelectObject(self.dc, self.was);
            DeleteDC(self.dc);
            DeleteObject(self.bitmap);
        }
    }
}

#[inline]
fn pack(red: f32, green: f32, blue: f32, alpha: f32) -> u32 {
    let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
    (channel(alpha) << 24) | (channel(red) << 16) | (channel(green) << 8) | channel(blue)
}

/// The channels of a pixel, each 0..1: red, green, blue, alpha.
#[inline]
fn unpack(pixel: u32) -> [f32; 4] {
    [
        ((pixel >> 16) & 0xFF) as f32 / 255.0,
        ((pixel >> 8) & 0xFF) as f32 / 255.0,
        (pixel & 0xFF) as f32 / 255.0,
        (pixel >> 24) as f32 / 255.0,
    ]
}

// SAFETY: the font is made from a filled description; Windows always answers with a font.
unsafe fn font(face: &[u16], pixels: i32) -> HFONT {
    let mut description: LOGFONTW = std::mem::zeroed();
    description.lfHeight = -pixels; // the height of the characters themselves, in pixels
    description.lfWeight = FW_NORMAL as i32;
    description.lfQuality = ANTIALIASED_QUALITY; // even edges on any background
    for (slot, unit) in description.lfFaceName.iter_mut().zip(face.iter().take(31)) {
        *slot = *unit;
    }
    CreateFontIndirectW(&description)
}

/// The characters of `text`, without the closing zero.
fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_MOUSEACTIVATE {
        return MA_NOACTIVATE as LRESULT; // a click on it goes to the window below, and the focus stays there
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

impl Overlay {
    pub fn create() -> Result<Overlay, String> {
        // SAFETY: handles are checked; the window is created by the calling thread, which then handles its messages.
        unsafe {
            let class = win::wide("RustGofteh-live-text");
            let instance = GetModuleHandleW(std::ptr::null());
            let class_data = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(window_proc),
                hInstance: instance,
                lpszClassName: class.as_ptr(),
                ..std::mem::zeroed()
            };
            if RegisterClassExW(&class_data) == 0 {
                return Err(format!(
                    "the live text window class cannot be registered: {}",
                    std::io::Error::last_os_error()
                ));
            }
            let style = WS_EX_LAYERED
                | WS_EX_NOACTIVATE
                | WS_EX_TOOLWINDOW
                | WS_EX_TRANSPARENT
                | WS_EX_TOPMOST;
            let hwnd = CreateWindowExW(
                style,
                class.as_ptr(),
                win::wide("").as_ptr(),
                WS_POPUP,
                0,
                0,
                0,
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                instance,
                std::ptr::null(),
            );
            if hwnd.is_null() {
                return Err(format!(
                    "the live text window cannot be created: {}",
                    std::io::Error::last_os_error()
                ));
            }
            // the font Windows uses for text in windows (on most computers "Segoe UI"): it has Persian letters
            let mut metrics: NONCLIENTMETRICSW = std::mem::zeroed();
            metrics.cbSize = std::mem::size_of::<NONCLIENTMETRICSW>() as u32;
            let mut face: Vec<u16> = Vec::new();
            if SystemParametersInfoW(
                SPI_GETNONCLIENTMETRICS,
                metrics.cbSize,
                &mut metrics as *mut NONCLIENTMETRICSW as *mut core::ffi::c_void,
                0,
            ) != 0
            {
                face = metrics
                    .lfMessageFont
                    .lfFaceName
                    .iter()
                    .copied()
                    .take_while(|unit| *unit != 0)
                    .take(31)
                    .collect();
            }
            if face.is_empty() {
                face = units("Segoe UI");
            }
            let (body, header) = (font(&face, BODY_PX as i32), font(&face, HEADER_PX as i32));
            let (width, height) = (SURFACE_WIDTH as usize, SURFACE_HEIGHT as usize);
            let surface = match Surface::create(width, height) {
                Ok(surface) => surface,
                Err(what) => {
                    DestroyWindow(hwnd);
                    return Err(what);
                }
            };
            let mask = match Surface::create(width, height) {
                Ok(mask) => mask,
                Err(what) => {
                    surface.destroy();
                    DestroyWindow(hwnd);
                    return Err(what);
                }
            };
            Ok(Overlay {
                hwnd,
                shown: false,
                text: String::new(),
                alpha: 0.0,
                towards: 0.0,
                ticks: 0,
                since: Instant::now(),
                scale: 1.0,
                face,
                body,
                header,
                status: units(STATUS_TEXT),
                hint: units(HINT_TEXT),
                surface,
                mask,
                work: RECT {
                    left: 0,
                    top: 0,
                    right: 0,
                    bottom: 0,
                },
                problem: None,
            })
        }
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    pub fn is_shown(&self) -> bool {
        self.shown
    }

    /// What went wrong when the window could not be put on screen.
    pub fn problem(&self) -> Option<String> {
        self.problem.clone()
    }

    /// The hotkey was pressed: the box comes up on the monitor the pointer is on.
    pub fn show(&mut self) {
        self.status = units(crate::tr(STATUS_TEXT, "Listening"));
        self.hint = units(crate::tr(HINT_TEXT, "Esc to cancel"));
        // SAFETY: plain calls that fill structures of this program.
        let (work, scale) = unsafe {
            let mut point: POINT = std::mem::zeroed();
            GetCursorPos(&mut point);
            let monitor = MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST);
            let mut info: MONITORINFO = std::mem::zeroed();
            info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            let work = if GetMonitorInfoW(monitor, &mut info) != 0 {
                info.rcWork
            } else {
                RECT {
                    left: 0,
                    top: 0,
                    right: GetSystemMetrics(SM_CXSCREEN),
                    bottom: GetSystemMetrics(SM_CYSCREEN),
                }
            };
            (work, win::monitor_dpi(monitor) as f32 / 96.0)
        };
        self.work = work;
        if scale != self.scale {
            self.rescale(scale);
        }
        self.text.clear();
        self.shown = true;
        self.towards = 1.0;
        self.ticks = 0;
        self.since = Instant::now();
        self.draw();
        // SAFETY: the window was created by this thread.
        unsafe {
            ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            SetTimer(self.hwnd, 1, TICK_MS, None);
        }
    }

    /// The words recognized so far.
    pub fn set_text(&mut self, text: &str) {
        if self.shown && text != self.text {
            self.text = text.to_string();
            self.draw();
        }
    }

    /// The hotkey was released: the box fades out.
    pub fn hide(&mut self) {
        if self.shown {
            self.towards = 0.0;
        }
    }

    /// Off the screen at once.
    pub fn hide_now(&mut self) {
        // SAFETY: the window and its timer belong to this thread.
        unsafe {
            KillTimer(self.hwnd, 1);
            ShowWindow(self.hwnd, SW_HIDE);
        }
        (self.shown, self.alpha, self.towards) = (false, 0.0, 0.0);
    }

    /// Every tick while the window is on screen: it moves towards its opacity, and its dot pulses.
    pub fn tick(&mut self) {
        if !self.shown {
            return;
        }
        if (self.alpha - self.towards).abs() > 0.0001 {
            let step = if self.towards > self.alpha {
                FADE_IN
            } else {
                FADE_OUT
            };
            self.alpha = if self.alpha < self.towards {
                (self.alpha + step).min(self.towards)
            } else {
                (self.alpha - step).max(self.towards)
            };
            self.draw();
            if self.towards == 0.0 && self.alpha == 0.0 {
                self.hide_now();
            }
        } else if self.towards > 0.0 {
            self.ticks += 1;
            if self.ticks % PULSE_EVERY == 0 {
                self.draw();
            }
        }
    }

    pub fn destroy(self) {
        // SAFETY: the window, the fonts and the surfaces were made by this program and are used once here.
        unsafe {
            KillTimer(self.hwnd, 1);
            DestroyWindow(self.hwnd);
            DeleteObject(self.body);
            DeleteObject(self.header);
        }
        self.surface.destroy();
        self.mask.destroy();
    }

    fn rescale(&mut self, scale: f32) {
        let (width, height) = (
            (SURFACE_WIDTH * scale) as usize,
            (SURFACE_HEIGHT * scale) as usize,
        );
        if let (Ok(surface), Ok(mask)) = (
            Surface::create(width, height),
            Surface::create(width, height),
        ) {
            // SAFETY: the old fonts and surfaces are replaced and then let go, each once.
            unsafe {
                DeleteObject(self.body);
                DeleteObject(self.header);
            }
            std::mem::replace(&mut self.surface, surface).destroy();
            std::mem::replace(&mut self.mask, mask).destroy();
            // SAFETY: as in `create`.
            self.body = unsafe { font(&self.face, (BODY_PX * scale).round() as i32) };
            self.header = unsafe { font(&self.face, (HEADER_PX * scale).round() as i32) };
            self.scale = scale;
        }
    }

    /// The width and the height of `text`, wrapped at `width`.
    fn measure(mask: &mut Surface, font: HFONT, text: &[u16], width: i32) -> (i32, i32) {
        if text.is_empty() {
            return (0, 0);
        }
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: width.max(1),
            bottom: 0,
        };
        // SAFETY: the mask is a canvas of this program; the text is a valid slice.
        unsafe {
            mask.use_font(font);
            DrawTextW(
                mask.dc,
                text.as_ptr(),
                text.len() as i32,
                &mut rect,
                DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX,
            );
        }
        (rect.right.max(0), rect.bottom.max(0))
    }

    /// The end of `text` that fits into `width` x `height`, or all of it when it does.
    fn fitting<'a>(
        mask: &mut Surface,
        font: HFONT,
        text: &'a [u16],
        width: i32,
        height: i32,
    ) -> &'a [u16] {
        if Self::measure(mask, font, text, width).1 <= height {
            return text;
        }
        // where each character begins (not between the two halves of one)
        let starts: Vec<usize> = (0..text.len())
            .filter(|at| !(0xDC00..=0xDFFF).contains(&text[*at]))
            .collect();
        // half way through the beginnings: the first one whose remainder fits
        let (mut too_long, mut fits) = (0, starts.len() - 1);
        while fits - too_long > 1 {
            let middle = (too_long + fits) / 2;
            if Self::measure(mask, font, &text[starts[middle]..], width).1 <= height {
                fits = middle;
            } else {
                too_long = middle;
            }
        }
        &text[starts[fits]..]
    }

    /// Draws the box with its texts and the dot, and puts it on screen.
    fn draw(&mut self) {
        let scale = self.scale;
        let (pad_x, pad_y, radius, gap, margin) = (
            PAD_X * scale,
            PAD_Y * scale,
            RADIUS * scale,
            GAP * scale,
            MARGIN * scale,
        );
        let max_text_width = MAX_TEXT_WIDTH * scale;
        let (body, header) = (self.body, self.header);
        let (status_width, header_height) =
            Self::measure(&mut self.mask, header, &self.status, 10_000);
        let (hint_width, _) = Self::measure(&mut self.mask, header, &self.hint, 10_000);
        let line_height = Self::measure(&mut self.mask, body, &units("ا"), 10_000)
            .1
            .max(1);
        // the text gets the lines it needs, up to MAX_LINES, and never more than the surface holds
        let room = self.surface.height as f32 - 2.0 * (margin + pad_y) - header_height as f32 - gap;
        let max_text_height = room
            .min(MAX_LINES as f32 * line_height as f32)
            .max(line_height as f32) as i32;

        let whole = units(&self.text);
        let text = Self::fitting(
            &mut self.mask,
            body,
            &whole,
            max_text_width as i32,
            max_text_height,
        );
        let (text_width, text_height) =
            Self::measure(&mut self.mask, body, text, max_text_width as i32);
        let has_text = text_height > 0;

        let min_width =
            (hint_width + status_width) as f32 + 2.0 * (DOT_RADIUS + DOT_GAP) * scale + 4.0 * pad_x;
        let box_width = (text_width as f32 + 2.0 * pad_x).clamp(
            min_width.max(MIN_WIDTH * scale),
            max_text_width + 2.0 * pad_x,
        );
        let box_height = 2.0 * pad_y
            + header_height as f32
            + if has_text {
                gap + text_height as f32
            } else {
                0.0
            };
        let width = ((box_width + 2.0 * margin) as usize).min(self.surface.width);
        let height = ((box_height + 2.0 * margin) as usize).min(self.surface.height);

        self.paint(width, height, margin, box_width, box_height, radius);

        // the status line, from the right (where a Persian line begins): the dot, then the words
        let right = margin + box_width - pad_x;
        let status_left = right - status_width as f32;
        Self::stamp(
            &mut self.mask,
            &mut self.surface,
            header,
            &self.status,
            status_left,
            margin + pad_y,
            status_width,
            header_height,
            false,
            STATUS,
        );
        // the hint at the other end
        Self::stamp(
            &mut self.mask,
            &mut self.surface,
            header,
            &self.hint,
            margin + pad_x,
            margin + pad_y,
            hint_width,
            header_height,
            false,
            HINT,
        );
        if has_text {
            Self::stamp(
                &mut self.mask,
                &mut self.surface,
                body,
                text,
                margin + pad_x,
                margin + pad_y + header_height as f32 + gap,
                (box_width - 2.0 * pad_x) as i32,
                text_height,
                true,
                TEXT,
            );
        }
        let pulse = 0.55 + 0.45 * (self.since.elapsed().as_secs_f32() * 6.2832 / 1.4).sin();
        self.dot(
            status_left - (DOT_GAP + DOT_RADIUS) * scale,
            margin + pad_y + header_height as f32 / 2.0,
            DOT_RADIUS * scale,
            pulse,
        );

        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: (self.alpha * 255.0).round().clamp(0.0, 255.0) as u8,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let place = POINT {
            x: self.work.left + (self.work.right - self.work.left - width as i32) / 2,
            y: self.work.bottom - (BOTTOM_GAP * scale) as i32 - height as i32,
        };
        let (size, source) = (
            SIZE {
                cx: width as i32,
                cy: height as i32,
            },
            POINT { x: 0, y: 0 },
        );
        // SAFETY: the surface is a bitmap in its own canvas.
        let shown = unsafe {
            UpdateLayeredWindow(
                self.hwnd,
                std::ptr::null_mut(),
                &place,
                &size,
                self.surface.dc,
                &source,
                0,
                &blend,
                ULW_ALPHA,
            )
        } != 0;
        if !shown && self.problem.is_none() {
            self.problem = Some(format!(
                "the live text cannot be put on screen: {}",
                std::io::Error::last_os_error()
            ));
        }
    }

    /// The rounded box with its shadow, in the top-left `width` x `height` of the surface; everything around is clear.
    fn paint(
        &mut self,
        width: usize,
        height: usize,
        margin: f32,
        box_width: f32,
        box_height: f32,
        radius: f32,
    ) {
        let (center_x, center_y) = (margin + box_width / 2.0, margin + box_height / 2.0);
        let (half_x, half_y) = (box_width / 2.0 - radius, box_height / 2.0 - radius);
        // how far outside the rounded box a point is (negative: inside)
        let outside = |x: f32, y: f32| {
            let (px, py) = ((x - center_x).abs() - half_x, (y - center_y).abs() - half_y);
            // only beyond a corner is it the length of both
            (if px > 0.0 && py > 0.0 {
                (px * px + py * py).sqrt()
            } else {
                px.max(py)
            }) - radius
        };
        let (blur, lift, edge) = (
            SHADOW_BLUR * self.scale,
            SHADOW_LIFT * self.scale,
            1.0 / self.scale,
        );
        // columns farther from the middle than this hold nothing
        let reach = half_x + radius + blur + 2.0;
        let first = (center_x - reach).max(0.0) as usize;
        let last = ((center_x + reach) as usize + 1).min(width);
        for y in 0..height {
            let fy = y as f32 + 0.5;
            // SAFETY: `y` is below the height of the surface, which has `width` columns for this box.
            let row = unsafe { self.surface.row(y) };
            row[..first].fill(0);
            for x in first..last {
                let fx = x as f32 + 0.5;
                // the shadow: the box a little lower, its edge spread over `blur`
                let spread = (0.5 - outside(fx, fy - lift) / blur).clamp(0.0, 1.0);
                let (mut red, mut green, mut blue, mut alpha) = (
                    0.0,
                    0.0,
                    0.0,
                    spread * spread * (3.0 - 2.0 * spread) * SHADOW_ALPHA,
                );
                let fill = (0.5 - outside(fx, fy)).clamp(0.0, 1.0) * BOX_ALPHA;
                if fill > 0.0 {
                    let keep = 1.0 - fill;
                    red = BOX[0] * fill + red * keep;
                    green = BOX[1] * fill + green * keep;
                    blue = BOX[2] * fill + blue * keep;
                    alpha = fill + alpha * keep;
                    // a thin lighter line just inside the edge
                    let line = (1.0 - (outside(fx, fy) + edge / 2.0).abs() / edge).clamp(0.0, 1.0)
                        * EDGE_ALPHA;
                    red += (1.0 - red) * line;
                    green += (1.0 - green) * line;
                    blue += (1.0 - blue) * line;
                    alpha += (1.0 - alpha) * line;
                }
                row[x] = pack(red, green, blue, alpha);
            }
            row[last..].fill(0);
        }
    }

    /// Draws `text` in white on the mask, then lays its color over the surface, inside the rectangle.
    #[allow(clippy::too_many_arguments)]
    fn stamp(
        mask: &mut Surface,
        surface: &mut Surface,
        font: HFONT,
        text: &[u16],
        left: f32,
        top: f32,
        width: i32,
        height: i32,
        flush_right: bool,
        color: [f32; 3],
    ) {
        if text.is_empty() || height <= 0 {
            return;
        }
        let mut rect = RECT {
            left: left.round() as i32,
            top: top.round() as i32,
            right: 0,
            bottom: 0,
        };
        rect.right = (rect.left + width.max(1)).clamp(0, surface.width as i32);
        rect.bottom = (rect.top + height).clamp(0, surface.height as i32);
        if rect.right <= rect.left || rect.bottom <= rect.top {
            return;
        }
        let (left, columns) = (rect.left as usize, (rect.right - rect.left) as usize);
        let (mask_pixels, mask_width) = (mask.pixels, mask.width);
        // SAFETY: the mask is a canvas of this program; the rectangle is inside both surfaces; the mask row
        // and the surface row of one line are read and written once each.
        unsafe {
            mask.use_font(font);
            SetTextColor(mask.dc, 0xFF_FFFF);
            SetBkMode(mask.dc, TRANSPARENT as i32);
            for y in rect.top as usize..rect.bottom as usize {
                mask.row(y)[left..left + columns].fill(0);
            }
            let rtl = text.iter().any(|c| (0x600..=0x6ff).contains(c));
            let alignment = if flush_right && rtl {
                DT_RIGHT
            } else {
                DT_LEFT
            };
            DrawTextW(
                mask.dc,
                text.as_ptr(),
                text.len() as i32,
                &mut rect,
                DT_WORDBREAK | DT_NOPREFIX | (if rtl { DT_RTLREADING } else { 0 }) | alignment,
            );
            for y in rect.top as usize..rect.bottom as usize {
                let coverage =
                    std::slice::from_raw_parts(mask_pixels.add(y * mask_width + left), columns);
                let row = surface.row(y);
                for (pixel, coverage) in row[left..left + columns].iter_mut().zip(coverage) {
                    let coverage = (coverage & 0xFF) as f32 / 255.0; // white on black: the brightness is the coverage
                    if coverage > 0.0 {
                        let under = unpack(*pixel);
                        let keep = 1.0 - coverage;
                        *pixel = pack(
                            color[0] * coverage + under[0] * keep,
                            color[1] * coverage + under[1] * keep,
                            color[2] * coverage + under[2] * keep,
                            coverage + under[3] * keep,
                        );
                    }
                }
            }
        }
    }

    /// A dot (the box is recording) at (`x`, `y`), `opacity` 0..1.
    fn dot(&mut self, x: f32, y: f32, radius: f32, opacity: f32) {
        let first_x = (x - radius - 1.0).max(0.0) as usize;
        let last_x = ((x + radius + 1.0) as usize + 1).min(self.surface.width);
        let first_y = (y - radius - 1.0).max(0.0) as usize;
        let last_y = ((y + radius + 1.0) as usize + 1).min(self.surface.height);
        for row in first_y..last_y {
            // SAFETY: the row is below the height of the surface, and the columns are inside its width.
            let pixels = unsafe { self.surface.row(row) };
            for column in first_x..last_x {
                let distance = ((column as f32 + 0.5 - x).powi(2) + (row as f32 + 0.5 - y).powi(2))
                    .sqrt()
                    - radius;
                let coverage = (0.5 - distance).clamp(0.0, 1.0) * opacity;
                if coverage > 0.0 {
                    let under = unpack(pixels[column]);
                    let keep = 1.0 - coverage;
                    pixels[column] = pack(
                        DOT[0] * coverage + under[0] * keep,
                        DOT[1] * coverage + under[1] * keep,
                        DOT[2] * coverage + under[2] * keep,
                        coverage + under[3] * keep,
                    );
                }
            }
        }
    }
}

const SAMPLE: &str = "سلام، چطوری؟ حالت خوبه؟ می‌خواستم برای فردا صبح یک نوبت معاینه بگیرم. آخرین بار که آمدم دکتر گفت که باید عصب‌کشی دندان پایین سمت چپ انجام شود، و Windows 11 هم";

/// `--overlay-test`: the window with a sample text for a few seconds, to see what it looks like. The exit code says
/// whether it could be put on screen.
pub fn test() -> i32 {
    let mut overlay = match Overlay::create() {
        Ok(overlay) => overlay,
        Err(what) => {
            win::message(&what, true);
            return 1;
        }
    };
    overlay.show();
    overlay.set_text(SAMPLE);
    let until = Instant::now() + Duration::from_millis(3500);
    let mut message: MSG = unsafe { std::mem::zeroed() };
    while Instant::now() < until {
        // SAFETY: plain message handling, on the thread that made the window.
        if unsafe { PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE) } > 0 {
            if message.message == WM_TIMER && message.hwnd == overlay.hwnd() {
                overlay.tick();
            } else {
                unsafe {
                    TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
            }
        } else {
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    let problem = overlay.problem();
    overlay.destroy();
    match problem {
        Some(what) => {
            win::message(&what, true);
            1
        }
        None => 0,
    }
}
