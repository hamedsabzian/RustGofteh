//! RustGofteh for Windows, in one file: hold Alt+Win (or another pair of keys), speak, release:
//! the text is typed into the focused window. While the key is held, the words recognized so far are shown in a
//! box on the screen. The recognizer, the bilingual model, the microphone and the tray icon are all inside this
//! program: nothing is installed, and no audio leaves the computer.
#![cfg(windows)]
#![windows_subsystem = "windows"]

mod panel;
mod settings;
use settings::tr;
mod audio;
mod input;
mod overlay;
mod selftest;
mod tray;
mod win;

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::Threading::{GetCurrentThreadId, WaitForSingleObject, INFINITE};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, PostThreadMessageW, MSG, WM_APP, WM_QUIT, WM_TIMER,
};

/// The models, inside the exe.
static RIZEH: &[u8] = include_bytes!("../../models/shenava-rizeh-v1.6.tzf");
static SILERO_VAD: &[u8] = include_bytes!("../../models/silero_vad.onnx");

const RATE: usize = 16_000;
/// After the hotkey is released the microphone stays on this long (buffered audio is still coming).
const GRACE: Duration = Duration::from_millis(150);
/// A shorter hold is not speech.
const MIN_SAMPLES: usize = RATE * 3 / 10;
/// Longer transcripts are not typed.
const MAX_CHARS: usize = 20_000;
/// A recording whose loudest sample is below this is silence: a muted microphone, or one Windows keeps from this program.
const SILENCE: f32 = 0.005;
/// A shorter recording that gives no text is not worth a notification (a key held by accident).
const NOTICE_AFTER: usize = RATE;
/// Posted to the main thread: the live text window has commands waiting.
const WM_COMMANDS: u32 = WM_APP + 2;

const USAGE: &str = "\
RustGofteh: hold the hotkey, speak, release; the text goes into the focused window.

  (no option)          open RustGofteh: hold alt+win and speak (the words show on the screen meanwhile)
  --background         start in the tray\n  --hotkey alt+win     keys to hold while speaking: any combination of alt, ctrl, shift, win
  --context \"...\"     raw text whose words should be recognized better (names, terms)
  --paste              put the text in with Ctrl+V instead of typing it (the clipboard is put back)
  --quiet              no beeps
  --beam 1             faster, with less punctuation (default: 4)
  --stop               stop the running copy
  --dry-run            recognize and log the text, never type it
  --selftest           check the keyboard, the typing, the microphone, the recognizer and the live text, then exit";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Type,
    Paste,
}

#[derive(Clone)]
struct Options {
    hotkey: input::Hotkey,
    mode: Mode,
    context: Option<String>,
    quiet: bool,
    beam: usize,
    threads: usize,
    selftest: bool,
    stop: bool,
    background: bool,
    /// Recognizes and logs the text, never types it (to see what the app hears).
    dry_run: bool,
    /// Counts input that other programs inject as real key presses (the self-test needs it).
    count_injected: bool,
    /// Fails on purpose, to try the crash reporter: "panic" or "fault".
    crash_test: Option<String>,
    /// Shows the live text window with a sample for a few seconds, to see what it looks like.
    overlay_test: bool,
}

impl Options {
    fn parse(args: &[String]) -> Result<Options, String> {
        let mut options = Options {
            hotkey: input::Hotkey::parse(input::SHORTCUTS[0])?,
            mode: Mode::Type,
            context: None,
            quiet: false,
            beam: 4,
            threads: 4,
            selftest: false,
            stop: false,
            background: false,
            dry_run: false,
            count_injected: false,
            crash_test: None,
            overlay_test: false,
        };
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            let mut value = || {
                args.next()
                    .cloned()
                    .ok_or_else(|| format!("{arg} needs a value"))
            };
            match arg.as_str() {
                "--hotkey" => options.hotkey = input::Hotkey::parse(&value()?)?,
                "--context" => options.context = Some(value()?),
                "--beam" => {
                    options.beam = value()?
                        .parse()
                        .map_err(|_| "--beam needs a number".to_string())?
                }
                "--threads" => {
                    options.threads = value()?
                        .parse()
                        .map_err(|_| "--threads needs a number".to_string())?
                }
                "--paste" => options.mode = Mode::Paste,
                "--quiet" => options.quiet = true,
                "--background" => options.background = true,
                "--stop" => options.stop = true,
                "--selftest" => options.selftest = true,
                "--dry-run" => options.dry_run = true,
                "--count-injected" => options.count_injected = true,
                "--crash-test" => options.crash_test = Some(value()?),
                "--overlay-test" => options.overlay_test = true,
                other => return Err(format!("unknown option {other:?}")),
            }
        }
        if options.beam == 0 {
            return Err("--beam must be at least 1".to_string());
        }
        Ok(options)
    }
}

