//! Keys: the global keyboard hook that watches the hotkey, and the text that goes into the focused window.
#![allow(dead_code)]

use std::cell::RefCell;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{GlobalFree, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData, OpenClipboard,
    SetClipboardData,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, PostThreadMessageW, SetWindowsHookExW,
    UnhookWindowsHookEx, HC_ACTION, HHOOK, KBDLLHOOKSTRUCT, LLKHF_INJECTED, LLKHF_UP, MSG,
    WH_KEYBOARD_LL, WM_APP, WM_QUIT,
};

/// Modifier keys by name: the left and the right one.
const MODIFIERS: [(&str, [u32; 2]); 4] = [
    ("ctrl", [0xA2, 0xA3]),
    ("alt", [0xA4, 0xA5]),
    ("shift", [0xA0, 0xA1]),
    ("win", [0x5B, 0x5C]),
];
const VK_ESCAPE: u32 = 0x1B;
const VK_CONTROL: u32 = 0x11;
/// Unassigned: pressed while Win or Alt is held, it tells Windows "a shortcut, not that key alone".
const MASK_VK: u32 = 0xE8;
/// "TINY": marks the input this app injects, so that its own hook ignores it.
const OWN_EXTRA: usize = 0x5449_4E59;
/// Posted to the hook's own thread when the mask key is due.
const WM_MASK: u32 = WM_APP + 0x54A5;
/// A longer hold means a key release was missed: end it, instead of keeping every other key swallowed.
const MAX_HOLD_S: f64 = 300.0;
const CF_UNICODETEXT: u32 = 13;
/// CF_TEXT, CF_OEMTEXT, CF_UNICODETEXT, CF_LOCALE: what Windows puts on the clipboard for plain text.
const PLAIN_TEXT_FORMATS: [u32; 4] = [1, 7, 13, 16];

/// All distinct combinations of two or more supported modifier keys.
/// Keep the default first. Preferences store the name, not the position.
pub const SHORTCUTS: &[&str] = &[
    "alt+win",
    "ctrl+win",
    "shift+win",
    "ctrl+alt",
    "ctrl+shift",
    "alt+shift",
    "ctrl+alt+win",
    "ctrl+shift+win",
    "alt+shift+win",
    "ctrl+alt+shift",
    "ctrl+alt+shift+win",
];

pub fn shortcut_label(spec: &str) -> String {
    spec.split('+')
        .map(|k| match k {
            "alt" => "Alt",
            "win" => "Win",
            "ctrl" => "Ctrl",
            "shift" => "Shift",
            other => other,
        })
        .collect::<Vec<_>>()
        .join(" + ")
}

/// Keys to hold together while speaking, e.g. "alt+win".
#[derive(Clone)]
pub struct Hotkey {
    pub groups: Vec<Vec<u32>>,
    pub text: String,
    /// Whether releasing the last key alone must be masked (the self-test turns it on for its harmless test keys).
    pub mask: bool,
}

impl Hotkey {
    pub fn parse(spec: &str) -> Result<Hotkey, String> {
        let (mut groups, mut names) = (Vec::new(), Vec::new());
        for name in spec.to_lowercase().replace(' ', "").split('+') {
            if let Some((label, keys)) = MODIFIERS.iter().find(|(label, _)| *label == name) {
                groups.push(keys.to_vec());
                names.push((*label).to_string());
            } else if let Some(code) = name
                .strip_prefix("vk")
                .and_then(|digits| u32::from_str_radix(digits, 16).ok())
                .filter(|code| *code < 0x100)
            {
                groups.push(vec![code]);
                names.push(format!("vk{code:02X}"));
            } else {
                return Err(format!(
                    "unknown key {name:?} in {spec:?}: use alt, ctrl, shift or win"
                ));
            }
        }
        for (i, group) in groups.iter().enumerate() {
            if group
                .iter()
                .any(|key| groups[..i].iter().any(|other| other.contains(key)))
            {
                return Err("use distinct keys in a hotkey".into());
            }
        }
        if groups.len() < 2 {
            return Err("the hotkey needs at least two keys, e.g. alt+win".to_string());
        }
        // Win alone opens the Start menu and Alt a menu bar when released: the app masks that.
        let mask = groups
            .iter()
            .flatten()
            .any(|vk| (0x5B..=0x5C).contains(vk) || (0xA4..=0xA5).contains(vk));
        Ok(Hotkey {
            groups,
            text: names.join("+"),
            mask,
        })
    }

