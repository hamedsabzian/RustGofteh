//! All platforms check the same public feed. Never use a server-provided
//! command, filename, or arbitrary download URL.
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, SystemTime},
};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const API: &str = "https://api.github.com/repos/hamedsabzian/RustGofteh/releases/latest";
const DOWNLOAD: &str = "https://github.com/hamedsabzian/RustGofteh/releases/download";
const ASSET: &str = if cfg!(target_os = "macos") {
    "RustGofteh-macOS.dmg"
} else if cfg!(windows) {
    if cfg!(target_arch = "x86") {
        "RustGofteh-Setup-x86.exe"
    } else {
        "RustGofteh-Setup-x64.exe"
    }
} else if cfg!(target_arch = "aarch64") {
    "RustGofteh-Linux-arm64.deb"
} else {
    "RustGofteh-Linux-amd64.deb"
};

#[derive(Debug)]
struct Release {
    tag: String,
    url: String,
    size: u64,
    sha: String,
}

fn invalid() -> io::Error {
    io::Error::other("Invalid update metadata or content")
}

fn version(text: &str) -> io::Result<[u32; 3]> {
    let mut parts = text.split('.');
    let mut out = [0; 3];
    for part in &mut out {
        let s = parts.next().ok_or_else(invalid)?;
        *part = s.parse().map_err(|_| invalid())?;
        if part.to_string() != s {
            return Err(invalid());
        }
    }
    if parts.next().is_some() {
        return Err(invalid());
    }
    Ok(out)
}

fn release(data: &[u8], current: &str) -> io::Result<Option<Release>> {
    let root: Value = serde_json::from_slice(data)?;
    if root["draft"] != false || root["prerelease"] != false {
        return Err(invalid());
    }
    let tag = root["tag_name"].as_str().ok_or_else(invalid)?;
    if version(tag.strip_prefix('v').ok_or_else(invalid)?)? <= version(current)? {
        return Ok(None);
    }
    let url = format!("{DOWNLOAD}/{tag}/{ASSET}");
    let mut matches = root["assets"]
        .as_array()
        .ok_or_else(invalid)?
        .iter()
        .filter(|a| a["name"] == ASSET);
    let asset = matches.next().ok_or_else(invalid)?;
    if matches.next().is_some()
        || asset["state"] != "uploaded"
        || asset["browser_download_url"] != url
    {
        return Err(invalid());
    }
    let sha = asset["digest"]
        .as_str()
        .and_then(|d| d.strip_prefix("sha256:"))
        .ok_or_else(invalid)?;
    let size = asset["size"].as_u64().ok_or_else(invalid)?;
    if sha.len() != 64
        || !sha.bytes().all(|b| b.is_ascii_hexdigit())
        || !(1..=256 * 1024 * 1024).contains(&size)
    {
        return Err(invalid());
    }
    Ok(Some(Release {
        tag: tag.to_string(),
        url,
        size,
        sha: sha.to_ascii_lowercase(),
    }))
}

fn curl() -> io::Result<Command> {
    #[cfg(windows)]
    {
        use std::os::windows::{ffi::OsStringExt, process::CommandExt};
        use windows_sys::Win32::System::SystemInformation::GetWindowsDirectoryW;
        let mut buf = [0; 32768];
        let len = unsafe { GetWindowsDirectoryW(buf.as_mut_ptr(), buf.len() as _) } as usize;
        if len == 0 || len >= buf.len() {
            return Err(invalid());
        }
        let root = PathBuf::from(std::ffi::OsString::from_wide(&buf[..len]));
        let mut exe = root.join("System32/curl.exe");
        if cfg!(target_arch = "x86") && !exe.is_file() {
            exe = root.join("Sysnative/curl.exe");
        }
        let mut cmd = Command::new(exe);
        cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
        Ok(cmd)
    }
    #[cfg(not(windows))]
    {
        Ok(Command::new("/usr/bin/curl"))
    }
}

fn get(url: &str, max: u64, timeout: &str, dest: &mut impl Write) -> io::Result<()> {
    // -q must come first so a local .curlrc cannot introduce extra transfers.
    let mut child = curl()?
        .args([
            "-q",
            "--silent",
            "--fail",
            "--location",
            "--max-redirs",
            "4",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--connect-timeout",
            "10",
            "--max-time",
            timeout,
            "--user-agent",
            concat!("RustGofteh/", env!("CARGO_PKG_VERSION")),
            url,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()?;
    let copied = io::copy(&mut child.stdout.take().unwrap().take(max + 1), dest);
    if !matches!(copied, Ok(n) if n <= max) {
        let _ = child.kill();
        let _ = child.wait();
        return Err(invalid());
    }
    if !child.wait()?.success() {
        return Err(io::Error::other("Update request failed"));
    }
    Ok(())
}

fn latest() -> io::Result<Option<Release>> {
    let mut data = Vec::new();
    get(API, 2 * 1024 * 1024, "20", &mut data)?;
    release(&data, VERSION)
}

fn cache() -> io::Result<PathBuf> {
    #[cfg(windows)]
    let root = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    #[cfg(target_os = "macos")]
    let root = std::env::var_os("HOME").map(|v| PathBuf::from(v).join("Library/Caches"));
    #[cfg(target_os = "linux")]
    let root = std::env::var_os("XDG_CACHE_HOME")
        .filter(|s| Path::new(s).is_absolute())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|v| PathBuf::from(v).join(".cache")));
    Ok(root
        .filter(|p| p.is_absolute())
        .ok_or_else(invalid)?
        .join("RustGofteh-Updates"))
}