/// What the threads share.
struct App {
    toggles: Arc<tray::Toggles>,
    recent: Mutex<VecDeque<String>>,
    /// The tray window, 0 until it exists.
    tray_hwnd: AtomicIsize,
    /// The main thread, the one that owns the live text window.
    main_thread: AtomicU32,
    /// The last error that was shown in a message box.
    shown: Mutex<Option<String>>,
    /// What the live text window is to do, in order.
    commands: Mutex<VecDeque<overlay::Command>>,
}

impl App {
    fn new(options: &Options) -> App {
        App {
            recent: Mutex::default(),
            toggles: Arc::new(tray::Toggles {
                beeps: AtomicBool::new(!options.quiet),
                paste: AtomicBool::new(options.mode == Mode::Paste),
                live: AtomicBool::new(true),
            }),
            tray_hwnd: AtomicIsize::new(0),
            main_thread: AtomicU32::new(0),
            shown: Mutex::new(None),
            commands: Mutex::new(VecDeque::new()),
        }
    }

    fn cue(&self, name: &str) {
        if self.toggles.beeps.load(Ordering::Relaxed) {
            win::cue(name);
        }
    }

    /// Whether the words are shown while the hotkey is held (a setting of the menu).
    fn live_text(&self) -> bool {
        self.toggles.live.load(Ordering::Relaxed)
    }

    fn listening(&self, on: bool) {
        let hwnd = self.tray_hwnd.load(Ordering::Relaxed);
        if hwnd != 0 {
            tray::set_listening(hwnd as HWND, on);
        }
    }

    /// A notification by the clock; any thread may call it.
    fn notify(&self, title: &str, text: &str) {
        let hwnd = self.tray_hwnd.load(Ordering::Relaxed);
        if hwnd != 0 {
            tray::notify(hwnd as HWND, title, text);
        }
    }

    /// Tells the live text window something; any thread may call it. The main thread carries it out.
    fn overlay(&self, command: overlay::Command) {
        let wake = self.commands.lock().map(|mut commands| {
            let wake = commands.is_empty();
            commands.push_back(command);
            wake
        });
        if let Ok(true) = wake {
            // SAFETY: plain call; the message wakes the main thread, which takes the commands.
            unsafe {
                PostThreadMessageW(self.main_thread.load(Ordering::Relaxed), WM_COMMANDS, 0, 0)
            };
        }
    }

    /// All the commands for the live text window, in the order they came (for the main thread).
    fn commands(&self) -> Vec<overlay::Command> {
        self.commands
            .lock()
            .map(|mut commands| commands.drain(..).collect())
            .unwrap_or_default()
    }

    /// An error that leaves the program useless until something is changed elsewhere: a message box, the same
    /// one only once. It is shown by a thread of its own, so that the thread that found it goes on.
    fn report_once(&self, text: String) {
        let again = match self.shown.lock() {
            Ok(mut shown) => {
                let again = shown.as_deref() == Some(text.as_str());
                *shown = Some(text.clone());
                again
            }
            // the lock cannot be taken (a thread failed while holding it): rather once too many than never
            Err(_) => false,
        };
        if !again {
            std::thread::spawn(move || win::alert(&text));
        }
    }
}

/// What the microphone thread tells the recognizer about one hold of the hotkey.
enum Live {
    /// The hotkey was pressed and the microphone is open.
    Begin,
    /// The audio that arrived since the last message.
    Audio(Vec<f32>),
    /// The microphone is closed.
    End {
        cancelled: bool,
        samples: usize,
        peak: f32,
    },
}

