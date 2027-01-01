//! New version: looks on GitHub and, when the person clicks, downloads, checks and swaps the program.
use crate::{Inner, pool::lock};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, Mutex},
    time::Duration,
};

const PAGE: &str = "https://github.com/yagodaoud/Discko/releases/latest";
const DAY: Duration = Duration::from_secs(24 * 3600);
const HOUR: Duration = Duration::from_secs(3600);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Update {
    #[default]
    None,
    Ready,
    /// How much has been downloaded, from 0 to 100.
    Loading(u8),
    /// All set: the app has to close, and `relaunch` opens the new one.
    Closing,
    Failed,
}

#[derive(Default)]
pub struct State {
    step: Update,
    found: Option<Found>,
}

#[derive(Clone, Debug)]
pub struct Found {
    pub version: String,
    /// (name, address, SHA-256)
    pub files: Vec<(String, String, String)>,
}

/// How this copy of the program gets swapped.
#[derive(Clone, Debug, PartialEq)]
enum Way {
    /// Installed on Windows: the new installer runs over it.
    Setup,
    Zip(PathBuf),
    AppImage(PathBuf),
    Tar(PathBuf),
    /// The system is in charge (.deb): just opens the page.
    Page,
}
impl Way {
    fn here() -> Self {
        let Ok(exe) = std::env::current_exe() else { return Self::Page };
        if cfg!(windows) {
            return if exe.with_file_name("unins000.exe").is_file() { Self::Setup } else { Self::Zip(exe) };
        }
        if !cfg!(target_os = "linux") {
            return Self::Page;
        }
        // both variables may come from another AppImage that opened this program: check that it lives in there
        let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
        match var("APPIMAGE").filter(|_| var("APPDIR").is_some_and(|d| exe.starts_with(d))) {
            Some(p) if p.is_file() => Self::AppImage(p),
            _ if exe.starts_with("/usr") || exe.starts_with("/opt") => Self::Page,
            _ => Self::Tar(exe),
        }
    }
    fn file(&self) -> &'static str {
        match self {
            Self::Setup => "Discko-Windows-Setup.exe",
            Self::Zip(_) => "Discko-Windows-Portable.zip",
            Self::AppImage(_) => "Discko-Linux-x86_64.AppImage",
            Self::Tar(_) => "Discko-Linux-x86_64.tar.gz",
            Self::Page => "",
        }
    }
}

/// What to open after the window closes.
static NEXT: Mutex<Option<Command>> = Mutex::new(None);
/// Call at the end of `main`, with the single instance lock already released.
pub fn relaunch() {
    if let Some(mut c) = lock(&NEXT).take() {
        let _ = c.spawn();
    }
}

pub fn newer(tag: &str, mine: &str) -> bool {
    let parts = |s: &str| -> Option<Vec<u64>> {
        let mut v: Vec<u64> = s.trim_start_matches('v').split('.').map(|n| n.parse().ok()).collect::<Option<_>>()?;
        v.resize(v.len().max(4), 0);
        Some(v)
    };
    matches!((parts(tag), parts(mine)), (Some(a), Some(b)) if a > b)
}

pub fn read(v: &Value) -> Option<Found> {
    let files = v["assets"].as_array()?.iter().filter_map(|a| {
        let sha = a["digest"].as_str()?.strip_prefix("sha256:")?;
        Some((a["name"].as_str()?.into(), a["browser_download_url"].as_str()?.into(), sha.into()))
    });
    Some(Found { version: v["tag_name"].as_str()?.trim_start_matches('v').into(), files: files.collect() })
}

/// `something.exe` + `.velho` ("old"): the name sits next to the original. Every version has to use the same suffix.
fn beside(path: &Path, end: &str) -> PathBuf {
    let mut p = path.as_os_str().to_owned();
    p.push(end);
    p.into()
}

/// Puts `new` in the place of `target`, which may be open.
pub fn swap(new: &Path, target: &Path) -> Option<()> {
    let (fresh, old) = (beside(target, ".novo"), beside(target, ".velho"));
    let put = || -> std::io::Result<()> {
        fs::copy(new, &fresh)?;
        #[cfg(unix)]
        fs::set_permissions(&fresh, std::os::unix::fs::PermissionsExt::from_mode(0o755))?;
        if cfg!(windows) {
            // Windows won't let an open program be overwritten, but it lets it be renamed
            let _ = fs::remove_file(&old);
            fs::rename(target, &old)?;
        }
        fs::rename(&fresh, target).inspect_err(|_| {
            if cfg!(windows) {
                let _ = fs::rename(&old, target);
            }
        })
    };
    let done = put();
    if done.is_err() {
        let _ = fs::remove_file(&fresh);
    }
    done.ok()
}

