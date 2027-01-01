//! Main window. Child buttons remain native keyboard and accessibility targets.
//! Model results reach this thread via a queue, never as pointers in window messages.
use crate::{
    input, model,
    settings::{self, tr, History, EN, SPEECH_EN},
    tray::Toggles,
    update,
    win::{self, wide},
};
use std::{
    cell::{Cell, RefCell},
    ptr::{null, null_mut},
    rc::Rc,
    sync::{
        atomic::{AtomicIsize, Ordering::Relaxed},
        Arc,
    },
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Controls::{Dialogs::*, DRAWITEMSTRUCT, ODS_DISABLED, ODS_FOCUS, ODS_SELECTED},
        Input::KeyboardAndMouse::{EnableWindow, SetFocus},
        Shell::ShellExecuteW,
        WindowsAndMessaging::*,
    },
};

const CLASS: &str = "RustGofteh.Desktop";
pub const RECENT: u32 = WM_APP + 30;
const OPEN: u32 = RECENT + 1;
const ACTION: u32 = RECENT + 2;
const WIDTH: i32 = 580;
const HEIGHT: i32 = 490;
const INK: u32 = 0x412419;
const MUTED: u32 = 0x805e51;
const ACCENT: u32 = 0xd44730;
const PALE: u32 = 0xfff3ed;
const WHITE: u32 = 0xffffff;
const SOFT: u32 = 0xf9f6f3;
const GREEN: u32 = 0x647b06;
const LIST: i32 = 30;
const PREVIEW: i32 = 31;
const SHORTCUT: i32 = 32;
const RESET: i32 = 33;
const MODEL_TAB: i32 = 34;
const BROWSE: i32 = 35;
const RESTORE: i32 = 36;
const UPDATE: i32 = 39;
const AUTO_UPDATE: i32 = 40;
const CHECK_TIMER: usize = 900;
const UPDATE_READY: u32 = RECENT + 4;
enum UpdateResult {
    Checked(bool, std::io::Result<Option<String>>),
    Downloaded(std::io::Result<std::path::PathBuf>),
}
const MODEL_READY: u32 = RECENT + 3;
const TABS: [i32; 4] = [11, 12, 13, MODEL_TAB];
type ModelResult = Result<model::Model, model::Error>;

unsafe fn choose_model(owner: HWND) -> Option<std::path::PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    let filter = wide("tinyasr (*.tzf, *.tzf.gz)\0*.tzf;*.tzf.gz\0");
    let title = wide(tr("انتخاب مدل گفتار", "Choose a speech model"));
    let mut file = vec![0u16; 32768];
    let mut dialog = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: filter.as_ptr(),
        lpstrTitle: title.as_ptr(),
        lpstrFile: file.as_mut_ptr(),
        nMaxFile: file.len() as u32,
        Flags: OFN_EXPLORER
            | OFN_FILEMUSTEXIST
            | OFN_PATHMUSTEXIST
            | OFN_NOCHANGEDIR
            | OFN_HIDEREADONLY
            | OFN_DONTADDTORECENT,
        ..std::mem::zeroed()
    };
    if GetOpenFileNameW(&mut dialog) == 0 {
        return None;
    }
    let end = file.iter().position(|c| *c == 0)?;
    Some(std::ffi::OsString::from_wide(&file[..end]).into())
}
static HANDLE: AtomicIsize = AtomicIsize::new(0);
thread_local! {static PANEL:RefCell<Option<Rc<Panel>>>=const{RefCell::new(None)};}

