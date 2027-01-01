//! The tray icon next to the clock: shows that the app runs (red while it listens) and carries its menu.
#![allow(dead_code)]

use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIIF_INFO, NIM_ADD,
    NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconFromResourceEx, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
    DestroyIcon, DestroyMenu, GetCursorPos, GetSystemMetrics, LoadCursorW, PostMessageW,
    PostQuitMessage, RegisterClassExW, SetForegroundWindow, TrackPopupMenu, HICON, IDC_ARROW,
    MF_SEPARATOR, MF_STRING, SM_CXSMICON, TPM_LEFTBUTTON, TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_APP,
    WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP, WNDCLASSEXW,
};

use crate::win;

/// Settings the menu changes while the app runs.
pub struct Toggles {
    pub beeps: AtomicBool,
    pub paste: AtomicBool,
    /// Whether the words recognized so far are shown while the hotkey is held.
    pub live: AtomicBool,
}

const WM_TRAY: u32 = WM_APP + 1;
const ID_EXIT: usize = 4;
/// A right-to-left menu, for a Persian reader.
const TPM_LAYOUTRTL: u32 = 0x8000;
const TIP: &str = "RustGofteh";

pub struct Tray {
    pub hwnd: HWND,
    idle: HICON,
    listening: HICON,
}

impl Tray {
    pub fn create() -> Result<Tray, String> {
        // SAFETY: the window class is registered once, and the window is created by this thread, which then handles its messages.
        unsafe {
            let class = win::wide("RustGofteh-tray");
            let instance = GetModuleHandleW(std::ptr::null());
            let class_data = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(window_proc),
                hInstance: instance,
                hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
                lpszClassName: class.as_ptr(),
                ..std::mem::zeroed()
            };
            if RegisterClassExW(&class_data) == 0 {
                return Err(format!(
                    "the tray window class cannot be registered: {}",
                    std::io::Error::last_os_error()
                ));
            }
            let hwnd = CreateWindowExW(
                0,
                class.as_ptr(),
                win::wide("").as_ptr(),
                0,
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
                    "the tray window cannot be created: {}",
                    std::io::Error::last_os_error()
                ));
            }
            let tray = Tray {
                hwnd,
                idle: app_icon(GetSystemMetrics(SM_CXSMICON).max(16)),
                listening: icon(
                    include_bytes!("../assets/listening.ico"),
                    GetSystemMetrics(SM_CXSMICON).max(16),
                ),
            };
            if tray.idle.is_null() || tray.listening.is_null() {
                tray.destroy_icons();
                return Err("the tray icons could not be loaded".to_string());
            }
            IDLE_ICON.store(tray.idle as isize, Ordering::Relaxed);
            LISTENING_ICON.store(tray.listening as isize, Ordering::Relaxed);
            let mut data = tray.data(NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP);
            data.uCallbackMessage = WM_TRAY;
            let tip = win::wide(TIP);
            let mut buf = [0; 128];
            buf[..tip.len()].copy_from_slice(&tip);
            data.szTip = buf;
            if Shell_NotifyIconW(NIM_ADD, &data) == 0 {
                tray.destroy_icons();
                return Err("the tray icon cannot be added".to_string());
            }
            Ok(tray)
        }
    }

    unsafe fn data(&self, flags: u32) -> NOTIFYICONDATAW {
        let mut data: NOTIFYICONDATAW = std::mem::zeroed();
        data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = self.hwnd;
        data.uID = 1;
        data.uFlags = flags;
        data.hIcon = self.idle;
        data
    }

    /// Red while the microphone is open, blue otherwise.
    pub fn set_listening(&self, on: bool) {
        set_listening(self.hwnd, on);
    }

    /// A notification by the clock (the app has no window of its own).
    pub fn balloon(&self, title: &str, text: &str) {
        notify(self.hwnd, title, text);
    }

    unsafe fn destroy_icons(&self) {
        DestroyIcon(self.idle);
        DestroyIcon(self.listening);
    }

    pub fn remove(self) {
        // SAFETY: as above.
        unsafe {
            Shell_NotifyIconW(NIM_DELETE, &self.data(0));
            self.destroy_icons();
        }
    }
}

static IDLE_ICON: AtomicIsize = AtomicIsize::new(0);
static LISTENING_ICON: AtomicIsize = AtomicIsize::new(0);

