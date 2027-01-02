//! Lettering: how text is written in the room and the lines on the wall (the current one lit, the previous and the next ones dimmed).
use crate::{motion::settle, paint::*};
use base::Verse;
use egui::{Align2, Color32, ColorImage, Context, CursorIcon, FontFamily, FontId, Galley, Id, Pos2, Rect, Sense, Shape, TextureHandle, TextureOptions, Ui, Vec2, emath::TSTransform, epaint::{TextShape, text::VariationCoords}, pos2, text::{LayoutJob, TextFormat, TextWrapping}, vec2};
use std::{collections::BTreeMap, sync::Arc};

/// Families the window registers with the bold weights of the system font (see the app's `fonts.rs`), from heaviest to lightest.
/// Without them, the regular font's weight axis counts, if there is one.
const STRONG: [(&str, f32); 2] = [("Bold", 700.), ("Semibold", 500.)];

pub struct Ink { pub size: f32, pub weight: f32, pub color: Color32, /// Line height, relative to the size.
    pub line: f32, pub kern: f32 }
/// Finished text, with an ellipsis when it goes past `rows` lines.
pub fn write(ctx: &Context, text: &str, k: &Ink, width: f32, rows: usize) -> Arc<Galley> {
    ctx.fonts_mut(|f| {
        let known = &f.definitions().families;
        let family = STRONG.iter().filter(|s| k.weight >= s.1).map(|s| FontFamily::Name(s.0.into())).find(|n| known.contains_key(n)).unwrap_or(FontFamily::Proportional);
        let format = TextFormat { font_id: FontId::new(k.size, family), color: k.color, extra_letter_spacing: k.kern * k.size, line_height: Some(k.size * k.line), coords: VariationCoords::new([(b"wght", k.weight), (b"opsz", k.size)]), ..Default::default() };
        let mut job = LayoutJob::single_section(text.to_owned(), format);
        job.wrap = TextWrapping { max_width: width, max_rows: rows, ..Default::default() }; job.round_output_to_gui = false;
        f.layout_job(job)
    })
}

struct Row { text: Arc<Galley>, halo: Option<TextureHandle>, from: [f32; 3], to: [f32; 3], since: f64, gone: bool }
impl Row {
    /// Height, scale and opacity now.
    fn now(&self, t: f64) -> [f32; 3] { let e = settle(((t - self.since) / 0.55) as f32); std::array::from_fn(|i| self.from[i] + (self.to[i] - self.from[i]) * e) }
    fn moving(&self, t: f64) -> bool { t - self.since < 0.55 }
}

#[derive(Default)]
pub struct Wall { rows: BTreeMap<usize, Row>, of: Option<u64>, look: (f32, f32, f32), index: Option<i64> }

fn print(key: &str, verses: &[Verse]) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher}; let mut h = DefaultHasher::new(); key.hash(&mut h); verses.len().hash(&mut h);
    for v in verses { v.at_ms.hash(&mut h); v.text.hash(&mut h) } h.finish()
}

/// Line for this instant; -1 before the first. Lights up a touch early.
pub fn current(v: &[Verse], ms: u64) -> i64 { v.partition_point(|v| v.at_ms <= ms + 180) as i64 - 1 }

