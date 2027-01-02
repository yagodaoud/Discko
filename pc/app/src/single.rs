//! Ensures a single instance of Discko. Opening it again brings the first one forward (and forwards any `.disckotheme` path) and quits.
use std::path::{Path, PathBuf};

pub struct InstanceGuard {
    #[cfg(windows)]
    handle: *mut std::ffi::c_void,
    #[cfg(unix)]
    sock_path: PathBuf,
}

#[cfg(windows)]
unsafe impl Send for InstanceGuard {}

impl Drop for InstanceGuard {
    fn drop(&mut self) {
        #[cfg(windows)]
        unsafe {
            if !self.handle.is_null() {
                CloseHandle(self.handle);
            }
        }
        #[cfg(unix)]
        {
            let _ = std::fs::remove_file(&self.sock_path);
        }
    }
}

/// Tries to become the main instance.
/// Returns `None` if another instance is already open (sending `open_file` if any, and asking it to show up).
pub fn acquire(open_file: Option<&Path>, on_activate: impl Fn(Option<PathBuf>) + Send + Sync + 'static) -> Option<InstanceGuard> {
    #[cfg(windows)]
    {
        let guard = acquire_windows(open_file)?;
        wait_for_calls(on_activate);
        Some(guard)
    }
    #[cfg(unix)]
    {
        acquire_unix(open_file, on_activate)
    }
    #[cfg(not(any(windows, unix)))]
    {
        let _ = (open_file, on_activate);
        Some(InstanceGuard {})
    }
}

/// Reads any pending file handoff written by a second Windows instance (e.g. double-clicking a `.disckotheme`).
#[cfg(windows)]
pub fn take_pending_open() -> Option<PathBuf> {
    let p = crate::platform::local_dir().join("open_pending.txt");
    let raw = std::fs::read_to_string(&p).ok()?;
    let _ = std::fs::remove_file(&p);
    let line = raw.lines().next()?.trim();
    (!line.is_empty()).then(|| PathBuf::from(line))
}

#[cfg(not(windows))]
pub fn take_pending_open() -> Option<PathBuf> {
    None
}

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateMutexW(
        lp_mutex_attributes: *mut std::ffi::c_void,
        b_initial_owner: i32,
        lp_name: *const u16,
    ) -> *mut std::ffi::c_void;
    fn CreateEventW(attributes: *mut std::ffi::c_void, manual_reset: i32, initial_state: i32, name: *const u16) -> *mut std::ffi::c_void;
    fn SetEvent(event: *mut std::ffi::c_void) -> i32;
    fn WaitForSingleObject(handle: *mut std::ffi::c_void, milliseconds: u32) -> u32;
    fn GetLastError() -> u32;
    fn CloseHandle(h_object: *mut std::ffi::c_void) -> i32;
}

#[cfg(windows)]
#[link(name = "user32")]
unsafe extern "system" {
    fn FindWindowW(lp_class_name: *const u16, lp_window_name: *const u16) -> *mut std::ffi::c_void;
    fn ShowWindow(h_wnd: *mut std::ffi::c_void, n_cmd_show: i32) -> i32;
    fn IsIconic(h_wnd: *mut std::ffi::c_void) -> i32;
    fn SetForegroundWindow(h_wnd: *mut std::ffi::c_void) -> i32;
}

#[cfg(windows)]
fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// The event a second instance sets to wake this one (created by whoever arrives first).
#[cfg(windows)]
fn call_event() -> *mut std::ffi::c_void {
    let name = to_wide("Local\\DisckoOpenedAgain");
    unsafe { CreateEventW(std::ptr::null_mut(), 0, 0, name.as_ptr()) }
}

/// An idle window draws no frames, so nobody would read the handoff file: each call from a second instance wakes it.
#[cfg(windows)]
fn wait_for_calls(on_activate: impl Fn(Option<PathBuf>) + Send + Sync + 'static) {
    std::thread::spawn(move || {
        let event = call_event();
        if event.is_null() {
            return;
        }
        while unsafe { WaitForSingleObject(event, u32::MAX) } == 0 {
            on_activate(take_pending_open());
        }
    });
}

