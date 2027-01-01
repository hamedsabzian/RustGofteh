//! Small Win32 helpers: text, logging, what the computer is, crashes that are reported instead of silent, beeps,
//! the scale of the screen, the Run key (start with Windows), one running copy.
#![allow(dead_code)]

use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use windows_sys::core::PCSTR;
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, BOOL, ERROR_ALREADY_EXISTS, ERROR_FILE_NOT_FOUND, ERROR_SUCCESS,
    EXCEPTION_ACCESS_VIOLATION, EXCEPTION_ILLEGAL_INSTRUCTION, EXCEPTION_STACK_OVERFLOW, HANDLE,
    SYSTEMTIME, WAIT_ABANDONED, WAIT_OBJECT_0,
};
use windows_sys::Win32::Graphics::Gdi::{GetDC, GetDeviceCaps, ReleaseDC, HMONITOR, LOGPIXELSX};
use windows_sys::Win32::System::Diagnostics::Debug::{
    Beep, SetUnhandledExceptionFilter, EXCEPTION_EXECUTE_HANDLER, EXCEPTION_POINTERS,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress, LoadLibraryW};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegGetValueW, RegSetValueExW, HKEY_CURRENT_USER,
    KEY_SET_VALUE, REG_SZ, RRF_RT_REG_SZ,
};
use windows_sys::Win32::System::SystemInformation::{
    GetLocalTime, GetNativeSystemInfo, GlobalMemoryStatusEx, MEMORYSTATUSEX, OSVERSIONINFOW,
    PROCESSOR_ARCHITECTURE_AMD64, PROCESSOR_ARCHITECTURE_ARM64, PROCESSOR_ARCHITECTURE_INTEL,
    SYSTEM_INFO,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateMutexW, OpenEventW, ReleaseMutex, SetEvent, WaitForSingleObject,
    EVENT_MODIFY_STATE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    MessageBoxW, SetProcessDPIAware, MB_ICONERROR, MB_ICONINFORMATION, MB_OK, MB_SETFOREGROUND,
    MB_TOPMOST,
};

pub const APP_ID: &str = "RustGofteh";
const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
static LOG_LOCK: Mutex<()> = Mutex::new(());
static CRASH_SHOWN: AtomicBool = AtomicBool::new(false);

pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn exe_path() -> std::path::PathBuf {
    std::env::current_exe().unwrap_or_default()
}

/// The folder of the log (empty when Windows gave this program no place for its files).
pub fn data_dir() -> Option<PathBuf> {
    // Keep the encrypted history and settings in place for existing users.
    let root = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    let current = root.join(APP_ID);
    let previous = root.join("GoftNegar");
    Some(if !current.exists() && previous.is_dir() {
        previous
    } else {
        current
    })
}

/// The log, for messages that send the reader to it.
pub fn log_path() -> PathBuf {
    data_dir()
        .map(|dir| dir.join("log.txt"))
        .unwrap_or_default()
}

/// One line in %LOCALAPPDATA%\RustGofteh\log.txt (no console: the app has none).
pub fn log(text: &str) {
    let Ok(_guard) = LOG_LOCK.lock() else { return };
    log_unchecked(text);
}

/// The same, without waiting for other writers: the crash reporter must never block.
fn log_unchecked(text: &str) {
    let Some(dir) = data_dir() else {
        return;
    };
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let path = dir.join("log.txt");
    // start over when the file has grown past 1 MB
    if std::fs::metadata(&path)
        .map(|m| m.len() > 1_000_000)
        .unwrap_or(false)
    {
        let _ = std::fs::remove_file(&path);
    }
    let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    else {
        return;
    };
    let mut now: SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut now) };
    let _ = writeln!(
        file,
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02} {}",
        now.wYear, now.wMonth, now.wDay, now.wHour, now.wMinute, now.wSecond, text
    );
}

/// A text for the person at the other end to send back (the self-test report): where it was saved.
pub fn save_report(text: &str) -> Option<PathBuf> {
    let path = data_dir()?.join("report.txt");
    std::fs::write(&path, text).ok().map(|_| path)
}

