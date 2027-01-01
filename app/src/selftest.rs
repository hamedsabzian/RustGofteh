//! `--selftest`: checks that are safe to run while the computer is in use. Each one is logged, and all
//! are shown in a message box (not with `--quiet`). The exit code is how many failed.
//!
//! Typing is only tried in a window of this program, and only when that window is in front.

use std::sync::mpsc::channel;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetFocus;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, GetForegroundWindow, GetWindowTextW,
    PeekMessageW, SetForegroundWindow, SetWindowTextW, ShowWindow, TranslateMessage,
    ES_AUTOHSCROLL, MSG, PM_REMOVE, SW_SHOW, WS_EX_TOPMOST, WS_OVERLAPPED, WS_VISIBLE,
};

use crate::{audio, input, overlay, tray, win, Options, RIZEH, SILERO_VAD};

struct Report {
    lines: String,
    failed: i32,
}

impl Report {
    fn check(&mut self, ok: bool, what: &str) {
        win::log(&format!(
            "selftest {}: {}",
            if ok { "ok" } else { "FAILED" },
            what
        ));
        self.lines.push_str(&format!(
            "{}  {what}\n",
            if ok { "ok    " } else { "FAIL  " }
        ));
        if !ok {
            self.failed += 1;
        }
    }

    fn skip(&mut self, what: &str) {
        win::log(&format!("selftest skipped: {what}"));
        self.lines.push_str(&format!("skip  {what}\n"));
    }
}

pub fn run(options: &Options) -> i32 {
    let mut report = Report {
        lines: format!(
            "RustGofteh: self-test\n{}\n{}\n\n",
            win::system(),
            win::exe_path().display()
        ),
        failed: 0,
    };

    let hotkey = input::Hotkey::parse("alt+win").expect("a valid hotkey");
    let mut state = input::KeyState::default();
    let steps = [
        (0xA4u32, false),
        (0x5C, false),
        (0x41, false),
        (0x41, true),
        (0x5C, true),
        (0xA4, true),
    ];
    let got: Vec<Option<bool>> = steps
        .iter()
        .map(|(vk, up)| state.update(&hotkey, *vk, *up))
        .collect();
    report.check(got == [None, Some(true), None, None, Some(false), None], "hotkey: alt down, win down, another key, key up, win up, alt up: pressed once, released once");
    report.check(
        input::Hotkey::parse("alt").is_err() && input::Hotkey::parse("win+foo").is_err(),
        "hotkey: one key alone, or an unknown one, is refused",
    );

    typing(&mut report, "سلام دنیا 123", "paste test 123");
    microphone(options, &mut report);
    keyboard_hook(&mut report);

    match tray::Tray::create() {
        Ok(tray) => {
            tray.set_listening(true);
            tray.remove();
            report.check(true, "tray icon added and removed");
        }
        Err(what) => report.check(false, &format!("tray icon: {what}")),
    };

    // the window that shows the words while the hotkey is held: made, put on screen once, gone
    match overlay::Overlay::create() {
        Ok(mut live) => {
            live.show();
            live.set_text("سلام، چطوری؟ حالت خوبه؟");
            live.tick();
            let shown = live.is_shown();
            live.hide_now();
            let problem = live.problem();
            live.destroy();
            report.check(
                shown && problem.is_none(),
                &format!(
                    "live text window: made, shown and hidden{}",
                    problem.map_or_else(String::new, |what| format!(" FAILED: {what}"))
                ),
            );
        }
        Err(what) => report.check(false, &format!("live text window: {what}")),
    }

    let failed = report.failed;
    let saved = win::save_report(&report.lines);
    if !options.quiet {
        let end = match (&saved, failed) {
            (Some(path), 0) => format!("\nAll is well.\n\nThis report is saved as {}", path.display()),
            (Some(path), _) => format!("\n{failed} check(s) FAILED: send this report to whoever gave the program. It is saved as {}", path.display()),
            (None, _) => format!("\n{failed} check(s) failed."),
        };
        win::message(&format!("{}{end}", report.lines), failed > 0);
    }
    failed
}

unsafe fn pump() {
    let mut message: MSG = std::mem::zeroed();
    while PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE) > 0 {
        TranslateMessage(&message);
        DispatchMessageW(&message);
    }
}

unsafe fn window_text(hwnd: HWND) -> String {
    let mut buffer = vec![0u16; crate::MAX_CHARS * 2 + 1];
    let length = GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32).max(0) as usize;
    String::from_utf16_lossy(&buffer[..length])
}

