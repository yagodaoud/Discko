//! The room: photo, spinning record, arm, cover, shelf, lamp, rain, lyrics on the wall, and custom `.disckotheme` support.
//!
//! `bake` bakes the pieces into textures on a thread of its own; `Room` only stacks them with meshes, so a frame costs next to nothing.
use std::{
    collections::VecDeque,
    sync::{Arc, mpsc},
    time::Instant,
};

use base::*;
use chrono::Timelike;
use egui::{
    Color32, Context, CursorIcon, Galley, Mesh, Painter, Pos2, Rect, Sense, Shape, Stroke, TextureHandle,
    TextureId, TextureOptions, Ui, Vec2, epaint::MarginF32, pos2, vec2,
};

use bake::{Batch, Card, Desk, Geo, Id, SceneSource, Slot, Tint, Want};
use camera::Camera;
use pack::{Pack, quad};
use paint::{Rgb, ink, mix, rgb};
use scenes::Air;

mod air;
pub mod arm;
pub mod bake;
pub mod camera;
pub mod catalog;
pub mod colors;
pub mod fit;
mod lyrics;
mod motion;
pub mod pack;
pub mod paint;
pub mod prompt;
mod scenes;
pub mod zip;

pub use catalog::{Catalog, ThemeItem, builtin_photo_bytes, is_app_photo, stock_packs, themes_dir};
pub use scenes::{AIRS, DECKS, Decor, Finish, THEMES, Theme, WOODS};

/// Everything the room needs to know in this frame.
pub struct View<'a> {
    pub now: &'a Playback,
    /// Already reduced; `None` shows the fallback cover.
    pub cover: Option<Pixels>,
    /// In shelf order, from the newest (on the right) to the oldest.
    pub shelf: &'a [(Item, Option<Pixels>)],
    pub theme: &'a str,
    /// Optional custom/stock `.disckotheme` pack to render instead of a built-in scene.
    pub pack: Option<Arc<Pack>>,
    /// Editor fast-path: keep the already-baked photo plate while handles are dragged.
    pub keep_plate: bool,
    /// Editor preview stage: disables interactive room clicks/hover.
    pub demo: bool,
    /// Paint, wood, lamp and weather.
    pub decor: Decor,
    /// Empty: no lyrics on the wall.
    pub verses: &'a [Verse],
    /// Wallpaper: how many frames per second at most (0: only redraws when someone asks) and what the taskbar covers.
    pub fps: Option<u32>,
    pub clear: MarginF32,
}

/// What the person did in the room in this frame.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    None,
    /// Clicked a record on the shelf.
    Shelf(usize),
    /// Clicked a line: go to this instant.
    Seek(u64),
    /// Clicked the title, artist or album on the cover.
    Title,
    Artist,
    Album,
}

#[derive(Default)]
pub struct Room {
    on: Option<Stage>,
}
impl Room {
    /// Takes the whole `ui`. Asks for the next frame by itself, only when something moves.
    pub fn show(&mut self, ui: &mut Ui, v: &View) -> Act {
        self.on.get_or_insert_with(|| Stage::new(ui.ctx())).show(ui, v)
    }
    /// The scene has already appeared (the first one takes a few instants to bake).
    pub fn ready(&self) -> bool {
        self.on.as_ref().is_some_and(|s| s.scene.is_some())
    }
    /// Current camera if ready (used by the editor to align overlays).
    pub fn camera(&self) -> Option<Arc<Camera>> {
        self.on.as_ref().and_then(|s| s.scene.as_ref().map(|(c, _)| Arc::clone(c)))
    }
}

/// How long to wait for the cover before showing the fallback.
const PATIENCE: f64 = 1.5;
/// Bytes that go up to the GPU per frame.
const UPLOAD: usize = 2 << 20;