/// The computer, for the log and the self-test report:
/// "Windows 11 (10.0.26300), x64, 8 processors, 31.4 GB RAM (8.0 GB free)".
pub fn system() -> String {
    // SAFETY: plain calls that fill structures of this program.
    unsafe {
        let (major, minor, build) = version();
        let name = match (major, minor, build) {
            (10, 0, build) if build >= 22000 => "Windows 11",
            (10, _, _) => "Windows 10",
            (6, 3, _) => "Windows 8.1",
            (6, 2, _) => "Windows 8",
            (6, 1, _) => "Windows 7",
            (5, 1, _) | (5, 2, _) => "Windows XP",
            (0, 0, 0) => "Windows (version unknown)",
            _ => "Windows",
        };
        let version = if major == 0 {
            String::new()
        } else {
            format!(" ({major}.{minor}.{build})")
        };
        let mut info: SYSTEM_INFO = std::mem::zeroed();
        GetNativeSystemInfo(&mut info);
        let architecture = match info.Anonymous.Anonymous.wProcessorArchitecture {
            PROCESSOR_ARCHITECTURE_AMD64 => "x64",
            PROCESSOR_ARCHITECTURE_INTEL => "x86",
            PROCESSOR_ARCHITECTURE_ARM64 => "ARM64",
            _ => "unknown",
        };
        let mut memory: MEMORYSTATUSEX = std::mem::zeroed();
        memory.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        let ram = if GlobalMemoryStatusEx(&mut memory) != 0 {
            let gigabyte = |bytes: u64| bytes as f64 / 1_073_741_824.0;
            format!(
                "{:.1} GB RAM ({:.1} GB free)",
                gigabyte(memory.ullTotalPhys),
                gigabyte(memory.ullAvailPhys)
            )
        } else {
            "RAM unknown".to_string()
        };
        format!(
            "{name}{version}, {architecture}, {} processors, {ram}",
            info.dwNumberOfProcessors
        )
    }
}

type RtlGetVersion = unsafe extern "system" fn(*mut OSVERSIONINFOW) -> i32;

/// How many logical processors the machine has.
pub fn processors() -> usize {
    let mut info: SYSTEM_INFO = unsafe { std::mem::zeroed() };
    unsafe { GetNativeSystemInfo(&mut info) };
    info.dwNumberOfProcessors as usize
}

static PER_MONITOR: AtomicBool = AtomicBool::new(false);

/// Makes the program see the screen's own pixels, so that text it draws itself (the live text window) is sharp on
/// a scaled display. It must come before the first window: after that Windows keeps the old way.
pub fn see_pixels() {
    type Context = unsafe extern "system" fn(*mut core::ffi::c_void) -> BOOL;
    type Awareness = unsafe extern "system" fn(i32) -> i32;
    let lookup = |library: &[u16], name: PCSTR| {
        // SAFETY: the library is loaded (or not), then the function is looked up: nothing is called here.
        let module = unsafe { LoadLibraryW(library.as_ptr()) };
        (!module.is_null()).then(|| unsafe { GetProcAddress(module, name) })
    };
    // SAFETY: each function is looked up before it is called, with the signature Windows documents for it.
    unsafe {
        if let Some(set) = lookup(
            &wide("user32.dll"),
            c"SetProcessDpiAwarenessContext".as_ptr() as PCSTR,
        ) {
            // -4: every monitor at its own scale (Windows 10, version 1703 and later)
            if std::mem::transmute::<_, Context>(set)((-4isize) as *mut core::ffi::c_void) != 0 {
                PER_MONITOR.store(true, Ordering::Relaxed);
                return;
            }
        }
        if let Some(set) = lookup(
            &wide("shcore.dll"),
            c"SetProcessDpiAwareness".as_ptr() as PCSTR,
        ) {
            // 2: the same, from Windows 8.1
            if std::mem::transmute::<_, Awareness>(set)(2) >= 0 {
                PER_MONITOR.store(true, Ordering::Relaxed);
                return;
            }
        }
        SetProcessDPIAware(); // one scale for all the monitors (Windows Vista and later)
    }
}

/// The scale of a monitor, in dots per inch (96 is 100%).
pub fn monitor_dpi(monitor: HMONITOR) -> u32 {
    // SAFETY: the function is looked up before it is called, with the signature Windows documents for it.
    unsafe {
        if PER_MONITOR.load(Ordering::Relaxed) {
            let module = GetModuleHandleA(c"shcore.dll".as_ptr() as PCSTR);
            let get = (!module.is_null())
                .then(|| GetProcAddress(module, c"GetDpiForMonitor".as_ptr() as PCSTR))
                .flatten();
            if let Some(get) = get {
                let get: unsafe extern "system" fn(HMONITOR, i32, *mut u32, *mut u32) -> i32 =
                    std::mem::transmute(get);
                let (mut x, mut y) = (0, 0);
                if get(monitor, 0, &mut x, &mut y) >= 0 && x > 0 {
                    return x;
                }
            }
        }
    }
    system_dpi()
}