pub fn is_foreground() -> bool {
    let h = HANDLE.load(Relaxed);
    h != 0 && unsafe { GetForegroundWindow() as isize == h }
}
pub fn reopen() {
    unsafe {
        let h = FindWindowW(wide(CLASS).as_ptr(), null());
        if !h.is_null() {
            ShowWindowAsync(h, SW_RESTORE);
            SetForegroundWindow(h);
            PostMessageW(h, OPEN, 0, 0);
        }
    }
}
pub fn open(tab: usize) {
    let h = HANDLE.load(Relaxed) as HWND;
    if !h.is_null() {
        unsafe {
            PostMessageW(h, OPEN, tab, 0);
        }
    }
}
fn storage_error() {
    win::message(
        tr(
            "خواندن یا ذخیرهٔ اطلاعات محلی ممکن نشد. فضای دیسک و دسترسی حساب را بررسی کنید.",
            "Couldn't read or save local data. Check disk space and account permissions.",
        ),
        true,
    )
}
pub struct Panel {
    hwnd: HWND,
    scale: Cell<f32>,
    page: Cell<usize>,
    controls: RefCell<Vec<HWND>>,
    font: Cell<HFONT>,
    icons: Cell<[HICON; 3]>,
    models: Arc<model::Store>,
    pending: RefCell<Option<std::sync::mpsc::Receiver<ModelResult>>>,
    toggles: Arc<Toggles>,
    history: RefCell<History>,
    hotkey: RefCell<String>,
    saved_shortcut: Cell<usize>,
    updates: std::sync::mpsc::Sender<input::Hotkey>,
    tray: HWND,
    updater: RefCell<Option<std::sync::mpsc::Receiver<UpdateResult>>>,
    offer: RefCell<Option<String>>,
}
impl Panel {
    pub fn create(
        toggles: Arc<Toggles>,
        keys: String,
        saved_shortcut: usize,
        updates: std::sync::mpsc::Sender<input::Hotkey>,
        models: Arc<model::Store>,
        persist: bool,
        tray: HWND,
    ) -> Option<Rc<Self>> {
        let history = if persist {
            History::read().unwrap_or_else(|_| {
                storage_error();
                History::default()
            })
        } else {
            History::default()
        };
        let scale = win::system_dpi() as f32 / 96.;
        unsafe {
            let class = wide(CLASS);
            let instance = GetModuleHandleW(null());
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(proc),
                hInstance: instance,
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                hIcon: LoadIconW(instance, 1 as _),
                lpszClassName: class.as_ptr(),
                ..std::mem::zeroed()
            };
            if RegisterClassExW(&wc) == 0 {
                return None;
            }
            let style = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
            let mut work: RECT = std::mem::zeroed();
            SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut work as *mut RECT).cast(), 0);
            let scale = scale
                .min((work.bottom - work.top - 55) as f32 / HEIGHT as f32)
                .min((work.right - work.left - 24) as f32 / WIDTH as f32)
                .max(0.7);
            let mut r = RECT {
                left: 0,
                top: 0,
                right: (WIDTH as f32 * scale).round() as i32,
                bottom: (HEIGHT as f32 * scale).round() as i32,
            };
            AdjustWindowRect(&mut r, style, 0);
            let (w, h) = (r.right - r.left, r.bottom - r.top);
            let hwnd = CreateWindowExW(
                0,
                class.as_ptr(),
                wide("RustGofteh").as_ptr(),
                style,
                (work.right + work.left - w) / 2,
                (work.bottom + work.top - h) / 2,
                w,
                h,
                null_mut(),
                null_mut(),
                instance,
                null(),
            );
            if hwnd.is_null() {
                return None;
            }
            let ui = Rc::new(Panel {
                hwnd,
                page: Cell::new(0),
                scale: Cell::new(scale),
                controls: RefCell::default(),
                font: Cell::new(null_mut()),
                icons: Cell::new([null_mut(); 3]),
                models,
                pending: RefCell::new(None),
                toggles,
                history: RefCell::new(history),
                hotkey: RefCell::new(keys),
                saved_shortcut: Cell::new(saved_shortcut),
                updates,
                tray,
                updater: RefCell::default(),
                offer: RefCell::default(),
            });
            ui.refresh_icons();
            PANEL.with(|p| *p.borrow_mut() = Some(ui.clone()));
            HANDLE.store(hwnd as isize, Relaxed);
            SetTimer(hwnd, CHECK_TIMER, 8000, None);
            Some(ui)
        }
    }
    unsafe fn update_button(&self) {
        let pending = self.updater.borrow().is_some();
        let offer = self.offer.borrow();
        let caption = match (pending, offer.as_ref()) {
            (true, Some(_)) => {
                tr("در حال دریافت و بررسی…", "Downloading and verifying…").to_owned()
            }
            (true, None) => tr("در حال بررسی…", "Checking…").to_owned(),
            (false, Some(tag)) => format!("{}  {tag}", tr("دریافت نسخهٔ جدید", "Download update")),
            (false, None) => tr("بررسی به‌روزرسانی", "Check for updates").to_owned(),
        };
        drop(offer);
        SetDlgItemTextW(self.hwnd, UPDATE, wide(&caption).as_ptr());
        let button = GetDlgItem(self.hwnd, UPDATE);
        if button.is_null() {
            return;
        }
        EnableWindow(button, (!pending) as i32);
        InvalidateRect(button, null(), 1);
    }
    unsafe fn start_update(&self, automatic: bool) {
        if self.updater.borrow().is_some() {
            return;
        }
        let tag = self.offer.borrow().clone();
        if automatic && (tag.is_some() || !settings::AUTO_UPDATE.load(Relaxed)) {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.updater.replace(Some(rx));
        self.update_button();
        let hwnd = self.hwnd as isize;
        std::thread::spawn(move || {
            let result = match tag {
                Some(tag) => UpdateResult::Downloaded(update::download(&tag)),
                None => UpdateResult::Checked(automatic, update::check(automatic)),
            };
            if tx.send(result).is_ok() {
                PostMessageW(hwnd as HWND, UPDATE_READY, 0, 0);
            }
        });
    }
    unsafe fn update_ready(&self) {
        let result = self
            .updater
            .borrow()
            .as_ref()
            .and_then(|rx| rx.try_recv().ok());
        let Some(result) = result else { return };
        self.updater.take();
        let title = wide("RustGofteh");
        let message =
            |s: &str, style| MessageBoxW(self.hwnd, wide(s).as_ptr(), title.as_ptr(), style);
        match result {
            UpdateResult::Checked(true, _) if !settings::AUTO_UPDATE.load(Relaxed) => (),
            UpdateResult::Checked(auto, Ok(Some(tag))) => {
                self.offer.replace(Some(tag.clone()));
                self.update_button();
                let body = format!(
                    "{} {tag}\n{}",
                    tr("نسخهٔ جدید راست‌گفته", "New RustGofteh release"),
                    tr(
                        "برای به‌روزرسانی، دکمهٔ دریافت نسخهٔ جدید را بزنید.",
                        "Select Download update in RustGofteh."
                    )
                );
                if auto && !self.tray.is_null() {
                    crate::tray::notify(self.tray, "RustGofteh", &body);
                } else if message(
                    &format!(
                        "{} {tag}\n{}",
                        tr("نسخهٔ جدید", "New release"),
                        tr(
                            "فایل نصب از گیت‌هاب دریافت شود؟",
                            "Download the installer from GitHub?"
                        )
                    ),
                    MB_YESNO | MB_ICONQUESTION,
                ) == IDYES
                {
                    self.start_update(false);
                }
            }
            UpdateResult::Checked(true, _) => (),
            UpdateResult::Checked(false, Ok(None)) => {
                message(
                    tr("راست‌گفته به‌روز است.", "RustGofteh is up to date."),
                    MB_OK | MB_ICONINFORMATION,
                );
            }
            UpdateResult::Checked(false, Err(_)) | UpdateResult::Downloaded(Err(_)) => {
                self.offer.take();
                if message(
                    tr(
                        "بررسی یا دریافت امن به‌روزرسانی ممکن نشد. صفحهٔ انتشار در گیت‌هاب باز شود؟",
                        "Could not check or verify the update. Open GitHub Releases?",
                    ),
                    MB_YESNO | MB_ICONWARNING,
                ) == IDYES
                {
                    ShellExecuteW(
                        self.hwnd,
                        wide("open").as_ptr(),
                        wide("https://github.com/hamedsabzian/RustGofteh/releases/latest").as_ptr(),
                        null(),
                        null(),
                        SW_SHOWNORMAL,
                    );
                }
            }
            UpdateResult::Downloaded(Ok(path)) => {
                use std::os::windows::ffi::OsStrExt;
                let path: Vec<_> = path.as_os_str().encode_wide().chain(Some(0)).collect();
                let confirmation = tr("فایل بررسی شد. راست‌گفته بسته و نصب‌کننده اجرا شود؟ تاریخچهٔ ذخیره‌نشده پاک می‌شود.",
                    "Download verified. Quit RustGofteh and open the installer? Unsaved history will be cleared.");
                if message(confirmation, MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2) == IDYES {
                    if ShellExecuteW(
                        self.hwnd,
                        wide("open").as_ptr(),
                        path.as_ptr(),
                        null(),
                        null(),
                        SW_SHOWNORMAL,
                    ) as isize
                        > 32
                    {
                        PostQuitMessage(0);
                    } else {
                        message(
                            tr("نصب‌کننده باز نشد.", "Could not open the installer."),
                            MB_OK | MB_ICONWARNING,
                        );
                    }
                }
            }
        }
        self.update_button();
    }
    unsafe fn refresh_icons(&self) {
        let icons = [16, 32, 48].map(|size| crate::tray::app_icon(self.px(size)));
        SendMessageW(self.hwnd, WM_SETICON, ICON_SMALL as _, icons[0] as _);
        SendMessageW(self.hwnd, WM_SETICON, ICON_BIG as _, icons[1] as _);
        for old in self.icons.replace(icons) {
            if !old.is_null() {
                DestroyIcon(old);
            }
        }
    }

    unsafe fn load_model(&self, path: Option<std::path::PathBuf>) {
        if self.pending.borrow().is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let threads = self.models.threads;
        let hwnd = self.hwnd as isize;
        self.pending.replace(Some(rx));
        self.layout();
        std::thread::spawn(move || {
            let result = std::panic::catch_unwind(|| model::Model::load(path, threads))
                .unwrap_or(Err(model::Error::Format));
            if tx.send(result).is_ok() {
                PostMessageW(hwnd as HWND, MODEL_READY, 0, 0);
            }
        });
    }
    unsafe fn model_ready(&self) {
        let result = self
            .pending
            .borrow()
            .as_ref()
            .and_then(|rx| rx.try_recv().ok());
        let Some(result) = result else { return };
        self.pending.take();
        let status = result.and_then(|model| self.models.activate(model));
        self.layout();
        if let Err(error) = status {
            win::message(
                &format!(
                    "{}\n\n{}",
                    error.message(),
                    tr("مدل فعلی تغییر نکرد.", "The current model is unchanged.")
                ),
                true,
            );
        }
    }
    pub fn show(&self, tab: usize) {
        self.page.set(tab.min(3));
        unsafe {
            self.layout();
            ShowWindow(self.hwnd, SW_RESTORE);
            SetForegroundWindow(self.hwnd);
        }
    }
    pub fn handle(&self, msg: &MSG) -> bool {
        unsafe {
            (msg.hwnd == self.hwnd || IsChild(self.hwnd, msg.hwnd) != 0)
                && IsDialogMessageW(self.hwnd, msg) != 0
        }
    }
    pub fn add(&self, text: String) {
        let mut h = self.history.borrow_mut();
        h.add(text);
        let failed = h.persistent && h.flush().is_err();
        drop(h);
        if failed {
            storage_error()
        }
        if self.page.get() == 1 || is_foreground() {
            self.page.set(1);
            unsafe {
                self.layout();
            }
        }
    }
    fn px(&self, x: i32) -> i32 {
        (x as f32 * self.scale.get()).round() as i32
    }
    fn x(&self, x: i32, w: i32) -> i32 {
        self.px(if EN.load(Relaxed) { x } else { WIDTH - w - x })
    }
    unsafe fn make_font(&self, size: i32, bold: bool) -> HFONT {
        CreateFontW(
            -self.px(size),
            0,
            0,
            0,
            if bold { 650 } else { 400 },
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            0,
            0,
            CLEARTYPE_QUALITY as u32,
            0,
            wide("Segoe UI").as_ptr(),
        )
    }
    unsafe fn control(&self, id: i32, kind: &str, caption: &str, style: u32, r: [i32; 4]) -> HWND {
        let [x, y, w, h] = r;
        let child = CreateWindowExW(
            if kind != "BUTTON" && kind != "COMBOBOX" && !EN.load(Relaxed) {
                WS_EX_RTLREADING | WS_EX_RIGHT
            } else {
                0
            },
            wide(kind).as_ptr(),
            wide(caption).as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | style,
            self.x(x, w),
            self.px(y),
            self.px(w),
            self.px(h),
            self.hwnd,
            id as _,
            GetModuleHandleW(null()),
            null(),
        );
        SendMessageW(child, WM_SETFONT, self.font.get() as _, 0);
        self.controls.borrow_mut().push(child);
        child
    }
    unsafe fn button(&self, id: i32, s: &str, r: [i32; 4]) {
        self.control(id, "BUTTON", s, BS_OWNERDRAW as u32, r);
    }
    unsafe fn layout(&self) {
        for child in self.controls.take() {
            DestroyWindow(child);
        }
        let old = self.font.replace(self.make_font(16, false));
        if !old.is_null() {
            DeleteObject(old);
        }
        SetWindowTextW(self.hwnd, wide(tr("راست‌گفته", "RustGofteh")).as_ptr());
        self.button(10, tr("English", "فارسی"), [456, 19, 96, 34]);
        for (i, s) in [
            tr("دیکته", "Dictation"),
            tr("تاریخچه", "History"),
            tr("تنظیمات", "Settings"),
            tr("مدل گفتار", "Model"),
        ]
        .iter()
        .enumerate()
        {
            self.button(TABS[i], s, [28 + i as i32 * 133, 74, 125, 38]);
        }
        match self.page.get() {
            0 => {
                self.button(14, "فارسی", [342, 318, 102, 36]);
                self.button(15, "English", [450, 318, 102, 36]);
                let active = self.models.current();
                EnableWindow(GetDlgItem(self.hwnd, 14), active.fa as i32);
                EnableWindow(GetDlgItem(self.hwnd, 15), active.en as i32);
                self.button(37, tr("تغییر مدل", "Change model"), [420, 375, 132, 36]);
            }
            1 => {
                let h = self.history.borrow();
                if !h.entries.is_empty() {
                    let list = self.control(
                        LIST,
                        "LISTBOX",
                        "",
                        WS_VSCROLL | WS_BORDER | (LBS_NOTIFY | LBS_NOINTEGRALHEIGHT) as u32,
                        [28, 160, 524, 126],
                    );
                    for (time, text) in &h.entries {
                        let preview: String = text.chars().take(45).collect();
                        let row = if preview
                            .chars()
                            .any(|c| ('\u{600}'..='\u{6ff}').contains(&c))
                        {
                            format!("\u{200e}{time}    \u{200f}{preview}")
                        } else {
                            format!("\u{200e}{time}    {preview}\u{200e}")
                        };
                        SendMessageW(list, LB_ADDSTRING, 0, wide(&row).as_ptr() as isize);
                    }
                    SendMessageW(list, LB_SETCURSEL, 0, 0);
                    self.control(
                        PREVIEW,
                        "EDIT",
                        &h.entries[0].1,
                        WS_VSCROLL
                            | WS_BORDER
                            | (ES_MULTILINE | ES_AUTOVSCROLL | ES_READONLY) as u32,
                        [28, 298, 524, 78],
                    );
                    self.button(17, tr("کپی متن", "Copy text"), [28, 388, 145, 36]);
                    self.button(18, tr("پاک کردن همه", "Clear all"), [407, 388, 145, 36]);
                }
            }
            3 => {
                let busy = self.pending.borrow().is_some();
                self.button(
                    BROWSE,
                    tr("انتخاب فایل مدل", "Choose model file"),
                    [28, 264, 255, 40],
                );
                self.button(
                    RESTORE,
                    tr("بازگشت به مدل داخلی", "Restore bundled model"),
                    [295, 264, 257, 40],
                );
                EnableWindow(GetDlgItem(self.hwnd, BROWSE), (!busy) as i32);
                EnableWindow(
                    GetDlgItem(self.hwnd, RESTORE),
                    (!busy && self.models.current().path.is_some()) as i32,
                );
                self.button(16, "Shenava Rizeh  ·  Reza2kn", [28, 382, 255, 34]);
                self.button(
                    38,
                    tr("مدل‌های tinyasr", "tinyasr models"),
                    [295, 382, 257, 34],
                );
            }
            _ => {
                let combo = self.control(
                    SHORTCUT,
                    "COMBOBOX",
                    "",
                    CBS_DROPDOWNLIST as u32 | WS_VSCROLL,
                    [183, 130, 261, 350],
                );
                let current = self.hotkey.borrow();
                for spec in input::SHORTCUTS {
                    SendMessageW(
                        combo,
                        CB_ADDSTRING,
                        0,
                        wide(&input::shortcut_label(spec)).as_ptr() as isize,
                    );
                }
                let index = input::SHORTCUTS
                    .iter()
                    .position(|s| *s == current.as_str())
                    .unwrap_or_else(|| {
                        SendMessageW(
                            combo,
                            CB_ADDSTRING,
                            0,
                            wide(&input::shortcut_label(&current)).as_ptr() as isize,
                        ) as usize
                    });
                SendMessageW(combo, CB_SETCURSEL, index, 0);
                self.button(RESET, tr("پیش‌فرض", "Default"), [454, 126, 98, 34]);
                for (i, (name, active)) in [
                    (
                        tr("نمایش متن هنگام صحبت", "Show live text"),
                        self.toggles.live.load(Relaxed),
                    ),
                    (
                        tr("صدای شروع و پایان", "Play start and finish sounds"),
                        self.toggles.beeps.load(Relaxed),
                    ),
                    (
                        tr("جای‌گذاری متن با Ctrl + V", "Paste using Ctrl + V"),
                        self.toggles.paste.load(Relaxed),
                    ),
                    (
                        tr("اجرا با شروع ویندوز", "Start with Windows"),
                        win::autostart_enabled(),
                    ),
                    (
                        tr("نگهداری تاریخچه پس از خروج", "Keep history after quitting"),
                        self.history.borrow().persistent,
                    ),
                    (
                        tr(
                            "بررسی روزانهٔ نسخهٔ جدید در گیت‌هاب",
                            "Check GitHub daily for updates",
                        ),
                        settings::AUTO_UPDATE.load(Relaxed),
                    ),
                ]
                .iter()
                .enumerate()
                {
                    let state = if *active {
                        tr("روشن", "On")
                    } else {
                        tr("خاموش", "Off")
                    };
                    self.button(
                        if i == 5 { AUTO_UPDATE } else { 20 + i as i32 },
                        &format!("{name}    ·    {state}"),
                        [28, 173 + i as i32 * 43, 524, 37],
                    );
                }
            }
        }
        self.button(UPDATE, "", [294, 441, 258, 36]);
        self.update_button();
        self.button(25, tr("خروج", "Quit"), [28, 444, 78, 30]);
        InvalidateRect(self.hwnd, null(), 1);
    }
    unsafe fn selected(&self) -> Option<String> {
        let i = SendDlgItemMessageW(self.hwnd, LIST, LB_GETCURSEL, 0, 0);
        self.history
            .borrow()
            .entries
            .get(i as usize)
            .map(|e| e.1.clone())
    }
    unsafe fn act(&self, id: i32) {
        match id {
            10 => {
                EN.fetch_xor(true, Relaxed);
            }
            11..=13 => self.page.set((id - 11) as usize),
            14 | 15 => {
                let active = self.models.current();
                if (id == 14 && !active.fa) || (id == 15 && !active.en) {
                    return;
                }
                SPEECH_EN.store(id == 15, Relaxed)
            }
            MODEL_TAB | 37 => self.page.set(3),
            BROWSE => {
                if let Some(path) = choose_model(self.hwnd) {
                    self.load_model(Some(path));
                }
                return;
            }
            RESTORE => {
                self.load_model(None);
                return;
            }
            16 | 38 => {
                let url = if id == 16 {
                    "https://huggingface.co/Reza2kn/Shenava-Rizeh-v1.6"
                } else {
                    "https://github.com/dkaraush/tinyasr"
                };
                ShellExecuteW(
                    self.hwnd,
                    wide("open").as_ptr(),
                    wide(url).as_ptr(),
                    null(),
                    null(),
                    SW_SHOWNORMAL,
                );
                return;
            }
            17 => {
                if let Some(text) = self.selected() {
                    if input::copy(self.hwnd, &text) {
                        SetDlgItemTextW(self.hwnd, id, wide(tr("کپی شد", "Copied")).as_ptr());
                    } else {
                        win::message(tr("کپی انجام نشد.", "Clipboard unavailable."), true)
                    }
                }
                return;
            }
            18 => {
                if MessageBoxW(
                    self.hwnd,
                    wide(tr("همهٔ متن‌های تاریخچه پاک شوند؟", "Delete all history?")).as_ptr(),
                    wide("RustGofteh").as_ptr(),
                    MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION,
                ) != IDYES
                {
                    return;
                }
                let mut history = self.history.borrow_mut();
                history.entries.clear();
                let err = history.flush().is_err();
                drop(history);
                if err {
                    storage_error()
                }
            }
            UPDATE => {
                self.start_update(false);
                return;
            }
            AUTO_UPDATE => {
                if !settings::AUTO_UPDATE.fetch_xor(true, Relaxed) {
                    SetTimer(self.hwnd, CHECK_TIMER, 1000, None);
                }
            }
            20 => {
                self.toggles.live.fetch_xor(true, Relaxed);
            }
            21 => {
                self.toggles.beeps.fetch_xor(true, Relaxed);
            }
            22 => {
                self.toggles.paste.fetch_xor(true, Relaxed);
            }
            23 => {
                if !win::set_autostart(!win::autostart_enabled()) {
                    win::message(
                        tr(
                            "تغییر اجرای خودکار ممکن نشد.",
                            "Could not change startup settings.",
                        ),
                        true,
                    )
                }
            }
            24 => {
                let mut h = self.history.borrow_mut();
                h.persistent = !h.persistent;
                if h.flush().is_err() {
                    h.persistent = !h.persistent;
                    drop(h);
                    storage_error();
                    return;
                }
            }
            SHORTCUT | RESET => {
                let index = if id == RESET {
                    0
                } else {
                    SendDlgItemMessageW(self.hwnd, SHORTCUT, CB_GETCURSEL, 0, 0) as usize
                };
                let Some(spec) = input::SHORTCUTS.get(index) else {
                    return;
                };
                let Ok(next) = input::Hotkey::parse(spec) else {
                    return;
                };
                if self.updates.send(next).is_err() {
                    win::message(
                        tr(
                            "تغییر میان‌بر ممکن نشد. برنامه را دوباره باز کنید.",
                            "Restart the app to change shortcuts.",
                        ),
                        true,
                    );
                    self.layout();
                    return;
                }
                self.hotkey.replace(spec.to_string());
                self.saved_shortcut.set(index);
                SendDlgItemMessageW(self.hwnd, SHORTCUT, CB_SETCURSEL, index, 0);
                if settings::save(&self.toggles, self.history.borrow().persistent, index).is_err() {
                    storage_error()
                }
                return;
            }
            25 => {
                PostQuitMessage(0);
                return;
            }
            LIST => {
                if let Some(text) = self.selected() {
                    SetDlgItemTextW(self.hwnd, PREVIEW, wide(&text).as_ptr());
                    SetDlgItemTextW(self.hwnd, 17, wide(tr("کپی متن", "Copy text")).as_ptr());
                }
                return;
            }
            2 => {
                PostMessageW(self.hwnd, WM_CLOSE, 0, 0);
                return;
            }
            _ => return,
        }
        if matches!(id, 10 | 14 | 15 | 20..=24 | AUTO_UPDATE)
            && settings::save(
                &self.toggles,
                self.history.borrow().persistent,
                self.saved_shortcut.get(),
            )
            .is_err()
        {
            storage_error()
        }
        self.layout();
        SetFocus(GetDlgItem(self.hwnd, id));
    }

    unsafe fn rect(&self, r: [i32; 4]) -> RECT {
        let [x, y, w, h] = r;
        let left = self.x(x, w);
        RECT {
            left,
            top: self.px(y),
            right: left + self.px(w),
            bottom: self.px(y + h),
        }
    }
    unsafe fn text(
        &self,
        dc: HDC,
        mut r: RECT,
        s: &str,
        size: i32,
        color: u32,
        bold: bool,
        center: bool,
    ) {
        let font = self.make_font(size, bold);
        let prev = SelectObject(dc, font);
        SetTextColor(dc, color);
        SetBkMode(dc, TRANSPARENT as i32);
        let align = if center {
            DT_CENTER
        } else if EN.load(Relaxed) {
            DT_LEFT
        } else {
            DT_RIGHT
        };
        let dir = if s
            .chars()
            .find(|c| c.is_alphabetic())
            .is_some_and(|c| ('\u{600}'..='\u{6ff}').contains(&c))
        {
            DT_RTLREADING
        } else {
            0
        };
        DrawTextW(
            dc,
            wide(s).as_ptr(),
            -1,
            &mut r,
            DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS | align | dir,
        );
        SelectObject(dc, prev);
        DeleteObject(font);
    }
    unsafe fn round(&self, dc: HDC, r: RECT, color: u32) {
        let brush = CreateSolidBrush(color);
        let old = SelectObject(dc, brush);
        let pen = SelectObject(dc, GetStockObject(NULL_PEN));
        RoundRect(
            dc,
            r.left,
            r.top,
            r.right + 1,
            r.bottom + 1,
            self.px(16),
            self.px(16),
        );
        SelectObject(dc, old);
        SelectObject(dc, pen);
        DeleteObject(brush);
    }
    unsafe fn draw_button(&self, d: &DRAWITEMSTRUCT) {
        let mut buf = [0u16; 160];
        let len = GetWindowTextW(d.hwndItem, buf.as_mut_ptr(), 160);
        let label = String::from_utf16_lossy(&buf[..len as usize]);
        let id = d.CtlID;
        let main = id == TABS[self.page.get()] as u32
            || (matches!(id, 14 | 15)
                && id == 14 + (self.models.current().language() == "en") as u32)
            || (id == UPDATE as u32 && self.offer.borrow().is_some())
            || id == 17
            || id == BROWSE as u32;
        let enabled = label.ends_with("On") || label.ends_with("روشن");
        let (bg, fg) = if d.itemState & ODS_DISABLED != 0 {
            (SOFT, 0xaa988b)
        } else if d.itemState & ODS_SELECTED != 0 {
            (INK, WHITE)
        } else if main {
            (ACCENT, WHITE)
        } else if enabled {
            (0xf2faf0, GREEN)
        } else if id == 18 {
            (0xf6f3ff, 0x3635ac)
        } else {
            (SOFT, INK)
        };
        FillRect(d.hDC, &d.rcItem, GetStockObject(WHITE_BRUSH) as _);
        self.round(d.hDC, d.rcItem, bg);
        self.text(d.hDC, d.rcItem, &label, 15, fg, true, true);
        if d.itemState & ODS_FOCUS != 0 {
            let mut r = d.rcItem;
            InflateRect(&mut r, -4, -4);
            DrawFocusRect(d.hDC, &r);
        }
    }
    unsafe fn draw(&self, dc: HDC) {
        let label = |r, s: &str, size, color, bold| {
            self.text(dc, self.rect(r), s, size, color, bold, false)
        };
        let center =
            |r, s: &str, size, color, bold| self.text(dc, self.rect(r), s, size, color, bold, true);
        let mut client = std::mem::zeroed();
        GetClientRect(self.hwnd, &mut client);
        FillRect(dc, &client, GetStockObject(WHITE_BRUSH) as _);
        let icon = self.icons.get()[2];
        DrawIconEx(
            dc,
            self.x(27, 48),
            self.px(12),
            icon,
            self.px(48),
            self.px(48),
            0,
            null_mut(),
            DI_NORMAL,
        );
        label(
            [82, 8, 295, 32],
            tr("راست‌گفته", "RustGofteh"),
            22,
            INK,
            true,
        );
        label(
            [82, 38, 318, 21],
            tr("تبدیل گفتار به متن  ·  آفلاین", "Offline voice typing"),
            14,
            GREEN,
            false,
        );
        match self.page.get() {
            0 => {
                self.round(dc, self.rect([28, 134, 524, 161]), PALE);
                center(
                    [38, 148, 504, 31],
                    tr(
                        "در محل تایپ کلیک کنید و این کلیدها را نگه دارید",
                        "Click in a text field and hold these keys",
                    ),
                    18,
                    INK,
                    true,
                );
                center(
                    [38, 185, 504, 53],
                    &input::shortcut_label(&self.hotkey.borrow()),
                    32,
                    ACCENT,
                    true,
                );
                center(
                    [34, 246, 512, 32],
                    tr(
                        "صحبت کنید و کلیدها را رها کنید تا متن تایپ شود.",
                        "Speak, then release the keys to type.",
                    ),
                    16,
                    INK,
                    false,
                );
                label(
                    [28, 315, 305, 38],
                    tr("زبان گفتار", "Spoken language"),
                    17,
                    INK,
                    true,
                );
                label(
                    [28, 370, 380, 25],
                    self.models.current().name(),
                    16,
                    INK,
                    true,
                );
                label(
                    [28, 395, 380, 21],
                    "tinyasr  ·  dkaraush      /      Silero VAD",
                    13,
                    MUTED,
                    false,
                );
            }
            1 => {
                let h = self.history.borrow();
                label(
                    [28, 123, 524, 31],
                    if h.persistent {
                        tr(
                            "۵۰ متن آخر روی این دستگاه ذخیره می‌شود.",
                            "Last 50 texts saved on this PC.",
                        )
                    } else {
                        tr(
                            "با خروج از برنامه تاریخچه پاک می‌شود.",
                            "History is cleared when you quit.",
                        )
                    },
                    15,
                    MUTED,
                    false,
                );
                if h.entries.is_empty() {
                    self.round(dc, self.rect([28, 164, 524, 248]), SOFT);
                    center(
                        [38, 238, 504, 40],
                        tr("هنوز متنی ثبت نشده", "No dictations yet"),
                        22,
                        INK,
                        true,
                    );
                    center(
                        [38, 283, 504, 33],
                        &format!(
                            "{}   ·   {}",
                            input::shortcut_label(&self.hotkey.borrow()),
                            tr("برای شروع نگه دارید", "Hold to start")
                        ),
                        16,
                        ACCENT,
                        true,
                    );
                }
            }
            3 => {
                let active = self.models.current();
                self.round(dc, self.rect([28, 133, 524, 115]), PALE);
                let caption = if self.pending.borrow().is_some() {
                    tr("در حال بررسی مدل…", "Checking model…")
                } else if active.path.is_none() {
                    tr("مدل داخلی فعال است", "Bundled model active")
                } else {
                    tr("مدل محلی فعال است", "Local model active")
                };
                center([40, 140, 500, 27], caption, 15, GREEN, true);
                center([39, 169, 502, 36], active.name(), 20, INK, true);
                let langs = match (active.fa, active.en) {
                    (true, true) => tr("فارسی و انگلیسی", "Persian and English"),
                    (true, false) => tr("فقط فارسی", "Persian only"),
                    _ => tr("فقط انگلیسی", "English only"),
                };
                center([40, 207, 500, 28], langs, 15, MUTED, false);
                center(
                    [25, 315, 530, 30],
                    tr(
                        "فایل معتبر با پسوند \u{200e}.tzf یا \u{200e}.tzf.gz را انتخاب کنید.",
                        "Choose a trusted tinyasr model (.tzf or .tzf.gz).",
                    ),
                    15,
                    INK,
                    false,
                );
                center(
                    [22, 343, 536, 27],
                    tr(
                        "فایل را جابه‌جا نکنید. برنامه در اجرای بعدی دوباره آن را می‌خواند.",
                        "Keep the file in place. It is loaded again at startup.",
                    ),
                    14,
                    MUTED,
                    false,
                );
            }
            _ => {
                label(
                    [28, 126, 151, 34],
                    tr("میان‌بر دیکته", "Dictation shortcut"),
                    16,
                    INK,
                    true,
                );
            }
        }
        self.round(dc, self.rect([28, 432, 524, 1]), SOFT);
        center(
            [110, 440, 180, 38],
            &format!("RustGofteh  {}", update::VERSION),
            14,
            MUTED,
            false,
        );
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let Some(ui) = PANEL.with(|p| p.borrow().clone()) else {
        return DefWindowProcW(hwnd, msg, w, l);
    };
    match msg {
        WM_CLOSE => {
            if !ui.tray.is_null() {
                ShowWindow(hwnd, SW_HIDE);
            } else {
                PostQuitMessage(0);
            }
        }
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            let mut ps = std::mem::zeroed();
            let dc = BeginPaint(hwnd, &mut ps);
            ui.draw(dc);
            EndPaint(hwnd, &ps);
        }
        WM_DRAWITEM if l != 0 => {
            ui.draw_button(&*(l as *const DRAWITEMSTRUCT));
            return 1;
        }
        WM_COMMAND => {
            let code = (w >> 16) as u32;
            if ((w & 0xffff) == SHORTCUT as usize && code == CBN_SELCHANGE)
                || code == BN_CLICKED
                || ((w & 0xffff) == LIST as usize && code == LBN_SELCHANGE)
            {
                PostMessageW(hwnd, ACTION, w & 0xffff, 0);
            }
        }
        WM_TIMER if w == CHECK_TIMER => {
            SetTimer(hwnd, CHECK_TIMER, 3_600_000, None);
            ui.start_update(true);
        }
        UPDATE_READY => ui.update_ready(),
        MODEL_READY => ui.model_ready(),
        ACTION => ui.act(w as i32),
        OPEN => ui.show(w),
        WM_DPICHANGED if l != 0 => {
            let r = &*(l as *const RECT);
            ui.scale.set((w & 0xffff) as f32 / 96.);
            ui.refresh_icons();
            SetWindowPos(
                hwnd,
                null_mut(),
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            ui.layout();
        }
        _ => return DefWindowProcW(hwnd, msg, w, l),
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn update_controls_in_hidden_window() {
        let (tx, _rx) = std::sync::mpsc::channel();
        let models = Arc::new(model::Store::bundled_for_test());
        let panel = Panel::create(
            Arc::new(Toggles::default()),
            "alt+win".into(),
            0,
            tx,
            models,
            false,
            null_mut(),
        )
        .unwrap();
        unsafe {
            KillTimer(panel.hwnd, CHECK_TIMER);
            panel.page.set(2);
            panel.layout();
            assert!(!GetDlgItem(panel.hwnd, AUTO_UPDATE).is_null());
            panel.offer.replace(Some("v99.0.0".into()));
            panel.update_button();
            let mut buf = [0u16; 128];
            let n = GetDlgItemTextW(panel.hwnd, UPDATE, buf.as_mut_ptr(), 128);
            assert!(String::from_utf16_lossy(&buf[..n as usize]).contains("v99.0.0"));
            DestroyWindow(panel.hwnd);
        }
    }
}
