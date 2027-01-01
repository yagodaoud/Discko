//! Image math: resizing, soft outline, colors and blending. No dependencies.
use egui::{Color32, Pos2, Rect};

pub type Rgb = [f32; 3];
pub const fn hex(v: u32) -> Rgb { [(v >> 16 & 255) as f32 / 255., (v >> 8 & 255) as f32 / 255., (v & 255) as f32 / 255.] }
pub const fn rgb(r: u8, g: u8, b: u8) -> Rgb { [r as f32 / 255., g as f32 / 255., b as f32 / 255.] }
pub fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb { [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t] }
pub fn ink(c: Rgb, a: f32) -> Color32 { pack([c[0] * a, c[1] * a, c[2] * a, a]) }
pub fn byte(v: f32) -> u8 { (v * 255. + 0.5) as u8 }

/// Color already multiplied by its opacity.
pub type Px = [f32; 4];
pub fn pack(c: Px) -> Color32 { Color32::from_rgba_premultiplied(byte(c[0]), byte(c[1]), byte(c[2]), byte(c[3])) }
pub fn unpack(c: Color32) -> Px { [c.r() as f32 / 255., c.g() as f32 / 255., c.b() as f32 / 255., c.a() as f32 / 255.] }
pub fn solid(c: Rgb, a: f32) -> Px { [c[0] * a, c[1] * a, c[2] * a, a] }
pub fn over(d: Px, s: Px) -> Px { let k = 1. - s[3]; [s[0] + d[0] * k, s[1] + d[1] * k, s[2] + d[2] * k, s[3] + d[3] * k] }
pub fn times(c: Px, a: f32) -> Px { c.map(|v| v * a) }

/// Value on a scale with increasing stops.
pub fn ramp(stops: &[(f32, f32)], t: f32) -> f32 {
    if t <= stops[0].0 { return stops[0].1 }
    for w in stops.windows(2) { if t <= w[1].0 { return w[0].1 + (w[1].1 - w[0].1) * (t - w[0].0) / (w[1].0 - w[0].0) } }
    stops[stops.len() - 1].1
}

/// Raw image: `ch` bytes per point (3 or 4, the latter already multiplied by opacity).
pub struct Raw<'a> { pub px: &'a [u8], pub w: usize, pub h: usize, pub ch: usize }

struct Taps { first: Vec<i32>, weights: Vec<f32>, n: usize }
/// Catmull-Rom, widened when reducing, so the photo doesn't alias.
fn taps(from: f32, to: f32, out: usize) -> Taps {
    let step = (to - from) / out as f32; let wide = step.abs().max(1.); let n = (4. * wide).ceil() as usize + 1;
    let (mut first, mut weights) = (Vec::with_capacity(out), Vec::with_capacity(out * n));
    for i in 0..out {
        let c = from + (i as f32 + 0.5) * step - 0.5; let f = (c - 2. * wide).ceil() as i32; first.push(f);
        let at = weights.len();
        for j in 0..n {
            let x = ((f + j as i32) as f32 - c).abs() / wide;
            weights.push(if x < 1. { 1.5 * x * x * x - 2.5 * x * x + 1. } else if x < 2. { -0.5 * x * x * x + 2.5 * x * x - 4. * x + 2. } else { 0. });
        }
        let sum: f32 = weights[at..].iter().sum(); weights[at..].iter_mut().for_each(|w| *w /= sum);
    }
    Taps { first, weights, n }
}
/// Piece `r` of the image at size `w`×`h`. Past the edge, repeats the edge. Uses few rows of memory.
pub fn resample(s: &Raw, r: Rect, w: usize, h: usize) -> Vec<Color32> {
    if w == 0 || h == 0 || s.w == 0 || s.h == 0 { return vec![Color32::TRANSPARENT; w * h] }
    let (tx, ty) = (taps(r.left(), r.right(), w), taps(r.top(), r.bottom(), h));
    let mut ring = vec![0f32; ty.n * w * 4]; let mut held = vec![i32::MIN; ty.n];
    let mut out = Vec::with_capacity(w * h); let mut row = vec![0f32; w * 4];
    for y in 0..h {
        row.fill(0.);
        for j in 0..ty.n {
            let sy = ty.first[y] + j as i32; let slot = sy.rem_euclid(ty.n as i32) as usize; let line = &mut ring[slot * w * 4..(slot + 1) * w * 4];
            if held[slot] != sy {
                held[slot] = sy;
                let src = &s.px[sy.clamp(0, s.h as i32 - 1) as usize * s.w * s.ch..][..s.w * s.ch];
                for (x, o) in line.chunks_exact_mut(4).enumerate() {
                    let mut c = [0f32; 4];
                    for (i, k) in tx.weights[x * tx.n..(x + 1) * tx.n].iter().enumerate() {
                        let p = &src[(tx.first[x] + i as i32).clamp(0, s.w as i32 - 1) as usize * s.ch..];
                        c[0] += p[0] as f32 * k; c[1] += p[1] as f32 * k; c[2] += p[2] as f32 * k; c[3] += if s.ch == 4 { p[3] as f32 * k } else { 255. * k };
                    }
                    o.copy_from_slice(&c);
                }
            }
            let k = ty.weights[y * ty.n + j];
            if k != 0. { for (a, b) in row.iter_mut().zip(line.iter()) { *a += b * k } }
        }
        out.extend(row.chunks_exact(4).map(|c| { let v = |x: f32| (x + 0.5) as u8; let a = v(c[3]); Color32::from_rgba_premultiplied(v(c[0]).min(a), v(c[1]).min(a), v(c[2]).min(a), a) }));
    }
    out
}