/// Returns false if the test window could not be created or focused.
fn typing(report: &mut Report, to_type: &str, to_paste: &str) -> bool {
    // SAFETY: a window of this program, destroyed before this returns; it is typed into only when it is in front.
    unsafe {
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST,
            win::wide("EDIT").as_ptr(),
            win::wide("").as_ptr(),
            WS_OVERLAPPED | WS_VISIBLE | ES_AUTOHSCROLL as u32,
            60,
            60,
            420,
            90,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null(),
        );
        if hwnd.is_null() {
            report.check(false, "typing: the test window cannot be created");
            return false;
        }
        ShowWindow(hwnd, SW_SHOW);
        // A program cannot put its window in front of another program's at will; a tap on Alt lets it (a Windows quirk).
        input::send(&[input::raw_key(0xA4, false)]);
        let _ = SetForegroundWindow(hwnd);
        input::send(&[input::raw_key(0xA4, true)]);
        std::thread::sleep(Duration::from_millis(700));
        pump();
        let in_front = GetForegroundWindow() == hwnd && GetFocus() == hwnd;
        if !in_front {
            report.skip(
                "typing: the test window did not come to the front, nothing was typed or pasted",
            );
            DestroyWindow(hwnd);
            return false;
        }
        let accepted = input::type_text(to_type, &[]);
        std::thread::sleep(Duration::from_millis(250));
        pump();
        let typed = window_text(hwnd);
        report.check(
            accepted == 2 * to_type.encode_utf16().count() && typed == to_type,
            &format!("typing: {} typed into the test window", quoted(&typed)),
        );

        // the clipboard is only used when it holds nothing, or plain text that can be put back
        let before = input::clipboard_text();
        if let Some(before) = before {
            SetWindowTextW(hwnd, win::wide("").as_ptr());
            pump();
            let text = to_paste.to_owned();
            let target = hwnd as isize;
            let paste = std::thread::spawn(move || {
                GetForegroundWindow() == target as HWND && input::paste(&text, &[])
            });
            let started = Instant::now();
            while started.elapsed() < Duration::from_millis(800) {
                pump();
                std::thread::sleep(Duration::from_millis(20));
            }
            let pasted = window_text(hwnd);
            let restored = input::clipboard_text() == Some(before);
            report.check(
                paste.join().unwrap_or(false) && pasted == to_paste && restored,
                &format!(
                    "paste: {} pasted into the test window; the clipboard is as it was",
                    quoted(&pasted)
                ),
            );
        } else {
            report.skip("paste: the clipboard holds formatted content, it was left alone");
        }
        DestroyWindow(hwnd);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Run, GRACE, RATE};

    // Expected full session results with the bundled Persian model. In both
    // recordings the previous sentence commits after the next one has started.
    const SAMPLES: [(&str, &str); 2] = [
        ("fa-1", "سلام، وقت شما بخیر. می‌خواستم برای فردا صبح یک نوبت معاینه بگیرم. آخرین بار که آمدم دکتر گفت که باید عصب‌کشی دندان پایین سمت چپ انجام شود. می‌خواستم بدانم این درمان در بیمه من پوشش داده می‌شود یا نه و اگر نه هزینه‌هاش تقریبا چقدر می‌شود. ممنون می‌شوم به من بگویید."),
        ("fa-2", "امروز هوا آفتابی بود. بعد از ظهر با خانواده به پارک رفتیم و بچه‌ها تا غروب در حیاط بازی کردند. فردا صبح باید زودتر بیدار شوم چون یک جلسه کاری دارم"),
    ];

    #[test]
    fn both_languages_start() {
        let models = tinyasr::Models::load(tinyasr::Files {
            asr: RIZEH,
            vad: SILERO_VAD,
        })
        .unwrap();
        for lang in ["fa", "en"] {
            tinyasr::Session::new(&models, lang, Default::default()).unwrap();
        }
    }
    #[test]
    #[ignore = "requires a local 16 kHz mono f32 English speech fixture"]
    fn english_audio() {
        let bytes = std::fs::read("../samples/en.f32").unwrap();
        let models = tinyasr::Models::load(tinyasr::Files {
            asr: RIZEH,
            vad: SILERO_VAD,
        })
        .unwrap();
        let mut run = Run::start(&models, &Options::parse(&[]).unwrap(), "en").unwrap();
        let pcm: Vec<_> = bytes
            .chunks_exact(4)
            .map(|x| f32::from_le_bytes(x.try_into().unwrap()))
            .collect();
        for chunk in pcm.chunks(320) {
            run.hear(chunk);
        }
        let text = run.finish();
        println!("{text}");
        assert!(text.to_lowercase().contains("morning"));
    }

    fn replay(check: impl Fn(&str)) {
        let options = Options::parse(&[]).unwrap();
        let mut models = tinyasr::Models::load(tinyasr::Files {
            asr: RIZEH,
            vad: SILERO_VAD,
        })
        .unwrap();
        models.set_threads(options.threads);
        for (name, expected) in SAMPLES {
            let bytes = std::fs::read(format!("../samples/{name}.f32")).unwrap();
            let pcm: Vec<_> = bytes
                .chunks_exact(4)
                .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
                .collect();
            let mut run = Run::start(&models, &options, "fa").unwrap();
            for piece in pcm.chunks(RATE / 50) {
                run.hear(piece);
            }
            // Release immediately, then deliver the microphone's final buffer.
            run.hear(&vec![0.0; RATE * GRACE.as_millis() as usize / 1000]);
            let text = run.finish();
            // Scalar i686 builds vary in sentence punctuation. Compare every
            // word in order, including the last one, independently of . or !.
            if cfg!(target_arch = "x86") {
                let words = |s: &str| {
                    s.split_whitespace()
                        .map(|w| w.trim_end_matches(['.', '!']).to_owned())
                        .collect::<Vec<_>>()
                };
                assert_eq!(words(&text), words(expected), "{name}");
            } else {
                assert_eq!(text, expected, "{name}");
            }
            check(&text);
        }
    }

    #[test]
    #[ignore = "requires local audio fixtures"]
    fn release_keeps_the_whole_last_sentence() {
        replay(|_| {});
    }

    #[test]
    #[ignore = "needs an interactive Windows desktop and briefly takes focus"]
    fn released_text_in_windows_edit() {
        replay(|text| {
            let mut report = Report {
                lines: String::new(),
                failed: 0,
            };
            let focused = typing(&mut report, text, text);
            println!("{}", report.lines);
            assert!(focused && report.failed == 0);
        });
    }
}

