//! Full Theme Editor UI in egui — functional port of `mac/Editor.swift`.
//! Live room preview + interactive piece markers on the left; 3-step panel (Foto / Peças / Salvar) on the right.

use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

use base::{Art, Item, Pixels, Playback, Track, Verse, tr};
use egui::{
    Align2, Area, Color32, ColorImage, CornerRadius, CursorIcon, Event, Id, Key, Layout as UiLayout,
    Order, Painter, Pos2, Rect, ScrollArea, Sense, Shape, Stroke, StrokeKind, TextureHandle,
    TextureOptions, Ui, Vec2, pos2, vec2,
};
use room::{
    Catalog, Decor, Room, View,
    arm,
    fit::{SCREEN_H, ABOVE},
    pack::{self, Disc, Layout, Oval, Pack, quad},
    prompt::{Order as PromptOrder, Part, guide_image, guide_row},
    zip::Zip,
};

use crate::{
    fonts,
    icons::{self, Icon},
    platform::{self, DialogKind},
    theme,
};

const DRAFT_ID: &str = "rascunho";
const PANEL_W: f32 = 324.0;

pub enum EditorOutcome {
    /// Stay open.
    Open,
    /// Close the editor cleanly.
    Close,
    /// Saved and requested switching the main room to `"tema:<id>"` (stays open unless closed).
    UseTheme(String),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Grip {
    part: Part,
    n: usize,
    i: usize,
}

struct DragState {
    start_photo: Pos2,
    start_layout: Layout,
    body: Option<Part>,
    n: usize,
}

enum DialogPurpose {
    PickPhoto,
    ExportTheme(Pack),
    SaveGuidePng(image::RgbaImage),
}

pub struct Editor {
    pub pack: Pack,
    pub tall: bool,
    pub step: usize,
    pub part: Part,
    pub view_mode: usize,
    pub dirty: bool,
    pub confirm_close: bool,
    /// What `sample` was asked for.
    pub shown: Option<(&'static str, usize)>,
    ctrl_at: Option<Instant>,
    pasted_at: Option<Instant>,

    fresh: HashMap<String, Vec<u8>>,
    order: PromptOrder,
    more: bool,
    copied: HashSet<usize>,
    guessed: HashSet<bool>,
    drawing: Option<Vec<Pos2>>,
    past: Vec<Pack>,
    future: Vec<Pack>,
    tinted_at: Option<Instant>,
    looked: String,
    last_watch_poll: Instant,

    // Interactive stage & markers state
    pick: Option<Grip>,
    drag: Option<DragState>,
    near: Option<Part>,
    over_photo: Pos2,
    bare: bool,
    levels: HashMap<Part, f32>,
    glide: Option<(Layout, Instant)>,

    // Live room preview
    room: Room,
    sample_now: Playback,
    sample_cover: Pixels,
    sample_shelf: Vec<(Item, Option<Pixels>)>,
    sample_lyrics: Vec<Verse>,
    cached_pack: Option<Arc<Pack>>,
    keep_plate: bool,
    plate_rev: u64,

    // Thumbnails for wide/tall slots in Step 0
    slot_tex: HashMap<String, (u64, TextureHandle)>,
    color_popup: Option<Part>,
    clipboard_img_failed: bool,
    toast: Option<(String, bool, Instant)>,
    dialog_rx: Option<(DialogPurpose, mpsc::Receiver<Option<PathBuf>>)>,
}

impl Editor {
    pub fn new(initial: Option<Pack>) -> Self {
        let mut pack = initial.unwrap_or_default();
        let mut fresh = HashMap::new();
        if pack.stock {
            // Editing one of the app's stock themes starts a fresh user copy
            for n in pack.images() {
                if let Ok(b) = pack.read_file_bytes(&n) {
                    fresh.insert(n, b);
                }
            }
            pack.id.clear();
            pack.name.clear();
            pack.author.clear();
            pack.license.clear();
            pack.home = None;
            pack.stock = false;
            pack.embedded.clear();
        }
        if pack.id.is_empty() {
            pack.id = DRAFT_ID.to_string();
        }
        let tall = pack.wide.is_none() && pack.tall.is_some();
        let step = if pack.wide.is_none() && pack.tall.is_none() { 0 } else { 1 };
        let looked = pack.mark.clone();

        let sample_now = Playback {
            track: Some(Track {
                key: "editor".into(),
                title: tr("Nome da música").into(),
                artist: tr("Artista").into(),
                album: tr("Álbum").into(),
                art: Art::None,
                duration_ms: 3_600_000,
            }),
            playing: true,
            position_ms: 1_200_000,
            at: Instant::now(),
            volume: Some(70),
            shuffle: Some(false),
            repeat: Some(base::Repeat::Off),
            can_seek: false,
            app: String::new(),
            spotify: false,
        };
        let sample_cover = Catalog::sample_cover(0);
        let sample_shelf = (1..=8)
            .map(|i| {
                let item = Item {
                    title: i.to_string(),
                    subtitle: String::new(),
                    album: i.to_string(),
                    art: Art::None,
                    uri: String::new(),
                    kind: base::Kind::Track,
                    duration_ms: 0,
                };
                (item, Some(Catalog::sample_cover(i)))
            })
            .collect();
        let sample_lyrics = Catalog::sample_lyrics();

        let mut ed = Self {
            pack,
            tall,
            step,
            part: Part::Record,
            view_mode: 0,
            dirty: false,
            confirm_close: false,
            shown: None,
            ctrl_at: None,
            pasted_at: None,
            fresh,
            order: PromptOrder::default(),
            more: false,
            copied: HashSet::new(),
            guessed: HashSet::new(),
            drawing: None,
            past: Vec::new(),
            future: Vec::new(),
            tinted_at: None,
            looked,
            last_watch_poll: Instant::now(),
            pick: None,
            drag: None,
            near: None,
            over_photo: Pos2::ZERO,
            bare: false,
            levels: HashMap::new(),
            glide: None,
            room: Room::default(),
            sample_now,
            sample_cover,
            sample_shelf,
            sample_lyrics,
            cached_pack: None,
            keep_plate: false,
            plate_rev: 1,
            slot_tex: HashMap::new(),
            color_popup: None,
            clipboard_img_failed: false,
            toast: None,
            dialog_rx: None,
        };
        ed.load_pics();
        ed.sync_stage(false);
        ed
    }

    fn now(&self) -> Option<&Layout> {
        if self.tall { self.pack.tall.as_ref() } else { self.pack.wide.as_ref() }
    }

    fn set_now(&mut self, l: Option<Layout>) {
        if self.tall {
            self.pack.tall = l;
        } else {
            self.pack.wide = l;
        }
    }

    fn load_pics(&mut self) {
        self.pack.pics.clear();
        let names: Vec<String> = [self.pack.wide.as_ref(), self.pack.tall.as_ref()]
            .into_iter()
            .flatten()
            .map(|l| l.image.clone())
            .collect();
        for name in names {
            if let Some(bytes) = self.fresh.get(&name) {
                if let Some(img) = pack::decode_picture(bytes) {
                    self.pack.pics.insert(name, Arc::new(img.into_rgba8()));
                }
            } else if let Ok(bytes) = self.pack.read_file_bytes(&name) {
                if let Some(img) = pack::decode_picture(&bytes) {
                    self.pack.pics.insert(name, Arc::new(img.into_rgba8()));
                }
            }
        }
    }

    fn sync_stage(&mut self, keep_plate: bool) {
        if !keep_plate {
            self.plate_rev = self.plate_rev.wrapping_add(1);
        }
        self.keep_plate = keep_plate;
        if self.now().is_some() {
            let mut p = self.pack.clone();
            p.id = DRAFT_ID.to_string();
            // Inject fresh bytes into embedded map so room::bake can read them without touching disk
            for (k, v) in &self.fresh {
                p.embedded.insert(k.clone(), Arc::from(v.as_slice()));
            }
            self.cached_pack = Some(Arc::new(p));
        } else {
            self.cached_pack = None;
        }
    }

    fn say(&mut self, msg: impl Into<String>, bad: bool) {
        self.toast = Some((msg.into(), bad, Instant::now()));
    }

    fn remember(&mut self) {
        self.past.push(self.pack.clone());
        if self.past.len() > 80 {
            self.past.remove(0);
        }
        self.future.clear();
    }

    fn forget(&mut self) {
        if let Some(last) = self.past.last() {
            if last.wide == self.pack.wide && last.tall == self.pack.tall {
                self.past.pop();
            }
        }
    }

    fn undo(&mut self, back: bool) {
        let next = if back { self.past.pop() } else { self.future.pop() };
        let Some(p) = next else { return };
        if back {
            self.future.push(self.pack.clone());
        } else {
            self.past.push(self.pack.clone());
        }
        for (name, img) in &p.pics {
            let changed = self
                .pack
                .pics
                .get(name)
                .map_or(true, |cur| !Arc::ptr_eq(cur, img));
            if changed {
                if let Ok(j) = pack::encode_jpeg(img) {
                    self.fresh.insert(name.clone(), j);
                }
            }
        }
        self.pack = p;
        self.dirty = true;
        if self.now().is_none() {
            self.tall = !self.tall;
        }
        self.pick = None;
        self.drawing = None;
        self.sync_stage(false);
    }

    fn change(&mut self, keep_plate: bool, f: impl FnOnce(&mut Self)) {
        self.remember();
        f(self);
        self.dirty = true;
        self.sync_stage(keep_plate);
    }

    fn tint(&mut self, f: impl FnOnce(&mut Pack)) {
        let fresh_undo = self
            .tinted_at
            .map_or(true, |t| t.elapsed() > Duration::from_secs(1));
        if fresh_undo {
            self.remember();
        }
        self.tinted_at = Some(Instant::now());
        f(&mut self.pack);
        self.dirty = true;
        self.sync_stage(true);
    }

    fn edit_layout(&mut self, mut l: Layout, is_record: bool, is_pin: bool) {
        if is_record {
            l.disc.pin = None;
            if is_pin {
                self.guessed.remove(&self.tall);
            }
        }
        if is_record || self.part == Part::Cover {
            l.crop();
        }
        if !l.sane() {
            return;
        }
        self.set_now(Some(l));
        self.dirty = true;
        self.sync_stage(true);
    }

    fn make_disc(&self, o: Oval, from: &Disc, k: Option<f32>) -> Disc {
        let sz = self.now().map_or(vec2(2720., 1770.), |l| l.size());
        let k_use = k.or_else(|| if self.guessed.contains(&self.tall) { None } else { Some(from.k) });
        Disc::from_oval(o, k_use, sz, from.painted)
    }

    fn bytes_of(&self, name: &str) -> Result<Vec<u8>, String> {
        if let Some(b) = self.fresh.get(name) {
            return Ok(b.clone());
        }
        self.pack.read_file_bytes(name)
    }

    fn shares(&self) -> bool {
        if self.now().is_none() {
            return false;
        }
        !self
            .pack
            .images()
            .iter()
            .any(|n| self.bytes_of(n).map(|b| room::is_app_photo(&b)).unwrap_or(true))
    }