/// The microphone, opened while the hotkey is held and closed when it is released. The `live` sender is owned
/// here: when this thread ends, the recognizer learns that there is nothing more to wait for.
fn listen(app: Arc<App>, rx: Receiver<input::Signal>, live: Sender<Live>) {
    audio::init_com();
    let (mut want, mut cancelled) = (false, false);
    // the recording so far: its length and its loudest sample
    let (mut samples, mut peak) = (0, 0.0f32);
    let mut microphone: Option<audio::Microphone> = None;
    let mut piece = Vec::<f32>::new();
    loop {
        let wait = if microphone.is_some() {
            Duration::from_millis(20)
        } else {
            Duration::from_millis(500)
        };
        let closed = match rx.recv_timeout(wait) {
            Ok(input::Signal::Start) => {
                (want, cancelled, samples, peak) = (true, false, 0, 0.0);
                if app.live_text() {
                    app.overlay(overlay::Command::Show);
                }
                match audio::Microphone::open() {
                    Ok(open) => {
                        microphone = Some(open);
                        app.listening(true);
                        app.cue("start");
                        let _ = live.send(Live::Begin);
                    }
                    Err(error) => {
                        win::log(&format!("microphone: {error}"));
                        app.cue("error");
                        app.overlay(overlay::Command::Hide);
                        app.report_once(error.report());
                        let _ = live.send(Live::End {
                            cancelled: true,
                            samples,
                            peak,
                        });
                    }
                }
                false
            }
            Ok(input::Signal::Stop) => {
                want = false;
                false
            }
            Ok(input::Signal::Cancel) => {
                cancelled = true;
                false
            }
            Err(RecvTimeoutError::Timeout) => false,
            Err(RecvTimeoutError::Disconnected) => true,
        };
        let Some(open) = microphone.as_mut() else {
            if closed {
                return;
            }
            continue;
        };
        if let Err(error) = heard(open, &mut piece, &mut samples, &mut peak) {
            win::log(&format!("microphone: {error}"));
            app.cue("error");
            app.overlay(overlay::Command::Hide);
            app.report_once(error.report());
            microphone = None;
            app.listening(false);
            let _ = live.send(Live::End {
                cancelled: true,
                samples,
                peak,
            });
            continue;
        }
        if !piece.is_empty() {
            let _ = live.send(Live::Audio(std::mem::take(&mut piece)));
        }
        if !want || cancelled {
            std::thread::sleep(GRACE);
            let _ = heard(open, &mut piece, &mut samples, &mut peak);
            microphone = None;
            app.listening(false);
            if !piece.is_empty() {
                let _ = live.send(Live::Audio(std::mem::take(&mut piece)));
            }
            let _ = live.send(Live::End {
                cancelled,
                samples,
                peak,
            });
        }
        if closed {
            return;
        }
    }
}

/// The audio that arrived since the last call, into `piece`. A sample that is no number becomes silence.
fn heard(
    open: &mut audio::Microphone,
    piece: &mut Vec<f32>,
    samples: &mut usize,
    peak: &mut f32,
) -> Result<(), audio::MicError> {
    piece.clear();
    open.read(piece)?;
    for sample in piece.iter_mut() {
        if sample.is_finite() {
            *peak = peak.max(sample.abs());
        } else {
            *sample = 0.0;
        }
    }
    *samples += piece.len();
    Ok(())
}

/// One hold of the hotkey: the live recognizer, and what it has said so far.
struct Run<'m> {
    session: tinyasr::Session<'m>,
    /// Only words committed by the recognizer, never the provisional preview.
    final_text: String,
    /// What the live text window shows.
    shown: String,
}

