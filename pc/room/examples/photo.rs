//! Tries the room out with made-up songs.
//!   photo --covers <folder> --theme noite --size 1440x900 --state playing --png output.png   takes a photo and quits
//!   photo … --measure 10                                                                    counts the frames per second
//! States: playing, paused, lyrics, nocover, empty, long. Others: --wait s, --scale n, --swap (changes song, theme and size by itself).
//! Room details: --decor toca=verde,madeira=clara,clima=neve,luz_abajur=-60,tom_abajur=40; --then … switches to these midway.
use base::*;
use eframe::egui;
use room::{Decor, Room, View};
use std::{collections::HashMap, sync::Arc, time::{Duration, Instant}};

struct Photo { room: Room, a: HashMap<String, String>, now: Playback, covers: Vec<Pixels>, shelf: Vec<(Item, Option<Pixels>)>, verses: Vec<Verse>, born: Instant, frames: u32, spent: f64, worst: f64, last: Instant, mark: Option<(Instant, u32)>, gap: f64, asked: bool, step: u64, theme: String, mouse: u32, beat: Instant }

fn cover(i: usize, dir: Option<&String>) -> Pixels {
    if let Some(p) = dir.and_then(|d| image::open(format!("{d}/cover{i}.png")).ok()) { return Arc::new(p.resize(512, 512, image::imageops::FilterType::Triangle).into_rgba8()) }
    let c = [[214, 92, 48], [30, 96, 110], [120, 40, 70], [70, 120, 60], [90, 50, 130], [60, 90, 150], [190, 150, 90]][i % 7];
    Arc::new(image::RgbaImage::from_fn(400, 400, |x, y| {
        let ring = ((x as f32 - 200.).hypot(y as f32 - 200.) / 18.) as u32 % 2 == 0 && (x as f32 - 200.).hypot(y as f32 - 200.) < 130.; let k = if ring { 1.35 } else { 1. - y as f32 / 900. };
        image::Rgba([(c[0] as f32 * k).min(255.) as u8, (c[1] as f32 * k).min(255.) as u8, (c[2] as f32 * k).min(255.) as u8, 255])
    }))
}

impl Photo {
    fn new(ctx: &egui::Context, a: HashMap<String, String>) -> Self {
        fonts(ctx); let state = a.get("state").map_or("playing", |s| s); let covers: Vec<_> = (0..7).map(|i| cover(i, a.get("covers"))).collect();
        let names = ["Maré Baixa", "Sol das Seis", "Jardim de Inverno", "Neon Tropical"];
        let shelf = names.iter().enumerate().map(|(i, n)| (Item { uri: format!("x:{i}"), title: n.to_string(), subtitle: "Banda Exemplo".into(), ..Default::default() }, Some(covers[i + 1].clone()))).collect();
        let long = state == "long";
        let track = Track { key: "x".into(), title: if long { "Uma música de nome bem comprido que não cabe em duas linhas da capa do disco de jeito nenhum".into() } else { "Fim de Tarde".into() }, artist: "Banda Exemplo".into(), album: "Maré Alta".into(), art: Art::None, duration_ms: 240000 };
        let now = Playback { track: (state != "empty").then_some(track), playing: !["paused", "empty"].contains(&state), position_ms: 110000, at: Instant::now(), app: "Spotifast".into(), ..Default::default() };
        let lines = ["A tarde cai devagar na janela", "e o rádio toca a nossa canção", "Fica mais um pouco, que a noite é bela", "tem lua cheia no meu violão", "", "Amanhã a gente vê o que faz"];
        let verses = if ["lyrics", "words"].contains(&state) { (0..60).map(|i| Verse { at_ms: i * 4000, text: lines[i as usize % 6].into() }).collect() } else { vec![] };
        let t = Instant::now(); let theme = a.get("theme").cloned().unwrap_or("noite".into());
        Self { room: Room::default(), a, now, covers, shelf, verses, born: t, frames: 0, spent: 0., worst: 0., last: t, mark: None, gap: 0., asked: false, step: 0, theme, mouse: 0, beat: t }
    }
}

