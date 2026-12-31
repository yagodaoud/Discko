//! A sala: foto, disco girando, braço, capa, prateleira, abajur, chuva e letra na parede.
//!
//! `forno` assa as peças em texturas numa thread própria; `Room` só as empilha com malhas, então um quadro custa quase nada.
use base::*;
use camera::Camera;
use chrono::Timelike;
use egui::{Color32, Context, CursorIcon, Galley, epaint::MarginF32, Mesh, Painter, Pos2, Rect, Sense, Shape, Stroke, TextureHandle, TextureId, TextureOptions, Ui, Vec2, pos2, vec2};
use forno::{Batch, Card, Desk, Geo, Id, Photo, Slot, Tint, Want};
use std::{collections::VecDeque, sync::{Arc, mpsc}, time::Instant};
use tinta::{Palette, Rgb, ink, mix, rgb};

mod braco;
mod camera;
mod forno;
mod letra;
mod tempo;
mod tinta;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Theme { pub id: &'static str, pub title: &'static str, pub swatch: [u32; 2] }
pub const THEMES: &[Theme] = &[
    Theme { id: "auto", title: "Automático", swatch: [0xf3dfb8, 0x4a2c1a] },
    Theme { id: "capa", title: "Do álbum", swatch: [0xd8d4cc, 0x55555c] },
    Theme { id: "manha", title: "Manhã", swatch: [0xfff3da, 0xd9b98a] },
    Theme { id: "noite", title: "Noite", swatch: [0xffb060, 0x3a2015] },
    Theme { id: "chuva", title: "Chuva", swatch: [0x9fb6c4, 0x263640] },
    Theme { id: "entardecer", title: "Entardecer", swatch: [0xff9a4d, 0xb0486e] },
    Theme { id: "neon", title: "Neon", swatch: [0xff4fc0, 0x5a3fd6] },
    Theme { id: "floresta", title: "Floresta", swatch: [0xffc070, 0x3f7a52] },
];

/// Tudo que a sala precisa saber neste quadro.
pub struct View<'a> {
    pub now: &'a Playback,
    /// Já reduzida; `None` mostra a capa de reserva.
    pub cover: Option<Pixels>,
    /// Na ordem da prateleira, do mais recente (à direita) para o mais antigo.
    pub shelf: &'a [(Item, Option<Pixels>)],
    pub theme: &'a str,
    /// Vazio: sem letra na parede.
    pub verses: &'a [Verse],
    /// Papel de parede: quantos quadros por segundo no máximo (0: só redesenha quando alguém pede) e o que a barra de tarefas cobre.
    pub fps: Option<u32>, pub clear: MarginF32,
}

/// O que a pessoa fez na sala neste quadro.
#[derive(Clone, Debug, PartialEq)]
pub enum Act { None, /// Clicou num disco da prateleira.
    Shelf(usize), /// Clicou num verso: ir para este instante.
    Seek(u64), /// Clicou no título, artista ou álbum da capa.
    Title, Artist, Album }

#[derive(Default)]
pub struct Room { on: Option<Stage> }
impl Room {
    /// Ocupa a `ui` inteira. Pede o próximo quadro sozinha, só quando algo se mexe.
    pub fn show(&mut self, ui: &mut Ui, v: &View) -> Act { self.on.get_or_insert_with(|| Stage::new(ui.ctx())).show(ui, v) }
    /// A cena já apareceu (a primeira leva uns instantes para assar).
    pub fn ready(&self) -> bool { self.on.as_ref().is_some_and(|s| s.scene.is_some()) }
}

/// Quanto se espera pela capa antes de mostrar a de reserva.
const PATIENCE: f64 = 1.5;
/// Bytes que sobem para a placa de vídeo por quadro.
const UPLOAD: usize = 2 << 20;