impl<'m> Run<'m> {
    fn start(
        models: &'m tinyasr::Models,
        options: &Options,
        lang: &str,
    ) -> Result<Run<'m>, String> {
        // on a small machine the live recognizer takes it easier (the words come a little later)
        let session = tinyasr::Session::new(
            models,
            lang,
            tinyasr::Options {
                beam: options.beam,
                low_cpu: win::processors() < 4,
                ..Default::default()
            },
        )?;
        let mut run = Run {
            session,
            final_text: String::new(),
            shown: String::new(),
        };
        if let Some(context) = options.context.as_deref() {
            run.session
                .set_context(&[(context, 1.0)], tinyasr::DEFAULT_CONTEXT_SCORE);
        }
        Ok(run)
    }

    /// Returns whether the live preview changed.
    fn hear(&mut self, piece: &[f32]) -> bool {
        let events = self.session.push(piece);
        self.take(events)
    }

    /// A commit can arrive well into the next sentence. Only the session knows
    /// which audio is still open, including any buffered partial frame.
    fn finish(mut self) -> String {
        let events = self.session.finish();
        self.take(events);
        one_spacing(&self.final_text)
    }

    /// Takes what the events say into the text shown; whether that text changed.
    fn take(&mut self, events: Vec<tinyasr::Event>) -> bool {
        let mut shown: Option<String> = None;
        for event in events {
            match event {
                tinyasr::Event::Commit(words) => {
                    add_words(&mut self.final_text, &words);
                    shown = Some(self.final_text.clone());
                }
                tinyasr::Event::Replace(words) => {
                    self.final_text.clear();
                    add_words(&mut self.final_text, &words);
                    shown = Some(self.final_text.clone());
                }
                tinyasr::Event::Partial { open, tail } => {
                    // the open sentence is decoded again with all the context so far, and the stream adds its newest words
                    let mut text = self.final_text.clone();
                    add_words(&mut text, &open);
                    add_words(&mut text, &tail);
                    shown = Some(text);
                }
                tinyasr::Event::Eou { .. } => {}
            }
        }
        match shown {
            Some(text) if text != self.shown => {
                self.shown = text;
                true
            }
            _ => false,
        }
    }
}

/// Puts words after a text, a space between words.
fn add_words(text: &mut String, words: &[tinyasr::Word]) {
    for (index, word) in words.iter().enumerate() {
        if (index > 0 || !text.is_empty()) && !word.join {
            text.push(' ');
        }
        text.push_str(&word.text);
    }
}

/// One space between words, none at the ends.
fn one_spacing(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Recognizes each hold of the hotkey while it lasts (the words go to the live text window) and puts the final
/// text into the focused window, until there is nothing more to wait for.
fn recognize(options: Options, app: Arc<App>, rx: Receiver<Live>) {
    let mut loaded = match tinyasr::Models::load(tinyasr::Files {
        asr: RIZEH,
        vad: SILERO_VAD,
    }) {
        Ok(models) => models,
        Err(what) => {
            win::log(&format!(
                "the model inside the program cannot be loaded: {what}"
            ));
            win::message(
                tr(
                    "مدل گفتار بارگیری نشد. برنامه را دوباره نصب کنید.",
                    "Could not load the speech model. Please reinstall RustGofteh.",
                ),
                true,
            );
            unsafe { PostThreadMessageW(app.main_thread.load(Ordering::Relaxed), WM_QUIT, 0, 0) };
            return;
        }
    };
    loaded.set_threads(options.threads);
    let models = &loaded; // the recognizer only reads it from here on
    let mut run: Option<Run> = None;
    while let Ok(message) = rx.recv() {
        // An internal error in one recording must not end this thread: the next one gets its chance.
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match message {
            Live::Begin => {
                run = match Run::start(models, &options, settings::language()) {
                    Ok(run) => Some(run),
                    Err(what) => {
                        win::log(&format!("the live recognizer cannot start: {what}"));
                        app.overlay(overlay::Command::Hide);
                        app.report_once(
                            tr(
                                "تشخیص گفتار شروع نشد.",
                                "Could not start speech recognition.",
                            )
                            .into(),
                        );
                        None
                    }
                };
            }
            Live::Audio(piece) => {
                if let Some(run) = run.as_mut() {
                    if run.hear(&piece) && app.live_text() {
                        app.overlay(overlay::Command::Text(run.shown.clone()));
                    }
                }
            }
            Live::End {
                cancelled,
                samples,
                peak,
            } => {
                if let Some(run) = run.take() {
                    put_text(run, &options, &app, cancelled, samples, peak);
                }
            }
        }));
    }
}