/// How much of each point of a `w`×`h` sheet the polygon covers (0 to 1).
pub fn coverage(poly: &[Pos2], w: usize, h: usize) -> Vec<f32> {
    const SUB: usize = 4;
    let mut out = vec![0f32; w * h]; let mut cuts: Vec<f32> = vec![];
    for sub in 0..h * SUB {
        let y = (sub as f32 + 0.5) / SUB as f32; cuts.clear();
        for i in 0..poly.len() {
            let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
            if (a.y <= y) != (b.y <= y) { cuts.push(a.x + (y - a.y) / (b.y - a.y) * (b.x - a.x)) }
        }
        cuts.sort_by(f32::total_cmp);
        let row = &mut out[sub / SUB * w..][..w];
        for c in cuts.chunks_exact(2) {
            let (x0, x1) = (c[0].clamp(0., w as f32), c[1].clamp(0., w as f32));
            for (x, v) in row.iter_mut().enumerate().take((x1.ceil() as usize).min(w)).skip(x0 as usize) { *v += (x1.min(x as f32 + 1.) - x0.max(x as f32)).max(0.) / SUB as f32 }
        }
    }
    out
}
/// Distance to the edge of a quadrilateral, positive inside.
pub fn inside(q: &[Pos2; 4], x: f32, y: f32) -> f32 {
    (0..4).map(|i| { let (a, b) = (q[i], q[(i + 1) % 4]); let e = b - a; (e.x * (y - a.y) - e.y * (x - a.x)) / e.length() }).fold(f32::MAX, f32::min)
}

/// Two colors: the ambience's and the light's, and the strength.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette { pub room: Rgb, pub light: Rgb, pub strength: f32 }

fn hsv(h: f32, s: f32, v: f32) -> Rgb {
    let f = |n: f32| { let k = (n + h * 6.) % 6.; v - v * s * k.min(4. - k).clamp(0., 1.) };
    [f(5.), f(3.), f(1.)]
}
pub fn lum(c: Rgb) -> f32 { 0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2] }
/// "Color" mode: hue and saturation of `s`, light of `b`.
fn tint(b: Rgb, s: Rgb) -> Rgb {
    let d = lum(b) - lum(s); let c = s.map(|v| v + d); let (l, n, x) = (lum(c), c[0].min(c[1]).min(c[2]), c[0].max(c[1]).max(c[2]));
    let c = if n < 0. { c.map(|v| l + (v - l) * l / (l - n)) } else { c };
    if x > 1. { c.map(|v| l + (v - l) * (1. - l) / (x - l)) } else { c }
}
fn soft(b: f32, s: f32) -> f32 {
    if s <= 0.5 { return b - (1. - 2. * s) * b * (1. - b) }
    let d = if b <= 0.25 { ((16. * b - 12.) * b + 4.) * b } else { b.sqrt() };
    b + (2. * s - 1.) * (d - b)
}