fn quoted(text: &str) -> String {
    format!("{text:?}")
}

fn microphone(options: &Options, report: &mut Report) {
    audio::init_com();
    let mut microphone = match audio::Microphone::open() {
        Ok(microphone) => microphone,
        Err(error) => {
            report.check(false, &error.report());
            return;
        }
    };
    let mut pcm = Vec::new();
    let started = Instant::now();
    while started.elapsed() < Duration::from_millis(1200) {
        let _ = microphone.read(&mut pcm);
        std::thread::sleep(Duration::from_millis(30));
    }
    drop(microphone);
    let peak = pcm
        .iter()
        .fold(0.0f32, |peak, sample| peak.max(sample.abs()));
    report.check(
        pcm.len() > 8_000,
        &format!(
            "microphone: {} samples in 1.2 s (16 kHz mono gives 19200)",
            pcm.len()
        ),
    );
    if peak == 0.0 {
        report.skip("microphone level: pure silence. If nothing is ever typed when you speak, the microphone is muted, or Windows keeps it from this program");
    } else {
        report.check(
            true,
            &format!("microphone level: it hears the room (loudest sample {peak:.4})"),
        );
    }

    match tinyasr::Models::load(tinyasr::Files {
        asr: RIZEH,
        vad: SILERO_VAD,
    }) {
        Ok(mut models) => {
            models.set_threads(options.threads);
            match crate::Run::start(&models, options, "fa") {
                Ok(mut run) => {
                    run.hear(&pcm);
                    let text = run.finish();
                    report.check(true, &format!("recognizer: the model is loaded; {} s from the microphone gave {} words", pcm.len() / crate::RATE, text.split_whitespace().count()));
                }
                Err(what) => report.check(false, &format!("recognizer: {what}")),
            }
        }
        Err(what) => report.check(
            false,
            &format!("recognizer: the model cannot be loaded: {what}"),
        ),
    }
}

/// The hook, with a test hotkey made of two unassigned keys: nothing else reacts to them. The mask is on, as it
/// is with alt+win: that key must be sent without harm (its first version ended the whole program).
fn keyboard_hook(report: &mut Report) {
    let mut hotkey = input::Hotkey::parse("vkE9+vkEA").expect("a valid hotkey");
    hotkey.mask = true;
    let (tx, rx) = channel();
    let hook = match input::Hook::start(hotkey, true, tx) {
        Ok(hook) => hook,
        Err(what) => {
            report.check(false, &format!("keyboard hook: {what}"));
            return;
        }
    };
    std::thread::sleep(Duration::from_millis(300));
    input::send(&[input::raw_key(0xE9, false), input::raw_key(0xEA, false)]); // the test hotkey, held ...
    std::thread::sleep(Duration::from_millis(300)); // the mask key is sent right after the hotkey is pressed
    let started = matches!(
        rx.recv_timeout(Duration::from_secs(3)),
        Ok(input::Signal::Start)
    );
    input::send(&[input::raw_key(0xEA, true), input::raw_key(0xE9, true)]); // ... and released
    let stopped = matches!(
        rx.recv_timeout(Duration::from_secs(3)),
        Ok(input::Signal::Stop)
    );
    report.check(started && stopped, "keyboard hook: the test hotkey was seen pressed and released, the mask key sent without harm");
    hook.stop();
}