struct Tex { tiles: Vec<(Rect, TextureHandle)>, card: Card, since: f64 }
/// Uma camada da cena: a peça de agora e as que ainda somem por baixo.
#[derive(Default)]
struct Layer { stack: Vec<Tex>, fade: f64 }
impl Layer {
    fn put(&mut self, tex: Tex, fade: f64) { if fade == 0. { self.stack.clear() } self.fade = fade; self.stack.push(tex); }
    fn alpha(&self, x: &Tex, t: f64) -> f32 { if self.fade == 0. { 1. } else { tempo::smooth(((t - x.since) / self.fade) as f32) } }
    /// Joga fora o que já está coberto. Devolve se ainda há transição.
    fn sweep(&mut self, t: f64) -> bool {
        if let Some(i) = self.stack.iter().rposition(|x| self.alpha(x, t) >= 1.) { self.stack.drain(..i); }
        if self.stack.len() == 1 && self.stack[0].tiles.is_empty() && self.alpha(&self.stack[0], t) >= 1. { self.stack.clear() }
        self.stack.last().is_some_and(|x| self.alpha(x, t) < 1.)
    }
    /// Peça vazia no topo quer dizer que a de baixo está sumindo.
    fn each(&self, t: f64, mut f: impl FnMut(&Tex, f32)) {
        let out = self.stack.last().filter(|x| x.tiles.is_empty()).map_or(1., |x| 1. - self.alpha(x, t));
        for x in &self.stack { if !x.tiles.is_empty() { f(x, self.alpha(x, t) * out) } }
    }
}

/// Peças que já chegaram do forno e sobem aos poucos.
struct Coming { batch: Batch, ready: Vec<(Id, Vec<(Rect, TextureHandle)>)> }

struct Stage {
    desk: Arc<Desk>, oven: mpsc::Receiver<Batch>, asked: Option<Want>, coming: VecDeque<Coming>,
    scene: Option<(&'static Camera, Photo)>, arm: braco::Arm, light: [(Option<Rgb>, f64); 2],
    back: Layer, plate: Layer, sleeve: Layer, disc: Layer, pin: Layer, weather: Layer, shelf: [Layer; 4],
    epoch: Instant, clock: tempo::Clock, pace: tempo::Pace, platter: tempo::Platter, swing: tempo::Swing, air: f32, born: f64,
    /// Tamanho pedido e desde quando; capa e prateleira pedidas e desde quando se espera por elas.
    size: (usize, usize, f64), cover: (String, f64), slots: Vec<(String, f64)>,
    seen: Option<(String, bool, f64, f64)>, wall: letra::Wall, metal: Option<([f32; 6], Arc<Mesh>)>, tag: [(String, String); 4],
}
impl Drop for Stage { fn drop(&mut self) { self.desk.close() } }

/// Como um ponto da foto cai na janela, agora.
#[derive(Clone, Copy)]
struct Map { k: f32, o: Pos2 }
impl Map {
    fn at(&self, p: Pos2) -> Pos2 { self.o + p.to_vec2() * self.k }
    fn rect(&self, r: Rect) -> Rect { Rect::from_min_max(self.at(r.min), self.at(r.max)) }
}

fn white(a: f32) -> Color32 { Color32::from_white_alpha(tinta::byte(a)) }
/// Quadrilátero com textura: centro e meios eixos.
fn plane(p: &Painter, tex: TextureId, c: Pos2, x: Vec2, y: Vec2, a: f32) {
    let mut m = Mesh::with_texture(tex);
    for (sx, sy) in [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)] { m.vertices.push(egui::epaint::Vertex { pos: c + x * sx + y * sy, uv: pos2((sx + 1.) / 2., (sy + 1.) / 2.), color: white(a) }) }
    m.add_triangle(0, 1, 2); m.add_triangle(0, 2, 3); p.add(Shape::mesh(m));
}

impl Stage {
    fn new(ctx: &Context) -> Self {
        let (desk, (send, oven), wake) = (Arc::new(Desk::default()), mpsc::channel(), ctx.clone()); let mine = desk.clone();
        std::thread::Builder::new().name("sala".into()).spawn(move || forno::work(mine, send, move || wake.request_repaint())).expect("thread da sala");
        Self {
            desk, oven, asked: None, coming: VecDeque::new(), scene: None, arm: braco::Arm::new(&camera::LARGA), light: [(None, 0.); 2],
            back: Layer::default(), plate: Layer::default(), sleeve: Layer::default(), disc: Layer::default(), pin: Layer::default(), weather: Layer::default(), shelf: Default::default(),
            epoch: Instant::now(), clock: Default::default(), pace: Default::default(), platter: Default::default(), swing: Default::default(), air: 0., born: 0.,
            size: (0, 0, 0.), cover: Default::default(), slots: vec![], seen: None, wall: Default::default(), metal: None, tag: Default::default(),
        }
    }

