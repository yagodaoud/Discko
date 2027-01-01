//! Full screen. On Windows it is just a borderless window one pixel taller than the display: at the exact size, the OpenGL
//! driver takes over the screen in exclusive mode, and then screenshots, recording and the Windows volume overlay stop working.
use winit::window::Window;

#[derive(Default)]
pub struct Full {
    #[cfg(windows)]
    now: Option<Now>,
}

#[cfg(windows)]
struct Now {
    /// Place, size and whether it was maximized, to go back.
    back: (winit::dpi::PhysicalPosition<i32>, winit::dpi::PhysicalSize<u32>, bool),
    /// The display is in use.
    over: (winit::dpi::PhysicalPosition<i32>, winit::dpi::PhysicalSize<u32>),
}

#[cfg(not(windows))]
impl Full {
    pub fn on(&self, win: &Window) -> bool {
        win.fullscreen().is_some()
    }
    pub fn enter(&mut self, win: &Window) {
        win.set_fullscreen(Some(winit::window::Fullscreen::Borderless(win.current_monitor())));
    }
    pub fn leave(&mut self, win: &Window) {
        win.set_fullscreen(None);
    }
    pub fn follow(&mut self, _: &Window) {}
}

#[cfg(windows)]
impl Full {
    pub fn on(&self, _: &Window) -> bool {
        self.now.is_some()
    }

    /// Takes the display where the window is.
    pub fn enter(&mut self, win: &Window) {
        use winit::platform::windows::{CornerPreference, WindowExtWindows};
        let Some(mon) = win.current_monitor() else { return };
        if self.now.is_none() {
            let max = win.is_maximized();
            if max {
                win.set_maximized(false);
            }
            let at = win.outer_position().unwrap_or(mon.position());
            self.now = Some(Now { back: (at, win.inner_size(), max), over: (mon.position(), mon.size()) });
            win.set_decorations(false);
            win.set_corner_preference(CornerPreference::DoNotRound);
            taskbar(win, true);
        }
        self.cover(win, &mon);
    }

    fn cover(&mut self, win: &Window, mon: &winit::monitor::MonitorHandle) {
        let (at, size) = (mon.position(), mon.size());
        if let Some(n) = &mut self.now {
            n.over = (at, size);
        }
        win.set_outer_position(at);
        let _ = win.request_inner_size(winit::dpi::PhysicalSize::new(size.width, size.height + 1));
    }

    pub fn leave(&mut self, win: &Window) {
        use winit::platform::windows::{CornerPreference, WindowExtWindows};
        let Some(n) = self.now.take() else { return };
        taskbar(win, false);
        win.set_corner_preference(CornerPreference::Default);
        win.set_decorations(true);
        let _ = win.request_inner_size(n.back.1);
        win.set_outer_position(n.back.0);
        if n.back.2 {
            win.set_maximized(true);
        }
    }

    /// Follows the display if its resolution changes.
    pub fn follow(&mut self, win: &Window) {
        let Some(n) = &self.now else { return };
        if let Some(mon) = win.current_monitor()
            && (mon.position(), mon.size()) != n.over
        {
            self.cover(win, &mon);
        }
    }
}

/// Tells the taskbar to stay behind, even when another window is in use.
#[cfg(windows)]
fn taskbar(win: &Window, full: bool) {
    use windows::Win32::{
        Foundation::HWND,
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
        UI::Shell::{ITaskbarList2, TaskbarList},
    };
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let Ok(h) = win.window_handle() else { return };
    let RawWindowHandle::Win32(h) = h.as_raw() else { return };
    // winit already started COM on this thread (drag and drop)
    unsafe {
        if let Ok(bar) = CoCreateInstance::<_, ITaskbarList2>(&TaskbarList, None, CLSCTX_INPROC_SERVER)
            && bar.HrInit().is_ok()
        {
            let _ = bar.MarkFullscreenWindow(HWND(h.hwnd.get() as _), full);
        }
    }
}