    fn take_photo(&mut self, raw: &[u8]) {
        let (j, img) = match pack::bring_picture(raw) {
            Ok(v) => v,
            Err(e) => return self.say(e, true),
        };
        let z = vec2(img.width() as f32, img.height() as f32);
        if z.x.max(z.y) / z.x.min(z.y).max(1.) > 3.5 {
            return self.say(
                tr("Essa foto é comprida demais. Use uma de até três vezes e meia."),
                true,
            );
        }

        self.remember();
        self.tall = z.y > z.x;
        let name = if self.tall { "tall.jpg" } else { "wide.jpg" }.to_string();
        self.fresh.insert(name.clone(), j);
        self.pack.pics.insert(name.clone(), Arc::clone(&img));

        let old = self.now().cloned();
        let start = Layout::fresh(z);
        let mut l = start.clone();
        let seen = l.read_photo(&img);

        if let Some(ref s) = seen {
            if let Some(ref clean) = s.image {
                if let Ok(cj) = pack::encode_jpeg(clean) {
                    self.fresh.insert(name.clone(), cj);
                    self.pack.pics.insert(name.clone(), Arc::clone(clean));
                }
            }
        }

        let mut o0 = old;
        if let Some(ref mut o) = o0 {
            if !self.tall && (o.h - SCREEN_H).abs() < 3. && z.y / z.x < 0.6 {
                let was = 2720. * z.y / z.x;
                o.shift(((was - o.h) * ABOVE).round());
                o.h = was;
            }
        }

        if seen.is_none()
            && o0
                .as_ref()
                .is_some_and(|o| (o.h / o.w() / (z.y / z.x) - 1.).abs() < 0.015)
        {
            let mut o = o0.unwrap();
            o.image = name.clone();
            self.set_now(Some(o));
            self.say(tr("Foto trocada."), false);
        } else {
            if !l.sane() {
                l = start.clone();
                l.disc.painted = true;
                l.post = true;
                l.blank = false;
                l.shelf_blank = false;
            }
            let painted = l.disc.painted;
            self.set_now(Some(l));
            if seen.as_ref().and_then(|s| s.record.as_ref()).is_none() {
                self.guessed.insert(self.tall);
            }
            if self.pack.wide.is_none() || self.pack.tall.is_none() {
                let pic = self.pack.pics.get(&name).cloned().unwrap_or_else(|| Arc::clone(&img));
                self.dress(&pic);
            }
            self.glide = Some((start, Instant::now()));
            let msg = if seen.is_some() {
                tr("Tudo no lugar.")
            } else if painted {
                tr("Sem toca-discos na foto: o app pinta um.")
            } else {
                tr("Encaixei o que achei. Confira.")
            };
            self.say(msg, false);
        }

        // Auto-extend wide 16:9 photos so they fit whole on 16:10 displays too
        if let Some(cur) = self.now().cloned() {
            if let Some(pic) = self.pack.pics.get(&name).cloned() {
                if let Some((nl, extended)) = cur.whole(&pic) {
                    if let Ok(ej) = pack::encode_jpeg(&extended) {
                        self.fresh.insert(name.clone(), ej);
                        self.pack.pics.insert(name, extended);
                        self.set_now(Some(nl));
                    }
                }
            }
        }

        if self.pack.source.is_empty() {
            self.pack.source = "ai".to_string();
        }
        self.dirty = true;
        self.step = 1;
        self.view_mode = 0;
        self.sync_stage(false);
    }

    fn apply_whole(&mut self) {
        let Some(l) = self.now().cloned() else { return };
        let Some(pic) = self.pack.pics.get(&l.image).cloned() else { return };
        let Some((mut nl, extended)) = l.whole(&pic) else { return };
        let Ok(j) = pack::encode_jpeg(&extended) else { return };
        nl.image = "wide.jpg".to_string();
        self.change(false, |s| {
            s.fresh.insert("wide.jpg".into(), j);
            s.pack.pics.insert("wide.jpg".into(), extended);
            s.set_now(Some(nl));
        });
    }

    fn dress(&mut self, img: &image::RgbaImage) {
        let (w, h) = (img.width() as usize, img.height() as usize);
        let mut sum_lum = 0u64;
        let mut sum_r = 0u64;
        let mut sum_g = 0u64;
        let mut sum_b = 0u64;
        let mut best_sat = -1.0f32;
        let mut best_col = [0xd8u8, 0xa8, 0x70];
        let step_x = (w / 16).max(1);
        let step_y = (h / 16).max(1);
        let mut n = 0u64;
        for y in (0..h).step_by(step_y) {
            for x in (0..w).step_by(step_x) {
                let p = img.get_pixel(x as u32, y as u32);
                let (r, g, b) = (p[0], p[1], p[2]);
                sum_r += r as u64;
                sum_g += g as u64;
                sum_b += b as u64;
                sum_lum += (r as u64 + g as u64 + b as u64) / 3;
                n += 1;
                let maxc = r.max(g).max(b) as f32;
                let minc = r.min(g).min(b) as f32;
                let sat = if maxc > 20. { (maxc - minc) / maxc } else { 0. };
                let score = sat * (0.5 + 0.5 * (maxc / 255.));
                if score > best_sat {
                    best_sat = score;
                    best_col = [r, g, b];
                }
            }
        }
        let n = n.max(1);
        let room_col = ((sum_r / n) as u32) << 16 | ((sum_g / n) as u32) << 8 | ((sum_b / n) as u32);
        let light_col = (best_col[0] as u32) << 16 | (best_col[1] as u32) << 8 | (best_col[2] as u32);
        self.pack.swatch = [light_col, room_col];
        self.pack.mood = if sum_lum / n > 128 { "day" } else { "night" }.to_string();
    }

    /// Ready for a picture (`--photo`).
    pub fn sample(from: &'static str, step: usize) -> Self {
        let mut e = Self::new(None);
        if !from.is_empty() {
            e.start_from_scene(from);
        }
        e.step = step;
        e.toast = None;
        e.shown = Some((from, step));
        e
    }

    fn start_from_scene(&mut self, scene_id: &str) {
        self.remember();
        let id = self.pack.id.clone();
        let name = self.pack.name.clone();
        let mut p = Pack::from_scene(scene_id, &id);
        p.name = name;
        p.author.clear();
        p.license.clear();
        p.home = None;
        for img_name in p.images() {
            if let Ok(b) = room::builtin_photo_bytes(scene_id, &img_name) {
                self.fresh.insert(img_name, b);
            }
        }
        self.pack = p;
        self.load_pics();
        self.guessed.clear();
        self.tall = false;
        self.dirty = true;
        self.step = 1;
        self.view_mode = 0;
        self.sync_stage(false);
    }

    fn ready(&mut self) -> Result<Pack, String> {
        let mut p = self.pack.clone();
        if p.wide.is_none() && p.tall.is_none() {
            return Err(tr("Escolha uma foto primeiro.").into());
        }
        p.name = p.name.trim().to_string();
        if p.name.is_empty() {
            self.step = 2;
            return Err(tr("Dê um nome ao tema.").into());
        }
        if p.id == DRAFT_ID {
            p.id = Catalog::id_for(&p.name);
        }
        p.wide = p.wide.map(|l| l.tidy());
        p.tall = p.tall.map(|l| l.tidy());
        let files = p.bundle(|n| self.bytes_of(n))?;
        let zip = Zip::parse(Zip::pack(&files))?;
        let _ = Pack::from_zip(&zip)?;
        Ok(p)
    }

    fn save(&mut self, catalog: &mut Catalog, use_theme: bool) -> Option<String> {
        let p = match self.ready() {
            Ok(p) => p,
            Err(e) => {
                self.say(e, true);
                return None;
            }
        };
        let saved = if let Some(home) = self.pack.home.clone().filter(|u| {
            u.parent()
                .and_then(|p| std::fs::canonicalize(p).ok())
                != std::fs::canonicalize(&catalog.home).ok()
        }) {
            // Working folder outside Discko's themes folder: only write theme.json + newly replaced images
            let files = match p.bundle(|n| self.bytes_of(n)) {
                Ok(f) => f,
                Err(e) => {
                    self.say(e, true);
                    return None;
                }
            };
            for (n, d) in files {
                if n == pack::FILE || self.fresh.contains_key(&n) {
                    if let Err(e) = std::fs::write(home.join(&n), d) {
                        self.say(e.to_string(), true);
                        return None;
                    }
                }
            }
            let out = match Pack::from_folder(&home) {
                Ok(o) => o,
                Err(e) => {
                    self.say(e, true);
                    return None;
                }
            };
            if use_theme {
                if let Err(e) = catalog.install(&home) {
                    self.say(e, true);
                    return None;
                }
            }
            out
        } else {
            let res = catalog.save(&p, |n| self.bytes_of(n));
            match res {
                Ok(arc) => (*arc).clone(),
                Err(e) => {
                    self.say(e, true);
                    return None;
                }
            }
        };

        let pics = self.pack.pics.clone();
        let out_id = saved.id.clone();
        self.pack = saved;
        self.pack.pics = pics;
        self.fresh.clear();
        self.dirty = false;
        self.looked = self.pack.mark.clone();
        self.sync_stage(true);
        self.say(tr("Tema salvo."), false);
        use_theme.then(|| format!("tema:{out_id}"))
    }

    fn spawn_dialog(&mut self, ctx: &egui::Context, kind: DialogKind, purpose: DialogPurpose) {
        if self.dialog_rx.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let wake = ctx.clone();
        std::thread::spawn(move || {
            let res = platform::run_dialog(kind);
            let _ = tx.send(res);
            wake.request_repaint();
        });
        self.dialog_rx = Some((purpose, rx));
    }

    fn poll_dialog(&mut self) {
        let Some((purpose, rx)) = self.dialog_rx.take() else { return };
        match rx.try_recv() {
            Ok(Some(path)) => match purpose {
                DialogPurpose::PickPhoto => match std::fs::read(&path) {
                    Ok(bytes) => self.take_photo(&bytes),
                    Err(_) => self.say(tr("Não consegui abrir essa imagem."), true),
                },
                DialogPurpose::ExportTheme(p) => {
                    match Catalog::export(&p, &path, |n| self.bytes_of(n)) {
                        Ok(()) => self.say(tr("Exportado."), false),
                        Err(e) => self.say(e, true),
                    }
                }
                DialogPurpose::SaveGuidePng(img) => {
                    match pack::encode_png(&img).and_then(|b| std::fs::write(&path, b).map_err(|e| e.to_string())) {
                        Ok(()) => {
                            self.copied.insert(1);
                            self.say(tr("Molde salvo."), false);
                        }
                        Err(e) => self.say(e, true),
                    }
                }
            },
            Ok(None) => {}
            Err(mpsc::TryRecvError::Empty) => {
                self.dialog_rx = Some((purpose, rx));
            }
            Err(mpsc::TryRecvError::Disconnected) => {}
        }
    }

    fn poll_external_folder(&mut self) {
        if self.last_watch_poll.elapsed() < Duration::from_millis(1500) {
            return;
        }
        self.last_watch_poll = Instant::now();
        let Some(home) = self.pack.home.clone() else { return };
        match Pack::from_folder(&home) {
            Ok(mut p) => {
                if p.mark != self.looked {
                    if self.dirty {
                        self.pack.mark = p.mark.clone();
                    } else {
                        let id = self.pack.id.clone();
                        p.id = id;
                        self.pack = p;
                        self.load_pics();
                    }
                    self.looked = self.pack.mark.clone();
                    self.sync_stage(false);
                    self.say(tr("A pasta do tema mudou. Já estou mostrando a versão nova."), false);
                }
            }
            Err(_) => {}
        }
    }

    fn has_part(p: Part, l: &Layout) -> bool {
        match p {
            Part::Light => l.light.is_some(),
            Part::Arm => l.arm.is_some(),
            Part::Shelf => !l.shelf.is_empty(),
            Part::Lyrics => l.lyrics.is_some(),
            Part::Front => !l.front.is_empty(),
            Part::Record | Part::Cover => true,
        }
    }

    fn toggle_part(&mut self, p: Part, on: bool) {
        self.part = p;
        let Some(l) = self.now().cloned() else { return };
        let f = Layout::fresh(l.size());
        self.change(p != Part::Shelf, |s| {
            let Some(mut cur) = s.now().cloned() else { return };
            match p {
                Part::Light => cur.light = if on { f.light } else { None },
                Part::Arm => {
                    cur.arm = if on {
                        Some(cur.disc.pull(cur.disc.at(1.12, -0.62, arm::H)))
                    } else {
                        None
                    };
                    cur.post = cur.disc.painted;
                }
                Part::Shelf => cur.shelf = if on { f.shelf } else { Vec::new() },
                Part::Lyrics => cur.lyrics = if on { f.lyrics } else { None },
                _ => {}
            }
            s.set_now(Some(cur));
        });
    }