impl eframe::App for Photo {
    /// `--mouse x,y` puts a fake mouse there; `--click` clicks once.
    fn raw_input_hook(&mut self, _: &egui::Context, i: &mut egui::RawInput) {
        let Some((x, y)) = self.a.get("mouse").and_then(|m| m.split_once(',')) else { return }; let pos = egui::pos2(x.parse().unwrap(), y.parse().unwrap());
        i.events.retain(|e| !matches!(e, egui::Event::PointerMoved(_) | egui::Event::PointerGone | egui::Event::PointerButton { .. }));
        if self.born.elapsed().as_secs_f64() < 2. { return } self.mouse += 1; i.events.push(egui::Event::PointerMoved(pos));
        if self.a.contains_key("click") && (self.mouse == 5 || self.mouse == 6) { i.events.push(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: self.mouse == 5, modifiers: Default::default() }) }
    }
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        // `--pace 144`: without waiting for the display (which may be off), a frame every 1/144 s
        if let Some(hz) = self.a.get("pace").and_then(|s| s.parse::<f64>().ok()) { let left = 1. / hz - self.beat.elapsed().as_secs_f64(); if left > 0. { std::thread::sleep(Duration::from_secs_f64(left)) } self.beat = Instant::now() }
        let begin = Instant::now(); let ctx = ui.ctx().clone(); let age = self.born.elapsed().as_secs_f64(); let state = self.a.get("state").cloned().unwrap_or_default();
        if let Some(z) = self.a.get("scale").and_then(|s| s.parse().ok()) { ctx.set_pixels_per_point(z) }
        if self.a.contains_key("swap") && age as u64 / 2 != self.step {
            self.step = age as u64 / 2; let i = self.step as usize; let t = self.now.track.get_or_insert_default(); (t.key, t.title) = (format!("x{i}"), format!("Música {i}"));
            self.now.position_ms = 0; self.now.at = Instant::now(); self.theme = ["noite", "neve", "neon", "manha", "cidade", "capa", "chuva", "dourada", "entardecer"][i / 2 % 9].into();
            if i % 5 == 4 { ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(900. + 40. * (i % 9) as f32, 700.))) }
        }
        let c = if state == "nocover" || state == "empty" { None } else { Some(self.covers[self.step as usize % 7].clone()) };
        // `none`: just the window, without the room, to know what the frame itself costs
        if state == "none" { ui.painter().rect_filled(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(50. + (age as f32 * 60.) % 200., 50.)), 0., egui::Color32::RED); ctx.request_repaint() }
        let pack = self.a.get("pack").and_then(|p| room::pack::Pack::open(std::path::Path::new(p)).ok().map(Arc::new))
            .or_else(|| room::stock_packs().iter().find(|p| p.id == self.theme || format!("tema:{}", p.id) == self.theme).cloned());
        let act = if state == "none" { room::Act::None } else { self.room.show(ui, &View { now: &self.now, cover: c, shelf: &self.shelf, theme: &self.theme, pack, keep_plate: false, demo: false, decor: self.a.get("then").filter(|_| age > 3.).or(self.a.get("decor")).map_or(Decor::default(), |l| { let mut d = Decor::default(); for (k, v) in l.split(',').filter_map(|p| p.split_once('=')) { d.set(k, v) } d }), verses: &self.verses, fps: None, clear: Default::default() }) };
        if act != room::Act::None { println!("{act:?}") }
        self.spent += begin.elapsed().as_secs_f64(); self.worst = self.worst.max(begin.elapsed().as_secs_f64()); self.frames += 1;
        if let Some((_, n)) = self.mark && self.frames > n + 1 { self.gap = self.gap.max(self.last.elapsed().as_secs_f64()) } self.last = Instant::now();
        let wait: f64 = self.a.get("wait").and_then(|s| s.parse().ok()).unwrap_or(6.);
        if let Some(png) = self.a.get("png") {
            if age > wait && !self.asked {
                self.asked = true; let (png, c) = (png.clone(), ctx.clone());
                ctx.request_screenshot(move |i| {
                    let [w, h] = i.resolution(); image::RgbaImage::from_raw(w as u32, h as u32, i.pixels().iter().flat_map(|c| c.to_array()).collect()).unwrap().save(png).unwrap();
                    c.send_viewport_cmd(egui::ViewportCommand::Close); c.request_repaint();
                });
            }
            ctx.request_repaint_after(Duration::from_secs_f64((wait - age).max(0.02)));
        }
        if let Some(secs) = self.a.get("measure").and_then(|s| s.parse::<f64>().ok()) {
            match self.mark {
                None if age > wait => { self.mark = Some((Instant::now(), self.frames)); (self.spent, self.worst, self.gap) = (0., 0., 0.); ctx.request_repaint_after(Duration::from_secs_f64(secs)) }
                None => ctx.request_repaint_after(Duration::from_secs_f64((wait - age).max(0.01))),
                Some((t, n)) if t.elapsed().as_secs_f64() >= secs => {
                    let (s, f) = (t.elapsed().as_secs_f64(), self.frames - n);
                    let line = format!("{} {}: {:.1} frames/s in {s:.1} s; room per frame {:.3} ms, worst {:.2} ms; longest gap {:.1} ms\n", self.theme, state, f as f64 / s, self.spent / f.max(1) as f64 * 1000., self.worst * 1000., self.gap * 1000.);
                    print!("{line}"); if let Some(p) = self.a.get("output") { std::fs::write(p, line).unwrap() } ctx.send_viewport_cmd(egui::ViewportCommand::Close)
                }
                _ => {}
            }
        }
    }
}

