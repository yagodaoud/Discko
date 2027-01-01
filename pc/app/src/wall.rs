//! Live wallpaper (Windows only): the window becomes a child of the desktop, behind the icons, and an icon near
//! the clock handles the way out. The person's wallpaper is never changed: it just stays underneath.
use egui::epaint::MarginF32;

pub const AVAILABLE: bool = cfg!(windows);

/// What was asked in the menu of the icon near the clock.
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cmd {
    PlayPause,
    Next,
    Previous,
    NextMonitor,
    /// Turns "only while playing" on and off.
    Ambient,
    Update,
    Leave,
    Quit,
}

/// How the room draws while it is the wallpaper.
#[derive(Clone, Copy, Default)]
pub struct Look {
    /// `None`: normal pace. `Some(0)`: covered, locked or with the screen off.
    pub fps: Option<u32>,
    /// What the taskbar covers, in points.
    pub clear: MarginF32,
}

#[cfg(not(windows))]
pub use none::*;
#[cfg(windows)]
pub use win::*;

#[cfg(not(windows))]
mod none {
    use super::{Cmd, Look};
    use winit::window::Window;

    #[derive(Default)]
    pub struct Wall;
    impl Wall {
        pub fn on(&self) -> bool { false }
        pub fn enter(&mut self, _: &Window, _: &egui::Context, _: &str, _quiet: bool, _ambient: bool) -> bool { false }
        pub fn leave(&mut self, _: &Window, _: &egui::Context) {}
        pub fn bye(&mut self) {}
        pub fn follow(&mut self, _: &Window, _: &egui::Context) {}
        pub fn look(&self) -> Look { Look::default() }
        pub fn cmds(&self) -> Vec<Cmd> { Vec::new() }
        pub fn tell(&self, _playing: bool, _update: bool, _ambient: bool) {}
        pub fn next_monitor(&mut self) -> Option<String> { None }
    }
    pub fn cloak(_: &Window, _: bool) {}
}

/// Points of the display's free area looked at to tell whether anything still shows.
#[cfg(any(windows, test))]
const GRID: (i32, i32) = (24, 16);

/// True if no point of `area` is left in sight. Rectangles: left, top, right, bottom.
#[cfg(any(windows, test))]
fn blanketed(area: [i32; 4], over: &[[i32; 4]]) -> bool {
    let (w, h) = (area[2] - area[0], area[3] - area[1]);
    (0..GRID.0 * GRID.1).all(|i| {
        let x = area[0] + (w * (2 * (i % GRID.0) + 1)) / (2 * GRID.0);
        let y = area[1] + (h * (2 * (i / GRID.0) + 1)) / (2 * GRID.1);
        over.iter().any(|r| x >= r[0] && x < r[2] && y >= r[1] && y < r[3])
    })
}