/// The scale of the main display (96 when the program sees none).
pub fn system_dpi() -> u32 {
    // SAFETY: plain calls; the screen's canvas is given back.
    unsafe {
        let dc = GetDC(std::ptr::null_mut());
        if dc.is_null() {
            return 96;
        }
        let dpi = GetDeviceCaps(dc, LOGPIXELSX as i32);
        ReleaseDC(std::ptr::null_mut(), dc);
        if dpi > 0 {
            dpi as u32
        } else {
            96
        }
    }
}

/// The Windows version as it really is: unlike GetVersionEx, this does not tell an older one to a program without a manifest.
unsafe fn version() -> (u32, u32, u32) {
    let module = GetModuleHandleA(c"ntdll.dll".as_ptr() as PCSTR);
    if module.is_null() {
        return (0, 0, 0);
    }
    let Some(procedure) = GetProcAddress(module, c"RtlGetVersion".as_ptr() as PCSTR) else {
        return (0, 0, 0);
    };
    let rtl: RtlGetVersion = std::mem::transmute(procedure);
    let mut info: OSVERSIONINFOW = std::mem::zeroed();
    info.dwOSVersionInfoSize = std::mem::size_of::<OSVERSIONINFOW>() as u32;
    if rtl(&mut info) < 0 {
        (0, 0, 0)
    } else {
        (info.dwMajorVersion, info.dwMinorVersion, info.dwBuildNumber)
    }
}

/// From here on, a crash or an internal error is written to the log and shown in a message box, instead of the
/// program vanishing without a trace (it has no console: its errors would go nowhere).
pub fn report_crashes() {
    std::panic::set_hook(Box::new(|info| {
        let payload = info.payload();
        let what = payload
            .downcast_ref::<&str>()
            .map(|text| text.to_string())
            .or_else(|| payload.downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "an internal error".to_string());
        let place = info
            .location()
            .map(|at| format!(" at {}:{}, column {}", at.file(), at.line(), at.column()))
            .unwrap_or_default();
        let thread = std::thread::current();
        let (name, in_hook) = (
            thread.name().unwrap_or("unnamed"),
            thread.name() == Some("keyboard-hook"),
        );
        log_unchecked(&format!(
            "INTERNAL ERROR in the {name} thread: {what}{place}"
        ));
        // the first one is shown; a program that fails over and over must not put a box in the way each time
        if !CRASH_SHOWN.swap(true, Ordering::Relaxed) {
            let text = format!(
                "An internal error stopped part of this program. It works again after a new start.\n\n{what}{place}\n\n\
                 The details are in the log, to send to whoever gave the program:\n{}",
                log_path().display()
            );
            if in_hook {
                // Windows drops a keyboard hook that does not answer at once: the box must not hold that thread
                std::thread::spawn(move || alert(&text));
            } else {
                alert(&text);
            }
        }
    }));
    // SAFETY: the filter only reads the exception record and shows a message box.
    unsafe { SetUnhandledExceptionFilter(Some(unhandled)) };
}

/// Windows calls this when nothing handles a fault: the program ends right after.
unsafe extern "system" fn unhandled(info: *const EXCEPTION_POINTERS) -> i32 {
    let (code, address) = if info.is_null() {
        (0, 0)
    } else {
        (
            (*(*info).ExceptionRecord).ExceptionCode as u32,
            (*(*info).ExceptionRecord).ExceptionAddress as usize,
        )
    };
    let meaning = match code as i32 {
        EXCEPTION_ACCESS_VIOLATION => "a memory access that is not allowed",
        EXCEPTION_ILLEGAL_INSTRUCTION => "an instruction this processor does not have",
        EXCEPTION_STACK_OVERFLOW => "out of stack",
        _ => "a fault",
    };
    log_unchecked(&format!(
        "CRASH: {meaning} (exception 0x{code:08X} at 0x{address:X}): the program ends here"
    ));
    alert(&format!(
        "This program crashed and closes now: {meaning} (exception 0x{code:08X}).\n\n\
         Send the log to whoever gave the program:\n{}",
        log_path().display()
    ));
    EXCEPTION_EXECUTE_HANDLER
}

/// One of the three cues of the app ("start", "done", "error"); returns at once, the sound plays on its own thread.
pub fn cue(name: &str) {
    let beeps: Vec<(u32, u32)> = match name {
        "start" => vec![(740, 60)],
        "done" => vec![(1180, 70)],
        _ => vec![(290, 160), (290, 160)],
    };
    std::thread::spawn(move || {
        for (frequency, milliseconds) in beeps {
            unsafe { Beep(frequency, milliseconds) };
            std::thread::sleep(Duration::from_millis(40));
        }
    });
}