struct Tex {
    tiles: Vec<(Rect, TextureHandle)>,
    card: Card,
    since: f64,
}
/// A layer of the scene: the current piece and those still fading underneath.
#[derive(Default)]
struct Layer {
    stack: Vec<Tex>,
    fade: f64,
}
impl Layer {
    fn put(&mut self, tex: Tex, fade: f64) {
        if fade == 0. {
            self.stack.clear();
        }
        self.fade = fade;
        self.stack.push(tex);
    }
    fn alpha(&self, x: &Tex, t: f64) -> f32 {
        if self.fade == 0. { 1. } else { motion::smooth(((t - x.since) / self.fade) as f32) }
    }
    /// Throws away what is already covered. Returns whether there is still a transition.
    fn sweep(&mut self, t: f64) -> bool {
        if let Some(i) = self.stack.iter().rposition(|x| self.alpha(x, t) >= 1.) {
            self.stack.drain(..i);
        }
        if self.stack.len() == 1 && self.stack[0].tiles.is_empty() && self.alpha(&self.stack[0], t) >= 1. {
            self.stack.clear();
        }
        self.stack.last().is_some_and(|x| self.alpha(x, t) < 1.)
    }
    /// An empty piece on top means the one below is fading away.
    fn each(&self, t: f64, mut f: impl FnMut(&Tex, f32)) {
        let out = self.stack.last().filter(|x| x.tiles.is_empty()).map_or(1., |x| 1. - self.alpha(x, t));
        for x in &self.stack {
            if !x.tiles.is_empty() {
                f(x, self.alpha(x, t) * out);
            }
        }
    }
}

/// Pieces that already came out of the oven and go up gradually.
struct Coming {
    batch: Batch,
    ready: Vec<(Id, Vec<(Rect, TextureHandle)>)>,
}

struct Stage {
    desk: Arc<Desk>,
    oven: mpsc::Receiver<Batch>,
    asked: Option<Want>,
    coming: VecDeque<Coming>,
    scene: Option<(Arc<Camera>, SceneSource)>,
    sky: Air,
    arm: arm::Arm,
    light: [(Option<Rgb>, f64); 2],
    back: Layer,
    plate: Layer,
    front: Layer,
    vinyl: Layer,
    overlay: Layer,
    drops: Layer,
    sleeve: Layer,
    disc: Layer,
    pin: Layer,
    weather: Layer,
    shelf: Vec<Layer>,
    epoch: Instant,
    clock: motion::Clock,
    pace: motion::Pace,
    platter: motion::Platter,
    swing: motion::Swing,
    air: f32,
    born: f64,
    /// Size ordered and since when; cover and shelf ordered and since when they've been awaited.
    size: (usize, usize, f64),
    cover: (String, f64),
    slots: Vec<(String, f64)>,
    seen: Option<(String, bool, f64, f64)>,
    wall: lyrics::Wall,
    metal: Option<([f32; 7], Arc<Mesh>)>,
    tag: [(String, String); 8],
}
impl Drop for Stage {
    fn drop(&mut self) {
        self.desk.close();
    }
}

/// How a point of the photo falls on the window, now.
#[derive(Clone, Copy)]
struct Map {
    k: f32,
    o: Pos2,
}
impl Map {
    fn at(&self, p: Pos2) -> Pos2 {
        self.o + p.to_vec2() * self.k
    }
    fn rect(&self, r: Rect) -> Rect {
        Rect::from_min_max(self.at(r.min), self.at(r.max))
    }
}

fn white(a: f32) -> Color32 {
    Color32::from_white_alpha(paint::byte(a))
}
/// Textured quad: center and half axes.
fn plane(p: &Painter, tex: TextureId, c: Pos2, x: Vec2, y: Vec2, a: f32) {
    let mut m = Mesh::with_texture(tex);
    for (sx, sy) in [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)] {
        m.vertices.push(egui::epaint::Vertex {
            pos: c + x * sx + y * sy,
            uv: pos2((sx + 1.) / 2., (sy + 1.) / 2.),
            color: white(a),
        });
    }
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    p.add(Shape::mesh(m));
}

/// Floating cover vertical drift + tiny rotation (port of `SceneView.sway` in `Scene.swift`).
fn float_offset(i: usize, air: f32, k: f32) -> (f32, f32) {
    const DURS: [f32; 4] = [3.7, 4.3, 3.4, 4.6];
    let dur = DURS[i % 4];
    let dy_t = air + i as f32 * 1.9;
    let rot_t = air + i as f32 * 1.9 + 0.3 * dur;
    let dy = (2. * motion::sway(dy_t, dur) - 1.) * 7. * k;
    let rot = (2. * motion::sway(rot_t, dur) - 1.) * 0.006;
    (dy, rot)
}