    fn change_shelf_count(&mut self, delta: i32) {
        let Some(mut l) = self.now().cloned() else { return };
        let next = l.shelf.len() as i32 + delta;
        if !(1..=8).contains(&next) {
            return;
        }
        let n = next as usize;
        let rows: HashSet<i32> = l
            .shelf
            .iter()
            .map(|q| {
                let b = quad::bbox(q);
                (b.center().y / (b.height() * 0.5).max(1.)) as i32
            })
            .collect();
        if rows.len() == 1 && !l.shelf_blank {
            l.shelf = guide_row(&l.shelf, n);
        } else if delta < 0 {
            l.shelf.pop();
        } else if let Some(&last) = l.shelf.last() {
            let b = quad::bbox(&last);
            let gap = if l.shelf.len() > 1 {
                b.min.x - quad::bbox(&l.shelf[l.shelf.len() - 2]).min.x
            } else {
                b.width() * 1.12
            };
            let mut dx = gap;
            let mut dy = 0.0f32;
            if b.max.x + dx > l.w() {
                dx = quad::bbox(&l.shelf[0]).min.x - b.min.x;
                dy = b.height() * 1.15;
            }
            l.shelf.push(last.map(|pt| pos2(pt.x + dx, pt.y + dy)));
        }
        if l.sane() {
            self.change(true, |s| s.set_now(Some(l)));
        }
    }

    fn snap_selected(&mut self) {
        let Some(mut l) = self.now().cloned() else { return };
        let Some(img) = self.pack.pics.get(&l.image).cloned() else { return };
        let Some(sense) = room::fit::Sense::new(&img, &l) else { return };
        let was = l.clone();
        match self.part {
            Part::Record => {
                l.fit(&sense);
                l.disc.pin = None;
                l.crop();
            }
            Part::Cover => {
                if let Some(q) = sense.snap_quad(&l.sleeve) {
                    l.sleeve = q;
                    l.crop();
                }
            }
            Part::Shelf => {
                l.shelf = l
                    .shelf
                    .iter()
                    .map(|q| sense.snap_quad(q).unwrap_or(*q))
                    .collect();
            }
            _ => return,
        }
        if l == was {
            return self.say(tr("Já está encaixado."), false);
        }
        if !l.sane() {
            return self.say(tr("Não achei a borda. Chegue mais perto e tente de novo."), true);
        }
        if self.part == Part::Record {
            self.guessed.remove(&self.tall);
        }
        self.change(true, |s| s.set_now(Some(l)));
        self.glide = Some((was, Instant::now()));
        self.say(tr("Encaixado."), false);
    }

    fn hand_prompt_or_guide(&mut self, ctx: &egui::Context, idx: usize) {
        if idx == 0 {
            let txt = self.order.text();
            if platform::copy_clipboard_text(&txt).is_err() {
                ctx.copy_text(txt);
            }
            self.copied.insert(0);
            self.say(tr("Pedido copiado."), false);
        } else {
            let img = guide_image(self.order.tall, self.order.count);
            match platform::copy_clipboard_image(&img) {
                Ok(()) => {
                    self.clipboard_img_failed = false;
                    self.copied.insert(1);
                    self.say(tr("Molde copiado."), false);
                }
                Err(e) => {
                    self.clipboard_img_failed = true;
                    self.say(e, true);
                }
            }
        }
    }

    fn copy_fix_prompt(&mut self, ctx: &egui::Context, part: Part) {
        let txt = PromptOrder::fix(part);
        if platform::copy_clipboard_text(&txt).is_err() {
            ctx.copy_text(txt);
        }
        self.say(tr("Pedido copiado. Cole na sua IA junto com a foto."), false);
    }

    fn try_paste_photo(&mut self) -> bool {
        match platform::grab_clipboard_image() {
            Ok(bytes) => {
                self.take_photo(&bytes);
                true
            }
            Err(_) => false,
        }
    }

    /// Main frame entry point called by `DisckoApp` while the editor is open.
    pub fn show(&mut self, ui: &mut Ui, catalog: &mut Catalog) -> EditorOutcome {
        let ctx = ui.ctx().clone();
        self.poll_dialog();
        self.poll_external_folder();

        let mut outcome = EditorOutcome::Open;

        // Dropped image files onto editor
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .filter(|p| !p.as_os_str().is_empty())
                .collect()
        });
        let hovered_files = ctx.input(|i| !i.raw.hovered_files.is_empty());
        if let Some(path) = dropped.into_iter().next() {
            if let Ok(bytes) = std::fs::read(&path) {
                self.take_photo(&bytes);
            }
        }

        // Global editor shortcuts (`Ctrl+V`, `Ctrl+Z`, `Ctrl+Shift+Z`, `Ctrl+S`, Space, Arrows, Esc)
        let typing = ctx.egui_wants_keyboard_input();
        let mut req_paste = false;
        let mut req_undo: Option<bool> = None;
        let mut req_save = false;
        let mut req_esc = false;
        let mut nudge = Vec2::ZERO;

        // The window never delivers Ctrl+V as a key press: it arrives as pasted text or image. A file copied in
        // Explorer is neither, and then only the key's release shows up.
        let mut pasted = None;
        ctx.input(|i| {
            if i.modifiers.command || i.modifiers.ctrl {
                self.ctrl_at = Some(Instant::now());
            }
            for ev in &i.events {
                match ev {
                    _ if typing => {}
                    Event::PasteImage(img) => pasted = Some(Arc::clone(img)),
                    Event::Paste(_) => req_paste = true,
                    Event::Key { key: Key::V, pressed: false, .. } => {
                        let ctrl = self.ctrl_at.is_some_and(|t| t.elapsed() < Duration::from_millis(400));
                        req_paste |= ctrl && self.pasted_at.is_none_or(|t| t.elapsed() > Duration::from_secs(1));
                    }
                    _ => {}
                }
            }
            self.bare = !typing && i.key_down(Key::Space);
            for ev in &i.events {
                if let Event::Key {
                    key,
                    pressed: true,
                    repeat,
                    modifiers,
                    ..
                } = ev
                {
                    let cmd = modifiers.command || modifiers.ctrl;
                    if cmd && *key == Key::Z && !typing {
                        req_undo = Some(!modifiers.shift);
                    } else if cmd && *key == Key::Y && !typing {
                        req_undo = Some(false);
                    } else if cmd && *key == Key::S && !*repeat {
                        req_save = true;
                    } else if *key == Key::Escape && !*repeat {
                        req_esc = true;
                    } else if !typing && !cmd && self.step == 1 && self.view_mode == 0 {
                        let far = if modifiers.shift { 10.0 } else { 1.0 };
                        match key {
                            Key::ArrowLeft => nudge.x -= far,
                            Key::ArrowRight => nudge.x += far,
                            Key::ArrowUp => nudge.y -= far,
                            Key::ArrowDown => nudge.y += far,
                            _ => {}
                        }
                    }
                }
            }
        });

        if req_paste || pasted.is_some() {
            self.pasted_at = Some(Instant::now());
        }
        if let Some(img) = pasted {
            let rgba = image::RgbaImage::from_fn(img.width() as u32, img.height() as u32, |x, y| {
                image::Rgba(img[(x as usize, y as usize)].to_srgba_unmultiplied())
            });
            match pack::encode_png(&rgba) {
                Ok(bytes) => self.take_photo(&bytes),
                Err(e) => self.say(e, true),
            }
        } else if req_paste {
            if !self.try_paste_photo() {
                self.say(tr("Copie uma imagem primeiro."), true);
            }
        }
        if let Some(back) = req_undo {
            self.undo(back);
        }
        if req_save {
            self.save(catalog, false);
        }
        if req_esc {
            if self.confirm_close {
                self.confirm_close = false;
            } else if self.color_popup.is_some() {
                self.color_popup = None;
            } else if self.drawing.is_some() {
                self.drawing = None;
            }
        }
        if nudge != Vec2::ZERO {
            if let Some(l) = self.now().cloned() {
                self.remember();
                let body = if self.pick.is_none() { Some(self.part) } else { None };
                let n = self.pick.map_or(0, |g| g.n);
                self.apply_move(&l, nudge, body, n, false);
            }
        }

        // Layout: dark studio background, left stage + right 324px panel
        let full = ui.max_rect();
        ui.painter()
            .rect_filled(full, 0.0, Color32::from_rgb(23, 20, 19));

        let side_w = PANEL_W.min((full.width() * 0.42).max(280.0));
        let pad = 18.0;
        let stage_area = Rect::from_min_max(
            pos2(full.left() + pad, full.top() + pad),
            pos2((full.right() - side_w - pad).max(full.left() + 200.0), full.bottom() - pad),
        );
        let side_area = Rect::from_min_max(
            pos2(full.right() - side_w, full.top()),
            full.max,
        );

        // Draw stage on the left
        self.draw_stage(ui, &ctx, stage_area, hovered_files);

        // Draw right panel
        let mut panel_outcome = EditorOutcome::Open;
        self.draw_panel(ui, &ctx, side_area, catalog, &mut panel_outcome);
        if !matches!(panel_outcome, EditorOutcome::Open) {
            outcome = panel_outcome;
        }

        // Toast over stage
        if let Some((msg, bad, at)) = &self.toast {
            let dur = Duration::from_secs_f32(if *bad { 6.0 } else { 3.2 });
            if at.elapsed() >= dur {
                self.toast = None;
            } else {
                let rem = dur - at.elapsed();
                let alpha = if rem < Duration::from_millis(350) {
                    ctx.request_repaint();
                    rem.as_secs_f32() / 0.35
                } else {
                    ctx.request_repaint_after(rem - Duration::from_millis(350));
                    1.0
                };
                let bottom_pad = if self.now().is_some() && !self.tall { 56.0 } else { 18.0 };
                draw_editor_toast(&ctx, msg, *bad, alpha, stage_area, bottom_pad);
            }
        }

        // Unsaved changes confirmation modal
        if self.confirm_close {
            if let Some(res) = draw_close_modal(&ctx) {
                match res {
                    CloseChoice::Save => {
                        self.confirm_close = false;
                        if self.save(catalog, false).is_some() || !self.dirty {
                            outcome = EditorOutcome::Close;
                        }
                    }
                    CloseChoice::Discard => {
                        self.confirm_close = false;
                        self.dirty = false;
                        outcome = EditorOutcome::Close;
                    }
                    CloseChoice::Cancel => {
                        self.confirm_close = false;
                    }
                }
            }
        }

        outcome
    }

