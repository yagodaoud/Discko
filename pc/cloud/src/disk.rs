//! Folders, safe writing and the vault for the Spotify key.
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
/// Stable file name for a text or image.
pub fn name(data: &[u8]) -> String {
    hex(&Sha256::digest(data)[..16])
}

/// (preferences, cache). `DISCKO_DATA` changes both, for tests.
pub fn dirs() -> (PathBuf, PathBuf) {
    let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    if let Some(d) = var("DISCKO_DATA") {
        return (d.clone(), d.join("cache"));
    }
    let home = var("HOME").unwrap_or_else(std::env::temp_dir);
    if cfg!(windows) {
        let base = var("APPDATA").unwrap_or_else(std::env::temp_dir);
        let local = var("LOCALAPPDATA").unwrap_or_else(|| base.clone());
        (base.join("Discko"), local.join("Discko").join("cache"))
    } else {
        // XDG only accepts absolute paths
        let xdg = |k: &str, d: &str| var(k).filter(|p| p.is_absolute()).unwrap_or_else(|| home.join(d));
        (
            xdg("XDG_CONFIG_HOME", ".config").join("discko"),
            xdg("XDG_CACHE_HOME", ".cache").join("discko"),
        )
    }
}

/// Writes to a file alongside and renames it: never left half done. On Linux, only the user can read it.
pub fn write(path: &Path, data: &[u8]) -> io::Result<()> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension(format!("tmp{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    let mut o = fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    let done = o
        .open(&tmp)
        .and_then(|mut f| f.write_all(data).and_then(|_| f.sync_all()))
        .and_then(|_| fs::rename(&tmp, path));
    if done.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    done
}

/// Keeps the folder below the cap, deleting the oldest.
pub fn prune(dir: &Path, max_bytes: u64, max_files: usize) {
    let Ok(read) = fs::read_dir(dir) else { return };
    let mut files: Vec<_> = read
        .flatten()
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            m.is_file().then(|| (m.modified().ok(), m.len(), e.path()))
        })
        .collect();
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    let mut count = files.len();
    if total <= max_bytes && count <= max_files {
        return;
    }
    files.sort_by_key(|f| f.0);
    for (_, len, path) in files {
        // leaves some slack, so it doesn't prune at every write
        if total <= max_bytes * 3 / 4 && count <= max_files * 3 / 4 {
            break;
        }
        if fs::remove_file(path).is_ok() {
            total -= len;
            count -= 1;
        }
    }
}

/// Where the refresh token is kept.
pub trait Vault: Send + Sync {
    fn get(&self) -> Option<String>;
    /// `false`: couldn't be stored (only good until closing).
    fn set(&self, secret: &str) -> bool;
    fn delete(&self);
}

/// File for the user only (0600).
pub struct FileVault(pub PathBuf);
impl Vault for FileVault {
    fn get(&self) -> Option<String> {
        fs::read_to_string(&self.0).ok().filter(|s| !s.is_empty())
    }
    fn set(&self, secret: &str) -> bool {
        write(&self.0, secret.as_bytes()).is_ok()
    }
    fn delete(&self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Credential Manager (Windows) or Secret Service (Linux). With no vault on Linux, falls back to the 0600 file.
#[cfg(any(windows, target_os = "linux"))]
pub struct SystemVault {
    pub service: &'static str,
    /// Linux only.
    pub fallback: Option<FileVault>,
}
#[cfg(any(windows, target_os = "linux"))]
impl SystemVault {
    fn entry(&self) -> Option<keyring::Entry> {
        keyring::Entry::new(self.service, "spotify").ok()
    }
}
#[cfg(any(windows, target_os = "linux"))]
impl Vault for SystemVault {
    fn get(&self) -> Option<String> {
        // the file only exists when the vault failed on the last write: so it is the newer one
        self.fallback
            .as_ref()
            .and_then(|f| f.get())
            .or_else(|| self.entry()?.get_password().ok())
    }
    fn set(&self, secret: &str) -> bool {
        if self.entry().is_some_and(|e| e.set_password(secret).is_ok()) {
            if let Some(f) = &self.fallback {
                f.delete();
            }
            return true;
        }
        self.fallback.as_ref().is_some_and(|f| f.set(secret))
    }
    fn delete(&self) {
        if let Some(e) = self.entry() {
            let _ = e.delete_credential();
        }
        if let Some(f) = &self.fallback {
            f.delete();
        }
    }
}

/// This system's real vault. In tests (`DISCKO_DATA`) and on the Mac, only the file in the folder.
pub fn vault(config: &Path) -> Box<dyn Vault> {
    let file = FileVault(config.join("spotify.chave"));
    if std::env::var_os("DISCKO_DATA").is_some() {
        return Box::new(file);
    }
    #[cfg(windows)]
    {
        drop(file);
        Box::new(SystemVault { service: "Discko", fallback: None })
    }
    #[cfg(target_os = "linux")]
    {
        Box::new(SystemVault { service: "Discko", fallback: Some(file) })
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        Box::new(file)
    }
}