/// A notification by the clock, on the tray window `hwnd`; any thread may call it.
pub fn notify(hwnd: HWND, title: &str, text: &str) {
    let (title, text) = (win::wide(title), win::wide(text));
    // SAFETY: the icon was added by `Tray::create`; the title and the text are cut to the sizes of the structure.
    unsafe {
        let mut data: NOTIFYICONDATAW = std::mem::zeroed();
        data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = hwnd;
        data.uID = 1;
        data.uFlags = NIF_INFO;
        data.dwInfoFlags = NIIF_INFO;
        let (title, text) = (&title[..title.len().min(63)], &text[..text.len().min(255)]);
        let mut buf = [0; 64];
        buf[..title.len()].copy_from_slice(title);
        data.szInfoTitle = buf;
        let mut buf = [0; 256];
        buf[..text.len()].copy_from_slice(text);
        data.szInfo = buf;
        if Shell_NotifyIconW(NIM_MODIFY, &data) == 0 {
            win::log("a notification by the clock was not accepted by Windows");
        }
    }
}

/// Swaps the icon; any thread may call it.
pub fn set_listening(hwnd: HWND, on: bool) {
    let icon = if on {
        LISTENING_ICON.load(Ordering::Relaxed)
    } else {
        IDLE_ICON.load(Ordering::Relaxed)
    };
    if hwnd.is_null() || icon == 0 {
        return;
    }
    // SAFETY: the icon was added by `Tray::create`.
    unsafe {
        let mut data: NOTIFYICONDATAW = std::mem::zeroed();
        data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = hwnd;
        data.uID = 1;
        data.uFlags = NIF_ICON;
        data.hIcon = icon as HICON;
        Shell_NotifyIconW(NIM_MODIFY, &data);
    }
}
/// Use the artwork rendered at the target size. For fractional DPI use
/// Windows' filtered reduction of the original 256px PNG, never stretch 32px.
pub unsafe fn app_icon(size: i32) -> HICON {
    let mut handle = std::ptr::null_mut();
    if !matches!(size, 16 | 20 | 24 | 32 | 40 | 48 | 64 | 96 | 128 | 256)
        && windows_sys::Win32::UI::Controls::LoadIconWithScaleDown(
            GetModuleHandleW(std::ptr::null()),
            1 as _,
            size,
            size,
            &mut handle,
        ) >= 0
        && !handle.is_null()
    {
        return handle;
    }
    icon(include_bytes!("../assets/tinyasr.ico"), size)
}

/// Both bundled ICO files contain square PNGs, including simplified artwork
/// at small sizes. Pick the closest native size for the current taskbar.
unsafe fn icon(ico: &[u8], size: i32) -> HICON {
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    let entries = ico[6..].chunks_exact(16).take(count);
    let entry = entries
        .min_by_key(|e| {
            let width = if e[0] == 0 { 256 } else { i32::from(e[0]) };
            (width - size).abs()
        })
        .expect("the bundled ICO contains images");
    let length = u32::from_le_bytes(entry[8..12].try_into().unwrap());
    let offset = u32::from_le_bytes(entry[12..16].try_into().unwrap()) as usize;
    let png = &ico[offset..offset + length as usize];
    CreateIconFromResourceEx(png.as_ptr(), length, 1, 0x0003_0000, size, size, 0)
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_TRAY && matches!(lparam as u32, WM_LBUTTONUP | WM_RBUTTONUP) {
        // A panic must not leave this function (it cannot unwind: the whole program would end with the menu).
        if lparam as u32 == WM_LBUTTONUP {
            crate::panel::open(0)
        } else {
            show_menu(hwnd)
        }
        return 0;
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe fn show_menu(hwnd: HWND) {
    use crate::settings::{tr, EN};
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return;
    }
    AppendMenuW(
        menu,
        MF_STRING,
        1,
        win::wide(tr("راست‌گفته", "RustGofteh")).as_ptr(),
    );
    AppendMenuW(
        menu,
        MF_STRING,
        2,
        win::wide(tr("تاریخچه", "History")).as_ptr(),
    );
    AppendMenuW(
        menu,
        MF_STRING,
        3,
        win::wide(tr("تنظیمات", "Settings")).as_ptr(),
    );
    AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
    AppendMenuW(
        menu,
        MF_STRING,
        ID_EXIT,
        win::wide(tr("خروج", "Quit")).as_ptr(),
    );
    let mut point: POINT = std::mem::zeroed();
    GetCursorPos(&mut point);
    SetForegroundWindow(hwnd); // so that the menu closes when the rest of the screen is clicked
    let flags = TPM_RETURNCMD
        | TPM_RIGHTBUTTON
        | TPM_LEFTBUTTON
        | if EN.load(Ordering::Relaxed) {
            0
        } else {
            TPM_LAYOUTRTL
        };
    let choice = TrackPopupMenu(menu, flags, point.x, point.y, 0, hwnd, std::ptr::null()) as usize;
    PostMessageW(hwnd, WM_NULL, 0, 0);
    DestroyMenu(menu);
    match choice {
        ID_EXIT => PostQuitMessage(0),
        1..=3 => crate::panel::open(choice - 1),
        _ => {}
    }
}
