//! Preferences and recent dictations. Only the UI thread touches these files.
use crate::{input::SHORTCUTS, tray::Toggles, win};
use std::{
    fs, io,
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering::Relaxed},
};
use windows_sys::Win32::{
    Foundation::{LocalFree, SYSTEMTIME},
    Security::Cryptography::*,
    System::SystemInformation::GetLocalTime,
};

pub static AUTO_UPDATE: AtomicBool = AtomicBool::new(true);
pub static EN: AtomicBool = AtomicBool::new(false);
pub static SPEECH_EN: AtomicBool = AtomicBool::new(false);
pub fn tr<'a>(fa: &'a str, en: &'a str) -> &'a str {
    if EN.load(Relaxed) {
        en
    } else {
        fa
    }
}
pub fn language() -> &'static str {
    if SPEECH_EN.load(Relaxed) {
        "en"
    } else {
        "fa"
    }
}

fn path(name: &str) -> io::Result<PathBuf> {
    let dir = win::data_dir().ok_or_else(|| io::Error::other("LOCALAPPDATA"))?;
    fs::create_dir_all(&dir)?;
    Ok(dir.join(name))
}

pub fn write(name: &str, data: &[u8]) -> io::Result<()> {
    let dest = path(name)?;
    let temp = dest.with_extension("tmp");
    fs::write(&temp, data)?;
    fs::rename(temp, dest)
}

fn shortcut_index(prefs: &str) -> usize {
    prefs
        .lines()
        .find_map(|line| line.strip_prefix("shortcut="))
        .and_then(|spec| SHORTCUTS.iter().position(|item| *item == spec))
        .unwrap_or(0)
}
pub fn load(t: &Toggles) -> (bool, usize) {
    let prefs = path("settings.ini")
        .and_then(fs::read_to_string)
        .unwrap_or_default();
    apply(&prefs, t)
}
fn apply(prefs: &str, t: &Toggles) -> (bool, usize) {
    for line in prefs.lines() {
        match line {
            "ui=en" => EN.store(true, Relaxed),
            "voice=en" => SPEECH_EN.store(true, Relaxed),
            "updates=off" => AUTO_UPDATE.store(false, Relaxed),
            "updates=on" => AUTO_UPDATE.store(true, Relaxed),
            "sound=on" => t.beeps.store(true, Relaxed),
            "paste=off" => t.paste.store(false, Relaxed),
            "sound=off" => t.beeps.store(false, Relaxed),
            "paste=on" => t.paste.store(true, Relaxed),
            "preview=off" => t.live.store(false, Relaxed),
            _ => {}
        }
    }
    (
        prefs.lines().any(|l| l == "save=on"),
        shortcut_index(&prefs),
    )
}
pub fn save(t: &Toggles, history: bool, shortcut: usize) -> io::Result<()> {
    let flag = |v: bool| if v { "on" } else { "off" };
    let data = format!(
        "ui={}\nvoice={}\nsound={}\npaste={}\npreview={}\nsave={}\nshortcut={}\nupdates={}\n",
        tr("fa", "en"),
        language(),
        flag(t.beeps.load(Relaxed)),
        flag(t.paste.load(Relaxed)),
        flag(t.live.load(Relaxed)),
        flag(history),
        SHORTCUTS[shortcut],
        flag(AUTO_UPDATE.load(Relaxed))
    );
    write("settings.ini", data.as_bytes())
}

const LIMIT: usize = 50;
const FILE: &str = "history.dat";
#[derive(Default)]
pub struct History {
    pub entries: Vec<(String, String)>,
    pub persistent: bool,
}
impl History {
    pub fn read() -> io::Result<Self> {
        let mut h = Self {
            persistent: true,
            ..Self::default()
        };
        let data = match fs::read(path(FILE)?) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(h),
            other => other?,
        };
        let plain = String::from_utf8(protect(&data, false)?).map_err(io::Error::other)?;
        h.entries = plain
            .lines()
            .filter_map(|s| s.split_once('\t'))
            .take(LIMIT)
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect();
        Ok(h)
    }
    pub fn add(&mut self, text: String) {
        let mut t: SYSTEMTIME = unsafe { std::mem::zeroed() };
        unsafe { GetLocalTime(&mut t) };
        let stamp = format!(
            "{:04}-{:02}-{:02}  {:02}:{:02}",
            t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute
        );
        self.entries
            .insert(0, (stamp, text.replace(['\n', '\r'], " ")));
        self.entries.truncate(LIMIT);
    }
    pub fn flush(&self) -> io::Result<()> {
        if !self.persistent || self.entries.is_empty() {
            return match fs::remove_file(path(FILE)?) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
                result => result,
            };
        }
        let data: String = self
            .entries
            .iter()
            .map(|(time, text)| format!("{time}\t{text}\n"))
            .collect();
        write(FILE, &protect(data.as_bytes(), true)?)
    }
}

// DPAPI binds saved text to this Windows user. Never fall back to plaintext.
fn protect(bytes: &[u8], encrypt: bool) -> io::Result<Vec<u8>> {
    use std::ptr::{null, null_mut};
    let input = CRYPT_INTEGER_BLOB {
        cbData: bytes.len().try_into().map_err(io::Error::other)?,
        pbData: bytes.as_ptr() as *mut u8,
    };
    unsafe {
        let mut out: CRYPT_INTEGER_BLOB = std::mem::zeroed();
        let ok = if encrypt {
            CryptProtectData(
                &input,
                null(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        } else {
            CryptUnprotectData(
                &input,
                null_mut(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        let result = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(out.pbData as _);
        Ok(result)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn defaults_and_explicit_preferences() {
        let t = Toggles::default();
        apply("", &t);
        assert!(!t.beeps.load(Relaxed) && t.paste.load(Relaxed));
        apply("sound=on\npaste=off", &t);
        assert!(t.beeps.load(Relaxed) && !t.paste.load(Relaxed));
        apply("sound=off\npaste=on", &t);
        assert!(!t.beeps.load(Relaxed) && t.paste.load(Relaxed));
    }
    #[test]
    fn saved_shortcut_or_default() {
        assert_eq!(shortcut_index("ui=en\r\nshortcut=ctrl+win\r\n"), 1);
        for prefs in [
            "",
            "shortcut=invalid",
            "shortcut=ctrl+ctrl",
            "shortcut=vk41+vk42",
        ] {
            assert_eq!(shortcut_index(prefs), 0);
        }
    }
    #[test]
    fn protect_unicode() {
        let value = "آزمایش privacy".as_bytes();
        let blob = protect(value, true).unwrap();
        assert_ne!(blob, value);
        assert_eq!(protect(&blob, false).unwrap(), value);
    }
    #[test]
    fn newest_first_bounded() {
        let mut h = History::default();
        for i in 0..60 {
            h.add(i.to_string())
        }
        assert_eq!(h.entries.len(), 50);
        assert_eq!(h.entries[0].1, "59");
        assert_eq!(h.entries[49].1, "10");
        assert!(!h.persistent);
    }
}