    fn draw_stage(&mut self, ui: &mut Ui, ctx: &egui::Context, area: Rect, drag_hover: bool) {
        let show_views = self.now().is_some() && !self.tall;
        if self.tall && self.view_mode > 0 {
            self.view_mode = 0;
        }
        let view_bar_h = if show_views { 48.0 } else { 0.0 };
        let frame_area = Rect::from_min_max(area.min, pos2(area.right(), area.bottom() - view_bar_h));

        let has_photo = self
            .now()
            .is_some_and(|l| self.pack.pics.contains_key(&l.image));

        if !has_photo || drag_hover {
            draw_dashed_rounded_rect(
                ui.painter(),
                frame_area.shrink(2.0),
                18.0,
                if drag_hover {
                    Color32::from_rgb(0xff, 0xb3, 0x40)
                } else {
                    Color32::from_white_alpha(64)
                },
            );
        }

        if !has_photo {
            // Empty stage ("Hello")
            let c = frame_area.center();
            let keycap = Rect::from_center_size(pos2(c.x, c.y - 72.0), vec2(120.0, 62.0));
            ui.painter().rect_filled(keycap, CornerRadius::same(18), Color32::from_white_alpha(22));
            ui.painter().rect_stroke(
                keycap,
                CornerRadius::same(18),
                Stroke::new(1.0, Color32::from_white_alpha(52)),
                StrokeKind::Inside,
            );
            ui.painter().text(
                keycap.center(),
                Align2::CENTER_CENTER,
                "Ctrl+V",
                fonts::semibold(22.0),
                Color32::from_white_alpha(242),
            );
            ui.painter().text(
                pos2(c.x, c.y - 12.0),
                Align2::CENTER_CENTER,
                tr("Cole uma foto"),
                fonts::semibold(24.0),
                Color32::from_white_alpha(242),
            );
            ui.painter().text(
                pos2(c.x, c.y + 18.0),
                Align2::CENTER_CENTER,
                tr("ou arraste para cá"),
                fonts::regular(13.5),
                Color32::from_white_alpha(128),
            );
            let btn_rect = Rect::from_center_size(pos2(c.x, c.y + 66.0), vec2(160.0, 36.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(btn_rect), |ui| {
                ui.centered_and_justified(|ui| {
                    if theme::pill_button(
                        ui,
                        "Escolher arquivo",
                        Some(Icon::Folder),
                        theme::PillStyle::Secondary,
                        34.0,
                    )
                    .clicked()
                    {
                        self.spawn_dialog(ctx, DialogKind::PickImage, DialogPurpose::PickPhoto);
                    }
                });
            });
            return;
        }

        let Some(l) = self.now().cloned() else { return };
        let z = match self.view_mode {
            1 => vec2(1512.0, 982.0),
            2 => vec2(1920.0, 1080.0),
            _ => l.size(),
        };
        let k = (frame_area.width() / z.x).min(frame_area.height() / z.y);
        let stage_size = vec2((z.x * k).round(), (z.y * k).round());
        let stage_rect = Rect::from_center_size(frame_area.center(), stage_size);

        // Live Room preview inside `stage_rect`
        ui.scope_builder(egui::UiBuilder::new().max_rect(stage_rect), |ui| {
            ui.set_clip_rect(stage_rect);
            let view = View {
                now: &self.sample_now,
                cover: Some(Arc::clone(&self.sample_cover)),
                shelf: &self.sample_shelf,
                theme: "tema:rascunho",
                pack: self.cached_pack.clone(),
                keep_plate: self.keep_plate,
                demo: true,
                decor: Decor::default(),
                verses: &self.sample_lyrics,
                fps: None,
                clear: egui::epaint::MarginF32::ZERO,
            };
            self.room.show(ui, &view);
        });

        // Markers overlay (when in "Foto" view mode and Space isn't held)
        if self.view_mode == 0 {
            self.draw_and_handle_marks(ui, ctx, stage_rect, &l);
        }

        // View switcher below stage (`Foto` / `Notebook` / `Monitor`)
        if show_views {
            let sw_rect = Rect::from_center_size(
                pos2(area.center().x, area.bottom() - 18.0),
                vec2(280.0, 32.0),
            );
            let labels = ["Foto", "Notebook", "Monitor"];
            if let Some(next) = segmented_pill(ui, sw_rect, "editor_looks", &labels, self.view_mode) {
                self.view_mode = next;
                self.pick = None;
                self.drawing = None;
            }
        }
    }

    fn draw_and_handle_marks(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        stage_rect: Rect,
        current: &Layout,
    ) {
        let k = stage_rect.width() / current.w().max(1.0);
        let to_view = |p: Pos2| pos2(stage_rect.left() + p.x * k, stage_rect.top() + p.y * k);
        let to_photo = |p: Pos2| pos2((p.x - stage_rect.left()) / k, (p.y - stage_rect.top()) / k);

        // Animate marker hover/selection glow + glide
        let mut animated = current.clone();
        if let Some((from, at)) = &self.glide {
            let x = (at.elapsed().as_secs_f32() / 0.6).clamp(0.0, 1.0);
            let t = 1.0 - (1.0 - x).powi(4);
            animated = Layout::mix(from, current, t);
            if x >= 1.0 {
                self.glide = None;
            } else {
                ctx.request_repaint();
            }
        }

        let mut busy = false;
        for p in Part::ALL {
            let aim = if self.step == 1 && p == self.part {
                1.0
            } else if Some(p) == self.near {
                0.85
            } else if self.step == 1 {
                0.3
            } else {
                0.0
            };
            let v = *self.levels.get(&p).unwrap_or(&0.0);
            let next = if (aim - v).abs() < 0.02 { aim } else { v + (aim - v) * 0.25 };
            if (next - v).abs() > 0.001 {
                busy = true;
            }
            self.levels.insert(p, next);
        }
        if busy {
            ctx.request_repaint();
        }

        // Interaction response covering stage_rect
        let resp = ui.interact(
            stage_rect,
            Id::unique("editor_marks"),
            Sense::click_and_drag(),
        );
        let shift = ctx.input(|i| i.modifiers.shift);

        if let Some(hp) = resp.hover_pos() {
            let pt = to_photo(hp);
            self.over_photo = pt;
            if self.drawing.is_some() {
                ctx.set_cursor_icon(CursorIcon::Crosshair);
            } else if self.drag.is_some() {
                ctx.set_cursor_icon(CursorIcon::Grabbing);
            } else {
                let h = hit_test(pt, current, self.part, k);
                self.near = h.map(|x| x.1);
                if let Some((_, p, _)) = h {
                    ctx.set_cursor_icon(if p == self.part {
                        CursorIcon::Grab
                    } else {
                        CursorIcon::PointingHand
                    });
                }
            }
        } else if self.drag.is_none() {
            self.near = None;
        }

        // Drawing mode clicks for `Part::Front`
        if self.drawing.is_some() {
            if resp.clicked() || resp.double_clicked() {
                if let Some(pos) = resp.interact_pointer_pos() {
                    let pt = to_photo(pos);
                    let mut d = self.drawing.take().unwrap_or_default();
                    let close_hit = d.len() > 2
                        && (d[0].distance(pt) * k < 12.0 || resp.double_clicked());
                    if close_hit {
                        self.change(true, |s| {
                            if let Some(mut cur) = s.now().cloned() {
                                if cur.front.len() < 12 {
                                    cur.front.push(d);
                                    s.set_now(Some(cur));
                                }
                            }
                        });
                    } else {
                        if d.len() < 300 {
                            d.push(pt);
                        }
                        self.drawing = Some(d);
                    }
                }
            }
        } else {
            // Normal selection + dragging
            if resp.is_pointer_button_down_on() && self.drag.is_none() {
                if let Some(pos) = resp.interact_pointer_pos() {
                    let pt = to_photo(pos);
                    if let Some((g, part, n)) = hit_test(pt, current, self.part, k) {
                        self.step = 1;
                        if self.part != part {
                            self.part = part;
                            self.drawing = None;
                        }
                        self.pick = g;
                        self.remember();
                        self.drag = Some(DragState {
                            start_photo: pt,
                            start_layout: current.clone(),
                            body: if g.is_none() { Some(part) } else { None },
                            n,
                        });
                    } else {
                        self.pick = None;
                    }
                }
            }
            if resp.dragged() {
                if let (Some(pos), Some(drag)) = (resp.interact_pointer_pos(), self.drag.as_ref()) {
                    let pt = to_photo(pos);
                    let delta = pt - drag.start_photo;
                    let base = drag.start_layout.clone();
                    let body = drag.body;
                    let n = drag.n;
                    ctx.set_cursor_icon(CursorIcon::Grabbing);
                    self.apply_move(&base, delta, body, n, shift);
                }
            }
            if resp.drag_stopped() || (!resp.is_pointer_button_down_on() && self.drag.is_some()) {
                if self.drag.take().is_some() {
                    self.forget();
                }
            }
        }

        if self.bare {
            return;
        }

        let painter = ui.painter().with_clip_rect(stage_rect);

        // Draw outlines, fill, crosshairs, labels and grips
        let mut draw_order: Vec<Part> = Part::ALL.into_iter().filter(|&p| p != self.part).collect();
        draw_order.push(self.part);

        for p in draw_order {
            let on = p == self.part;
            let v = *self.levels.get(&p).unwrap_or(&0.0);
            if v <= 0.01 {
                continue;
            }
            let base_col = p.color();
            let col = base_col.gamma_multiply(v);
            let all_shapes = part_shapes(p, &animated, k);

            for poly in &all_shapes {
                let pts: Vec<Pos2> = poly.iter().map(|&pt| to_view(pt)).collect();
                if on && p != Part::Record && pts.len() >= 3 {
                    // Translucent fill (works cleanly for convex quads; for front polygons, fan or convex)
                    if pts.len() == 4 {
                        painter.add(Shape::convex_polygon(
                            pts.clone(),
                            base_col.gamma_multiply(0.10 * v),
                            Stroke::NONE,
                        ));
                    }
                }
                let w = 1.0 + (v - 0.3).max(0.0) * 1.4;
                stroke_shadowed(&painter, &pts, col, w, true);
            }

            if on && p == Part::Record {
                let d = &animated.disc;
                let label_ring: Vec<Pos2> = (0..60)
                    .map(|i| {
                        let t = i as f32 / 30.0 * std::f32::consts::PI;
                        to_view(d.at(0.345 * t.cos(), 0.345 * t.sin(), 0.0))
                    })
                    .collect();
                stroke_dashed(&painter, &label_ring, col.gamma_multiply(0.8), 1.0, true);
                stroke_dashed(
                    &painter,
                    &[to_view(d.at(-1., 0., 0.)), to_view(d.at(1., 0., 0.))],
                    col.gamma_multiply(0.6),
                    1.0,
                    false,
                );
                stroke_dashed(
                    &painter,
                    &[to_view(d.at(0., -1., 0.)), to_view(d.at(0., 1., 0.))],
                    col.gamma_multiply(0.6),
                    1.0,
                    false,
                );
            }

            if v > 0.45 {
                if let Some(first_poly) = all_shapes.first() {
                    let vpts: Vec<Pos2> = first_poly.iter().map(|&pt| to_view(pt)).collect();
                    let min_x = vpts.iter().map(|pt| pt.x).fold(f32::INFINITY, f32::min);
                    let min_y = vpts.iter().map(|pt| pt.y).fold(f32::INFINITY, f32::min);
                    let alpha = ((v - 0.45) / 0.55).clamp(0.0, 1.0);
                    let label = tr(p.title());
                    let gal = painter.layout_no_wrap(
                        label.to_string(),
                        fonts::semibold(11.0),
                        Color32::from_black_alpha((220.0 * alpha) as u8),
                    );
                    let lw = gal.size().x + 12.0;
                    let lh = 17.0;
                    let lx = min_x.clamp(stage_rect.left() + 2.0, stage_rect.right() - lw - 2.0);
                    let ly = if min_y - stage_rect.top() > 22.0 {
                        min_y - 21.0
                    } else {
                        (min_y + 5.0).min(stage_rect.bottom() - lh - 2.0)
                    };
                    let lr = Rect::from_min_size(pos2(lx, ly), vec2(lw, lh));
                    painter.rect_filled(lr, CornerRadius::same(8), base_col.gamma_multiply(alpha));
                    painter.galley(pos2(lr.left() + 6.0, lr.top() + 1.5), gal, Color32::TRANSPARENT);
                }
            }

            if on {
                for (g, at) in part_grips(p, &animated) {
                    let vp = to_view(at);
                    let active = Some(g) == self.pick;
                    let r = if active { 7.5 } else { 6.0 };
                    painter.circle_filled(vp, r + 1.5, Color32::from_black_alpha((120.0 * v) as u8));
                    painter.circle_filled(vp, r, Color32::from_white_alpha((255.0 * v) as u8));
                    painter.circle_stroke(
                        vp,
                        r,
                        Stroke::new(if active { 3.2 } else { 2.4 }, base_col.gamma_multiply(v)),
                    );
                }
            }
        }

        // In-progress polygon for `Part::Front`
        if let Some(ref d) = self.drawing {
            if !d.is_empty() {
                let mut pts: Vec<Pos2> = d.iter().map(|&pt| to_view(pt)).collect();
                pts.push(to_view(self.over_photo));
                stroke_shadowed(&painter, &pts, Part::Front.color(), 2.0, false);
            }
            for (i, &pt) in d.iter().enumerate() {
                let vp = to_view(pt);
                let r = if i == 0 { 7.0 } else { 4.0 };
                let col = if i == 0 { Part::Front.color() } else { Color32::WHITE };
                painter.circle_filled(vp, r, col);
            }
        }
    }

    fn apply_move(&mut self, was: &Layout, d: Vec2, body: Option<Part>, n: usize, shift: bool) {
        let mut l = was.clone();
        let go = |p: Pos2| p + d;
        if let Some(b) = body {
            match b {
                Part::Light => l.light = was.light.map(go),
                Part::Arm => l.arm = was.arm.map(|p| was.disc.pull(go(p))),
                Part::Record => {
                    let mut o = was.disc.oval();
                    o.c = go(o.c);
                    let nd = self.make_disc(o, &was.disc, None);
                    l.turn(nd);
                }
                Part::Cover => l.sleeve = was.sleeve.map(go),
                Part::Shelf => {
                    if shift && n < l.shelf.len() {
                        l.shelf[n] = was.shelf[n].map(go);
                    } else {
                        l.shelf = was.shelf.iter().map(|q| q.map(go)).collect();
                    }
                }
                Part::Lyrics => l.lyrics = was.lyrics.map(|r| r.translate(d)),
                Part::Front => {
                    if n < l.front.len() {
                        l.front[n] = was.front[n].iter().map(|&p| go(p)).collect();
                    }
                }
            }
            self.edit_layout(l, b == Part::Record, false);
            return;
        }
        let Some(g) = self.pick else { return };
        match g.part {
            Part::Light => l.light = was.light.map(go),
            Part::Arm => l.arm = was.arm.map(|p| was.disc.pull(go(p))),
            Part::Cover => {
                if g.i < 4 {
                    l.sleeve[g.i] = go(was.sleeve[g.i]);
                }
            }
            Part::Shelf => {
                if g.n < l.shelf.len() && g.i < 4 {
                    l.shelf[g.n][g.i] = go(was.shelf[g.n][g.i]);
                }
            }
            Part::Front => {
                if g.n < l.front.len() && g.i < l.front[g.n].len() {
                    l.front[g.n][g.i] = go(was.front[g.n][g.i]);
                }
            }
            Part::Lyrics => {
                let Some(b) = was.lyrics else { return };
                let q = rect_corners(b);
                let p = go(q[g.i % 4]);
                let o = q[(g.i + 2) % 4];
                l.lyrics = Some(Rect::from_two_pos(p, o));
            }
            Part::Record => {
                let mut o = was.disc.oval();
                let (left, right, top, bot) = (o.left(), o.right(), o.top(), o.bottom());
                match g.i {
                    0 => {
                        let x = (left.x + d.x).min(right.x - 60.0);
                        o.c.x = (x + right.x) * 0.5;
                        o.w = (right.x - x) * 0.5;
                    }
                    1 => {
                        let x = (right.x + d.x).max(left.x + 60.0);
                        o.c.x = (x + left.x) * 0.5;
                        o.w = (x - left.x) * 0.5;
                    }
                    2 => {
                        let t = pos2(top.x + d.x, (top.y + d.y).min(bot.y - 12.0));
                        o.c = pos2((t.x + bot.x) * 0.5, (t.y + bot.y) * 0.5);
                        o.low = vec2((bot.x - t.x) * 0.5, (bot.y - t.y) * 0.5);
                    }
                    3 => {
                        let b = pos2(bot.x + d.x, (bot.y + d.y).max(top.y + 12.0));
                        o.c = pos2((top.x + b.x) * 0.5, (top.y + b.y) * 0.5);
                        o.low = vec2((b.x - top.x) * 0.5, (b.y - top.y) * 0.5);
                    }
                    _ => {
                        let k = Disc::depth(o, was.disc.cy + d.y);
                        let nd = self.make_disc(o, &was.disc, Some(k));
                        l.turn(nd);
                        self.edit_layout(l, true, true);
                        return;
                    }
                }
                let nd = self.make_disc(o, &was.disc, None);
                l.turn(nd);
                self.edit_layout(l, true, false);
                return;
            }
        }
        self.edit_layout(l, false, false);
    }

    fn draw_panel(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        rect: Rect,
        catalog: &mut Catalog,
        outcome: &mut EditorOutcome,
    ) {
        let p = ui.painter();
        p.rect_filled(rect, 0.0, Color32::from_rgb(20, 18, 18));
        p.line_segment(
            [rect.left_top(), rect.left_bottom()],
            Stroke::new(1.0, Color32::from_white_alpha(20)),
        );

        let inner = rect.shrink2(vec2(18.0, 14.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
            // Header: Back, title, Undo/Redo
            ui.horizontal(|ui| {
                if theme::icon_button(ui, 30.0, 16.0, Icon::Back, false, false, "Voltar").clicked() {
                    if self.dirty {
                        self.confirm_close = true;
                    } else {
                        *outcome = EditorOutcome::Close;
                    }
                }
                ui.label(
                    egui::RichText::new(tr("Editor de temas"))
                        .font(fonts::semibold(15.5))
                        .color(theme::TEXT_PRIMARY),
                );
                ui.with_layout(UiLayout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    ui.add_enabled_ui(!self.future.is_empty(), |ui| {
                        if theme::icon_button(ui, 28.0, 15.0, Icon::Redo, false, false, "Refazer (Ctrl+Shift+Z)")
                            .clicked()
                        {
                            self.undo(false);
                        }
                    });
                    ui.add_enabled_ui(!self.past.is_empty(), |ui| {
                        if theme::icon_button(ui, 28.0, 15.0, Icon::Undo, false, false, "Desfazer (Ctrl+Z)")
                            .clicked()
                        {
                            self.undo(true);
                        }
                    });
                });
            });

            ui.add_space(12.0);

            // Step selector: Foto / Peças / Salvar
            let cw = ui.available_width();
            let (sr, _) = ui.allocate_exact_size(vec2(cw, 34.0), Sense::hover());
            if let Some(next) = segmented_pill(ui, sr, "editor_steps", &["Foto", "Peças", "Salvar"], self.step) {
                self.step = next;
                self.drawing = None;
                self.color_popup = None;
            }

            ui.add_space(14.0);

            ScrollArea::vertical()
                .id_salt("editor_side_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 10.0;
                    let cw = ui.available_width();

                    if self.step == 1 && self.pack.wide.is_some() && self.pack.tall.is_some() {
                        let (r, _) = ui.allocate_exact_size(vec2(cw, 32.0), Sense::hover());
                        if let Some(i) = segmented_pill(ui, r, "editor_orient", &["Deitada", "Em pé"], usize::from(self.tall)) {
                            let nt = i == 1;
                            if nt != self.tall {
                                self.tall = nt;
                                self.pick = None;
                                self.drawing = None;
                                self.sync_stage(false);
                            }
                        }
                        ui.add_space(4.0);
                    }

                    match self.step {
                        0 => self.draw_step_photo(ui, ctx, cw),
                        1 => self.draw_step_pieces(ui, ctx, cw),
                        _ => self.draw_step_save(ui, ctx, cw, catalog, outcome),
                    }
                    ui.add_space(18.0);
                });
        });
    }

    fn draw_step_photo(&mut self, ui: &mut Ui, ctx: &egui::Context, cw: f32) {
        if self.now().is_some() {
            // Wide + Tall thumbnail slots
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                for is_tall in [false, true] {
                    let img_name = if is_tall {
                        self.pack.tall.as_ref().map(|l| l.image.clone())
                    } else {
                        self.pack.wide.as_ref().map(|l| l.image.clone())
                    };
                    let tex_id = img_name.as_deref().and_then(|n| self.ensure_slot_tex(ctx, n));
                    let w = if is_tall { 62.0 } else { (cw - 74.0).max(120.0) };
                    let h = 96.0;
                    let active = self.tall == is_tall && img_name.is_some();
                    let (r, resp) = ui.allocate_exact_size(vec2(w, h + 18.0), Sense::click());
                    let box_r = Rect::from_min_size(r.min, vec2(w, h));
                    if resp.hovered() {
                        ctx.set_cursor_icon(CursorIcon::PointingHand);
                    }
                    if let Some(tid) = tex_id {
                        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                        ui.painter().image(tid, box_r, uv, Color32::WHITE);
                        ui.painter().rect_stroke(
                            box_r,
                            CornerRadius::same(10),
                            Stroke::new(
                                if active { 2.5 } else { 1.0 },
                                if active {
                                    Color32::from_rgb(0xff, 0xb3, 0x40)
                                } else {
                                    Color32::from_white_alpha(40)
                                },
                            ),
                            StrokeKind::Inside,
                        );
                    } else {
                        ui.painter().rect_filled(box_r, CornerRadius::same(10), Color32::from_white_alpha(10));
                        draw_dashed_rounded_rect(ui.painter(), box_r.shrink(1.0), 10.0, Color32::from_white_alpha(64));
                        ui.painter().text(
                            box_r.center(),
                            Align2::CENTER_CENTER,
                            "+",
                            fonts::regular(22.0),
                            Color32::from_white_alpha(128),
                        );
                    }
                    ui.painter().text(
                        pos2(r.center().x, r.bottom() - 7.0),
                        Align2::CENTER_CENTER,
                        tr(if is_tall { "Em pé" } else { "Deitada" }),
                        fonts::regular(11.0),
                        if active { theme::TEXT_PRIMARY } else { theme::TEXT_SECONDARY },
                    );
                    if resp.clicked() {
                        if img_name.is_none() {
                            self.spawn_dialog(ctx, DialogKind::PickImage, DialogPurpose::PickPhoto);
                        } else if self.tall != is_tall {
                            self.tall = is_tall;
                            self.pick = None;
                            self.drawing = None;
                            self.sync_stage(false);
                        }
                    }
                }
            });

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if theme::pill_button(ui, "Colar foto  Ctrl+V", Some(Icon::Clipboard), theme::PillStyle::ActiveWhite, 32.0)
                    .clicked()
                {
                    if !self.try_paste_photo() {
                        self.say(tr("Copie uma imagem primeiro."), true);
                    }
                }
                if theme::pill_button(ui, "Arquivo", Some(Icon::Folder), theme::PillStyle::Secondary, 32.0)
                    .clicked()
                {
                    self.spawn_dialog(ctx, DialogKind::PickImage, DialogPurpose::PickPhoto);
                }
            });

            if self.now().is_some_and(|l| l.is_short()) {
                if theme::pill_button(ui, "Mostrar a foto inteira", None, theme::PillStyle::Secondary, 30.0)
                    .clicked()
                {
                    self.apply_whole();
                }
                ui.label(
                    egui::RichText::new(tr("Sua foto é mais larga que a tela do notebook. O app completa em cima e embaixo."))
                        .font(fonts::regular(11.5))
                        .color(theme::TEXT_SECONDARY),
                );
            }

            ui.add_space(6.0);
        }

        // Criar com IA
        ui.label(
            egui::RichText::new(tr("Criar com IA"))
                .font(fonts::semibold(17.0))
                .color(theme::TEXT_PRIMARY),
        );

        let prev_idea = self.order.idea.clone();
        egui::Frame::NONE
            .fill(Color32::from_white_alpha(18))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(egui::Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.add(
                    egui::TextEdit::multiline(&mut self.order.idea)
                        .desired_width(cw - 20.0)
                        .desired_rows(3)
                        .frame(egui::Frame::NONE)
                        .hint_text(tr("Um trem noturno na neve"))
                        .font(fonts::regular(13.0)),
                );
            });
        if self.order.idea.chars().count() > 1500 {
            self.order.idea = self.order.idea.chars().take(1500).collect();
        }
        if self.order.idea != prev_idea {
            self.copied.remove(&0);
        }

        let (or_r, _) = ui.allocate_exact_size(vec2(cw, 32.0), Sense::hover());
        if let Some(i) = segmented_pill(ui, or_r, "editor_order_orient", &["Deitada", "Em pé"], usize::from(self.order.tall)) {
            let nt = i == 1;
            if nt != self.order.tall {
                self.order.tall = nt;
                self.order.count = if nt { self.order.count.min(3) } else { self.order.count.max(4) };
                self.copied.clear();
            }
        }

        // Capas na prateleira stepper
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(tr("Capas na prateleira"))
                    .font(fonts::semibold(13.0))
                    .color(theme::TEXT_PRIMARY),
            );
            ui.with_layout(UiLayout::right_to_left(egui::Align::Center), |ui| {
                if let Some(d) = stepper(ui, self.order.count, 0, 8) {
                    self.order.count = (self.order.count as i32 + d).clamp(0, 8) as usize;
                    self.copied.clear();
                }
            });
        });

        // Step 1 & Step 2 beat buttons
        for (idx, title) in [(0, "Copiar pedido"), (1, "Copiar molde")] {
            if beat_button(ui, cw, idx + 1, tr(title), self.copied.contains(&idx)).clicked() {
                self.hand_prompt_or_guide(ctx, idx);
            }
        }

        if self.clipboard_img_failed {
            if theme::pill_button(ui, "Salvar molde PNG", Some(Icon::Folder), theme::PillStyle::Secondary, 30.0)
                .clicked()
            {
                let img = guide_image(self.order.tall, self.order.count);
                let name = if self.order.tall { "molde-em-pe.png" } else { "molde-deitada.png" }.to_string();
                self.spawn_dialog(ctx, DialogKind::SavePng(name), DialogPurpose::SaveGuidePng(img));
            }
        }

        let tip = tr("Cole os dois na sua IA e traga a foto com Ctrl+V. As capas saem rosa de propósito: a cor mostra ao app onde fica cada peça.");
        ui.label(
            egui::RichText::new(tip)
                .font(fonts::regular(11.5))
                .color(theme::TEXT_SECONDARY),
        );

        ui.add_space(6.0);

        // Start from a Discko scene
        egui::ComboBox::from_id_salt("editor_start_scene")
            .width(cw)
            .selected_text(tr("Partir de uma cena do Discko"))
            .show_ui(ui, |ui| {
                for (id, name) in [("manha", "Manhã"), ("noite", "Noite"), ("chuva", "Chuva")] {
                    if ui.selectable_label(false, tr(name)).clicked() {
                        self.start_from_scene(id);
                    }
                }
            });
    }

    fn draw_step_pieces(&mut self, ui: &mut Ui, ctx: &egui::Context, cw: f32) {
        let Some(l) = self.now().cloned() else {
            ui.label(
                egui::RichText::new(tr("Escolha uma foto primeiro."))
                    .font(fonts::regular(13.0))
                    .color(theme::TEXT_SECONDARY),
            );
            return;
        };

        // 7-part icon dock
        let (dock_r, _) = ui.allocate_exact_size(vec2(cw, 42.0), Sense::hover());
        let side = cw / Part::ALL.len() as f32;
        for (i, p) in Part::ALL.into_iter().enumerate() {
            let cell = Rect::from_min_size(pos2(dock_r.left() + i as f32 * side, dock_r.top()), vec2(side, 42.0));
            let resp = ui.interact(cell, Id::unique(("editor_dock", p.id())), Sense::click());
            let selected = p == self.part;
            let on = p == Part::Front || Self::has_part(p, &l);
            if resp.hovered() {
                ctx.set_cursor_icon(CursorIcon::PointingHand);
            }
            if selected {
                ui.painter().rect_filled(
                    cell.shrink(2.0),
                    CornerRadius::same(12),
                    p.color().gamma_multiply(0.22),
                );
            } else if resp.hovered() {
                ui.painter().rect_filled(
                    cell.shrink(2.0),
                    CornerRadius::same(12),
                    Color32::from_white_alpha(15),
                );
            }
            let alpha = if !on { 0.30 } else if selected { 1.0 } else { 0.78 };
            let ic_r = Rect::from_center_size(cell.center(), vec2(20.0, 20.0));
            icons::draw(ui.painter(), ic_r, part_icon(p), p.color().gamma_multiply(alpha));
            if resp.on_hover_text(tr(p.title())).clicked() {
                if self.view_mode > 0 {
                    self.view_mode = 0;
                }
                if self.part != p {
                    self.part = p;
                    self.drawing = None;
                    self.pick = None;
                    self.color_popup = None;
                }
            }
        }

        ui.add_space(4.0);

        // Part title + optional toggle
        let on = Self::has_part(self.part, &l);
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(tr(self.part.title()))
                    .font(fonts::semibold(20.0))
                    .color(theme::TEXT_PRIMARY),
            );
            if !self.part.needed() && self.part != Part::Front {
                ui.with_layout(UiLayout::right_to_left(egui::Align::Center), |ui| {
                    let mut val = on;
                    if theme::spotify_toggle(ui, &mut val).changed() {
                        self.toggle_part(self.part, val);
                    }
                });
            }
        });

        ui.label(
            egui::RichText::new(tr(self.part.help()))
                .font(fonts::regular(12.5))
                .color(theme::TEXT_SECONDARY),
        );

        if !on && self.part != Part::Front {
            return;
        }

        ui.add_space(4.0);

        let mut show_fit = false;
        match self.part {
            Part::Light => {
                let presets = [None, Some(0xffd9a0), Some(0xff7a4a), Some(0xff8ac4), Some(0xb79cff), Some(0x7cc7ff)];
                if let Some(c) = color_dots_row(ui, "Cor", &presets, self.pack.light, &mut self.color_popup, Part::Light) {
                    self.tint(|p| p.light = c);
                }
                let moods = ["day", "night", "rain"];
                let mi = moods.iter().position(|&m| m == self.pack.mood).unwrap_or(1);
                let (mr, _) = ui.allocate_exact_size(vec2(cw, 32.0), Sense::hover());
                if let Some(i) = segmented_pill(ui, mr, "editor_mood", &["Dia", "Noite", "Chuva"], mi) {
                    self.change(false, |s| s.pack.mood = moods[i].to_string());
                }
                let airs = ["none", "leaves", "rain"];
                let ai = airs.iter().position(|&a| a == self.pack.weather).unwrap_or(0);
                let (ar, _) = ui.allocate_exact_size(vec2(cw, 32.0), Sense::hover());
                if let Some(i) = segmented_pill(ui, ar, "editor_air", &["Parado", "Folhas", "Gotas"], ai) {
                    self.change(true, |s| s.pack.weather = airs[i].to_string());
                }
            }
            Part::Record => {
                let (rr, _) = ui.allocate_exact_size(vec2(cw, 32.0), Sense::hover());
                if let Some(i) = segmented_pill(
                    ui,
                    rr,
                    "editor_vinyl",
                    &["Vinil da foto", "Vinil do app"],
                    usize::from(l.disc.painted),
                ) {
                    self.change(true, |s| {
                        if let Some(mut cur) = s.now().cloned() {
                            cur.disc.painted = i == 1;
                            s.set_now(Some(cur));
                        }
                    });
                }
                show_fit = !l.disc.painted;
            }
            Part::Arm => {
                let (br, _) = ui.allocate_exact_size(vec2(cw, 32.0), Sense::hover());
                if let Some(i) = segmented_pill(
                    ui,
                    br,
                    "editor_arm_post",
                    &["Base da foto", "Base do app"],
                    usize::from(l.post),
                ) {
                    self.change(true, |s| {
                        if let Some(mut cur) = s.now().cloned() {
                            cur.post = i == 1;
                            s.set_now(Some(cur));
                        }
                    });
                }
            }
            Part::Cover => {
                let mut blank = l.blank;
                if simple_toggle_row(ui, "Luz da foto na capa", &mut blank) {
                    self.change(false, |s| {
                        if let Some(mut cur) = s.now().cloned() {
                            cur.blank = blank;
                            s.set_now(Some(cur));
                        }
                    });
                }
                show_fit = l.blank;
            }
            Part::Shelf => {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(tr("Capas"))
                            .font(fonts::semibold(13.0))
                            .color(theme::TEXT_PRIMARY),
                    );
                    ui.with_layout(UiLayout::right_to_left(egui::Align::Center), |ui| {
                        if let Some(d) = stepper(ui, l.shelf.len(), 1, 8) {
                            self.change_shelf_count(d);
                        }
                    });
                });
                let mut float = l.float;
                if simple_toggle_row(ui, "Flutuar de leve", &mut float) {
                    self.change(false, |s| {
                        if let Some(mut cur) = s.now().cloned() {
                            cur.float = float;
                            s.set_now(Some(cur));
                        }
                    });
                }
                let mut sb = l.shelf_blank;
                if simple_toggle_row(ui, "Luz da foto nas capas", &mut sb) {
                    self.change(false, |s| {
                        if let Some(mut cur) = s.now().cloned() {
                            cur.shelf_blank = sb;
                            s.set_now(Some(cur));
                        }
                    });
                }
                show_fit = l.shelf_blank;
            }
            Part::Lyrics => {
                let presets = [None, Some(0xffffff), Some(0xffc46b), Some(0xff9ecb), Some(0x9fd8ff), Some(0x231a14)];
                if let Some(c) = color_dots_row(ui, "Cor", &presets, self.pack.ink, &mut self.color_popup, Part::Lyrics) {
                    self.tint(|p| p.ink = c);
                }
            }
            Part::Front => {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                    let lbl = if self.drawing.is_none() { "Desenhar contorno" } else { "Cancelar" };
                    let ic = if self.drawing.is_none() { Icon::Front } else { Icon::Close };
                    if theme::pill_button(ui, lbl, Some(ic), theme::PillStyle::Secondary, 30.0).clicked() {
                        self.drawing = if self.drawing.is_none() { Some(Vec::new()) } else { None };
                    }
                    if !l.front.is_empty()
                        && theme::pill_button(ui, "Apagar", Some(Icon::Trash), theme::PillStyle::Ghost, 30.0).clicked()
                    {
                        self.change(true, |s| {
                            if let Some(mut cur) = s.now().cloned() {
                                cur.front.clear();
                                s.set_now(Some(cur));
                            }
                        });
                    }
                });
            }
        }

        // Action buttons: Encaixar / Consertar com IA
        let show_ai = !matches!(self.part, Part::Front | Part::Light);
        if show_fit || show_ai {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                if show_fit
                    && theme::pill_button(ui, "Encaixar", Some(Icon::Target), theme::PillStyle::ActiveWhite, 30.0)
                        .clicked()
                {
                    self.snap_selected();
                }
                if show_ai {
                    let lbl = if self.part == Part::Arm {
                        "Tirar o braço da foto"
                    } else {
                        "Consertar com IA"
                    };
                    if theme::pill_button(ui, lbl, Some(Icon::Wand), theme::PillStyle::Secondary, 30.0).clicked() {
                        self.copy_fix_prompt(ctx, self.part);
                    }
                }
            });
        }
    }

    fn draw_step_save(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        cw: f32,
        catalog: &mut Catalog,
        outcome: &mut EditorOutcome,
    ) {
        if single_line_field(ui, cw, "Nome do tema", &mut self.pack.name, 60) {
            self.dirty = true;
        }
        if single_line_field(ui, cw, "Seu nome ou apelido", &mut self.pack.author, 80) {
            self.dirty = true;
        }

        if theme::pill_button(ui, "Mais detalhes", None, theme::PillStyle::Ghost, 28.0).clicked() {
            self.more = !self.more;
        }

        if self.more {
            if single_line_field(ui, cw, "Seu site (https://…)", &mut self.pack.link, 200) {
                self.dirty = true;
            }
            let sources = [
                ("Gerada por IA", "ai"),
                ("Fotografia minha", "photo"),
                ("Desenho", "drawing"),
                ("Imagem 3D", "3d"),
                ("Mistura", "mixed"),
            ];
            let cur_src = sources
                .iter()
                .find(|(_, id)| *id == self.pack.source)
                .map_or("Gerada por IA", |(n, _)| *n);
            egui::ComboBox::from_id_salt("editor_source")
                .width(cw)
                .selected_text(tr(cur_src))
                .show_ui(ui, |ui| {
                    for (name, id) in sources {
                        if ui.selectable_label(self.pack.source == id, tr(name)).clicked() {
                            self.pack.source = id.to_string();
                            self.dirty = true;
                        }
                    }
                });

            let mut licenses: Vec<(String, String)> = vec![
                (tr("Livre, sem crédito (CC0)").into(), "CC0-1.0".into()),
                (tr("Livre, com crédito (CC BY)").into(), "CC-BY-4.0".into()),
                (tr("Com crédito, sem uso comercial (CC BY-NC)").into(), "CC-BY-NC-4.0".into()),
                (tr("Só para mim").into(), String::new()),
            ];
            if !licenses.iter().any(|(_, id)| id == &self.pack.license) {
                licenses.push((self.pack.license.clone(), self.pack.license.clone()));
            }
            let cur_lic = licenses
                .iter()
                .find(|(_, id)| id == &self.pack.license)
                .map_or_else(|| tr("Só para mim").to_string(), |(n, _)| n.clone());
            egui::ComboBox::from_id_salt("editor_license")
                .width(cw)
                .selected_text(cur_lic)
                .show_ui(ui, |ui| {
                    for (name, id) in &licenses {
                        if ui.selectable_label(self.pack.license == *id, name).clicked() {
                            self.pack.license = id.clone();
                            self.dirty = true;
                        }
                    }
                });
        }

        ui.add_space(6.0);
        let can_share = self.shares();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            if theme::pill_button(ui, "Salvar e usar", Some(Icon::Check), theme::PillStyle::ActiveWhite, 34.0)
                .clicked()
            {
                if let Some(tid) = self.save(catalog, true) {
                    *outcome = EditorOutcome::UseTheme(tid);
                }
            }
            if can_share
                && theme::pill_button(ui, "Exportar", Some(Icon::Upload), theme::PillStyle::Secondary, 34.0)
                    .clicked()
            {
                match self.ready() {
                    Ok(p) => {
                        let fname = format!("{}.{}", p.id, pack::EXT);
                        self.spawn_dialog(ctx, DialogKind::SaveTheme(fname), DialogPurpose::ExportTheme(p));
                    }
                    Err(e) => self.say(e, true),
                }
            }
        });

        if can_share {
            ui.label(
                egui::RichText::new(tr("Compartilhe só imagens que você pode usar."))
                    .font(fonts::regular(11.5))
                    .color(theme::TEXT_MUTED),
            );
        }
    }

    fn ensure_slot_tex(&mut self, ctx: &egui::Context, name: &str) -> Option<egui::TextureId> {
        if let Some((rev, h)) = self.slot_tex.get(name) {
            if *rev == self.plate_rev {
                return Some(h.id());
            }
        }
        let img = self.pack.pics.get(name)?;
        let (iw, ih) = (img.width() as usize, img.height() as usize);
        let max_side = 240usize;
        let k = (max_side as f32 / iw.max(ih) as f32).min(1.0);
        let (tw, th) = (((iw as f32 * k) as usize).max(2), ((ih as f32 * k) as usize).max(2));
        let resized = image::imageops::resize(img.as_ref(), tw as u32, th as u32, image::imageops::FilterType::Triangle);
        let ci = ColorImage::from_rgba_unmultiplied([tw, th], resized.as_raw());
        let h = ctx.load_texture(format!("editor_slot_{name}_{}", self.plate_rev), ci, TextureOptions::LINEAR);
        let id = h.id();
        self.slot_tex.insert(name.to_string(), (self.plate_rev, h));
        Some(id)
    }
}