/// The hotkey was released: the final text, then into the focused window.
fn put_text(run: Run, options: &Options, app: &App, cancelled: bool, samples: usize, peak: f32) {
    if cancelled || samples < MIN_SAMPLES {
        app.overlay(overlay::Command::Hide);
        return;
    }
    let seconds = samples as f32 / RATE as f32;
    let started = Instant::now();
    let text = run.finish();
    let elapsed = started.elapsed().as_millis();
    app.overlay(overlay::Command::Hide);
    if options.dry_run {
        let heard = if text.is_empty() {
            "(nothing recognized)".to_string()
        } else {
            text
        };
        win::log(&format!(
            "dry run, {seconds:.1} s of audio in {elapsed} ms, peak {peak:.3}: {heard}"
        ));
        return;
    }
    if text.is_empty() {
        let heard = peak >= SILENCE;
        win::log(&format!(
            "{}: {seconds:.1} s of audio, peak {peak:.4}",
            if heard {
                "nothing recognized"
            } else {
                "nothing heard (silence)"
            },
        ));
        if samples >= NOTICE_AFTER {
            // Without this the program would look dead: the key was held, and nothing came of it.
            app.notify(
                tr("متنی دریافت نشد","No text recognized"),
                if heard {tr("کمی نزدیک‌تر به میکروفون و واضح‌تر صحبت کنید.","Try speaking clearly, closer to the microphone.")}
                else{tr("صدایی دریافت نشد. میکروفون و مجوز دسترسی به آن را در تنظیمات ویندوز بررسی کنید.","Check your microphone and its permissions in Windows Settings.")},
            );
        }
        return;
    }
    let text = text.chars().take(MAX_CHARS).collect::<String>();
    if let Ok(mut recent) = app.recent.lock() {
        recent.push_back(text.clone());
        unsafe { PostThreadMessageW(app.main_thread.load(Ordering::Relaxed), panel::RECENT, 0, 0) };
    }
    if panel::is_foreground() {
        app.cue("done");
        return;
    }
    let held = input::held_keys();
    let pasted = app.toggles.paste.load(Ordering::Relaxed) && input::paste(&text, &held);
    let typed = !pasted && input::type_text(&text, &held) > 0;
    if !pasted && !typed {
        let why = tr(
            "این پنجره متن را نپذیرفت. متن را از تاریخچه کپی کنید.",
            "This window did not accept input. Copy your text from History.",
        );
        win::log(why);
        app.cue("error");
        app.report_once(why.to_string());
        return;
    }
    win::log(&format!(
        "{} characters put into the focused window ({seconds:.1} s of audio, ready {elapsed} ms after the key{})",
        text.chars().count(),
        if pasted { ", pasted" } else { "" }
    ));
    app.cue("done");
}