    /// Win alone opens the Start menu and Alt a menu bar when released: the app masks that.
    pub fn needs_mask(&self) -> bool {
        self.mask
    }

    fn contains(&self, vk: u32) -> bool {
        self.groups.iter().flatten().any(|key| *key == vk)
    }
}

/// Which keys are physically down; when the whole hotkey is pressed and when it is released.
pub struct KeyState {
    pub held: Vec<u32>,
    active: bool,
    since: Instant,
}

impl Default for KeyState {
    fn default() -> Self {
        KeyState {
            held: Vec::new(),
            active: false,
            since: Instant::now(),
        }
    }
}

impl KeyState {
    /// One key event: `Some(true)` when the hotkey was just pressed, `Some(false)` when just released.
    pub fn update(&mut self, hotkey: &Hotkey, vk: u32, up: bool) -> Option<bool> {
        if up {
            self.held.retain(|key| *key != vk);
        } else if !self.held.contains(&vk) {
            self.held.push(vk);
        }
        let active = hotkey
            .groups
            .iter()
            .all(|group| group.iter().any(|key| self.held.contains(key)));
        if active == self.active {
            return None;
        }
        self.active = active;
        if active {
            self.since = Instant::now();
        }
        Some(active)
    }

    fn held_too_long(&self) -> bool {
        self.active && self.since.elapsed().as_secs_f64() > MAX_HOLD_S
    }
}

/// What the hook tells the microphone.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Signal {
    Start,
    Stop,
    Cancel,
}

struct Watch {
    updates: Receiver<Hotkey>,
    hotkey: Hotkey,
    state: KeyState,
    count_injected: bool,
    tx: Sender<Signal>,
}

thread_local! {
    static WATCH: RefCell<Option<Watch>> = const { RefCell::new(None) };
}
static HELD: Mutex<Vec<u32>> = Mutex::new(Vec::new());

/// The keys that are physically down right now; their modifiers get released before text is typed.
pub fn held_keys() -> Vec<u32> {
    HELD.lock().map(|held| held.clone()).unwrap_or_default()
}

/// A low-level keyboard hook: every key event of the system reaches the watch, on the hook's own thread.
pub struct Hook {
    pub updates: Sender<Hotkey>,
    thread: Option<std::thread::JoinHandle<()>>,
    thread_id: u32,
}