    fn show(&mut self, ui: &mut Ui, v: &View) -> Act {
        let area = ui.max_rect(); let ctx = ui.ctx().clone(); let ppp = ctx.pixels_per_point(); let t = self.epoch.elapsed().as_secs_f64();
        ui.allocate_rect(area, Sense::hover());
        if area.width() < 2. || area.height() < 2. { return Act::None }
        ui.painter().rect_filled(area, 0., Color32::from_rgb(11, 15, 16));
        self.order(&ctx, area.size() * ppp, ppp, v, t);
        let mut busy = self.unload(&ctx, t); if busy { ctx.request_repaint() }
        let Some((cam, photo)) = self.scene else { return Act::None };

        // relógio
        let dt = self.clock.tick(t); let len = v.now.track.as_ref().map_or(0., |t| t.duration_ms as f64 / 1000.); let pos = v.now.position() as f64 / 1000.;
        let on = v.now.playing && v.now.track.is_some(); self.notice(v, on, pos, t);
        self.platter.step(dt, on); self.air += dt * self.platter.rate;
        let arm = &self.arm; self.swing.step(dt, arm, |ahead| arm.angle(tempo::groove(on, pos + ahead, len)));
        let turning = on || self.platter.rate > 0.; busy |= self.swing.busy() || turning && self.platter.rate < 1.;
        for l in [&mut self.back, &mut self.plate, &mut self.sleeve, &mut self.disc, &mut self.pin, &mut self.weather].into_iter().chain(&mut self.shelf) { busy |= l.sweep(t) }

        // de trás para a frente
        let p = ui.painter().with_clip_rect(area); let (k, o) = cam.fit_clear(area.size(), v.clear); let map = Map { k, o: area.min + o };
        let stack = |l: &Layer| l.each(t, |x, a| for (r, tex) in &x.tiles { p.image(tex.id(), map.rect(*r), letra::UV, white(a)); });
        let covered = self.plate.stack.last().is_some_and(|x| x.tiles.iter().fold(Rect::NOTHING, |r, t| r.union(map.rect(t.0))).expand(0.6).contains_rect(area));
        if !covered { stack(&self.back) }
        stack(&self.plate);
        let e = tempo::smooth(((t - self.light[1].1) / 1.6) as f32); let [was, now] = self.light; let lamp = |d: Rgb| mix(was.0.unwrap_or(d), now.0.unwrap_or(d), e);
        let (seek, moving) = self.wall.show(ui, map.rect(cam.wall), ((if cam.tall { 50. } else { 46. }) * k).max(13.), lamp([1., 0.66, 0.34]), photo == Photo::Manha,
            v.now.track.as_ref().map_or("", |t| &t.key), v.verses, (pos * 1000.) as u64, t);
        busy |= moving; let mut act = seek.map_or(Act::None, Act::Seek);
        for l in &self.shelf { stack(l) }
        for (i, q) in cam.shelf.iter().enumerate() {
            let n = cam.shelf.len() - 1 - i; let q = q.map(|p| map.at(p)); let zone = Rect::from_points(&q); // o mais recente fica à direita
            let (id, item) = (ui.scope_id().with(("disco", i)), v.shelf.get(n)); let mut hot = false;
            if let Some((item, _)) = item {
                let r = ui.interact(zone, id, Sense::click()).on_hover_cursor(CursorIcon::PointingHand); hot = r.hovered();
                if r.clicked() { act = Act::Shelf(n) }
                if hot { self.tag[i] = (item.title.clone(), item.subtitle.clone()) }
            }
            let a = letra::anim(&ctx, id, hot);
            if a > 0. {
                p.add(Shape::convex_polygon(q.to_vec(), ink(rgb(255, 220, 174), 0.16 * a), Stroke::new(2., ink(rgb(255, 226, 186), 0.85 * a))));
                letra::chip(&p, &self.tag[i].0, &self.tag[i].1, zone.center(), (zone.width() - 34.).max(110.), a);
            }
        }
        stack(&self.sleeve);
        if let Some(a) = self.words(ui, &p, cam, map, v, t) { act = a }

        // disco: um quadrilátero no plano do prato, com o giro nos cantos
        let (c, x, y) = cam.plane(); let (sin, cos) = self.platter.angle.sin_cos();
        self.disc.each(t, |d, a| for (_, tex) in &d.tiles { plane(&p, tex.id(), map.at(c), (x * cos + y * sin) * k, (y * cos - x * sin) * k, a) });
        stack(&self.pin); p.add(Shape::Mesh(self.metal(photo, map, 1. / ppp)));
        if photo != Photo::Manha { lampshade(&p, map.at(cam.lamp), 750. * k, lamp([1., 0.63, 0.27]), tempo::breath(self.air)) }
        self.blow(&p, area, photo, t);

        let dusk = 1. - tempo::smooth(((t - self.born) / 0.5) as f32); // a primeira cena acende
        if dusk > 0. { busy = true; p.rect_filled(area, 0., Color32::from_rgb(11, 15, 16).gamma_multiply(dusk)); }
        if (busy || turning) && v.fps != Some(0) {
            // minimizada ou coberta, só confere de vez em quando se já voltou
            let hidden = ctx.input(|i| { i.viewport().visible() == Some(false) });
            let wait = if hidden { Some(1.) } else { self.pace.wait(t, self.clock.beat(), busy) };
            let wait = match v.fps { Some(n) => Some(wait.unwrap_or(0.).max(1. / n as f64)), None => wait };
            match wait { Some(s) => ctx.request_repaint_after_secs((s - (self.epoch.elapsed().as_secs_f64() - t)).max(0.001) as f32), None => ctx.request_repaint() }
        }
        act
    }