/// The system's `tar` opens .tar.gz on Linux and also .zip on Windows 10 and 11.
fn unpack(file: &Path, dir: &Path) -> Option<()> {
    let mut c = if cfg!(windows) {
        Command::new(PathBuf::from(std::env::var_os("SystemRoot")?).join("System32").join("tar.exe"))
    } else {
        Command::new("tar")
    };
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000); // no terminal window
    c.arg("-xf").arg(file).arg("-C").arg(dir).status().ok()?.success().then_some(())
}

impl Inner {
    pub fn update(&self) -> Update { lock(&self.update).step }
    fn step(&self, s: Update) {
        if std::mem::replace(&mut lock(&self.update).step, s) != s {
            (self.notify)();
        }
    }

    /// Once a day; without internet, tries again in an hour.
    pub fn watch_updates(self: &Arc<Self>, wait: Duration) {
        let me = self.clone();
        self.net.after(wait, move || {
            let _ = fs::remove_dir_all(me.cfg.cache_dir.join("versao")); // leftovers from the last swap
            if let Ok(exe) = std::env::current_exe() {
                let _ = fs::remove_file(beside(&exe, ".velho"));
            }
            match me.look() {
                Some(true) => me.step(Update::Ready),
                Some(false) => me.watch_updates(DAY),
                None => me.watch_updates(HOUR),
            }
        });
    }
    /// Is there a version newer than this one? `None`: couldn't find out.
    pub fn look(&self) -> Option<bool> {
        let res = self.http.get(&self.cfg.releases).call().ok()?;
        if res.status().as_u16() != 200 {
            return None;
        }
        let found = read(&serde_json::from_slice(&res.into_body().read_to_vec().ok()?).ok()?)?;
        let new = newer(&found.version, env!("CARGO_PKG_VERSION"));
        lock(&self.update).found = new.then_some(found);
        Some(new)
    }

    /// The click on the button.
    pub fn install_update(self: &Arc<Self>) {
        let way = Way::here();
        match self.update() {
            Update::Ready if way != Way::Page => {}
            Update::Ready | Update::Failed => {
                (self.cfg.open)(PAGE);
                return;
            }
            _ => return,
        }
        self.step(Update::Loading(0));
        let me = self.clone();
        self.net.run(move || {
            let next = me.prepare(&way);
            let ok = next.is_some();
            *lock(&NEXT) = next;
            me.step(if ok { Update::Closing } else { Update::Failed });
        });
    }

    fn prepare(&self, way: &Way) -> Option<Command> {
        let found = lock(&self.update).found.clone()?;
        let dir = self.cfg.cache_dir.join("versao");
        let file = self.fetch(&found, way.file(), &dir)?;
        let (exe, new) = match way {
            Way::Page => return None,
            Way::Setup => {
                let mut c = Command::new(file);
                c.args(["/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/abrir=1"]);
                return Some(c);
            }
            Way::AppImage(p) => (p, file),
            Way::Zip(p) => {
                unpack(&file, &dir)?;
                (p, dir.join("discko.exe"))
            }
            Way::Tar(p) => {
                unpack(&file, &dir)?;
                (p, dir.join(format!("discko-{}", found.version)).join("bin").join("discko"))
            }
        };
        swap(&new, exe)?;
        let mut c = Command::new(exe);
        for k in ["APPIMAGE", "APPDIR", "ARGV0", "OWD"] {
            c.env_remove(k); // belonged to the old AppImage
        }
        Some(c)
    }

    /// Downloads and checks the file. `None`: it didn't arrive whole, or isn't what GitHub says it is.
    pub fn fetch(&self, found: &Found, name: &str, dir: &Path) -> Option<PathBuf> {
        let (_, url, sha) = found.files.iter().find(|f| f.0 == name)?;
        if self.cfg.https_only && !url.starts_with("https://github.com/") {
            return None;
        }
        let res = self.http.get(url).config().timeout_global(Some(Duration::from_secs(900))).build().call().ok()?;
        if res.status().as_u16() != 200 {
            return None;
        }
        let total = res.body().content_length().unwrap_or(0);
        let mut body = res.into_body().into_with_config().limit(300 << 20).reader();
        fs::create_dir_all(dir).ok()?;
        let path = dir.join(name);
        let mut out = fs::File::create(&path).ok()?;
        let (mut hash, mut buf, mut got) = (Sha256::new(), vec![0; 64 << 10], 0u64);
        loop {
            let n = body.read(&mut buf).ok()?;
            if n == 0 {
                break;
            }
            hash.update(&buf[..n]);
            out.write_all(&buf[..n]).ok()?;
            got += n as u64;
            if let Some(p) = (got * 100).checked_div(total) {
                self.step(Update::Loading(p.min(100) as u8));
            }
        }
        out.sync_all().ok()?;
        (crate::disk::hex(&hash.finalize()) == *sha).then_some(path)
    }
}