impl Hook {
    pub fn start(hotkey: Hotkey, count_injected: bool, tx: Sender<Signal>) -> Result<Hook, String> {
        let (updates, rx) = std::sync::mpsc::channel();
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("keyboard-hook".to_string())
            .spawn(move || unsafe {
                WATCH.with(|slot| {
                    *slot.borrow_mut() = Some(Watch {
                        updates: rx,
                        hotkey,
                        state: KeyState::default(),
                        count_injected,
                        tx,
                    })
                });
                let hook = SetWindowsHookExW(
                    WH_KEYBOARD_LL,
                    Some(hook_proc),
                    GetModuleHandleW(std::ptr::null()),
                    0,
                );
                let failed = if hook.is_null() {
                    Err(std::io::Error::last_os_error().to_string())
                } else {
                    Ok(())
                };
                let _ = ready_tx.send((GetCurrentThreadId(), failed));
                if hook.is_null() {
                    return;
                }
                // the hook is called from this thread, while it handles messages
                let mut message: MSG = std::mem::zeroed();
                while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
                    if message.message == WM_MASK {
                        mask(); // between two key events, never from inside the hook procedure (see `mask_later`)
                    } else {
                        DispatchMessageW(&message);
                    }
                }
                UnhookWindowsHookEx(hook);
            })
            .map_err(|e| format!("cannot start the keyboard hook thread: {e}"))?;
        let (thread_id, failed) = ready_rx
            .recv()
            .map_err(|_| "the keyboard hook thread ended at once".to_string())?;
        failed.map_err(|e| format!("keyboard hook: {e}"))?;
        Ok(Hook {
            updates,
            thread: Some(thread),
            thread_id,
        })
    }

    pub fn stop(mut self) {
        unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0) };
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Watch {
    /// One key event; `true` keeps the key from the rest of the system.
    fn on_key(&mut self, vk: u32, up: bool, injected: bool, extra: usize) -> bool {
        if extra == OWN_EXTRA || (injected && !self.count_injected) {
            return false; // this app's own input, or another program's
        }
        if self.state.held_too_long() {
            self.state.held.clear();
        }
        // Let an in-flight dictation finish with its original combination.
        // No window messages, blocking locks or hook reinstallation on changes.
        if !self.state.active && self.state.held.is_empty() {
            for next in self.updates.try_iter() {
                self.hotkey = next;
            }
        }
        let swallow = match self.state.update(&self.hotkey, vk, up) {
            Some(true) => {
                let _ = self.tx.send(Signal::Start);
                if self.hotkey.needs_mask() {
                    mask_later();
                }
                false
            }
            Some(false) => {
                let _ = self.tx.send(Signal::Stop);
                false
            }
            None if self.state.active && !self.hotkey.contains(vk) => {
                // another key while the hotkey is held would be a Win+Alt+... shortcut: swallow it
                if vk == VK_ESCAPE && !up {
                    let _ = self.tx.send(Signal::Cancel);
                }
                true
            }
            None => false,
        };
        let _ = HELD.lock().map(|mut held| *held = self.state.held.clone());
        swallow
    }
}

unsafe extern "system" fn hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // A panic must not leave this function: it cannot unwind, and the whole program would end at the
        // first key of the hotkey, without a word. It is caught, logged and shown by the crash reporter.
        let swallow = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            WATCH.with(|slot| {
                slot.borrow_mut().as_mut().map(|watch| {
                    // SAFETY: a low-level keyboard hook receives a pointer to KBDLLHOOKSTRUCT
                    let info = &*(lparam as *const KBDLLHOOKSTRUCT);
                    watch.on_key(
                        info.vkCode,
                        info.flags & LLKHF_UP != 0,
                        info.flags & LLKHF_INJECTED != 0,
                        info.dwExtraInfo,
                    )
                })
            })
        }));
        if let Ok(Some(true)) = swallow {
            return 1;
        }
    }
    CallNextHookEx(
        std::ptr::null_mut::<core::ffi::c_void>() as HHOOK,
        code,
        wparam,
        lparam,
    )
}

// ---------------------------------------------------------------- input to the focused window

fn key_event(vk: u32, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk as u16,
                wScan: 0,
                dwFlags: if up { KEYEVENTF_KEYUP } else { 0 },
                time: 0,
                dwExtraInfo: OWN_EXTRA,
            },
        },
    }
}

fn char_event(unit: u16, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: 0,
                wScan: unit,
                dwFlags: KEYEVENTF_UNICODE | if up { KEYEVENTF_KEYUP } else { 0 },
                time: 0,
                dwExtraInfo: OWN_EXTRA,
            },
        },
    }
}