impl Wall {
    /// Returns the instant of the clicked line and whether something still moves.
    pub fn show(&mut self, ui: &Ui, area: Rect, size: f32, light: Rgb, custom_ink: Option<Rgb>, day: bool, pane: bool, key: &str, verses: &[Verse], ms: u64, t: f64) -> (Option<u64>, bool) {
        let ctx = ui.ctx(); let look = (area.width(), size, ctx.pixels_per_point());
        let of = Some(print(key, verses)); let same = self.of == of; // by content: the list may come cloned at every frame
        let mut cut = false;
        if !same { // other lyrics: the old ones fade in place
            self.of = of; self.index = None;
            let old = std::mem::take(&mut self.rows);
            for (i, (_, mut r)) in old.into_iter().enumerate() { if !r.gone { r.from = r.now(t); r.to = [r.from[0], r.from[1], 0.]; r.since = t; r.gone = true } self.rows.insert(usize::MAX - i, r); }
        }
        if look != self.look { self.look = look; self.rows.clear(); self.index = None; cut = true }
        let i = current(verses, ms);
        if !verses.is_empty() && self.index != Some(i) { self.place(ctx, area, size, verses, i, t, cut); self.index = Some(i) }
        if verses.is_empty() { self.index = None }
        self.rows.retain(|_, r| !r.gone || r.moving(t));

        let warm = custom_ink.unwrap_or_else(|| mix(light, [1.; 3], 0.78));
        let text_alpha = if custom_ink.is_some() { 1.0 } else { 0.94 };
        let soft = custom_ink.is_some_and(|c| {
            let v = c[0].max(c[1]).max(c[2]);
            let s = if v > 0. { (v - c[0].min(c[1]).min(c[2])) / v } else { 0. };
            v * (1. - s * 0.35) < 0.5
        });
        let (halo, glow) = if soft {
            (rgb(255, 250, 240), 0.7)
        } else if pane {
            (rgb(6, 8, 14), 0.9)
        } else if day {
            (rgb(20, 30, 26), 0.6)
        } else {
            (light, 0.55)
        };
        let (mut hit, mut moving) = (None, false); let m = size * 0.5;
        for (&k, r) in &self.rows {
            moving |= r.moving(t); let [y, s, mut a] = r.now(t);
            if !r.gone && r.to[2] > 0. && let Some(v) = verses.get(k) {
                let zone = Rect::from_min_size(area.min + vec2(-10., y - size * 0.2), vec2(area.width() * r.to[1] + 20., r.text.size().y * r.to[1] + size * 0.4));
                let id = ui.scope_id().with(("verso", k)); let o = ui.interact(zone, id, Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
                if o.clicked() { hit = Some(v.at_ms) }
                let hot = ctx.animate_bool_with_time(id, o.hovered(), 0.18); a += (a.max(0.8) - a) * hot; // under the mouse, lights up a little
            }
            if a <= 0.004 { continue }
            if pane { a = (a * 1.92).min(0.46 + (a - 0.24) * 0.71) } // the window behind has lights of its own: the dimmed lines have to show more
            let at = area.min + vec2(0., y); let p = ui.painter();
            if let Some(h) = &r.halo { p.image(h.id(), Rect::from_min_size(at - Vec2::splat(m * s), (r.text.size() + Vec2::splat(2. * m)) * s), UV, ink(halo, glow * a)); }
            draw(p, &r.text, at, s, ink(warm, text_alpha * a));
        }
        (hit, moving)
    }
    /// The current line sits in the middle; the others stack around it.
    fn place(&mut self, ctx: &Context, area: Rect, size: f32, verses: &[Verse], i: i64, t: f64, cut: bool) {
        const SMALL: f32 = 0.78;
        let near = |k: i64| (k >= 0 && (k as usize) < verses.len()).then_some(k as usize);
        let want: Vec<usize> = (i - 1..=i + 2).filter_map(near).collect();
        let pause = if ctx.fonts_mut(|f| f.has_glyph(&FontId::proportional(size), '♪')) { "♪" } else { "•  •  •" };
        let mut texts = BTreeMap::new();
        for &k in &want {
            let text = if verses[k].text.trim().is_empty() { pause } else { &verses[k].text };
            texts.insert(k, write(ctx, text, &Ink { size, weight: 600., color: Color32::PLACEHOLDER, line: 1.17, kern: -0.012 }, area.width(), 2));
        }
        let tall = |k: i64| near(k).and_then(|k| texts.get(&k)).map(|g: &Arc<Galley>| g.size().y);
        let (gap, mut y) = (size * 0.5, BTreeMap::new()); let top = area.height() * 0.46 - tall(i).unwrap_or(0.) / 2.;
        y.insert(i, top); let mut down = top + tall(i).unwrap_or(0.) + gap;
        for k in [i + 1, i + 2] { if let Some(h) = tall(k) { y.insert(k, down); down += h * SMALL + gap } }
        if let Some(h) = tall(i - 1) { y.insert(i - 1, top - gap - h * SMALL); }
        for (k, r) in &mut self.rows { if !want.contains(k) && !r.gone { r.from = r.now(t); r.to = [r.from[0] - size * 0.6, r.from[1], 0.]; r.since = t; r.gone = true } }
        for (k, text) in texts {
            let n = k as i64; let s = if n == i { 1. } else { SMALL }; let at = y[&n];
            let fits = n <= i || at + text.size().y * SMALL <= area.height() + 1.;
            let to = [at, s, if !fits { 0. } else if n == i { 1. } else if n == i + 1 { 0.42 } else { 0.24 }];
            let from = if cut { to } else { self.rows.get(&k).map_or([at + size * 0.6, s, 0.], |r| r.now(t)) };
            let halo = self.rows.remove(&k).and_then(|r| r.halo).or_else(|| halo(ctx, &text, size));
            self.rows.insert(k, Row { text, halo, from, to, since: t, gone: false });
        }
    }
}

pub const UV: Rect = Rect { min: Pos2::ZERO, max: pos2(1., 1.) };
fn draw(p: &egui::Painter, g: &Arc<Galley>, at: Pos2, scale: f32, color: Color32) {
    let mut s = Shape::Text(TextShape::new(Pos2::ZERO, g.clone(), color));
    s.transform(TSTransform::new(at.to_vec2(), scale)); p.add(s);
}

/// Light around the words: the font's finished letters, blurred on a small sheet.
fn halo(ctx: &Context, g: &Galley, size: f32) -> Option<TextureHandle> {
    let (atlas, m, cell) = (ctx.fonts(|f| f.image()), size * 0.5, size * 0.1); // the blur has a radius of 2 cells
    let full = g.size() + Vec2::splat(2. * m); let (w, h) = ((full.x / cell).ceil() as usize, (full.y / cell).ceil() as usize);
    if w == 0 || h == 0 || w * h > 1 << 18 { return None }
    let mut a = vec![0f32; w * h]; let [aw, ah] = atlas.resolution();
    for row in &g.rows { for q in row.row.visuals.mesh.vertices[row.row.visuals.glyph_vertex_range.clone()].chunks_exact(4) {
        let (mut pos, mut uv) = (Rect::NOTHING, Rect::NOTHING); for v in q { pos.extend_with(v.pos); uv.extend_with(v.uv) }
        let n = uv.size().round(); if n.x < 1. || n.y < 1. { continue }
        let step = pos.size() / n; let area = step.x * step.y / (cell * cell);
        for j in 0..n.y as usize { for i in 0..n.x as usize {
            let (u, v) = (uv.left().round() as usize + i, uv.top().round() as usize + j); if u >= aw || v >= ah { continue }
            let c = atlas.pixels()[v * aw + u].a() as f32 / 255.; if c == 0. { continue }
            let p = (row.pos + pos.min.to_vec2() + vec2((i as f32 + 0.5) * step.x + m, (j as f32 + 0.5) * step.y + m)) / cell;
            let (x, y) = (p.x as usize, p.y as usize); if x < w && y < h { a[y * w + x] += c * area }
        } }
    } }
    let kernel = [0.028, 0.066, 0.122, 0.177, 0.214, 0.177, 0.122, 0.066, 0.028f32];
    for (dx, dy) in [(1i32, 0i32), (0, 1)] {
        let src = a.clone();
        for y in 0..h as i32 { for x in 0..w as i32 {
            a[(y * w as i32 + x) as usize] = kernel.iter().enumerate().map(|(i, k)| { let o = i as i32 - 4; let (x, y) = (x + o * dx, y + o * dy); if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 { 0. } else { src[(y * w as i32 + x) as usize] * k } }).sum();
        } }
    }
    let px = a.into_iter().map(|v| Color32::from_white_alpha(byte(v.min(1.)))).collect();
    Some(ctx.load_texture("letra", ColorImage::new([w, h], px), TextureOptions::LINEAR))
}

/// Dark tag with title and artist in the middle of the cover pointed at. `a`: opacity.
pub fn chip(p: &egui::Painter, title: &str, artist: &str, at: Pos2, max: f32, a: f32) {
    let ctx = p.ctx(); let ink_of = |size, weight, alpha| Ink { size, weight, color: ink([1.; 3], alpha * a), line: 1.3, kern: 0. };
    let t = write(ctx, title, &ink_of(13., 600., 1.), max, 1); let s = (!artist.is_empty()).then(|| write(ctx, artist, &ink_of(12., 400., 0.72), max, 1));
    let sub = s.as_ref().map_or(Vec2::ZERO, |s| s.size()); let play = 16.;
    let size = vec2((t.size().x + play).max(sub.x) + 26., t.size().y + sub.y + 15.);
    let r = Align2::CENTER_CENTER.anchor_size(at, size); let r = Rect::from_min_size((r.min * ctx.pixels_per_point()).round() / ctx.pixels_per_point(), size);
    p.rect(r, 10., ink(rgb(24, 19, 17), 0.88 * a), egui::Stroke::new(1., ink([1.; 3], 0.26 * a)), egui::StrokeKind::Inside);
    let line = pos2(r.center().x - (t.size().x + play) / 2., r.top() + 7.5); let (x, y) = (line.x, line.y + t.size().y / 2.);
    p.add(Shape::convex_polygon(vec![pos2(x, y - 5.), pos2(x + 9., y), pos2(x, y + 5.)], ink([1.; 3], a), egui::Stroke::NONE));
    let under = line.y + t.size().y; p.galley(line + vec2(play, 0.), t, Color32::WHITE);
    if let Some(s) = s { p.galley(pos2(r.center().x - s.size().x / 2., under), s, Color32::WHITE); }
}

pub fn anim(ctx: &Context, id: Id, on: bool) -> f32 { ctx.animate_bool_with_time(id, on, 0.22) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cloned_lyrics_are_the_same_lyrics() {
        let v = vec![Verse { at_ms: 1, text: "a".into() }, Verse { at_ms: 9, text: "b".into() }]; let mut w = v.clone();
        assert_eq!(print("x", &v), print("x", &w)); assert_ne!(print("x", &v), print("y", &v)); w[1].text = "c".into(); assert_ne!(print("x", &v), print("x", &w));
    }
    #[test]
    fn verso_do_instante() {
        let v: Vec<Verse> = [1000, 4000, 4000, 9000].map(|at_ms| Verse { at_ms, text: "a".into() }).into();
        assert_eq!([0, 819, 820, 3819, 3820, 99999].map(|t| current(&v, t)), [-1, -1, 0, 0, 2, 3]);
        assert_eq!(current(&[], 5), -1);
    }
}
