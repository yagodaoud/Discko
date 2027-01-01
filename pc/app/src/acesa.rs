//! Tela acesa: em tela cheia e com música, o sistema não apaga a tela, como num player de filme.
//! Uma linha própria segura e solta, porque o D-Bus pode demorar e o Windows guarda o pedido por linha.
use std::{sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel}, time::Duration};

/// De quanto em quanto tempo olha a tomada e o bloqueio. Só com a tela pedida.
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

/// O que se pede ao sistema.
trait Hold {
    /// Na tomada e sem bloqueio.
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
            refused = !held; // sistema sem esse serviço: não insiste até a próxima vez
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
            // 0 é bateria; 255 é "não sei", como num computador de mesa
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

    /// Com a tela de bloqueio na frente, a área de trabalho que recebe o teclado é outra e não abre para a gente.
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
                // sem o serviço antigo, o portal; 8 é "não considere a pessoa ausente"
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

    /// A bateria do computador está gastando? A do mouse ou do fone (`scope` Device) não conta.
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
        panic!("{:?} em vez de {want:?}", f.log.lock().unwrap());
    }

    #[test]
    fn segura_tocando_e_solta_na_pausa_na_bateria_e_ao_sair() {
        let (tx, f, t) = go(true);
        tx.send(true).unwrap();
        until(&f, &["segura"]);
        tx.send(false).unwrap();
        until(&f, &["segura", "solta"]);
        tx.send(true).unwrap();
        until(&f, &["segura", "solta", "segura"]);
        f.ok.store(false, SeqCst); // saiu da tomada ou bloqueou
        until(&f, &["segura", "solta", "segura", "solta"]);
        f.ok.store(true, SeqCst);
        until(&f, &["segura", "solta", "segura", "solta", "segura"]);
        drop(tx);
        t.join().unwrap();
        until(&f, &["segura", "solta", "segura", "solta", "segura", "solta"]);
    }

    #[test]
    fn nao_insiste_com_sistema_que_recusa() {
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
    fn so_a_bateria_do_computador_conta() {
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

    /// À mão: `cargo test -p app de_verdade -- --ignored --nocapture`, olhando `powercfg /requests` ou o D-Bus enquanto isso.
    #[test]
    #[ignore]
    fn de_verdade() {
        let mut s = real::Screen::default();
        println!("pode: {}", s.allowed());
        println!("segurou: {}", s.hold());
        std::thread::sleep(Duration::from_secs(6));
        s.release();
        println!("soltou");
        std::thread::sleep(Duration::from_secs(4));
    }
}