    /// Escolhe o que a cena deve mostrar e deixa o pedido no forno se algo mudou.
    fn order(&mut self, ctx: &Context, px: Vec2, ppp: f32, v: &View, t: f64) {
        let (w, h) = (px.x.round() as usize, px.y.round() as usize);
        if (self.size.0, self.size.1) != (w, h) { self.size = (w, h, t) }
        let mut geo = Geo::new(w, h, v.clear * ppp);
        if let Some(a) = &self.asked && !a.geo.same(&geo) { // enquanto a borda é arrastada, a cena pronta só é esticada
            let left = 0.15 - (t - self.size.2); if left > 0. { ctx.request_repaint_after_secs(left as f32 + 0.005); geo = a.geo }
        }
        let theme = if v.theme == "auto" {
            let now = chrono::Local::now(); let day = (6..17).contains(&now.hour()); let past = now.minute() * 60 + now.second();
            ctx.request_repaint_after_secs((3601 - past.min(3600)) as f32); if day { "manha" } else { "noite" }
        } else { v.theme };
        let (photo, tint) = match theme {
            "manha" => (Photo::Manha, Tint::None), "chuva" => (Photo::Chuva, Tint::None), "capa" => (Photo::Noite, Tint::Album),
            "entardecer" => (Photo::Noite, Tint::Fixed(Palette::new(0xb0486e, 0xff9a4d, 0.62))), "neon" => (Photo::Chuva, Tint::Fixed(Palette::new(0x5a3fd6, 0xff4fc0, 0.8))),
            "floresta" => (Photo::Noite, Tint::Fixed(Palette::new(0x3f7a52, 0xffc070, 0.62))), _ => (Photo::Noite, Tint::None),
        };
        let late = |since: f64| { let left = PATIENCE - (t - since); if left > 0. { ctx.request_repaint_after_secs(left as f32 + 0.01) } left <= 0. };
        // a capa e o texto trocam juntos: enquanto a capa não chega, fica a anterior
        let key = v.now.track.as_ref().map_or("", |t| &t.key); if self.cover.0 != key { self.cover = (key.to_owned(), t) }
        let art = v.now.track.as_ref().is_some_and(|t| t.art != Art::None);
        let (cover, card) = match &self.asked { Some(a) if v.cover.is_none() && art && !late(self.cover.1) => (a.cover.clone(), a.card.clone()), _ => (v.cover.clone(), card(v.now)) };
        let n = geo.cam.shelf.len(); self.slots.resize(n, Default::default());
        let shelf: Vec<Slot> = (0..n).map(|i| {
            let (item, pic) = v.shelf.get(n - 1 - i)?; let mark = if item.uri.is_empty() { &item.title } else { &item.uri };
            if self.slots[i].0 != *mark { self.slots[i] = (mark.clone(), t) }
            if pic.is_none() && item.art != Art::None && !late(self.slots[i].1) { return self.asked.as_ref().and_then(|a| a.shelf.get(i).cloned()).flatten() }
            Some(pic.clone())
        }).collect();
        let want = Want { geo, photo, tint, cover, card, shelf };
        if self.asked.as_ref().is_none_or(|a| !a.same(&want)) { self.asked = Some(want.clone()); self.desk.put(want) }
    }