impl Palette {
    pub const fn new(room: u32, light: u32, strength: f32) -> Self { Self { room: hex(room), light: hex(light), strength } }
    /// Changes a point's color and keeps the photo's light. `t`: distance from the lamp, 1 at the end of the wash.
    pub fn wash(&self, c: Rgb, t: f32) -> Rgb {
        let paint = mix(self.light, self.room, ((t - 0.22) / 0.4).clamp(0., 1.));
        let c = mix(c, tint(c, paint), self.strength);
        mix(c, [soft(c[0], paint[0]), soft(c[1], paint[1]), soft(c[2], paint[2])], 0.42 * self.strength)
    }
    /// Colors that rule the cover. A black and white cover leaves the room almost colorless.
    pub fn of(cover: &image::RgbaImage) -> Self {
        const N: usize = 40; const BINS: usize = 24;
        let gray = Self::new(0x8a8a90, 0xd8d4cc, 0.8);
        let (iw, ih) = (cover.width() as usize, cover.height() as usize);
        let px = resample(&Raw { px: cover, w: iw, h: ih, ch: 4 }, Rect::from_min_size(Pos2::ZERO, egui::vec2(iw as f32, ih as f32)), N, N);
        let (mut w, mut sat, mut dx, mut dy) = ([0f32; BINS], [0f32; BINS], [0f32; BINS], [0f32; BINS]);
        for c in px {
            let [r, g, b, _] = unpack(c); let v = r.max(g).max(b); let d = v - r.min(g).min(b);
            if v <= 0.1 || d / v <= 0.16 { continue }
            let h = if v == r { (g - b) / d } else if v == g { 2. + (b - r) / d } else { 4. + (r - g) / d }.rem_euclid(6.);
            let k = ((h / 6. * BINS as f32) as usize).min(BINS - 1); let m = d * (0.4 + v); let (sin, cos) = (h * std::f32::consts::FRAC_PI_3).sin_cos();
            w[k] += m; sat[k] += m * d / v; dx[k] += m * cos; dy[k] += m * sin;
        }
        if w.iter().sum::<f32>() / (N * N) as f32 <= 0.012 { return gray }
        let near: Vec<f32> = (0..BINS).map(|k| w[k] + 0.6 * (w[(k + 1) % BINS] + w[(k + BINS - 1) % BINS])).collect();
        let hue = |k: usize| (dy[k].atan2(dx[k]) / std::f32::consts::TAU).rem_euclid(1.);
        let Some(a) = (0..BINS).filter(|&k| w[k] > 0.).max_by(|&x, &y| near[x].total_cmp(&near[y])) else { return gray };
        let gap = |k: usize| { let d = k.abs_diff(a); d.min(BINS - d) };
        // the second color is worth more the more it contrasts with the first
        let b = (0..BINS).filter(|&k| w[k] > 0. && gap(k) >= 3 && near[k] > near[a] * 0.08).max_by(|&x, &y| (near[x] * gap(x) as f32).total_cmp(&(near[y] * gap(y) as f32)));
        let s = sat[a] / w[a]; let (h2, s2) = b.map_or(((hue(a) + 0.015) % 1., s), |k| (hue(k), sat[k] / w[k]));
        Self { room: hsv(hue(a), s.clamp(0.28, 0.8), 0.72), light: hsv(h2, s2.clamp(0.28, 0.7), 1.), strength: 0.72 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::pos2;
    #[test]
    fn resizing_keeps_flat_color_and_average() {
        let px = [200u8, 100, 50].repeat(64); let s = Raw { px: &px, w: 8, h: 8, ch: 3 };
        for (w, h) in [(3, 5), (8, 8), (21, 13)] {
            let o = resample(&s, Rect::from_min_max(pos2(-1., 0.), pos2(8.5, 8.)), w, h);
            assert!(o.len() == w * h && o.iter().all(|c| c.r().abs_diff(200) < 2 && c.g().abs_diff(100) < 2 && c.a() == 255));
        }
    }
    #[test]
    fn outline_has_the_right_area() {
        let q = [pos2(1.5, 1.25), pos2(7.5, 1.25), pos2(7.5, 5.), pos2(1.5, 5.)];
        assert!((coverage(&q, 10, 8).iter().sum::<f32>() - 6. * 3.75).abs() < 0.01);
        assert!(inside(&q, 4., 3.) > 1.7 && inside(&q, 0., 3.) < 0.);
    }
    #[test]
    fn cover_color() {
        let two = image::RgbaImage::from_fn(60, 60, |x, _| image::Rgba(if x < 40 { [200, 40, 30, 255] } else { [30, 60, 200, 255] }));
        let p = Palette::of(&two);
        assert!(p.room[0] > p.room[2] && p.light[2] > p.light[0], "{p:?}");
        assert_eq!(Palette::of(&image::RgbaImage::from_pixel(9, 9, image::Rgba([128, 128, 128, 255]))), Palette::new(0x8a8a90, 0xd8d4cc, 0.8));
    }
    #[test]
    fn hsv_matches() { for (h, c) in [(0., [1., 0., 0.]), (1. / 3., [0., 1., 0.]), (2. / 3., [0., 0., 1.]), (1. / 6., [1., 1., 0.])] { let v = hsv(h, 1., 1.); assert!((0..3).all(|i| (v[i] - c[i]).abs() < 1e-4), "{h} {v:?}") } }
}