#[cfg(windows)]
mod win {
    use super::{Cmd, Look, blanketed};
    use egui::epaint::MarginF32;
    use std::cell::{Cell, RefCell};
    use std::sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering::Relaxed},
    };
    use std::time::{Duration, Instant};
    use windows::{
        Win32::{
            Foundation::*,
            Graphics::{Dwm::*, Gdi::*},
            System::{LibraryLoader::GetModuleHandleW, Power::*, RemoteDesktop::*, SystemServices::GUID_CONSOLE_DISPLAY_STATE},
            UI::{HiDpi::*, Shell::*, WindowsAndMessaging::*},
        },
        core::{BOOL, HSTRING, PCWSTR, w},
    };
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use winit::window::Window;

    /// Opening the app a second time looks for this window and sends `COME_BACK`.
    pub const TRAY: PCWSTR = w!("DisckoBandeja");
    pub const COME_BACK: u32 = WM_APP + 2;
    const ICON: u32 = WM_APP + 1;
    const NIN_KEYSELECT: u32 = NIN_SELECT | 1; // in the crate, only as a C macro

    #[derive(Clone, Copy)]
    struct Host { parent: HWND, icons: Option<HWND> }

    #[derive(Clone, PartialEq)]
    struct Mon { name: String, all: [i32; 4], work: [i32; 4], dpi: u32 }

    /// What the window and the icon's thread tell each other.
    struct Shared {
        ctx: egui::Context,
        app: isize, parent: isize, icons: isize,
        tray: AtomicIsize,
        mon: Mutex<String>, at: Mutex<Option<Mon>>,
        fps: AtomicU32,
        moved: AtomicBool, playing: AtomicBool, update: AtomicBool,
        /// Only appears with music playing; `away`: it is out, waiting.
        ambient: AtomicBool, away: AtomicBool,
        cmds: Mutex<Vec<Cmd>>,
    }

    struct Now { shared: Arc<Shared>, style: isize, ex: isize, rect: RECT, zoom: f32 }

    #[derive(Default)]
    pub struct Wall(Option<Now>);

    fn hold<T>(m: &Mutex<T>) -> MutexGuard<'_, T> { m.lock().unwrap_or_else(|e| e.into_inner()) }
    fn hwnd(v: isize) -> HWND { HWND(v as _) }
    fn handle(win: &Window) -> Option<HWND> {
        match win.window_handle().ok()?.as_raw() { RawWindowHandle::Win32(h) => Some(hwnd(h.hwnd.get())), _ => None }
    }
    fn arr(r: RECT) -> [i32; 4] { [r.left, r.top, r.right, r.bottom] }
    fn text(b: &[u16]) -> String { String::from_utf16_lossy(&b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())]) }
    fn class(h: HWND) -> String { let mut b = [0u16; 64]; let n = unsafe { GetClassNameW(h, &mut b) }; text(&b[..n.max(0) as usize]) }
    fn rect(h: HWND) -> RECT { let mut r = RECT::default(); unsafe { let _ = GetWindowRect(h, &mut r); } r }
    fn find(parent: Option<HWND>, after: Option<HWND>, class: PCWSTR) -> Option<HWND> {
        unsafe { FindWindowExW(parent, after, class, PCWSTR::null()) }.ok().filter(|h| !h.is_invalid())
    }

    /// Finds the place behind the icons. The undocumented message makes Explorer separate the icons from the background.
    /// Up to 24H2 the background is a separate WorkerW window; after it everything lives inside Progman, and the room
    /// goes between the icons and the wallpaper's WorkerW.
    fn host() -> Option<Host> {
        #[cfg(debug_assertions)] // any window in place of Explorer, to test what happens when it goes down
        if let Ok(c) = std::env::var("DISCKO_WALL_TEST") {
            return find(None, None, PCWSTR(HSTRING::from(c).as_ptr())).map(|parent| Host { parent, icons: None });
        }
        unsafe {
            let progman = FindWindowW(w!("Progman"), PCWSTR::null()).ok()?;
            SendMessageTimeoutW(progman, 0x052C, WPARAM(0xD), LPARAM(1), SMTO_NORMAL, 1000, None);
            for _ in 0..10 {
                let raised = GetWindowLongPtrW(progman, GWL_EXSTYLE) as u32 & WS_EX_NOREDIRECTIONBITMAP.0 != 0;
                let icons = find(Some(progman), None, w!("SHELLDLL_DefView"));
                if raised && icons.is_some() { return Some(Host { parent: progman, icons }) }
                if !raised {
                    // the first window with the icons, and the WorkerW right behind it
                    let mut top = None;
                    while let Some(h) = find(None, top, PCWSTR::null()) {
                        top = Some(h);
                        if find(Some(h), None, w!("SHELLDLL_DefView")).is_some() {
                            if let Some(parent) = find(None, top, w!("WorkerW")) { return Some(Host { parent, icons: None }) }
                            break;
                        }
                    }
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }
        None
    }

    fn monitor(h: HMONITOR) -> Option<Mon> {
        let mut i = MONITORINFOEXW::default();
        i.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        let (mut dpi, mut y) = (96, 96);
        unsafe {
            if !GetMonitorInfoW(h, &mut i as *mut _ as *mut MONITORINFO).as_bool() { return None }
            let _ = GetDpiForMonitor(h, MDT_EFFECTIVE_DPI, &mut dpi, &mut y);
        }
        Some(Mon { name: text(&i.szDevice), all: arr(i.monitorInfo.rcMonitor), work: arr(i.monitorInfo.rcWork), dpi })
    }
    fn monitors() -> Vec<Mon> {
        unsafe extern "system" fn each(h: HMONITOR, _: HDC, _: *mut RECT, out: LPARAM) -> BOOL {
            let v = unsafe { &mut *(out.0 as *mut Vec<Mon>) }; v.extend(monitor(h)); true.into()
        }
        let mut v = Vec::new();
        unsafe { let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut v as *mut _ as isize)); }
        v
    }
    /// The chosen display or, if it isn't connected, the main one (always at 0,0).
    fn pick(name: &str) -> Option<Mon> {
        let mut v = monitors();
        let i = v.iter().position(|m| m.name == name).or_else(|| v.iter().position(|m| m.all[..2] == [0, 0])).unwrap_or(0);
        (i < v.len()).then(|| v.swap_remove(i))
    }

    /// Hides the window from view without eframe thinking it is invisible.
    pub fn cloak(win: &Window, on: bool) { if let Some(h) = handle(win) { veil(h, on) } }
    fn veil(h: HWND, on: bool) {
        let v = BOOL::from(on);
        unsafe { let _ = DwmSetWindowAttribute(h, DWMWA_CLOAK, &v as *const _ as _, size_of::<BOOL>() as u32); }
    }

    /// One pixel taller than the display, as in full screen: at the exact size, the OpenGL driver tries to take over the screen and
    /// the room freezes behind the icons. The extra pixel goes below or, if there is another display there, above.
    fn span(m: &Mon) -> [i32; 4] {
        let [l, t, r, b] = m.all;
        if monitors().iter().any(|o| o.all[1] == b && o.all[0] < r && o.all[2] > l) { [l, t - 1, r, b] } else { [l, t, r, b + 1] }
    }

    /// Puts the window on display `m` and right behind the icons.
    fn place(app: HWND, host: Host, m: &Mon, away: bool) {
        let s = spot(host, m, away);
        let mut p = [POINT { x: s[0], y: s[1] }];
        unsafe {
            MapWindowPoints(None, Some(host.parent), &mut p);
            let after = host.icons.unwrap_or(HWND_TOP);
            let _ = SetWindowPos(app, Some(after), p[0].x, p[0].y, s[2] - s[0], s[3] - s[1], SWP_NOACTIVATE);
            // the WorkerW with the real wallpaper has to stay last
            if host.icons.is_some() && let Some(w) = find(Some(host.parent), None, w!("WorkerW")) {
                let _ = SetWindowPos(w, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
    }
    /// Off stage, in the new layout the room turns transparent; in the old one, it goes far off screen. If truly hidden,
    /// eframe would stop and it wouldn't know about the next song.
    fn spot(host: Host, m: &Mon, away: bool) -> [i32; 4] {
        let [l, t, r, b] = span(m);
        if away && host.icons.is_none() { [l - FAR, t, r - FAR, b] } else { [l, t, r, b] }
    }
    const FAR: i32 = 20_000;
    fn fade(app: HWND, a: u8) { unsafe { let _ = SetLayeredWindowAttributes(app, COLORREF(0), a, LWA_ALPHA); } }
    /// Is it still a child of the desktop, visible, behind the icons and the size of the display?
    fn settled(app: HWND, host: Host, m: &Mon, away: bool) -> bool {
        unsafe {
            GetAncestor(app, GA_PARENT) == host.parent
                && IsWindowVisible(app).as_bool()
                && arr(rect(app)) == spot(host, m, away)
                && host.icons.is_none_or(|i| below(i, app) && find(Some(host.parent), None, w!("WorkerW")).is_none_or(|w| below(app, w)))
        }
    }
    /// `b` is somewhere behind `a`, among siblings.
    fn below(a: HWND, b: HWND) -> bool {
        let mut h = a;
        for _ in 0..64 {
            match unsafe { GetWindow(h, GW_HWNDNEXT) } { Ok(n) if n == b => return true, Ok(n) if !n.is_invalid() => h = n, _ => return false }
        }
        false
    }

    impl Wall {
        pub fn on(&self) -> bool { self.0.is_some() }

        /// The window must already be out of full screen and not maximized. False: nothing changed (and, with `quiet`, it stays hidden).
        pub fn enter(&mut self, win: &Window, ctx: &egui::Context, mon: &str, quiet: bool, ambient: bool) -> bool {
            if self.on() { return true }
            let Some(app) = handle(win) else { return false };
            let mon = if monitors().iter().any(|m| m.name == mon) { mon.to_owned() } else {
                monitor(unsafe { MonitorFromWindow(app, MONITOR_DEFAULTTONEAREST) }).map(|m| m.name).unwrap_or_default()
            };
            let (Some(host), Some(m)) = (host(), pick(&mon)) else { return false };
            let (style, ex) = unsafe { (GetWindowLongPtrW(app, GWL_STYLE), GetWindowLongPtrW(app, GWL_EXSTYLE)) };
            let away = quiet && ambient; // opened with Windows: only comes on stage when the music plays
            let back = Now {
                shared: Arc::new(Shared {
                    ctx: ctx.clone(), app: app.0 as _, parent: host.parent.0 as _, icons: host.icons.map_or(0, |h| h.0 as _),
                    tray: AtomicIsize::new(0), mon: Mutex::new(mon), at: Mutex::new(Some(m.clone())), fps: AtomicU32::new(30),
                    moved: false.into(), playing: false.into(), update: false.into(), ambient: ambient.into(), away: away.into(), cmds: Mutex::default(),
                }),
                style, ex, rect: rect(app), zoom: ctx.zoom_factor(),
            };
            unsafe {
                veil(app, true);
                let _ = ShowWindow(app, SW_HIDE);
                let s = (style as u32 & !(WS_OVERLAPPEDWINDOW | WS_POPUP | WS_VISIBLE).0) | (WS_CHILD | WS_CLIPSIBLINGS | WS_CLIPCHILDREN).0;
                // the new Progman is composed by the DWM, and only a "layered" window, marked before SetParent, gets in there
                let layer = if host.icons.is_some() { WS_EX_LAYERED.0 } else { 0 };
                let e = (ex as u32 & !(WS_EX_APPWINDOW | WS_EX_WINDOWEDGE | WS_EX_ACCEPTFILES).0) | WS_EX_NOACTIVATE.0 | layer;
                SetWindowLongPtrW(app, GWL_STYLE, s as i32 as isize);
                SetWindowLongPtrW(app, GWL_EXSTYLE, e as isize);
                if layer != 0 { fade(app, if away { 0 } else { 255 }) }
                let _ = SetParent(app, Some(host.parent));
                let _ = SetWindowPos(app, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
                veil(app, false);
                place(app, host, &m, away);
                let _ = ShowWindow(app, SW_SHOWNA);
            }
            if !settled(app, host, &m, away) {
                restore(app, &back, quiet);
                return false;
            }
            unsafe { let _ = SetWindowSubclass(app, Some(watch), 1, 0); }
            let shared = back.shared.clone();
            let _ = std::thread::Builder::new().name("discko-bandeja".into()).spawn(move || tray(shared));
            self.0 = Some(back);
            self.zoom(win, ctx);
            true
        }

        pub fn leave(&mut self, win: &Window, ctx: &egui::Context) {
            let Some(n) = self.0.take() else { return };
            dismiss(&n.shared);
            ctx.set_zoom_factor(n.zoom);
            if let Some(app) = handle(win) { restore(app, &n, false) }
        }

        /// When closing the app: leaves the desktop before the window is destroyed.
        pub fn bye(&mut self) {
            let Some(n) = self.0.take() else { return };
            dismiss(&n.shared);
            unsafe {
                let app = hwnd(n.shared.app);
                if IsWindow(Some(app)).as_bool() { let _ = RemoveWindowSubclass(app, Some(watch), 1); let _ = ShowWindow(app, SW_HIDE); let _ = SetParent(app, None); repaint(&n.shared) }
            }
        }

        /// Follows changes of resolution, scale, displays and window order.
        pub fn follow(&mut self, win: &Window, ctx: &egui::Context) {
            let Some(n) = &self.0 else { return };
            if n.shared.moved.swap(false, Relaxed) && let Some(m) = pick(&hold(&n.shared.mon)) {
                place(hwnd(n.shared.app), n.shared.host(), &m, n.shared.away.load(Relaxed));
                *hold(&n.shared.at) = Some(m);
            }
            self.zoom(win, ctx);
        }
        /// A child window gets no scale notice: what's missing becomes zoom.
        fn zoom(&self, win: &Window, ctx: &egui::Context) {
            let Some(n) = &self.0 else { return };
            if let Some(m) = &*hold(&n.shared.at) {
                let z = n.zoom * m.dpi as f32 / 96. / win.scale_factor() as f32;
                if (ctx.zoom_factor() - z).abs() > 0.001 { ctx.set_zoom_factor(z) }
            }
        }

        pub fn look(&self) -> Look {
            let Some(n) = &self.0 else { return Look::default() };
            let fps = Some(n.shared.fps.load(Relaxed));
            let clear = hold(&n.shared.at).as_ref().map_or(MarginF32::default(), |m| {
                let k = 96. / m.dpi as f32 / n.zoom;
                let d = |a: i32, b: i32| (a - b).max(0) as f32 * k;
                MarginF32 { left: d(m.work[0], m.all[0]), top: d(m.work[1], m.all[1]), right: d(m.all[2], m.work[2]), bottom: d(m.all[3], m.work[3]) }
            });
            Look { fps, clear }
        }
        pub fn cmds(&self) -> Vec<Cmd> { self.0.as_ref().map_or(Vec::new(), |n| std::mem::take(&mut *hold(&n.shared.cmds))) }
        /// What the menu needs to know.
        pub fn tell(&self, playing: bool, update: bool, ambient: bool) {
            if let Some(n) = &self.0 { n.shared.playing.store(playing, Relaxed); n.shared.update.store(update, Relaxed); n.shared.ambient.store(ambient, Relaxed) }
        }
        /// Returns the new display's name, so it can be remembered.
        pub fn next_monitor(&mut self) -> Option<String> {
            let (n, v) = (self.0.as_ref()?, monitors());
            let now = hold(&n.shared.at).as_ref().and_then(|a| v.iter().position(|m| m.name == a.name)).unwrap_or(0);
            let name = v.get((now + 1) % v.len().max(1))?.name.clone();
            *hold(&n.shared.mon) = name.clone();
            n.shared.moved.store(true, Relaxed);
            n.shared.ctx.request_repaint();
            Some(name)
        }
    }

    /// Goes back to being an ordinary window, where it was (or centered, if that display is gone).
    fn restore(app: HWND, n: &Now, quiet: bool) {
        unsafe {
            let _ = RemoveWindowSubclass(app, Some(watch), 1);
            let _ = ShowWindow(app, SW_HIDE);
            let _ = SetParent(app, None);
            SetWindowLongPtrW(app, GWL_STYLE, n.style & !(WS_VISIBLE.0 as isize));
            SetWindowLongPtrW(app, GWL_EXSTYLE, n.ex);
            veil(app, quiet);
            let (mut r, bar) = (n.rect, RECT { bottom: n.rect.top + 40, ..n.rect });
            if MonitorFromRect(&bar, MONITOR_DEFAULTTONULL).is_invalid() && let Some(m) = pick("") {
                let (w, h) = ((r.right - r.left).min(m.work[2] - m.work[0]), (r.bottom - r.top).min(m.work[3] - m.work[1]));
                r.left = (m.work[0] + m.work[2] - w) / 2; r.top = (m.work[1] + m.work[3] - h) / 2;
                (r.right, r.bottom) = (r.left + w, r.top + h);
            }
            let _ = SetWindowPos(app, Some(HWND_TOP), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_FRAMECHANGED);
            let _ = ShowWindow(app, if quiet { SW_SHOWNA } else { SW_SHOW });
            if !quiet { let _ = SetForegroundWindow(app); }
        }
        repaint(&n.shared);
    }
    /// Asks Explorer to redraw the real wallpaper where the room was. In the new layout the DWM already takes care
    /// of it, and meddling there would make Explorer redo the WorkerW.
    fn repaint(s: &Shared) {
        if s.icons == 0 { unsafe { let _ = RedrawWindow(Some(hwnd(s.parent)), None, None, RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN); } }
    }
    fn dismiss(s: &Shared) {
        let h = hwnd(s.tray.swap(0, Relaxed));
        if !h.is_invalid() { unsafe { let _ = Shell_NotifyIconW(NIM_DELETE, &icon(h)); let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)); } }
    }

    // MARK: - icon near the clock

    /// What only the icon's thread uses.
    struct Desk { s: Arc<Shared>, added: Cell<bool>, locked: Cell<bool>, dark: Cell<bool>, born: u32, heard: Cell<Instant>, alpha: Cell<u8> }
    thread_local! { static DESK: RefCell<Option<Desk>> = const { RefCell::new(None) } }

    impl Shared {
        fn host(&self) -> Host { Host { parent: hwnd(self.parent), icons: (self.icons != 0).then(|| hwnd(self.icons)) } }
        fn push(&self, c: Cmd) { hold(&self.cmds).push(c); self.ctx.request_repaint() }
    }

    fn tray(s: Arc<Shared>) {
        unsafe {
            let me: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: me, lpszClassName: TRAY, ..Default::default() });
            // top-level and hidden: a message-only window doesn't hear TaskbarCreated
            let Ok(h) = CreateWindowExW(WS_EX_TOOLWINDOW, TRAY, w!(""), WS_POPUP, 0, 0, 0, 0, None, None, Some(me), None) else { return };
            DESK.with(|d| *d.borrow_mut() = Some(Desk { s: s.clone(), added: false.into(), locked: false.into(), dark: false.into(), heard: Instant::now().into(), alpha: Cell::new(if s.away.load(Relaxed) { 0 } else { 255 }), born: RegisterWindowMessageW(w!("TaskbarCreated")) }));
            s.tray.store(h.0 as _, Relaxed);
            let _ = WTSRegisterSessionNotification(h, NOTIFY_FOR_THIS_SESSION);
            let power = RegisterPowerSettingNotification(HANDLE(h.0), &GUID_CONSOLE_DISPLAY_STATE, DEVICE_NOTIFY_WINDOW_HANDLE);
            SetTimer(Some(h), 1, 500, None);
            tick(h);
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).as_bool() { let _ = TranslateMessage(&m); DispatchMessageW(&m); }
            if let Ok(p) = power { let _ = UnregisterPowerSettingNotification(p); }
        }
    }

    fn desk<T>(f: impl FnOnce(&Desk) -> T) -> Option<T> { DESK.with(|d| d.try_borrow().ok().and_then(|d| d.as_ref().map(f))) }

    unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        unsafe {
            match msg {
                WM_TIMER if wp.0 == FADE => step(h),
                WM_TIMER | WM_DISPLAYCHANGE | WM_SETTINGCHANGE => tick(h),
                ICON => if matches!(lp.0 as u32 & 0xffff, WM_CONTEXTMENU | NIN_SELECT | NIN_KEYSELECT) { menu(h) },
                COME_BACK => { desk(|d| d.s.push(Cmd::Leave)); return LRESULT(1) }
                WM_WTSSESSION_CHANGE => { desk(|d| match wp.0 as u32 { WTS_SESSION_LOCK => d.locked.set(true), WTS_SESSION_UNLOCK => d.locked.set(false), _ => {} }); tick(h) }
                WM_POWERBROADCAST => {
                    if wp.0 as u32 == PBT_POWERSETTINGCHANGE && lp.0 != 0 {
                        let p = &*(lp.0 as *const POWERBROADCAST_SETTING);
                        if p.PowerSetting == GUID_CONSOLE_DISPLAY_STATE { desk(|d| d.dark.set(p.Data[0] == 0)); }
                    }
                    tick(h);
                    return LRESULT(1);
                }
                WM_DESTROY => { let _ = WTSUnRegisterSessionNotification(h); let _ = Shell_NotifyIconW(NIM_DELETE, &icon(h)); PostQuitMessage(0) }
                m if desk(|d| d.born == m) == Some(true) => { desk(|d| d.added.set(false)); tick(h) } // new taskbar
                _ => return DefWindowProcW(h, msg, wp, lp),
            }
        }
        LRESULT(0)
    }

    fn icon(h: HWND) -> NOTIFYICONDATAW { NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: h, uID: 1, ..Default::default() } }
    fn add_icon(h: HWND) -> bool {
        let mut d = icon(h);
        d.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP;
        d.uCallbackMessage = ICON;
        for (o, c) in d.szTip.iter_mut().zip("Discko".encode_utf16()) { *o = c }
        unsafe {
            let size = |m| GetSystemMetrics(m);
            // 1 is the icon build.rs puts in the executable
            d.hIcon = GetModuleHandleW(None).ok()
                .and_then(|m| LoadImageW(Some(m.into()), PCWSTR(1 as _), IMAGE_ICON, size(SM_CXSMICON), size(SM_CYSMICON), LR_SHARED).ok())
                .map_or_else(|| LoadIconW(None, IDI_APPLICATION).unwrap_or_default(), |i| HICON(i.0));
            if !Shell_NotifyIconW(NIM_ADD, &d).as_bool() { return false }
            d.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            let _ = Shell_NotifyIconW(NIM_SETVERSION, &d);
        }
        true
    }

    fn menu(h: HWND) {
        let Some(s) = desk(|d| d.s.clone()) else { return };
        let all = [Cmd::PlayPause, Cmd::Next, Cmd::Previous, Cmd::NextMonitor, Cmd::Ambient, Cmd::Leave, Cmd::Update, Cmd::Quit];
        unsafe {
            let Ok(m) = CreatePopupMenu() else { return };
            let add = |c: Cmd, t: &str| { let i = all.iter().position(|x| *x == c).unwrap_or(0) + 1; let _ = AppendMenuW(m, MF_STRING, i, &HSTRING::from(base::tr(t))); };
            let line = || { let _ = AppendMenuW(m, MF_SEPARATOR, 0, None); };
            add(Cmd::PlayPause, if s.playing.load(Relaxed) { "Pausar" } else { "Tocar" });
            add(Cmd::Next, "Próxima");
            add(Cmd::Previous, "Anterior");
            line();
            if monitors().len() > 1 { add(Cmd::NextMonitor, "Mover para o próximo monitor") }
            add(Cmd::Ambient, "Papel de parede só com música");
            if s.ambient.load(Relaxed) { let i = all.iter().position(|x| *x == Cmd::Ambient).unwrap_or(0) + 1; CheckMenuItem(m, i as u32, MF_CHECKED.0); }
            add(Cmd::Leave, "Sair do papel de parede");
            line();
            if s.update.load(Relaxed) { add(Cmd::Update, "Atualização disponível") }
            add(Cmd::Quit, "Fechar o Discko");
            let mut p = POINT::default();
            let _ = GetCursorPos(&mut p);
            let _ = SetForegroundWindow(h); // without this the menu doesn't close when clicking outside
            let n = TrackPopupMenu(m, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, p.x, p.y, None, h, None).0 as usize;
            let _ = PostMessageW(Some(h), WM_NULL, WPARAM(0), LPARAM(0));
            let _ = DestroyMenu(m);
            if n > 0 && let Some(&c) = all.get(n - 1) { s.push(c) }
        }
    }

    /// Twice a second: does the window still exist, is it in place, and can anyone see it?
    fn tick(h: HWND) {
        let Some((s, hidden)) = desk(|d| {
            if !d.added.get() { d.added.set(add_icon(h)) }
            (d.s.clone(), d.locked.get() || d.dark.get())
        }) else { return };
        let app = hwnd(s.app);
        if !unsafe { IsWindow(Some(app)) }.as_bool() { return }
        let mon = hold(&s.mon).clone();
        let Some(m) = pick(&mon) else { return }; // nenhum monitor ligado
        heed(h, &s, app, &m);
        let away = s.away.load(Relaxed);
        let same = hold(&s.at).as_ref() == Some(&m);
        if !same || !settled(app, s.host(), &m, away) { s.moved.store(true, Relaxed); s.ctx.request_repaint() }
        let mut p = SYSTEM_POWER_STATUS::default();
        let _ = unsafe { GetSystemPowerStatus(&mut p) };
        // on screen all day, 30 frames are enough for the record and cost a third of 60; on battery, fewer still
        let fps = if hidden || away || covered(&m) { 0 } else if p.SystemStatusFlag == 1 { 15 } else if p.ACLineStatus == 0 { 24 } else { 30 };
        if s.fps.swap(fps, Relaxed) != fps { s.ctx.request_repaint() }
    }

    /// A short pause or a song change doesn't take the room away.
    const PATIENCE: Duration = Duration::from_secs(20);
    const FADE: usize = 2;

    /// The room comes in with the music and leaves some time after it.
    fn heed(h: HWND, s: &Shared, app: HWND, m: &Mon) {
        let stay = !s.ambient.load(Relaxed) || s.playing.load(Relaxed);
        let away = desk(|d| { if stay { d.heard.set(Instant::now()) } !stay && (s.away.load(Relaxed) || d.heard.get().elapsed() >= PATIENCE) }).unwrap_or(false);
        if away == s.away.load(Relaxed) { return }
        if s.icons != 0 {
            // while leaving, keeps drawing until gone: the last step is what sets `away`
            if !away { s.away.store(false, Relaxed) }
            unsafe { SetTimer(Some(h), FADE, 16, None); }
        } else {
            s.away.store(away, Relaxed);
            place(app, s.host(), m, away);
            repaint(s);
        }
    }
    /// One step of the fade: 0.8 s to come in, 1.2 s to leave.
    fn step(h: HWND) {
        let Some((s, done)) = desk(|d| {
            let stay = !d.s.ambient.load(Relaxed) || d.s.playing.load(Relaxed);
            if stay { d.heard.set(Instant::now()) }
            let on = stay || (d.heard.get().elapsed() < PATIENCE && !d.s.away.load(Relaxed));
            let a = if on { d.alpha.get().saturating_add(5) } else { d.alpha.get().saturating_sub(3) };
            d.alpha.set(a);
            (d.s.clone(), a == if on { 255 } else { 0 })
        }) else { return };
        let app = hwnd(s.app);
        if unsafe { IsWindow(Some(app)) }.as_bool() { fade(app, desk(|d| d.alpha.get()).unwrap_or(255)) }
        if done {
            unsafe { let _ = KillTimer(Some(h), FADE); }
            s.away.store(desk(|d| d.alpha.get()) == Some(0), Relaxed);
            tick(h);
        }
    }

    /// Do other windows cover the display's whole free area?
    fn covered(m: &Mon) -> bool {
        unsafe extern "system" fn each(h: HWND, out: LPARAM) -> BOOL {
            if let Some(r) = solid(h) { unsafe { &mut *(out.0 as *mut Vec<[i32; 4]>) }.push(r) }
            true.into()
        }
        let mut v: Vec<[i32; 4]> = Vec::new();
        unsafe { let _ = EnumWindows(Some(each), LPARAM(&mut v as *mut _ as isize)); }
        blanketed(m.work, &v)
    }
    /// The rectangle of a window that really covers what's behind it; transparent layers and Explorer itself don't count.
    fn solid(h: HWND) -> Option<[i32; 4]> {
        unsafe {
            if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() { return None }
            let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
            if ex & WS_EX_TRANSPARENT.0 != 0 { return None }
            if ex & WS_EX_LAYERED.0 != 0 {
                let (mut a, mut f) = (255u8, LAYERED_WINDOW_ATTRIBUTES_FLAGS(0));
                if GetLayeredWindowAttributes(h, None, Some(&mut a), Some(&mut f)).is_err() || f.contains(LWA_COLORKEY) || (f.contains(LWA_ALPHA) && a < 250) { return None }
            }
            let mut cloaked = 0u32;
            let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4);
            if cloaked != 0 || matches!(class(h).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") { return None }
            let mut r = RECT::default();
            if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, size_of::<RECT>() as u32).is_err() { r = rect(h) }
            Some(arr(r))
        }
    }

    // MARK: - when Explorer goes down

    /// Marks the copy that opens in place of this one: it waits for the single instance lock instead of giving up.
    pub const HEIR: &str = "DISCKO_RETURN";

    /// When Explorer restarts it destroys child windows, and eframe doesn't survive without its own. So the app opens again
    /// right here; the new copy remembers it was the wallpaper and waits for the desktop to return.
    unsafe extern "system" fn watch(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
        if msg == WM_DESTROY {
            if unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) } == 0 && let Ok(exe) = std::env::current_exe() {
                let _ = std::process::Command::new(exe).env(HEIR, "1").spawn();
            }
            std::process::exit(0);
        }
        unsafe { DefSubclassProc(h, msg, wp, lp) }
    }
}

#[cfg(test)]
mod tests {
    use super::blanketed;

    #[test]
    fn stops_only_when_everything_is_covered() {
        let area = [0, 0, 1920, 1032];
        assert!(!blanketed(area, &[]));
        assert!(blanketed(area, &[[-8, -8, 1928, 1040]])); // maximizada
        assert!(blanketed(area, &[[0, 0, 960, 1032], [960, 0, 1920, 1032]])); // side by side
        assert!(!blanketed(area, &[[0, 0, 960, 1032], [1060, 0, 1920, 1032]])); // a gap is left
        assert!(!blanketed(area, &[[1920, 0, 3840, 1080]])); // on the other display
    }
}