impl Stage {
    fn new(ctx: &Context) -> Self {
        let (desk, (send, oven), wake) = (Arc::new(Desk::default()), mpsc::channel(), ctx.clone());
        let mine = desk.clone();
        std::thread::Builder::new()
            .name("room".into())
            .spawn(move || bake::work(mine, send, move || wake.request_repaint()))
            .expect("room thread");
        Self {
            desk,
            oven,
            asked: None,
            coming: VecDeque::new(),
            scene: None,
            sky: Air::None,
            arm: arm::Arm::new(Arc::clone(&camera::WIDE)),
            light: [(None, 0.); 2],
            back: Layer::default(),
            plate: Layer::default(),
            front: Layer::default(),
            vinyl: Layer::default(),
            overlay: Layer::default(),
            drops: Layer::default(),
            sleeve: Layer::default(),
            disc: Layer::default(),
            pin: Layer::default(),
            weather: Layer::default(),
            shelf: (0..8).map(|_| Layer::default()).collect(),
            epoch: Instant::now(),
            clock: Default::default(),
            pace: Default::default(),
            platter: Default::default(),
            swing: Default::default(),
            air: 0.,
            born: 0.,
            size: (0, 0, 0.),
            cover: Default::default(),
            slots: vec![],
            seen: None,
            wall: Default::default(),
            metal: None,
            tag: Default::default(),
        }
    }