pub fn check(auto: bool) -> io::Result<Option<String>> {
    let dir = cache()?;
    let stamp = dir.join("checked");
    if auto
        && fs::metadata(&stamp)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age < Duration::from_secs(86400))
    {
        return Ok(None);
    }
    let found = latest()?;
    let _ = fs::create_dir_all(&dir).and_then(|_| fs::write(stamp, b""));
    Ok(found.map(|r| r.tag))
}

fn verify(file: &Path, r: &Release) -> io::Result<()> {
    let mut f = fs::File::open(file)?;
    if !f.metadata()?.is_file() || f.metadata()?.len() != r.size {
        return Err(invalid());
    }
    let mut hash = Sha256::new();
    io::copy(&mut f, &mut hash)?;
    if format!("{:x}", hash.finalize()) != r.sha {
        return Err(invalid());
    }
    Ok(())
}

pub fn download(tag: &str) -> io::Result<PathBuf> {
    // Recheck after consent. A different release requires a new prompt.
    let r = latest()?.filter(|r| r.tag == tag).ok_or_else(invalid)?;
    fetch(&cache()?, &r)
}

fn fetch(root: &Path, r: &Release) -> io::Result<PathBuf> {
    fs::create_dir_all(root)?;
    let unique = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_err(|_| invalid())?
        .as_nanos();
    let dir = root.join(format!("{}-{unique}", r.tag));
    let builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        let mut builder = builder;
        builder.mode(0o700).create(&dir)?;
    }
    #[cfg(windows)]
    builder.create(&dir)?;
    let temp = dir.join("download.part");
    let dest = dir.join(ASSET);
    let result = (|| {
        let mut file = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&temp)?;
        get(&r.url, r.size, "900", &mut file)?;
        file.sync_all()?;
        drop(file);
        verify(&temp, r)?;
        // Preserve the operating system's normal downloaded-app safety checks.
        #[cfg(windows)]
        {
            let mut zone = temp.as_os_str().to_owned();
            zone.push(":Zone.Identifier");
            fs::write(zone, b"[ZoneTransfer]\r\nZoneId=3\r\n")?;
        }
        #[cfg(target_os = "macos")]
        {
            let origin = format!("0081;{:x};RustGofteh;", unique / 1_000_000_000);
            if !Command::new("/usr/bin/xattr")
                .args(["-w", "com.apple.quarantine", &origin])
                .arg(&temp)
                .status()?
                .success()
            {
                return Err(invalid());
            }
        }
        fs::rename(&temp, &dest)?;
        Ok(dest)
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
        let _ = fs::remove_dir(dir);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Value {
        serde_json::json!({"tag_name":"v1.10.0","prerelease":false,"draft":false,"assets":[{
            "name":ASSET,"size":3,"state":"uploaded","browser_download_url":format!("{DOWNLOAD}/v1.10.0/{ASSET}"),
            "digest":format!("sha256:{:x}",Sha256::digest(b"abc"))
        }]})
    }
    #[test]
    fn stable_only() {
        let data = sample().to_string();
        assert!(release(data.as_bytes(), "1.9.9").unwrap().is_some());
        assert!(release(data.as_bytes(), "1.10.0").unwrap().is_none());
        assert!(release(data.as_bytes(), "2.0.0").unwrap().is_none());
        for tag in [
            "v1.2.0-beta",
            "v1.2.3.4",
            "v01.2.0",
            "v1.2.3/extra",
            "1.2.3",
        ] {
            let mut bad = sample();
            bad["tag_name"] = tag.into();
            assert!(release(bad.to_string().as_bytes(), "1.0.0").is_err());
        }
        for key in ["draft", "prerelease"] {
            let mut bad = sample();
            bad[key] = true.into();
            assert!(release(bad.to_string().as_bytes(), "1.0.0").is_err());
        }
    }
    #[test]
    fn requires_official_asset_and_hash() {
        for key in ["name", "digest", "browser_download_url", "size", "state"] {
            let mut bad = sample();
            bad["assets"][0][key] = "unexpected".into();
            assert!(release(bad.to_string().as_bytes(), "1.0.0").is_err());
        }
        let r = release(sample().to_string().as_bytes(), "1.0.0")
            .unwrap()
            .unwrap();
        let file = std::env::temp_dir().join(format!("rg-hash-{}", std::process::id()));
        for content in ["ab", "abc", "abd"] {
            fs::write(&file, content).unwrap();
            assert_eq!(verify(&file, &r).is_ok(), content == "abc");
        }
        fs::remove_file(file).unwrap();
    }
    #[test]
    #[ignore = "downloads the current official installer, never runs it"]
    fn public_release() {
        let mut data = Vec::new();
        get(API, 2 * 1024 * 1024, "20", &mut data).unwrap();
        let r = release(&data, "0.0.0").unwrap().unwrap();
        let file = fetch(&std::env::temp_dir(), &r).unwrap();
        println!("Verified {} {}", r.tag, ASSET);
        fs::remove_file(&file).unwrap();
        fs::remove_dir(file.parent().unwrap()).unwrap();
    }
}