/// If the open app is the wallpaper, opening it again is a way out of it.
#[cfg(windows)]
fn leave_wall() -> bool {
    use windows::Win32::{Foundation::*, UI::WindowsAndMessaging::*};
    use windows::core::PCWSTR;
    unsafe {
        let Ok(tray) = FindWindowW(crate::wall::TRAY, PCWSTR::null()) else { return false };
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        let mut done = 0;
        SendMessageTimeoutW(tray, crate::wall::COME_BACK, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 1000, Some(&mut done));
        done == 1
    }
}

#[cfg(windows)]
fn wake_first() {
    let event = call_event();
    if !event.is_null() {
        unsafe {
            SetEvent(event);
            CloseHandle(event);
        }
    }
}

#[cfg(windows)]
fn acquire_windows(open_file: Option<&Path>) -> Option<InstanceGuard> {
    const ERROR_ALREADY_EXISTS: u32 = 183;
    const SW_RESTORE: i32 = 9;
    const SW_SHOW: i32 = 5;

    let name = to_wide("Local\\DisckoSingleInstanceMutex");
    unsafe {
        let mut handle = CreateMutexW(std::ptr::null_mut(), 1, name.as_ptr());
        if handle.is_null() {
            return Some(InstanceGuard { handle });
        }
        let mut taken = GetLastError() == ERROR_ALREADY_EXISTS;
        for _ in 0..if std::env::var_os(crate::wall::HEIR).is_some() { 50 } else { 0 } {
            if !taken {
                break;
            }
            CloseHandle(handle);
            std::thread::sleep(std::time::Duration::from_millis(100));
            handle = CreateMutexW(std::ptr::null_mut(), 1, name.as_ptr());
            taken = GetLastError() == ERROR_ALREADY_EXISTS;
        }
        if taken {
            CloseHandle(handle);
            if let Some(f) = open_file {
                let abs = std::fs::canonicalize(f).unwrap_or_else(|_| f.to_path_buf());
                let dir = crate::platform::local_dir();
                let _ = std::fs::create_dir_all(&dir);
                let _ = std::fs::write(dir.join("open_pending.txt"), abs.to_string_lossy().as_bytes());
            }
            if leave_wall() {
                wake_first();
                return None;
            }
            let title = to_wide("Discko");
            let hwnd = FindWindowW(std::ptr::null(), title.as_ptr());
            if !hwnd.is_null() {
                if IsIconic(hwnd) != 0 {
                    ShowWindow(hwnd, SW_RESTORE);
                } else {
                    ShowWindow(hwnd, SW_SHOW);
                }
                SetForegroundWindow(hwnd);
            }
            wake_first();
            return None;
        }
        // a request nobody picked up (the app died first) must not show up now; the wallpaper's heir still wants it
        if std::env::var_os(crate::wall::HEIR).is_none() {
            let _ = take_pending_open();
        }
        Some(InstanceGuard { handle })
    }
}

#[cfg(unix)]
fn acquire_unix(open_file: Option<&Path>, on_activate: impl Fn(Option<PathBuf>) + Send + Sync + 'static) -> Option<InstanceGuard> {
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::{UnixListener, UnixStream};

    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
        .unwrap_or_else(std::env::temp_dir);
    let uid = unsafe { libc::geteuid() };
    let sock_path = dir.join(format!("discko-{uid}.sock"));

    if let Ok(mut stream) = UnixStream::connect(&sock_path) {
        if let Some(f) = open_file {
            let abs = std::fs::canonicalize(f).unwrap_or_else(|_| f.to_path_buf());
            let _ = writeln!(stream, "open\t{}", abs.to_string_lossy());
        } else {
            let _ = stream.write_all(b"show\n");
        }
        let _ = stream.flush();
        return None;
    }

    let _ = std::fs::remove_file(&sock_path);
    if let Ok(listener) = UnixListener::bind(&sock_path) {
        let _ = std::thread::Builder::new()
            .name("discko-single".into())
            .spawn(move || {
                for conn in listener.incoming().flatten() {
                    let mut line = String::new();
                    let _ = BufReader::new(conn).read_line(&mut line);
                    let path = line
                        .trim_end_matches(['\r', '\n'])
                        .strip_prefix("open\t")
                        .filter(|s| !s.is_empty())
                        .map(PathBuf::from);
                    on_activate(path);
                }
            });
    }

    Some(InstanceGuard { sock_path })
}