fn main() {
    // First, so that nothing after it fails without a trace.
    win::report_crashes();
    win::log(&format!(
        "starting: {}; {}",
        win::system(),
        win::exe_path().display()
    ));
    // before the first window: the live text must be sharp on a scaled display
    win::see_pixels();
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "-h" || arg == "--help") {
        win::message(USAGE, false);
        return;
    }
    let mut options = match Options::parse(&args) {
        Ok(options) => options,
        Err(what) => {
            win::message(&format!("{what}\n\n{USAGE}"), true);
            return;
        }
    };
    if options.crash_test.as_deref() == Some("fault") {
        // SAFETY: on purpose: a read from address 0, which Windows stops with a fault.
        std::hint::black_box(unsafe { std::ptr::read_volatile(std::ptr::null::<u8>()) });
        return;
    }
    if options.crash_test.as_deref() == Some("panic") {
        panic!("a panic on purpose (--crash-test)");
    }
    if options.crash_test.is_some() {
        win::message("--crash-test takes panic or fault", true);
        return;
    }
    if options.overlay_test {
        std::process::exit(overlay::test());
    }
    if options.selftest {
        std::process::exit(selftest::run(&options));
    }
    if options.stop {
        match win::Instance::stop("") {
            win::Stop::Stopped => win::log("stopped by --stop"),
            win::Stop::NotRunning => (),
            win::Stop::StillRunning => {
                win::message("It has not stopped yet; try again in a moment.", false)
            }
        }
        return;
    }
    let Some(instance) = win::Instance::acquire("") else {
        panel::reopen();
        return;
    };

    let app = Arc::new(App::new(&options));
    let (persist, shortcut) = settings::load(&app.toggles);
    if !args.iter().any(|arg| arg == "--hotkey") {
        options.hotkey =
            input::Hotkey::parse(input::SHORTCUTS[shortcut]).expect("validated shortcut");
    }
    if options.quiet {
        app.toggles.beeps.store(false, Ordering::Relaxed);
    }
    if options.mode == Mode::Paste {
        app.toggles.paste.store(true, Ordering::Relaxed);
    }
    let background = options.background || options.dry_run;
    app.main_thread
        .store(unsafe { GetCurrentThreadId() }, Ordering::Relaxed);
    let hotkey_text = options.hotkey.text.clone();
    let (signal_tx, signal_rx) = channel();
    let hook = match input::Hook::start(
        options.hotkey.clone(),
        options.count_injected,
        signal_tx.clone(),
    ) {
        Ok(hook) => hook,
        Err(what) => {
            win::message(&what, true);
            return;
        }
    };
    let (live_tx, live_rx) = channel();
    let listener_app = Arc::clone(&app);
    let listener = std::thread::spawn(move || listen(listener_app, signal_rx, live_tx));
    let worker_app = Arc::clone(&app);
    let worker = std::thread::spawn(move || recognize(options, worker_app, live_rx));
    // `--stop` from another copy: this one ends (the handle travels as a number: a raw pointer cannot cross threads)
    let (stop_event, main_thread) = (instance.stop_event() as isize, unsafe {
        GetCurrentThreadId()
    });
    std::thread::spawn(move || unsafe {
        WaitForSingleObject(stop_event as HWND, INFINITE);
        PostThreadMessageW(main_thread, WM_QUIT, 0, 0);
    });

    // The tray icon and its messages, until "خروج" is chosen; and the live text window, which this thread draws.
    let tray = match tray::Tray::create() {
        Ok(tray) => Some(tray),
        Err(what) => {
            win::log(&format!("tray icon: {what} (stop the app with --stop)"));
            None
        }
    };
    if let Some(tray) = tray.as_ref() {
        app.tray_hwnd.store(tray.hwnd as isize, Ordering::Relaxed);
    }
    let panel = panel::Panel::create(
        app.toggles.clone(),
        hotkey_text.clone(),
        shortcut,
        hook.updates.clone(),
        persist,
        tray.is_some(),
    );
    if let Some(ui) = &panel {
        if !background || tray.is_none() {
            ui.show(0);
        }
    } else if tray.is_none() {
        win::alert(tr("برنامه باز نشد.", "RustGofteh could not open."));
        unsafe { windows_sys::Win32::UI::WindowsAndMessaging::PostQuitMessage(1) };
    }
    let mut overlay = match overlay::Overlay::create() {
        Ok(overlay) => Some(overlay),
        Err(what) => {
            win::log(&format!("live text window: {what}"));
            None
        }
    };
    win::log(&format!("ready: hold {hotkey_text} and speak"));

    let mut message: MSG = unsafe { std::mem::zeroed() };
    while unsafe { GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) } > 0 {
        let for_overlay = overlay
            .as_ref()
            .is_some_and(|live| live.hwnd() == message.hwnd);
        if message.message == panel::RECENT && message.hwnd.is_null() {
            let entries = app
                .recent
                .lock()
                .map(|mut q| std::mem::take(&mut *q))
                .unwrap_or_default();
            if let Some(ui) = &panel {
                for text in entries {
                    ui.add(text)
                }
            }
        } else if for_overlay && message.message == WM_TIMER {
            if let Some(live) = overlay.as_mut() {
                live.tick();
            }
        } else if message.message == WM_COMMANDS && message.hwnd.is_null() {
            for command in app.commands() {
                if let Some(live) = overlay.as_mut() {
                    match command {
                        overlay::Command::Show => live.show(),
                        overlay::Command::Text(text) => live.set_text(&text),
                        overlay::Command::Hide => live.hide(),
                    }
                }
            }
        } else {
            if panel.as_ref().is_some_and(|ui| ui.handle(&message)) {
                continue;
            }
            unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::TranslateMessage(&message);
                DispatchMessageW(&message)
            };
        }
    }
    win::log("stopped");
    if let Some(tray) = tray {
        tray.remove();
    }
    if let Some(live) = overlay {
        live.destroy();
    }
    hook.stop();
    drop(signal_tx); // the last signal sender goes: the listener ends, and with it the worker
    let _ = listener.join();
    let _ = worker.join();
    instance.release();
}