/// A key event without the app's mark (for the self-test): as if another program injected it.
pub fn raw_key(vk: u32, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk as u16,
                wScan: 0,
                dwFlags: if up { KEYEVENTF_KEYUP } else { 0 },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

/// Injects `events` as one block (no other key gets in between); how many were accepted.
pub fn send(events: &[INPUT]) -> usize {
    if events.is_empty() {
        return 0;
    }
    // SAFETY: `events` is an array of INPUT structures.
    unsafe {
        SendInput(
            events.len() as u32,
            events.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        ) as usize
    }
}

/// Asks the hook's own thread to press the mask key once this key event is through.
///
/// It cannot be sent from inside the hook procedure: Windows calls that again for whatever SendInput sends there,
/// and the watch is already borrowed by the first call (that was a panic, which ended the whole program the first
/// time alt+win was pressed).
fn mask_later() {
    // SAFETY: plain call; the message goes to this thread, the hook's, which handles its messages until it ends.
    unsafe { PostThreadMessageW(GetCurrentThreadId(), WM_MASK, 0, 0) };
}

fn mask() {
    send(&[key_event(MASK_VK, false), key_event(MASK_VK, true)]);
}

fn is_modifier(vk: u32) -> bool {
    MODIFIERS.iter().any(|(_, keys)| keys.contains(&vk))
}

fn push_released(held: &[u32], events: &mut Vec<INPUT>) {
    // left down, a held Ctrl, Shift, Alt or Win would turn the text into shortcuts
    events.extend(
        held.iter()
            .filter(|vk| is_modifier(**vk))
            .map(|vk| key_event(*vk, true)),
    );
}

/// Types `text` into the focused window character by character (the clipboard is not touched).
/// How many events were accepted: 0 when the focused window is above this program's rights.
pub fn type_text(text: &str, held: &[u32]) -> usize {
    let mut events = Vec::new();
    push_released(held, &mut events);
    for unit in text.encode_utf16() {
        events.push(char_event(unit, false));
        events.push(char_event(unit, true));
    }
    send(&events)
}

enum Clipboard {
    Empty,
    Text(String),
    Other,
}

fn open_clipboard() -> bool {
    for _ in 0..25 {
        // SAFETY: plain Win32 calls.
        if unsafe { OpenClipboard(std::ptr::null_mut()) } != 0 {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20)); // another program may be using it for a moment
    }
    false
}

/// What the clipboard holds: nothing, plain text, or anything else (files, formatted text, a picture).
fn clipboard_state() -> Clipboard {
    if !open_clipboard() {
        return Clipboard::Other;
    }
    // SAFETY: the clipboard is open; every handle is checked before it is used.
    let state = unsafe {
        let (mut format, mut formats) = (0, Vec::new());
        while {
            format = EnumClipboardFormats(format);
            format != 0
        } {
            formats.push(format);
        }
        if formats.is_empty() {
            Clipboard::Empty
        } else if !formats
            .iter()
            .all(|format| PLAIN_TEXT_FORMATS.contains(format))
        {
            Clipboard::Other
        } else {
            let handle = GetClipboardData(CF_UNICODETEXT);
            let pointer = if handle.is_null() {
                std::ptr::null()
            } else {
                GlobalLock(handle) as *const u16
            };
            if pointer.is_null() {
                Clipboard::Other
            } else {
                let length = (0..).find(|i| *pointer.add(*i) == 0).unwrap_or(0);
                let text = String::from_utf16_lossy(std::slice::from_raw_parts(pointer, length));
                GlobalUnlock(handle);
                Clipboard::Text(text)
            }
        }
    };
    unsafe { CloseClipboard() };
    state
}

/// What the clipboard holds when that is nothing, or plain text (`Some`: the text, empty when there was nothing); `None` when it holds anything else.
pub fn clipboard_text() -> Option<String> {
    match clipboard_state() {
        Clipboard::Empty => Some(String::new()),
        Clipboard::Text(text) => Some(text),
        Clipboard::Other => None,
    }
}

/// Replaces the clipboard content with `text`; the caller has the clipboard open.
fn set_clipboard_text(text: &str) -> bool {
    let data: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: the clipboard is open; the memory is allocated and filled before it is handed over.
    unsafe {
        let memory = GlobalAlloc(GMEM_MOVEABLE, data.len() * 2);
        if memory.is_null() {
            return false;
        }
        let target = GlobalLock(memory) as *mut u16;
        if target.is_null() {
            GlobalFree(memory);
            return false;
        }
        std::ptr::copy_nonoverlapping(data.as_ptr(), target, data.len());
        GlobalUnlock(memory);
        EmptyClipboard();
        if SetClipboardData(CF_UNICODETEXT, memory).is_null() {
            GlobalFree(memory);
            return false;
        } // on success the system owns the memory
    }
    true
}