/// System font with a weight axis, when there is one; otherwise, the regular and the bold.
fn fonts(ctx: &egui::Context) {
    let mut f = egui::FontDefinitions::default(); let mut add = |name: &str, paths: &[&str], family: egui::FontFamily| for p in paths { if let Ok(b) = std::fs::read(p) {
        f.font_data.insert(name.into(), Arc::new(egui::FontData::from_owned(b))); let rest = f.families.get(&egui::FontFamily::Proportional).cloned().unwrap_or_default(); let l = f.families.entry(family).or_insert(rest); l.insert(0, name.into()); return
    } };
    add("regular", &["/System/Library/Fonts/SFNS.ttf", "C:/Windows/Fonts/SegUIVar.ttf", "C:/Windows/Fonts/segoeui.ttf", "/usr/share/fonts/truetype/ubuntu/Ubuntu[wdth,wght].ttf", "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"], egui::FontFamily::Proportional);
    if !std::path::Path::new("/System/Library/Fonts/SFNS.ttf").exists() {
        add("semi", &["C:/Windows/Fonts/seguisb.ttf", "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf"], egui::FontFamily::Name("Semibold".into()));
        add("bold", &["C:/Windows/Fonts/segoeuib.ttf", "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf"], egui::FontFamily::Name("Bold".into()));
    }
    ctx.set_fonts(f);
}

fn main() -> eframe::Result {
    let mut a = HashMap::new(); let mut it = std::env::args().skip(1).peekable();
    while let Some(k) = it.next() { let v = if it.peek().is_some_and(|n| !n.starts_with("--")) { it.next().unwrap() } else { String::new() }; a.insert(k.trim_start_matches("--").to_string(), v); }
    let (w, h) = a.get("size").and_then(|s| s.split_once('x')).map_or((1440., 900.), |(w, h)| (w.parse().unwrap(), h.parse().unwrap()));
    let mut o = eframe::NativeOptions { viewport: egui::ViewportBuilder::default().with_inner_size([w, h]).with_position([0., 0.]).with_decorations(false).with_active(false), ..Default::default() };
    if a.contains_key("pace") { o.glow_options.vsync = false }
    if a.contains_key("full") { o.viewport = o.viewport.with_fullscreen(true) }
    #[cfg(target_os = "macos")]
    { o.event_loop_builder = Some(Box::new(|b| { use winit::platform::macos::*; b.with_activation_policy(ActivationPolicy::Accessory).with_activate_ignoring_other_apps(false); })); }
    eframe::run_native("Discko: room test", o, Box::new(|c| Ok(Box::new(Photo::new(&c.egui_ctx, a)))))
}