    /// Recebe o que o forno terminou; uma remessa só entra em cena quando subiu inteira.
    fn unload(&mut self, ctx: &Context, t: f64) -> bool {
        self.coming.extend(self.oven.try_iter().map(|batch| Coming { batch, ready: vec![] }));
        let mut left = UPLOAD as isize;
        while let Some(c) = self.coming.front_mut() {
            while let Some(p) = c.batch.pieces.first_mut() {
                if c.ready.last().is_none_or(|r| r.0 != p.id) { c.ready.push((p.id, vec![])); p.tiles.reverse() }
                while let Some((r, img)) = p.tiles.pop() {
                    left -= (img.pixels().len() * 4) as isize;
                    let how = TextureOptions { mipmap_mode: (p.id == Id::Disc).then_some(egui::TextureFilter::Linear), ..TextureOptions::LINEAR };
                    c.ready.last_mut().unwrap().1.push((r, ctx.load_texture("sala", img, how)));
                    if left <= 0 { return true }
                }
                c.batch.pieces.remove(0);
            }
            let Coming { batch, ready } = self.coming.pop_front().unwrap(); let first = self.scene.is_none(); let cut = first || batch.cut;
            if let Some((cam, photo)) = batch.scene {
                if self.scene.is_none_or(|s| !std::ptr::eq(s.0, cam)) { self.arm = braco::Arm::new(cam); self.swing = tempo::Swing::at(self.arm.angle(braco::REST)); self.metal = None; self.seen = None }
                if first { self.born = t } self.scene = Some((cam, photo));
            }
            if let Some(l) = batch.light { self.light = [if cut { (l, 0.) } else { self.light[1] }, (l, if cut { -9. } else { t })] }
            for (id, tiles) in ready {
                let (layer, fade) = match id {
                    Id::Back => (&mut self.back, 1.6), Id::Plate => (&mut self.plate, 1.6), Id::Pin => (&mut self.pin, 1.6), Id::Weather => (&mut self.weather, 1.6),
                    Id::Sleeve => (&mut self.sleeve, 0.75), Id::Disc => (&mut self.disc, 0.75), Id::Shelf(i) => (&mut self.shelf[i], 0.75),
                };
                layer.put(Tex { tiles, card: batch.card.clone(), since: t }, if cut { 0. } else { fade });
            }
        }
        false
    }

    /// Compara com o quadro passado: trocou de música, deu play, pulou.
    fn notice(&mut self, v: &View, on: bool, pos: f64, t: f64) {
        let key = v.now.track.as_ref().map_or("", |t| &t.key);
        match &mut self.seen {
            None => { if on { self.swing.go(false) } self.seen = Some((key.to_owned(), on, pos, t)) }
            Some((k, was, p, at)) => {
                let guess = *p + if *was { t - *at } else { 0. }; let (changed, flipped, jumped) = (k != key, *was != on, (pos - guess).abs() > 1.6);
                if flipped || on && (changed || jumped) { self.swing.go(changed && !flipped) }
                if changed { *k = key.to_owned() } (*was, *p, *at) = (on, pos, t);
            }
        }
    }

    /// Título, artista e álbum impressos na capa; só as palavras levam a algum lugar.
    fn words(&self, ui: &Ui, p: &Painter, cam: &Camera, map: Map, v: &View, t: f64) -> Option<Act> {
        let (ctx, mut act) = (ui.ctx(), None); let box_ = map.rect(Rect::from_points(&cam.sleeve)); let k = map.k;
        let top = self.sleeve.stack.len().wrapping_sub(1); let e = self.sleeve.stack.last().map_or(1., |x| self.sleeve.alpha(x, t));
        for (i, x) in self.sleeve.stack.iter().enumerate() {
            let a = if i == top { e } else { (1. - e) * self.sleeve.alpha(x, t) }; if a <= 0. { continue }
            let mut y = box_.bottom() - (if cam.tall { 162. } else { 36. }) * k;
            // de baixo para cima: tamanho, o menor que ainda se lê, peso, tinta, linha, linhas, folga
            for (n, (text, size, least, weight, alpha, line, rows, gap)) in [(&x.card.album, 25., 10., 400., 0.68, 1.3, 1, 0.), (&x.card.artist, 30., 11., 500., 0.9, 1.25, 2, 8.), (&x.card.title, 44., 14., 700., 1., 1.16, 2, 0.)].into_iter().enumerate() {
                if text.is_empty() { continue }
                let size = f32::max(size * k, least); let color = ink([1., 0.965, 0.918], alpha * a);
                let g: Arc<Galley> = letra::write(ctx, text, &letra::Ink { size, weight, color, line, kern: if n == 2 { -0.018 } else { 0. } }, box_.width() - 80. * k, rows);
                y -= g.size().y; let at = pos2(box_.left() + 40. * k, y); y -= gap * k;
                let real = v.now.track.is_some() || n == 2;
                if i == top && real {
                    let (id, mut hot) = (ui.scope_id().with(("capa", n)), false);
                    for (j, r) in g.rows.iter().enumerate() {
                        let o = ui.interact(r.rect().translate(at.to_vec2()).expand2(vec2(4., 1.)), id.with(j), Sense::click()).on_hover_cursor(CursorIcon::PointingHand); hot |= o.hovered();
                        if o.clicked() { act = Some([Act::Album, Act::Artist, Act::Title][n].clone()) }
                    }
                    let h = letra::anim(ctx, id, hot);
                    if h > 0. { for r in &g.rows { if let Some(c) = r.glyphs.first() {
                        let (b, y) = (r.rect().translate(at.to_vec2()), at.y + r.pos.y + c.pos.y + size * 0.13);
                        let end = r.glyphs.iter().rfind(|g| !g.chr.is_whitespace()).map_or(b.right(), |g| at.x + r.pos.x + g.pos.x + g.advance_width);
                        p.line_segment([pos2(at.x + r.pos.x, y), pos2(end, y)], Stroke::new((size * 0.055).max(1.), ink([1., 0.965, 0.918], [0.75, 0.9, 1.][n] * h * a)));
                    } } }
                }
                p.galley(at, g, color);
            }
        }
        act
    }