/// Puts `text` into the focused window with Ctrl+V, then puts the clipboard back.
/// `false`, and nothing done, when the clipboard holds something that could not be put back.
pub fn paste(text: &str, held: &[u32]) -> bool {
    let before = clipboard_state();
    if matches!(before, Clipboard::Other) || !open_clipboard() {
        return false;
    }
    let set = set_clipboard_text(text);
    unsafe { CloseClipboard() };
    if !set {
        return false;
    }
    let mut events = Vec::new();
    push_released(held, &mut events);
    events.extend([
        key_event(VK_CONTROL, false),
        key_event(b'V' as u32, false),
        key_event(b'V' as u32, true),
        key_event(VK_CONTROL, true),
    ]);
    let accepted = send(&events) > 0;
    std::thread::sleep(Duration::from_millis(300)); // the focused window reads the clipboard as it handles the keystroke
    if !matches!(clipboard_state(), Clipboard::Text(current) if current == text) {
        return accepted; // something used the clipboard meanwhile: leave it as it is
    }
    if open_clipboard() {
        match &before {
            Clipboard::Text(old) => {
                set_clipboard_text(old);
            }
            _ => {
                unsafe { EmptyClipboard() };
            }
        }
        unsafe { CloseClipboard() };
    }
    accepted
}

/// Waits for the next signal; `None` at the end of the channel.
pub fn next_signal(rx: &Receiver<Signal>) -> Option<Signal> {
    rx.recv().ok()
}

pub fn copy(hwnd: windows_sys::Win32::Foundation::HWND, text: &str) -> bool {
    unsafe {
        if OpenClipboard(hwnd) == 0 {
            return false;
        }
        let ok = set_clipboard_text(text);
        CloseClipboard();
        ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;
    #[test]
    fn unique_shortcuts_with_distinct_keys() {
        assert!(Hotkey::parse("ctrl+ctrl").is_err());
        assert!(Hotkey::parse("ctrl+vka2").is_err());
        let mut seen = std::collections::HashSet::new();
        for spec in SHORTCUTS {
            let key = Hotkey::parse(spec).unwrap();
            let mut groups = key.groups;
            groups.sort();
            assert!(seen.insert(groups));
            assert_eq!(Hotkey::parse(&shortcut_label(spec)).unwrap().text, *spec);
        }
        assert_eq!(seen.len(), 11);
    }
    #[test]
    fn switching_does_not_interrupt_a_hold_or_keep_old_binding() {
        let (tx, rx) = channel();
        let (updates, inbox) = channel();
        let mut watch = Watch {
            updates: inbox,
            hotkey: Hotkey::parse("alt+win").unwrap(),
            state: KeyState::default(),
            count_injected: false,
            tx,
        };
        let mut key = |vk, up| watch.on_key(vk, up, false, 0);
        key(0xa4, false);
        key(0x5b, false);
        updates.send(Hotkey::parse("ctrl+shift").unwrap()).unwrap();
        key(0x5b, true);
        key(0xa4, true);
        assert_eq!(
            rx.try_iter().collect::<Vec<_>>(),
            [Signal::Start, Signal::Stop]
        );
        key(0xa4, false);
        key(0x5b, false);
        key(0x5b, true);
        key(0xa4, true);
        assert!(rx.try_recv().is_err());
        key(0xa3, false);
        key(0xa1, false);
        key(VK_ESCAPE, false);
        key(VK_ESCAPE, true);
        key(0xa1, true);
        key(0xa3, true);
        assert_eq!(
            rx.try_iter().collect::<Vec<_>>(),
            [Signal::Start, Signal::Cancel, Signal::Stop]
        );
    }
}