// MARK: - Geometry & hit testing helpers for `Marks`

fn rect_corners(r: Rect) -> [Pos2; 4] {
    [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()]
}

fn part_icon(p: Part) -> Icon {
    match p {
        Part::Light => Icon::Sun,
        Part::Record => Icon::Disc,
        Part::Arm => Icon::Arm,
        Part::Cover => Icon::Cover,
        Part::Shelf => Icon::Shelf,
        Part::Lyrics => Icon::Lyrics,
        Part::Front => Icon::Front,
    }
}

fn part_grips(p: Part, l: &Layout) -> Vec<(Grip, Pos2)> {
    let g = |i: usize, at: Pos2, n: usize| (Grip { part: p, n, i }, at);
    match p {
        Part::Light => l.light.map(|c| vec![g(0, c, 0)]).unwrap_or_default(),
        Part::Record => {
            let o = l.disc.oval();
            vec![
                g(4, pos2(l.disc.cx, l.disc.cy), 0),
                g(0, o.left(), 0),
                g(1, o.right(), 0),
                g(2, o.top(), 0),
                g(3, o.bottom(), 0),
            ]
        }
        Part::Arm => l.arm.map(|c| vec![g(0, c, 0)]).unwrap_or_default(),
        Part::Cover => l.sleeve.iter().enumerate().map(|(i, &pt)| g(i, pt, 0)).collect(),
        Part::Shelf => l
            .shelf
            .iter()
            .enumerate()
            .flat_map(|(n, q)| q.iter().enumerate().map(move |(i, &pt)| g(i, pt, n)))
            .collect(),
        Part::Lyrics => l
            .lyrics
            .map(|r| rect_corners(r).into_iter().enumerate().map(|(i, pt)| g(i, pt, 0)).collect())
            .unwrap_or_default(),
        Part::Front => l
            .front
            .iter()
            .enumerate()
            .flat_map(|(n, poly)| poly.iter().enumerate().map(move |(i, &pt)| g(i, pt, n)))
            .collect(),
    }
}

