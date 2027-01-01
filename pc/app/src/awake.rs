//! Awake screen: in full screen with music playing, the system keeps the display on, like a movie player.
//! A thread of its own holds and releases it, because D-Bus may be slow and Windows keeps the request per thread.
use std::{sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel}, time::Duration};

/// How often it checks the power adapter and the lock. Only while the screen is being held.
const LOOK: Duration = Duration::from_secs(5);

#[derive(Default)]
pub struct Awake {
    tx: Option<Sender<bool>>,
    last: bool,
}

impl Awake {
    pub fn want(&mut self, on: bool) {
        if on == self.last {
            return;
        }
        self.last = on;
        let tx = self.tx.get_or_insert_with(|| {
            let (tx, rx) = channel();
            let _ = std::thread::Builder::new().name("discko-awake".into()).spawn(move || run(rx, LOOK, real::Screen::default()));
            tx
        });
        let _ = tx.send(on);
    }
}

/// What is asked of the system.
trait Hold {
    /// Plugged in and not locked.
    fn allowed(&mut self) -> bool;
    fn hold(&mut self) -> bool;
    fn release(&mut self);
}

fn run(rx: Receiver<bool>, every: Duration, mut screen: impl Hold) {
    let (mut want, mut held, mut refused) = (false, false, false);
    loop {
        let heard = if want { rx.recv_timeout(every) } else { rx.recv().map_err(|_| RecvTimeoutError::Disconnected) };
        match heard {
            Ok(on) => (want, refused) = (on, false),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        let on = want && !refused && screen.allowed();
        if on && !held {
            held = screen.hold();
            refused = !held; // a system without this service: don't insist until next time
        } else if !on && held {
            screen.release();
            held = false;
        }
    }
    if held {
        screen.release();
    }
}

#[cfg(windows)]
mod real {
    use windows::Win32::System::{Power::*, StationsAndDesktops::*};

    #[derive(Default)]
    pub struct Screen;

    impl super::Hold for Screen {
        fn allowed(&mut self) -> bool {
            let mut p = SYSTEM_POWER_STATUS::default();
            // 0 is battery; 255 is "don't know", as on a desktop computer
            let battery = unsafe { GetSystemPowerStatus(&mut p) }.is_ok() && p.ACLineStatus == 0;
            !battery && !locked()
        }
        fn hold(&mut self) -> bool {
            unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED).0 != 0 }
        }
        fn release(&mut self) {
            unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
        }
    }

    /// With the lock screen in front, the desktop that gets the keyboard is another one and won't open for us.
    fn locked() -> bool {
        match unsafe { OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_SWITCHDESKTOP) } {
            Ok(d) => {
                let _ = unsafe { CloseDesktop(d) };
                false
            }
            Err(_) => true,
        }
    }
}

#[cfg(target_os = "linux")]
mod real {
    use std::{collections::HashMap, path::Path, time::Duration};
    use zbus::{Connection, DynamicType, Message, OwnedObjectPath, Variant, block_on, connection::Builder, export::serde::Serialize};

    const SAVER: [&str; 3] = ["org.freedesktop.ScreenSaver", "/org/freedesktop/ScreenSaver", "org.freedesktop.ScreenSaver"];
    const PORTAL: [&str; 3] = ["org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop", "org.freedesktop.portal.Inhibit"];
    const WHY: &str = "Music playing in full screen";

    enum Held { Saver(u32), Portal(OwnedObjectPath) }

    #[derive(Default)]
    pub struct Screen { con: Option<Connection>, held: Option<Held> }

    impl Screen {
        fn call<B: Serialize + DynamicType>(&mut self, to: [&str; 3], method: &str, body: &B) -> Option<Message> {
            if self.con.is_none() {
                self.con = block_on(Builder::session().method_timeout(Duration::from_secs(2)).build()).ok();
            }
            block_on(self.con.as_ref()?.call_method(Some(to[0]), to[1], Some(to[2]), method, body)).ok()
        }
    }

    impl super::Hold for Screen {
        fn allowed(&mut self) -> bool {
            let locked = self.call(SAVER, "GetActive", &()).and_then(|m| m.body().deserialize::<bool>().ok()).unwrap_or(false);
            !locked && !discharging(Path::new("/sys/class/power_supply"))
        }
        fn hold(&mut self) -> bool {
            self.held = self.call(SAVER, "Inhibit", &("Discko", WHY)).and_then(|m| m.body().deserialize().ok()).map(Held::Saver);
            if self.held.is_none() {
                // without the old service, the portal; 8 is "don't consider the person away"
                let how = HashMap::from([("reason", Variant::from(WHY))]);
                self.held = self.call(PORTAL, "Inhibit", &("", 8u32, how)).and_then(|m| m.body().deserialize().ok()).map(Held::Portal);
            }
            self.held.is_some()
        }
        fn release(&mut self) {
            match self.held.take() {
                Some(Held::Saver(cookie)) => { self.call(SAVER, "UnInhibit", &(cookie,)); }
                Some(Held::Portal(path)) => { self.call([PORTAL[0], path.as_str(), "org.freedesktop.portal.Request"], "Close", &()); }
                None => {}
            }
        }
    }