pub fn message(text: &str, error: bool) {
    // SAFETY: plain call; the strings end with a zero.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            wide(text).as_ptr(),
            wide(APP_ID).as_ptr(),
            MB_OK
                | MB_SETFOREGROUND
                | if error {
                    MB_ICONERROR
                } else {
                    MB_ICONINFORMATION
                },
        );
    }
}

/// An error that must be seen even when another program's window is in front.
pub fn alert(text: &str) {
    // SAFETY: as above.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            wide(text).as_ptr(),
            wide(APP_ID).as_ptr(),
            MB_OK | MB_SETFOREGROUND | MB_TOPMOST | MB_ICONERROR,
        );
    }
}

/// The one running copy, and the event that tells it to stop.
pub struct Instance {
    mutex: HANDLE,
    stop: HANDLE,
}

impl Instance {
    /// The event that `--stop` signals.
    pub fn stop_event(&self) -> HANDLE {
        self.stop
    }

    /// Closes the handles; call when the copy ends.
    pub fn release(self) {
        unsafe {
            CloseHandle(self.stop);
            CloseHandle(self.mutex);
        }
    }

    fn mutex_name(suffix: &str) -> Vec<u16> {
        wide(&format!("Local\\{APP_ID}{suffix}"))
    }

    /// `None` when a copy with this name runs already.
    pub fn acquire(suffix: &str) -> Option<Instance> {
        unsafe {
            let mutex = CreateMutexW(std::ptr::null(), 1, Self::mutex_name(suffix).as_ptr());
            if mutex.is_null() || GetLastError() == ERROR_ALREADY_EXISTS {
                if !mutex.is_null() {
                    CloseHandle(mutex);
                }
                return None;
            }
            let stop = CreateEventW(
                std::ptr::null(),
                1,
                0,
                wide(&format!("Local\\{APP_ID}{suffix}-stop")).as_ptr(),
            );
            Some(Instance { mutex, stop })
        }
    }

    /// Tells the running copy to stop and waits a few seconds for it to be gone.
    pub fn stop(suffix: &str) -> Stop {
        unsafe {
            let event = OpenEventW(
                EVENT_MODIFY_STATE,
                0,
                wide(&format!("Local\\{APP_ID}{suffix}-stop")).as_ptr(),
            );
            if event.is_null() {
                return Stop::NotRunning;
            }
            SetEvent(event);
            CloseHandle(event);
            let mutex = CreateMutexW(std::ptr::null(), 0, Self::mutex_name(suffix).as_ptr());
            if mutex.is_null() {
                return Stop::Stopped;
            }
            let waited = WaitForSingleObject(mutex, 5000);
            if waited == WAIT_OBJECT_0 || waited == WAIT_ABANDONED {
                ReleaseMutex(mutex);
            }
            CloseHandle(mutex);
            if waited == WAIT_OBJECT_0 || waited == WAIT_ABANDONED {
                Stop::Stopped
            } else {
                Stop::StillRunning
            }
        }
    }
}

/// How `--stop` went.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    Stopped,
    NotRunning,
    StillRunning,
}

/// Whether the app starts with Windows: its entry in the Run key of the current user.
pub fn autostart_enabled() -> bool {
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(RUN_KEY).as_ptr(),
            wide(APP_ID).as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut 0u32,
        ) == ERROR_SUCCESS
    }
}

/// Adds or removes that entry; whether it worked.
pub fn set_autostart(on: bool) -> bool {
    use std::os::windows::ffi::OsStrExt;
    let mut command: Vec<u16> = vec![b'"' as u16];
    command.extend(exe_path().as_os_str().encode_wide());
    command.extend(wide("\" --background"));
    unsafe {
        let mut key = std::ptr::null_mut();
        if RegCreateKeyExW(
            HKEY_CURRENT_USER,
            wide(RUN_KEY).as_ptr(),
            0,
            std::ptr::null(),
            0,
            KEY_SET_VALUE,
            std::ptr::null(),
            &mut key,
            std::ptr::null_mut(),
        ) != ERROR_SUCCESS
        {
            return false;
        }
        let result = if on {
            RegSetValueExW(
                key,
                wide(APP_ID).as_ptr(),
                0,
                REG_SZ,
                command.as_ptr() as *const u8,
                (command.len() * 2) as u32,
            )
        } else {
            match RegDeleteValueW(key, wide(APP_ID).as_ptr()) {
                ERROR_FILE_NOT_FOUND => ERROR_SUCCESS, // it was not there: as good as removed
                other => other,
            }
        };
        RegCloseKey(key);
        result == ERROR_SUCCESS
    }
}