fn part_shapes(p: Part, l: &Layout, k: f32) -> Vec<Vec<Pos2>> {
    match p {
        Part::Record => {
            let d = &l.disc;
            vec![(0..90)
                .map(|i| {
                    let t = i as f32 / 45.0 * std::f32::consts::PI;
                    d.at(t.cos(), t.sin(), 0.0)
                })
                .collect()]
        }
        Part::Cover => vec![l.sleeve.to_vec()],
        Part::Shelf => l.shelf.iter().map(|q| q.to_vec()).collect(),
        Part::Lyrics => l.lyrics.map(|r| vec![rect_corners(r).to_vec()]).unwrap_or_default(),
        Part::Front => l.front.clone(),
        Part::Light => l
            .light
            .map(|c| {
                vec![(0..40)
                    .map(|i| {
                        let t = i as f32 / 20.0 * std::f32::consts::PI;
                        pos2(c.x + 22.0 / k * t.cos(), c.y + 22.0 / k * t.sin())
                    })
                    .collect()]
            })
            .unwrap_or_default(),
        Part::Arm => l
            .arm
            .map(|c| {
                vec![(0..40)
                    .map(|i| {
                        let t = i as f32 / 20.0 * std::f32::consts::PI;
                        pos2(c.x + 13.0 / k * t.cos(), c.y + 13.0 / k * t.sin())
                    })
                    .collect()]
            })
            .unwrap_or_default(),
    }
}