    /// Is the computer's battery draining? The mouse's or the headphones' (`scope` Device) doesn't count.
    pub fn discharging(dir: &Path) -> bool {
        let read = |p: &Path, f: &str| std::fs::read_to_string(p.join(f)).unwrap_or_default().trim().to_string();
        std::fs::read_dir(dir).into_iter().flatten().flatten().any(|e| {
            let p = e.path();
            read(&p, "type") == "Battery" && read(&p, "scope") != "Device" && read(&p, "status") == "Discharging"
        })
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod real {
    #[derive(Default)]
    pub struct Screen;
    impl super::Hold for Screen {
        fn allowed(&mut self) -> bool { false }
        fn hold(&mut self) -> bool { false }
        fn release(&mut self) {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex, atomic::{AtomicBool, Ordering::SeqCst}};

    #[derive(Clone)]
    struct Fake { ok: Arc<AtomicBool>, works: bool, log: Arc<Mutex<Vec<&'static str>>> }
    impl Hold for Fake {
        fn allowed(&mut self) -> bool { self.ok.load(SeqCst) }
        fn hold(&mut self) -> bool { self.log.lock().unwrap().push("segura"); self.works }
        fn release(&mut self) { self.log.lock().unwrap().push("solta"); }
    }
    fn go(works: bool) -> (Sender<bool>, Fake, std::thread::JoinHandle<()>) {
        let f = Fake { ok: Arc::new(true.into()), works, log: Default::default() };
        let (tx, rx) = channel();
        let g = f.clone();
        (tx, f, std::thread::spawn(move || run(rx, Duration::from_millis(10), g)))
    }
    fn until(f: &Fake, want: &[&str]) {
        for _ in 0..300 {
            if *f.log.lock().unwrap() == want { return; }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("{:?} instead of {want:?}", f.log.lock().unwrap());
    }

    #[test]
    fn holds_while_playing_and_releases_on_pause_battery_and_exit() {
        let (tx, f, t) = go(true);
        tx.send(true).unwrap();
        until(&f, &["segura"]);
        tx.send(false).unwrap();
        until(&f, &["segura", "solta"]);
        tx.send(true).unwrap();
        until(&f, &["segura", "solta", "segura"]);
        f.ok.store(false, SeqCst); // unplugged or locked
        until(&f, &["segura", "solta", "segura", "solta"]);
        f.ok.store(true, SeqCst);
        until(&f, &["segura", "solta", "segura", "solta", "segura"]);
        drop(tx);
        t.join().unwrap();
        until(&f, &["segura", "solta", "segura", "solta", "segura", "solta"]);
    }

    #[test]
    fn does_not_insist_when_the_system_refuses() {
        let (tx, f, t) = go(false);
        tx.send(true).unwrap();
        until(&f, &["segura"]);
        std::thread::sleep(Duration::from_millis(80));
        drop(tx);
        t.join().unwrap();
        until(&f, &["segura"]);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn only_the_computer_battery_counts() {
        let dir = std::env::temp_dir().join(format!("discko-bateria-{}", std::process::id()));
        let put = |n: &str, l: &[(&str, &str)]| { let d = dir.join(n); std::fs::create_dir_all(&d).unwrap(); for (f, v) in l { std::fs::write(d.join(f), format!("{v}\n")).unwrap(); } };
        assert!(!real::discharging(&dir));
        put("mouse", &[("type", "Battery"), ("scope", "Device"), ("status", "Discharging")]);
        put("AC", &[("type", "Mains"), ("online", "1")]);
        put("BAT0", &[("type", "Battery"), ("status", "Charging")]);
        assert!(!real::discharging(&dir));
        put("BAT0", &[("type", "Battery"), ("status", "Discharging")]);
        assert!(real::discharging(&dir));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// By hand: `cargo test -p app for_real -- --ignored --nocapture`, watching `powercfg /requests` or D-Bus meanwhile.
    #[test]
    #[ignore]
    fn for_real() {
        let mut s = real::Screen::default();
        println!("allowed: {}", s.allowed());
        println!("held: {}", s.hold());
        std::thread::sleep(Duration::from_secs(6));
        s.release();
        println!("released");
        std::thread::sleep(Duration::from_secs(4));
    }
}