    fn show(&mut self, ui: &mut Ui, v: &View) -> Act {
        let area = ui.max_rect();
        let ctx = ui.ctx().clone();
        let ppp = ctx.pixels_per_point();
        let t = self.epoch.elapsed().as_secs_f64();
        ui.allocate_rect(area, Sense::hover());
        if area.width() < 2. || area.height() < 2. {
            return Act::None;
        }
        ui.painter().rect_filled(area, 0., Color32::from_rgb(11, 15, 16));
        self.order(&ctx, area.size() * ppp, ppp, v, t);
        let mut busy = self.unload(&ctx, t);
        if busy {
            ctx.request_repaint();
        }
        let Some((cam, source)) = self.scene.clone() else {
            return Act::None;
        };

        // clock
        let dt = self.clock.tick(t);
        let len = v.now.track.as_ref().map_or(0., |t| t.duration_ms as f64 / 1000.);
        let pos = v.now.position() as f64 / 1000.;
        let on = v.now.playing && v.now.track.is_some();
        self.notice(v, on, pos, t);
        self.platter.step(dt, on);
        self.air += dt * self.platter.rate;
        let arm = &self.arm;
        self.swing.step(dt, arm, |ahead| arm.angle(motion::groove(on, pos + ahead, len)));
        let turning = on || self.platter.rate > 0.;
        busy |= self.swing.busy() || turning && self.platter.rate < 1.;
        for l in [
            &mut self.back, &mut self.plate, &mut self.front, &mut self.vinyl, &mut self.overlay,
            &mut self.drops, &mut self.sleeve, &mut self.disc, &mut self.pin, &mut self.weather,
        ]
        .into_iter()
        .chain(&mut self.shelf)
        {
            busy |= l.sweep(t);
        }

        // from back to front
        let p = ui.painter().with_clip_rect(area);
        let (k, o) = cam.fit_clear(area.size(), v.clear);
        let map = Map { k, o: area.min + o };
        let stack = |l: &Layer| {
            l.each(t, |x, a| {
                for (r, tex) in &x.tiles {
                    p.image(tex.id(), map.rect(*r), lyrics::UV, white(a));
                }
            });
        };
        let covered = self.plate.stack.last().is_some_and(|x| {
            x.tiles
                .iter()
                .fold(Rect::NOTHING, |r, t| r.union(map.rect(t.0)))
                .expand(0.6)
                .contains_rect(area)
        });
        if !covered {
            stack(&self.back);
        }
        stack(&self.plate);
        let fall = |s: &Self, zone: Rect| {
            s.drops.each(t, |x, a| {
                for (_, tex) in &x.tiles {
                    air::fall(&p.with_clip_rect(zone), s.sky, tex.id(), area, k, s.air, a);
                }
            });
        };
        let glass = self
            .front
            .stack
            .last()
            .map(|x| x.tiles.iter().fold(Rect::NOTHING, |r, t| r.union(map.rect(t.0))))
            .filter(|r| r.is_positive());
        if let Some(r) = glass {
            fall(self, r.intersect(area));
            stack(&self.front);
        }

        let own = cam.own.as_ref();
        let e = motion::smooth(((t - self.light[1].1) / 1.6) as f32);
        let [was, now] = self.light;
        let lamp = |d: Rgb| {
            let base = own.and_then(|o| o.lamp_color).unwrap_or(d);
            mix(was.0.unwrap_or(base), now.0.unwrap_or(base), e)
        };

        let mut act = Act::None;
        if let Some(wall_rect) = cam.wall {
            let width_scale = if own.is_some() {
                (wall_rect.width() / if cam.tall { 1140. } else { 760. }).clamp(0.5, 1.6)
            } else {
                1.0
            };
            let font_sz = ((if cam.tall { 50. } else { 46. }) * k * width_scale).max(13.);
            let pane_like = source.is_pane() || own.is_some();
            let (seek, moving) = self.wall.show(
                ui,
                map.rect(wall_rect),
                font_sz,
                lamp([1., 0.66, 0.34]),
                own.and_then(|o| o.ink_color),
                source.is_day(),
                pane_like,
                v.now.track.as_ref().map_or("", |t| &t.key),
                v.verses,
                (pos * 1000.) as u64,
                t,
            );
            busy |= moving;
            if !v.demo {
                act = seek.map_or(Act::None, Act::Seek);
            }
        }

        let floating = own.is_some_and(|o| o.float);
        for (i, l) in self.shelf.iter().enumerate().take(cam.shelf.len()) {
            if floating {
                let (dy, rot) = float_offset(i, self.air, k);
                let (sin, cos) = rot.sin_cos();
                l.each(t, |x, a| {
                    for (r, tex) in &x.tiles {
                        let mr = map.rect(*r);
                        let c = mr.center() + vec2(0., dy);
                        let hx = vec2(mr.width() * 0.5 * cos, mr.width() * 0.5 * sin);
                        let hy = vec2(-mr.height() * 0.5 * sin, mr.height() * 0.5 * cos);
                        plane(&p, tex.id(), c, hx, hy, a);
                    }
                });
            } else {
                stack(l);
            }
        }

        if !v.demo {
            for (i, q) in cam.shelf.iter().enumerate() {
                let n = cam.shelf.len() - 1 - i;
                let dy = if floating { float_offset(i, self.air, k).0 } else { 0. };
                let q = q.map(|p| map.at(p) + vec2(0., dy));
                let zone = Rect::from_points(&q);
                let (id, item) = (ui.scope_id().with(("disco", i)), v.shelf.get(n));
                let mut hot = false;
                if let Some((item, _)) = item {
                    let r = ui.interact(zone, id, Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
                    hot = r.hovered();
                    if r.clicked() {
                        act = Act::Shelf(n);
                    }
                    if hot && i < self.tag.len() {
                        self.tag[i] = (item.title.clone(), item.subtitle.clone());
                    }
                }
                let a = lyrics::anim(&ctx, id, hot);
                if a > 0. && i < self.tag.len() {
                    p.add(Shape::convex_polygon(
                        q.to_vec(),
                        ink(rgb(255, 220, 174), 0.16 * a),
                        Stroke::new(2., ink(rgb(255, 226, 186), 0.85 * a)),
                    ));
                    lyrics::chip(&p, &self.tag[i].0, &self.tag[i].1, zone.center(), (zone.width() - 34.).max(110.), a);
                }
            }
        }

        stack(&self.sleeve);
        if let Some(a) = self.words(ui, &p, &cam, map, v, t) {
            if !v.demo {
                act = a;
            }
        }

        // Painted vinyl platter & arm base (only for photos with no turntable)
        stack(&self.vinyl);

        // Record: a quad on the platter's plane, with the spin in the corners
        let (c, x, y) = cam.plane();
        let (sin, cos) = self.platter.angle.sin_cos();
        self.disc.each(t, |d, a| {
            for (_, tex) in &d.tiles {
                plane(&p, tex.id(), map.at(c), (x * cos + y * sin) * k, (y * cos - x * sin) * k, a);
            }
        });
        stack(&self.pin);
        if own.map_or(true, |o| o.has_arm) {
            p.add(Shape::Mesh(self.metal(&source, map, 1. / ppp)));
        }
        // Foreground occluders (`front.paths` / `front.mask`) pass in front of record, arm and cover
        stack(&self.overlay);

        if !source.is_day() && own.map_or(true, |o| o.has_light) {
            let (c, power) = v.decor.glow(lamp([1., 0.63, 0.27]));
            lampshade(&p, map.at(cam.lamp), 750. * k, c, power * motion::breath(self.air));
        }
        self.blow(&p, area, t);
        if glass.is_none() {
            fall(self, area);
        }

        let dusk = 1. - motion::smooth(((t - self.born) / 0.5) as f32);
        if dusk > 0. {
            busy = true;
            p.rect_filled(area, 0., Color32::from_rgb(11, 15, 16).gamma_multiply(dusk));
        }
        if (busy || turning) && v.fps != Some(0) {
            let hidden = ctx.input(|i| i.viewport().visible() == Some(false));
            let wait = if hidden { Some(1.) } else { self.pace.wait(t, self.clock.beat(), busy) };
            let wait = match v.fps {
                Some(n) => Some(wait.unwrap_or(0.).max(1. / n as f64)),
                None => wait,
            };
            match wait {
                Some(s) => ctx.request_repaint_after_secs((s - (self.epoch.elapsed().as_secs_f64() - t)).max(0.001) as f32),
                None => ctx.request_repaint(),
            }
        }
        act
    }

    /// Chooses what the scene should show and leaves the order with `bake` if something changed.
    fn order(&mut self, ctx: &Context, px: Vec2, ppp: f32, v: &View, t: f64) {
        let (w, h) = (px.x.round() as usize, px.y.round() as usize);
        if (self.size.0, self.size.1) != (w, h) {
            self.size = (w, h, t);
        }

        let tall_win = h > w;
        let (cam, source, tint) = if let Some(pack) = &v.pack {
            if let Some(layout) = pack.layout(tall_win) {
                let cam = Camera::from_layout(layout, pack);
                let tint = pack.palette().map_or(Tint::None, Tint::Fixed);
                let key = format!("{}/{}/{}", pack.id, if layout.tall { "tall" } else { "wide" }, pack.mark);
                (cam, SceneSource::Pack { pack: Arc::clone(pack), key }, tint)
            } else {
                let (photo, tint) = scenes::look("noite");
                (Camera::of(vec2(w as f32, h as f32)), SceneSource::Builtin(photo), tint)
            }
        } else {
            let theme = if v.theme == "auto" {
                let now = chrono::Local::now();
                let past = now.minute() * 60 + now.second();
                ctx.request_repaint_after_secs((3601 - past.min(3600)) as f32);
                scenes::now(now.hour())
            } else {
                v.theme
            };
            let (photo, tint) = scenes::look(theme);
            (Camera::of(vec2(w as f32, h as f32)), SceneSource::Builtin(photo), tint)
        };

        let mut geo = Geo::new(w, h, v.clear * ppp, cam);
        if let Some(a) = &self.asked && !a.geo.same_frame(&geo) && a.source.same_photo(&source) && a.geo.cam == geo.cam {
            // While the edge is dragged, the finished scene is just stretched
            let left = 0.15 - (t - self.size.2);
            if left > 0. {
                ctx.request_repaint_after_secs(left as f32 + 0.005);
                geo = a.geo.clone();
            }
        }

        let late = |since: f64| {
            let left = PATIENCE - (t - since);
            if left > 0. {
                ctx.request_repaint_after_secs(left as f32 + 0.01);
            }
            left <= 0.
        };
        let key = v.now.track.as_ref().map_or("", |t| &t.key);
        if self.cover.0 != key {
            self.cover = (key.to_owned(), t);
        }
        let art = v.now.track.as_ref().is_some_and(|t| t.art != Art::None);
        let (cover, card) = match &self.asked {
            Some(a) if v.cover.is_none() && art && !late(self.cover.1) => (a.cover.clone(), a.card.clone()),
            _ => (v.cover.clone(), card(v.now)),
        };
        let n = geo.cam.shelf.len();
        self.slots.resize(n, Default::default());
        let shelf: Vec<Slot> = (0..n)
            .map(|i| {
                let (item, pic) = v.shelf.get(n - 1 - i)?;
                let mark = if item.uri.is_empty() { &item.title } else { &item.uri };
                if self.slots[i].0 != *mark {
                    self.slots[i] = (mark.clone(), t);
                }
                if pic.is_none() && item.art != Art::None && !late(self.slots[i].1) {
                    return self.asked.as_ref().and_then(|a| a.shelf.get(i).cloned()).flatten();
                }
                Some(pic.clone())
            })
            .collect();
        let want = Want { geo, source, tint, decor: v.decor, cover, card, shelf, keep_plate: v.keep_plate };
        if self.asked.as_ref().is_none_or(|a| !a.same(&want)) {
            self.asked = Some(want.clone());
            self.desk.put(want);
        }
    }

    /// Takes what `bake` finished; a batch only comes on stage once it has gone up whole.
    fn unload(&mut self, ctx: &Context, t: f64) -> bool {
        self.coming.extend(self.oven.try_iter().map(|batch| Coming { batch, ready: vec![] }));
        let mut left = UPLOAD as isize;
        while let Some(c) = self.coming.front_mut() {
            while let Some(p) = c.batch.pieces.first_mut() {
                if c.ready.last().is_none_or(|r| r.0 != p.id) {
                    c.ready.push((p.id, vec![]));
                    p.tiles.reverse();
                }
                while let Some((r, img)) = p.tiles.pop() {
                    left -= (img.pixels().len() * 4) as isize;
                    let how = TextureOptions {
                        mipmap_mode: (p.id == Id::Disc).then_some(egui::TextureFilter::Linear),
                        wrap_mode: if p.id == Id::Air {
                            egui::TextureWrapMode::Repeat
                        } else {
                            egui::TextureWrapMode::ClampToEdge
                        },
                        ..TextureOptions::LINEAR
                    };
                    c.ready.last_mut().unwrap().1.push((r, ctx.load_texture("sala", img, how)));
                    if left <= 0 {
                        return true;
                    }
                }
                c.batch.pieces.remove(0);
            }
            let Coming { batch, ready } = self.coming.pop_front().unwrap();
            let first = self.scene.is_none();
            let cut = first || batch.cut;
            if let Some((cam, source)) = batch.scene {
                let cam_changed = self.scene.as_ref().is_none_or(|s| s.0 != cam);
                if cam_changed {
                    let was_same_photo = self.scene.as_ref().is_some_and(|s| s.1.same_photo(&source));
                    self.arm = arm::Arm::new(Arc::clone(&cam));
                    if !was_same_photo || first {
                        self.swing = motion::Swing::at(self.arm.angle(arm::REST));
                        self.seen = None;
                    }
                    self.metal = None;
                }
                if first {
                    self.born = t;
                }
                self.scene = Some((cam, source));
            }
            self.sky = batch.sky;
            if let Some(l) = batch.light {
                self.light = [if cut { (l, 0.) } else { self.light[1] }, (l, if cut { -9. } else { t })];
            }
            for (id, tiles) in ready {
                let (layer, fade) = match id {
                    Id::Back => (&mut self.back, 1.6),
                    Id::Plate => (&mut self.plate, 1.6),
                    Id::Front => (&mut self.front, 1.6),
                    Id::Vinyl => (&mut self.vinyl, 1.6),
                    Id::Overlay => (&mut self.overlay, 1.6),
                    Id::Air => (&mut self.drops, 0.),
                    Id::Pin => (&mut self.pin, 1.6),
                    Id::Weather => (&mut self.weather, 1.6),
                    Id::Sleeve => (&mut self.sleeve, 0.75),
                    Id::Disc => (&mut self.disc, 0.75),
                    Id::Shelf(i) if i < self.shelf.len() => (&mut self.shelf[i], 0.75),
                    Id::Shelf(_) => continue,
                };
                layer.put(Tex { tiles, card: batch.card.clone(), since: t }, if cut { 0. } else { fade });
            }
        }
        false
    }

    /// Compares with the last frame: changed song, pressed play, skipped.
    fn notice(&mut self, v: &View, on: bool, pos: f64, t: f64) {
        let key = v.now.track.as_ref().map_or("", |t| &t.key);
        match &mut self.seen {
            None => {
                if on {
                    self.swing.go(false);
                }
                self.seen = Some((key.to_owned(), on, pos, t));
            }
            Some((k, was, p, at)) => {
                let guess = *p + if *was { t - *at } else { 0. };
                let (changed, flipped, jumped) = (k != key, *was != on, (pos - guess).abs() > 1.6);
                if flipped || on && (changed || jumped) {
                    self.swing.go(changed && !flipped);
                }
                if changed {
                    *k = key.to_owned();
                }
                (*was, *p, *at) = (on, pos, t);
            }
        }
    }

    /// Title, artist and album printed on the cover; supports both straight and perspective-skewed covers.
    fn words(&self, ui: &Ui, p: &Painter, cam: &Camera, map: Map, v: &View, t: f64) -> Option<Act> {
        let (ctx, mut act) = (ui.ctx(), None);
        let q_scr = cam.sleeve.map(|pt| map.at(pt));
        let skewed = cam.own.is_some() && quad::skewed(&q_scr);
        let warp = skewed.then(|| quad::Warp::new(&q_scr)).flatten();
        let qsize = quad::size(&q_scr);
        let box_ = if warp.is_some() {
            Rect::from_min_size(Pos2::ZERO, qsize)
        } else {
            Rect::from_points(&q_scr)
        };
        let fit = if cam.own.is_some() {
            let f = box_.width() / (map.k * if cam.tall { 692. } else { 604. });
            if (f - 1.).abs() < 0.05 { 1. } else { f.clamp(0.4, 1.6) }
        } else {
            1.0
        };
        let k = map.k * fit;
        let has_cut = !cam.front_polys().is_empty();
        let top = self.sleeve.stack.len().wrapping_sub(1);
        let e = self.sleeve.stack.last().map_or(1., |x| self.sleeve.alpha(x, t));
        for (i, x) in self.sleeve.stack.iter().enumerate() {
            let a = if i == top { e } else { (1. - e) * self.sleeve.alpha(x, t) };
            if a <= 0. {
                continue;
            }
            let mut y = box_.bottom() - (if has_cut { 162. } else { 36. }) * k;
            for (n, (text, size, least, weight, alpha, line, rows, gap)) in [
                (&x.card.album, 25., 10., 400., 0.68, 1.3, 1, 0.),
                (&x.card.artist, 30., 11., 500., 0.9, 1.25, 2, 8.),
                (&x.card.title, 44., 14., 700., 1., 1.16, 2, 0.),
            ]
            .into_iter()
            .enumerate()
            {
                if text.is_empty() {
                    continue;
                }
                let size = f32::max(size * k, least);
                let color = ink([1., 0.965, 0.918], alpha * a);
                let g: Arc<Galley> = lyrics::write(
                    ctx,
                    text,
                    &lyrics::Ink { size, weight, color, line, kern: if n == 2 { -0.018 } else { 0. } },
                    (box_.width() - 80. * k).max(20.),
                    rows,
                );
                y -= g.size().y;
                let at = pos2(box_.left() + 40. * k, y);
                y -= gap * k;
                let real = v.now.track.is_some() || n == 2;
                if let Some(wp) = warp {
                    // Perspective-warp each glyph vertex into the skewed cover quad
                    let map_pt = |pt: Pos2| wp.fwd(pos2(pt.x / qsize.x.max(1.), pt.y / qsize.y.max(1.)));
                    let mut hit_rect = Rect::NOTHING;
                    for r in &g.rows {
                        let rb = r.rect().translate(at.to_vec2());
                        let corners = quad::of(rb).map(map_pt);
                        hit_rect = hit_rect.union(quad::bbox(&corners));
                        let mut mesh = r.row.visuals.mesh.clone();
                        for vtx in &mut mesh.vertices {
                            vtx.pos = map_pt(vtx.pos + at.to_vec2() + r.pos.to_vec2());
                        }
                        p.add(Shape::mesh(mesh));
                    }
                    if i == top && real && !v.demo && hit_rect.is_positive() {
                        let id = ui.scope_id().with(("capa", n));
                        let o = ui.interact(hit_rect.expand(2.), id, Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
                        if o.clicked() {
                            act = Some([Act::Album, Act::Artist, Act::Title][n].clone());
                        }
                    }
                } else {
                    if i == top && real && !v.demo {
                        let (id, mut hot) = (ui.scope_id().with(("capa", n)), false);
                        for (j, r) in g.rows.iter().enumerate() {
                            let o = ui
                                .interact(r.rect().translate(at.to_vec2()).expand2(vec2(4., 1.)), id.with(j), Sense::click())
                                .on_hover_cursor(CursorIcon::PointingHand);
                            hot |= o.hovered();
                            if o.clicked() {
                                act = Some([Act::Album, Act::Artist, Act::Title][n].clone());
                            }
                        }
                        let h = lyrics::anim(ctx, id, hot);
                        if h > 0. {
                            for r in &g.rows {
                                if let Some(c) = r.glyphs.first() {
                                    let (b, y) = (r.rect().translate(at.to_vec2()), at.y + r.pos.y + c.pos.y + size * 0.13);
                                    let end = r
                                        .glyphs
                                        .iter()
                                        .rfind(|g| !g.chr.is_whitespace())
                                        .map_or(b.right(), |g| at.x + r.pos.x + g.pos.x + g.advance_width);
                                    p.line_segment(
                                        [pos2(at.x + r.pos.x, y), pos2(end, y)],
                                        Stroke::new((size * 0.055).max(1.), ink([1., 0.965, 0.918], [0.75, 0.9, 1.][n] * h * a)),
                                    );
                                }
                            }
                        }
                    }
                    p.galley(at, g, color);
                }
            }
        }
        act
    }

    /// The arm is only redrawn when the difference would show on screen.
    fn metal(&mut self, source: &SceneSource, map: Map, soft: f32) -> Arc<Mesh> {
        let new = [self.swing.angle, self.swing.height, map.k, map.o.x, map.o.y, soft, source.id_tag() as f32];
        if let Some((old, m)) = &self.metal
            && old[1..] == new[1..]
            && self.arm.travel(old[0] - new[0]) * map.k < soft * 0.05
        {
            return m.clone();
        }
        let m = Arc::new(self.arm.mesh(new[0], new[1], |p| map.at(p), map.k, soft, source.shade().unwrap_or(([0.; 3], 0.))));
        self.metal = Some((new, m.clone()));
        m
    }

    /// Leaves in the wind in the corner, or rain running down.
    fn blow(&self, p: &Painter, area: Rect, t: f64) {
        let v = area.width().max(area.height());
        self.weather.each(t, |x, a| {
            for (_, tex) in &x.tiles {
                if self.sky == Air::Drops {
                    plane(
                        p,
                        tex.id(),
                        area.center() + vec2(0., 0.036 * v * (2. * motion::sway(self.air, 24.) - 1.)),
                        vec2(0.6 * v, 0.),
                        vec2(0., 0.6 * v),
                        0.24 * a,
                    );
                } else {
                    let e = motion::sway(self.air, 11.);
                    let r = (-1.3 + 2.8 * e).to_radians();
                    let s = 0.42 * v * (1. + 0.025 * e);
                    let (x, y) = (Vec2::angled(r) * s, Vec2::angled(r + std::f32::consts::FRAC_PI_2) * s);
                    plane(p, tex.id(), area.right_top() + vec2(0.06 * v, -0.06 * v) - x + y, x, y, 0.5 * a);
                }
            }
        });
    }
}

/// What gets written on the cover.
fn card(now: &Playback) -> Card {
    let same = |a: &str, b: &str| a.trim().to_lowercase() == b.trim().to_lowercase();
    match &now.track {
        Some(t) => Card {
            title: t.title.clone(),
            artist: t.artist.clone(),
            album: if same(&t.album, &t.title) || same(&t.album, &t.artist) { String::new() } else { t.album.clone() },
        },
        None => Card {
            title: tr("Escolha um disco").into(),
            artist: if now.app.is_empty() {
                tr("Dê o play numa música e ela toca aqui").into()
            } else {
                tr1("Dê o play no {} e ele toca aqui", &now.app)
            },
            album: String::new(),
        },
    }
}

/// Lamp light: three rings of transparency.
fn lampshade(p: &Painter, c: Pos2, r: f32, light: Rgb, a: f32) {
    const N: u32 = 48;
    let mut m = Mesh::default();
    m.colored_vertex(c, ink(light, 0.17 * a));
    for i in 0..N {
        let d = Vec2::angled(i as f32 / N as f32 * std::f32::consts::TAU);
        m.colored_vertex(c + d * r * 0.45, ink(light, 0.06 * a));
        m.colored_vertex(c + d * r, Color32::TRANSPARENT);
    }
    for i in 0..N {
        let (a, b) = (1 + i * 2, 1 + (i + 1) % N * 2);
        m.add_triangle(0, a, b);
        m.add_triangle(a, a + 1, b);
        m.add_triangle(a + 1, b + 1, b);
    }
    p.add(Shape::mesh(m));
}