    /// O braço só é redesenhado quando a diferença apareceria na tela.
    fn metal(&mut self, photo: Photo, map: Map, soft: f32) -> Arc<Mesh> {
        let new = [self.swing.angle, self.swing.height, map.k, map.o.x, map.o.y, photo as u8 as f32 + soft];
        if let Some((old, m)) = &self.metal && old[1..] == new[1..] && self.arm.travel(old[0] - new[0]) * map.k < soft * 0.05 { return m.clone() }
        let m = Arc::new(self.arm.mesh(new[0], new[1], |p| map.at(p), map.k, soft, photo.metal())); self.metal = Some((new, m.clone())); m
    }

    /// Folhas ao vento no canto, ou chuva escorrendo.
    fn blow(&self, p: &Painter, area: Rect, photo: Photo, t: f64) {
        let v = area.width().max(area.height());
        self.weather.each(t, |x, a| for (_, tex) in &x.tiles {
            if photo == Photo::Chuva { plane(p, tex.id(), area.center() + vec2(0., 0.036 * v * (2. * tempo::sway(self.air, 24.) - 1.)), vec2(0.6 * v, 0.), vec2(0., 0.6 * v), 0.24 * a) }
            else {
                let e = tempo::sway(self.air, 11.); let r = (-1.3 + 2.8 * e).to_radians(); let s = 0.42 * v * (1. + 0.025 * e); let (x, y) = (Vec2::angled(r) * s, Vec2::angled(r + std::f32::consts::FRAC_PI_2) * s);
                plane(p, tex.id(), area.right_top() + vec2(0.06 * v, -0.06 * v) - x + y, x, y, 0.5 * a);
            }
        });
    }
}

/// O que se escreve na capa.
fn card(now: &Playback) -> Card {
    let same = |a: &str, b: &str| a.trim().to_lowercase() == b.trim().to_lowercase();
    match &now.track {
        Some(t) => Card { title: t.title.clone(), artist: t.artist.clone(), album: if same(&t.album, &t.title) || same(&t.album, &t.artist) { String::new() } else { t.album.clone() } }, // álbum homônimo não repete
        None => Card { title: tr("Escolha um disco").into(), artist: if now.app.is_empty() { tr("Dê o play numa música e ela toca aqui").into() } else { tr1("Dê o play no {} e ele toca aqui", &now.app) }, album: String::new() },
    }
}

/// Luz do abajur: três anéis de transparência.
fn lampshade(p: &Painter, c: Pos2, r: f32, light: Rgb, a: f32) {
    const N: u32 = 48; let mut m = Mesh::default(); m.colored_vertex(c, ink(light, 0.17 * a));
    for i in 0..N { let d = Vec2::angled(i as f32 / N as f32 * std::f32::consts::TAU); m.colored_vertex(c + d * r * 0.45, ink(light, 0.06 * a)); m.colored_vertex(c + d * r, Color32::TRANSPARENT); }
    for i in 0..N { let (a, b) = (1 + i * 2, 1 + (i + 1) % N * 2); m.add_triangle(0, a, b); m.add_triangle(a, a + 1, b); m.add_triangle(a + 1, b + 1, b) }
    p.add(Shape::mesh(m));
}