fn point_in_poly(poly: &[Pos2], p: Pos2) -> bool {
    if poly.len() < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = poly.len() - 1;
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[j]);
        if ((a.y > p.y) != (b.y > p.y))
            && (p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y + 1e-9) + a.x)
        {
            inside = !inside;
        }
        j = i;
    }
    inside
}

fn hit_test(p: Pos2, l: &Layout, active: Part, k: f32) -> Option<(Option<Grip>, Part, usize)> {
    // 1. Check grips on the active part first (14px hit radius)
    if let Some((g, _)) = part_grips(active, l)
        .into_iter()
        .map(|(g, at)| (g, at.distance(p) * k))
        .filter(|(_, d)| *d < 14.0)
        .min_by(|a, b| a.1.total_cmp(&b.1))
    {
        return Some((Some(g), active, g.n));
    }
    // 2. Check body shapes (active part first, then small handles before big rectangles)
    let mut order = vec![active];
    for q in [Part::Light, Part::Arm, Part::Front, Part::Record, Part::Cover, Part::Shelf, Part::Lyrics] {
        if q != active {
            order.push(q);
        }
    }
    for q in order {
        for (n, poly) in part_shapes(q, l, k).iter().enumerate() {
            if point_in_poly(poly, p) {
                return Some((None, q, n));
            }
        }
    }
    None
}

// MARK: - Small editor UI widgets

fn stroke_shadowed(painter: &Painter, pts: &[Pos2], col: Color32, w: f32, close: bool) {
    if pts.len() < 2 {
        return;
    }
    let shadow = Color32::from_black_alpha((col.a() as f32 * 0.45) as u8);
    if close {
        painter.add(Shape::closed_line(pts.to_vec(), Stroke::new(w + 2.0, shadow)));
        painter.add(Shape::closed_line(pts.to_vec(), Stroke::new(w, col)));
    } else {
        painter.add(Shape::line(pts.to_vec(), Stroke::new(w + 2.0, shadow)));
        painter.add(Shape::line(pts.to_vec(), Stroke::new(w, col)));
    }
}

fn stroke_dashed(painter: &Painter, pts: &[Pos2], col: Color32, w: f32, close: bool) {
    if pts.len() < 2 {
        return;
    }
    let total = if close { pts.len() } else { pts.len() - 1 };
    let dash = 4.0f32;
    let gap = 4.0f32;
    let mut phase = 0.0f32;
    for i in 0..total {
        let a = pts[i];
        let b = pts[(i + 1) % pts.len()];
        let seg = a.distance(b);
        if seg < 0.5 {
            continue;
        }
        let dir = (b - a) / seg;
        let mut t = 0.0f32;
        while t < seg {
            let cyc = (phase % (dash + gap) + (dash + gap)) % (dash + gap);
            if cyc < dash {
                let run = (dash - cyc).min(seg - t);
                painter.line_segment([a + dir * t, a + dir * (t + run)], Stroke::new(w, col));
                t += run;
                phase += run;
            } else {
                let skip = (dash + gap - cyc).min(seg - t);
                t += skip;
                phase += skip;
            }
        }
    }
}

fn draw_dashed_rounded_rect(painter: &Painter, rect: Rect, r: f32, col: Color32) {
    let mut pts = Vec::with_capacity(64);
    let r = r.min(rect.width() * 0.5).min(rect.height() * 0.5);
    let corners = [
        (pos2(rect.right() - r, rect.top() + r), -std::f32::consts::FRAC_PI_2, 0.0),
        (pos2(rect.right() - r, rect.bottom() - r), 0.0, std::f32::consts::FRAC_PI_2),
        (pos2(rect.left() + r, rect.bottom() - r), std::f32::consts::FRAC_PI_2, std::f32::consts::PI),
        (pos2(rect.left() + r, rect.top() + r), std::f32::consts::PI, 1.5 * std::f32::consts::PI),
    ];
    for (c, a0, a1) in corners {
        for s in 0..=6 {
            let a = a0 + (a1 - a0) * (s as f32 / 6.0);
            pts.push(c + vec2(a.cos(), a.sin()) * r);
        }
    }
    stroke_dashed(painter, &pts, col, 1.6, true);
}

fn segmented_pill(ui: &mut Ui, rect: Rect, id: &str, labels: &[&str], active: usize) -> Option<usize> {
    let n = labels.len().max(1);
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(16), Color32::from_white_alpha(18));
    let seg_w = rect.width() / n as f32;
    let pill = Rect::from_min_size(
        pos2(rect.left() + seg_w * active as f32 + 3.0, rect.top() + 3.0),
        vec2(seg_w - 6.0, rect.height() - 6.0),
    );
    p.rect_filled(pill, CornerRadius::same(13), Color32::from_white_alpha(44));

    let mut picked = None;
    for (i, lbl) in labels.iter().enumerate() {
        let cell = Rect::from_min_size(pos2(rect.left() + seg_w * i as f32, rect.top()), vec2(seg_w, rect.height()));
        let resp = ui.interact(cell, Id::unique((id, i)), Sense::click());
        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        p.text(
            cell.center(),
            Align2::CENTER_CENTER,
            tr(lbl),
            fonts::semibold(12.0),
            if i == active {
                Color32::from_white_alpha(250)
            } else {
                Color32::from_white_alpha(145)
            },
        );
        if resp.clicked() && i != active {
            picked = Some(i);
        }
    }
    picked
}

fn stepper(ui: &mut Ui, value: usize, min: usize, max: usize) -> Option<i32> {
    let (r, _) = ui.allocate_exact_size(vec2(100.0, 30.0), Sense::hover());
    ui.painter().rect_filled(r, CornerRadius::same(15), Color32::from_white_alpha(18));
    let left = Rect::from_min_size(r.min, vec2(32.0, 30.0));
    let right = Rect::from_min_size(pos2(r.right() - 32.0, r.top()), vec2(32.0, 30.0));
    let r_minus = ui.interact(left, Id::unique(("step_minus", r.min.y as i32)), Sense::click());
    let r_plus = ui.interact(right, Id::unique(("step_plus", r.min.y as i32)), Sense::click());
    if r_minus.hovered() && value > min || r_plus.hovered() && value < max {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    icons::draw(
        ui.painter(),
        Rect::from_center_size(left.center(), vec2(12.0, 12.0)),
        Icon::Minus,
        Color32::from_white_alpha(if value > min { 220 } else { 70 }),
    );
    icons::draw(
        ui.painter(),
        Rect::from_center_size(right.center(), vec2(12.0, 12.0)),
        Icon::Plus,
        Color32::from_white_alpha(if value < max { 220 } else { 70 }),
    );
    ui.painter().text(
        r.center(),
        Align2::CENTER_CENTER,
        value.to_string(),
        fonts::semibold(13.5),
        theme::TEXT_PRIMARY,
    );
    if r_minus.clicked() && value > min {
        Some(-1)
    } else if r_plus.clicked() && value < max {
        Some(1)
    } else {
        None
    }
}

fn beat_button(ui: &mut Ui, cw: f32, num: usize, title: &str, done: bool) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(cw, 40.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let bg = if resp.hovered() {
        Color32::from_white_alpha(34)
    } else {
        Color32::from_white_alpha(18)
    };
    ui.painter().rect_filled(r, CornerRadius::same(13), bg);

    let dot_c = pos2(r.left() + 21.0, r.center().y);
    let dot_col = if done {
        Color32::from_rgb(0xff, 0xb3, 0x40)
    } else {
        Color32::from_white_alpha(36)
    };
    ui.painter().circle_filled(dot_c, 11.0, dot_col);
    if done {
        icons::draw(
            ui.painter(),
            Rect::from_center_size(dot_c, vec2(13.0, 13.0)),
            Icon::Check,
            Color32::from_rgb(24, 24, 24),
        );
    } else {
        ui.painter().text(
            dot_c,
            Align2::CENTER_CENTER,
            num.to_string(),
            fonts::bold(11.5),
            Color32::from_white_alpha(230),
        );
    }
    ui.painter().text(
        pos2(r.left() + 42.0, r.center().y),
        Align2::LEFT_CENTER,
        title,
        fonts::semibold(13.0),
        Color32::from_white_alpha(236),
    );
    icons::draw(
        ui.painter(),
        Rect::from_center_size(pos2(r.right() - 22.0, r.center().y), vec2(15.0, 15.0)),
        Icon::Copy,
        Color32::from_white_alpha(130),
    );
    resp
}

fn simple_toggle_row(ui: &mut Ui, title: &str, value: &mut bool) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(tr(title))
                .font(fonts::semibold(13.0))
                .color(theme::TEXT_PRIMARY),
        );
        ui.with_layout(UiLayout::right_to_left(egui::Align::Center), |ui| {
            if theme::spotify_toggle(ui, value).changed() {
                changed = true;
            }
        });
    });
    changed
}

fn single_line_field(ui: &mut Ui, cw: f32, hint: &str, value: &mut String, max_chars: usize) -> bool {
    let prev = value.clone();
    egui::Frame::NONE
        .fill(Color32::from_white_alpha(18))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.add(
                egui::TextEdit::singleline(value)
                    .desired_width(cw - 24.0)
                    .frame(egui::Frame::NONE)
                    .hint_text(tr(hint))
                    .font(fonts::regular(13.5)),
            );
        });
    if value.chars().count() > max_chars {
        *value = value.chars().take(max_chars).collect();
    }
    *value != prev
}

fn color_dots_row(
    ui: &mut Ui,
    label: &str,
    presets: &[Option<u32>],
    current: Option<u32>,
    popup: &mut Option<Part>,
    part: Part,
) -> Option<Option<u32>> {
    let mut out = None;
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(tr(label))
                .font(fonts::semibold(13.0))
                .color(theme::TEXT_PRIMARY),
        );
        ui.with_layout(UiLayout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            // Custom color button (rightmost)
            let (wr, wresp) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
            let custom_active = current.is_some() && !presets.contains(&current);
            let wheel_col = current.map(icons::hex).unwrap_or(Color32::from_rgb(0xdd, 0xaa, 0xff));
            ui.painter().circle_filled(wr.center(), 9.5, wheel_col);
            ui.painter().circle_stroke(
                wr.center(),
                9.5,
                Stroke::new(1.5, Color32::from_white_alpha(150)),
            );
            if custom_active {
                ui.painter().circle_stroke(wr.center(), 12.0, Stroke::new(2.0, Color32::WHITE));
            }
            if wresp.on_hover_text(tr("Outra cor")).on_hover_cursor(CursorIcon::PointingHand).clicked() {
                *popup = if *popup == Some(part) { None } else { Some(part) };
            }

            // Preset dots (right-to-left, so iterate in reverse)
            for &c in presets.iter().rev() {
                let (r, resp) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
                let fill = c.map(icons::hex).unwrap_or(Color32::from_white_alpha(30));
                ui.painter().circle_filled(r.center(), 9.5, fill);
                ui.painter().circle_stroke(r.center(), 9.5, Stroke::new(0.8, Color32::from_white_alpha(100)));
                if c.is_none() {
                    ui.painter().text(r.center(), Align2::CENTER_CENTER, "A", fonts::bold(10.5), Color32::WHITE);
                }
                if current == c {
                    ui.painter().circle_stroke(r.center(), 12.0, Stroke::new(2.0, Color32::WHITE));
                }
                let tip = if c.is_none() { tr("Automática") } else { tr(label) };
                if resp.on_hover_text(tip).on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    out = Some(c);
                    *popup = None;
                }
            }
        });
    });

    if *popup == Some(part) {
        let mut srgb = current.map(icons::hex).unwrap_or(Color32::WHITE);
        egui::Frame::NONE
            .fill(Color32::from_white_alpha(14))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                if egui::color_picker::color_picker_color32(ui, &mut srgb, egui::color_picker::Alpha::Opaque) {
                    let [r, g, b, _] = srgb.to_srgba_unmultiplied();
                    out = Some(Some(((r as u32) << 16) | ((g as u32) << 8) | (b as u32)));
                }
            });
    }
    out
}

fn draw_editor_toast(ctx: &egui::Context, msg: &str, bad: bool, alpha: f32, stage: Rect, bottom_pad: f32) {
    Area::new(Id::unique("editor_toast"))
        .order(Order::Tooltip)
        .fade_in(false)
        .fixed_pos(pos2(stage.center().x - 180.0, stage.bottom() - bottom_pad - 42.0))
        .interactable(false)
        .show(ctx, |ui| {
            ui.set_max_width(360.0);
            ui.multiply_opacity(alpha.clamp(0.0, 1.0));
            ui.vertical_centered(|ui| {
                egui::Frame::NONE
                    .fill(Color32::from_rgba_unmultiplied(28, 24, 22, 240))
                    .corner_radius(CornerRadius::same(16))
                    .stroke(Stroke::new(1.0, Color32::from_white_alpha(55)))
                    .inner_margin(egui::Margin::symmetric(16, 9))
                    .show(ui, |ui| {
                        ui.label(
                            egui::RichText::new(msg)
                                .font(fonts::semibold(12.5))
                                .color(if bad {
                                    Color32::from_rgb(255, 184, 153)
                                } else {
                                    Color32::from_white_alpha(242)
                                }),
                        );
                    });
            });
        });
}

enum CloseChoice {
    Save,
    Discard,
    Cancel,
}

fn draw_close_modal(ctx: &egui::Context) -> Option<CloseChoice> {
    let mut choice = None;
    let screen = ctx.viewport_rect();
    Area::new(Id::unique("editor_close_backdrop"))
        .order(Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(screen, 0.0, Color32::from_black_alpha(150));
        });
    Area::new(Id::unique("editor_close_modal"))
        .order(Order::Tooltip)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            egui::Frame::NONE
                .fill(theme::BG_ELEVATED)
                .corner_radius(CornerRadius::same(theme::RADIUS))
                .stroke(Stroke::new(1.0, theme::BORDER))
                .shadow(theme::panel_shadow())
                .inner_margin(egui::Margin::same(20))
                .show(ui, |ui| {
                    ui.set_max_width(340.0);
                    ui.label(
                        egui::RichText::new(tr("Salvar o tema antes de fechar?"))
                            .font(fonts::bold(16.0))
                            .color(theme::TEXT_PRIMARY),
                    );
                    ui.add_space(14.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if theme::pill_button(ui, "Salvar", None, theme::PillStyle::ActiveWhite, 32.0).clicked() {
                            choice = Some(CloseChoice::Save);
                        }
                        if theme::pill_button(ui, "Não salvar", None, theme::PillStyle::Secondary, 32.0).clicked() {
                            choice = Some(CloseChoice::Discard);
                        }
                        if theme::pill_button(ui, "Cancelar", None, theme::PillStyle::Ghost, 32.0).clicked() {
                            choice = Some(CloseChoice::Cancel);
                        }
                    });
                });
        });
    choice
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The editor in a window that doesn't exist, used like a person would.
    struct Bench { ctx: egui::Context, ed: Editor, cat: Catalog, dir: PathBuf, time: f64 }

    impl Bench {
        fn new(name: &str, ed: Editor) -> Self {
            let dir = std::env::temp_dir().join(format!("discko-editor-{name}-{}", std::process::id()));
            let ctx = egui::Context::default();
            fonts::install(&ctx);
            theme::configure_style(&ctx);
            let mut b = Self { ctx, ed, cat: Catalog::new(dir.clone()), dir, time: 0.0 };
            b.step(vec![]);
            b.step(vec![]);
            b
        }
        fn step(&mut self, events: Vec<Event>) -> EditorOutcome {
            self.time += 0.1;
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440.0, 900.0))),
                time: Some(self.time),
                events,
                ..Default::default()
            };
            let mut out = EditorOutcome::Open;
            let (ed, cat) = (&mut self.ed, &mut self.cat);
            let mut full = self.ctx.run_ui(input, |ui| out = ed.show(ui, cat));
            full.textures_delta.clear();
            out
        }
        fn key(&mut self, key: Key, modifiers: egui::Modifiers) {
            for pressed in [true, false] {
                self.step(vec![Event::Key { key, physical_key: None, pressed, repeat: false, modifiers }]);
            }
        }
        /// Where a point of the photo is in the window.
        fn at(&self, p: Pos2) -> Pos2 {
            let area = Rect::from_min_max(pos2(18.0, 18.0), pos2(1440.0 - PANEL_W - 18.0, 900.0 - 18.0 - 48.0));
            let z = self.ed.now().unwrap().size();
            let k = (area.width() / z.x).min(area.height() / z.y);
            Rect::from_center_size(area.center(), vec2((z.x * k).round(), (z.y * k).round())).min + p.to_vec2() * k
        }
        fn drag(&mut self, from: Pos2, to: Pos2) {
            let button = |pos, pressed| Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            self.step(vec![Event::PointerMoved(from)]);
            self.step(vec![button(from, true)]);
            for i in 1..=5 {
                self.step(vec![Event::PointerMoved(from + (to - from) * (i as f32 / 5.0))]);
            }
            self.step(vec![button(to, false)]);
        }
    }
    impl Drop for Bench {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    #[test]
    fn drags_undoes_saves_and_opens_again() {
        let mut b = Bench::new("drag", Editor::sample("noite", 1));
        b.ed.part = Part::Cover;
        let was = b.ed.now().unwrap().clone();
        let mid = was.sleeve.iter().fold(Vec2::ZERO, |a, p| a + p.to_vec2()).to_pos2() / 4.0;
        let (from, to) = (b.at(mid), b.at(mid + vec2(-60.0, -40.0)));
        b.drag(from, to);
        let moved = b.ed.now().unwrap().sleeve[0] - was.sleeve[0];
        assert!((moved - vec2(-60.0, -40.0)).length() < 6.0, "{moved:?}");

        b.key(Key::Z, egui::Modifiers::CTRL);
        assert_eq!(b.ed.now().unwrap().sleeve, was.sleeve, "undo");
        b.key(Key::Z, egui::Modifiers::CTRL | egui::Modifiers::SHIFT);
        assert!((b.ed.now().unwrap().sleeve[0] - was.sleeve[0] - moved).length() < 0.01, "redo");

        assert!(b.ed.save(&mut b.cat, true).is_none(), "no name, no saving");
        b.ed.pack.name = "Meu Quarto".into();
        let id = b.ed.save(&mut b.cat, true).expect("saves");
        b.cat.reload();
        let back = b.cat.find(&id).expect("it is on the list");
        assert_eq!(back.name, "Meu Quarto");
        assert!((back.layout(false).unwrap().sleeve[0] - was.sleeve[0] - moved).length() < 1.0);
    }

    #[test]
    fn pastes_a_photo_with_the_guide_colors() {
        let mut b = Bench::new("paste", Editor::new(None));
        let g = guide_image(false, 4);
        let img = ColorImage::from_rgba_unmultiplied([g.width() as usize, g.height() as usize], g.as_raw());
        b.step(vec![Event::PasteImage(Arc::new(img))]);
        let l = b.ed.now().expect("the photo came in");
        assert_eq!(l.shelf.len(), 4, "the pink squares became covers");
        assert!(b.ed.pack.pics.contains_key(&l.image));
    }
}
