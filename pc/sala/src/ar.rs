//! Neve, poeira e chuva que cai: um azulejo que emenda nele mesmo, repetido em três profundidades. É a conta do `Ar.swift`.
use crate::{cenas::Air, tempo, tinta::byte};
use egui::{Color32, ColorImage, Mesh, Painter, Rect, Shape, TextureId, Vec2, pos2, vec2};

/// Lado do azulejo em pixels da foto, segundos por volta, opacidade, balanço para os lados e segundos do balanço.
struct Depth(f32, f32, f32, f32, f32);
fn depths(a: Air) -> &'static [Depth] {
    match a {
        Air::Neve => &[Depth(430., 17., 0.5, 14., 7.), Depth(760., 16., 0.72, 26., 9.), Depth(1350., 15., 0.5, 44., 11.)],
        Air::Chuva => &[Depth(420., 0.62, 0.34, 0., 1.), Depth(700., 0.7, 0.42, 0., 1.)],
        Air::Poeira => &[Depth(620., -75., 0.34, 30., 19.), Depth(1050., -90., 0.42, 46., 23.), Depth(1900., -100., 0.2, 70., 29.)],
        _ => &[],
    }
}

const N: usize = 512;
pub fn tile(kind: Air) -> Option<ColorImage> {
    if depths(kind).is_empty() { return None }
    let (rain, snow) = (kind == Air::Chuva, kind == Air::Neve); let tint = if rain { [0.82, 0.9, 1.] } else if snow { [0.97, 0.985, 1.] } else { [1., 0.88, 0.68] };
    let mut a = vec![0f32; N * N]; let mut seed = 7u32;
    let mut dice = || { seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); (seed >> 8) as f32 / 16_777_216. };
    for _ in 0..if snow { 46 } else if rain { 40 } else { 34 } {
        let (x, y, s, p) = (dice() * 512., dice() * 512., dice(), 0.35 + 0.65 * dice());
        let rx = if snow { 1.6 + 3.6 * s * s } else if rain { 1.1 } else { 1.1 + 2.6 * s * s }; let ry = if rain { 28. + 46. * s } else { rx };
        for j in (y - ry).floor() as i32..=(y + ry).ceil() as i32 { for i in (x - rx).floor() as i32..=(x + rx).ceil() as i32 {
            let (u, v) = ((i as f32 - x).abs() / rx, (j as f32 - y) / ry);
            let c = if rain { (1. - u).max(0.) * (1. - v.abs()).max(0.) * (0.5 + 0.5 * v) * 2. } // risco que afina para cima
                else { let t = ((1. - u.hypot(v)) / 0.7).clamp(0., 1.); t * t * (3. - 2. * t) };
            let o = (j & 511) as usize * N + (i & 511) as usize; a[o] = a[o].max(c.min(1.) * p);
        } }
    }
    Some(ColorImage::new([N, N], a.into_iter().map(|v| Color32::from_rgba_premultiplied(byte(v * tint[0]), byte(v * tint[1]), byte(v * tint[2]), byte(v))).collect()))
}

/// Cobre `area`; `k` é o tamanho de um pixel da foto e `t` o relógio da sala.
pub fn fall(p: &Painter, kind: Air, tex: TextureId, area: Rect, k: f32, t: f32, alpha: f32) {
    let axis = Vec2::angled(if kind == Air::Chuva { 0.12 } else { 0. }); let down = vec2(-axis.y, axis.x);
    for d in depths(kind) {
        let side = d.0 * k; let lap = (t / d.1.abs()).fract(); let y = if d.1 > 0. { lap } else { -lap }; let x = d.3 * k * (2. * tempo::sway(t, d.4) - 1.) / side;
        let a = d.2 * alpha * if kind == Air::Poeira { 0.45 + 0.55 * tempo::sway(t, d.4 * 0.4) } else { 1. };
        let mut m = Mesh::with_texture(tex);
        for c in [area.left_top(), area.right_top(), area.right_bottom(), area.left_bottom()] {
            let r = c - area.min; let uv = pos2((r.x * axis.x + r.y * axis.y) / side - x, (r.x * down.x + r.y * down.y) / side - y);
            m.vertices.push(egui::epaint::Vertex { pos: c, uv, color: Color32::from_white_alpha(byte(a)) });
        }
        m.add_triangle(0, 1, 2); m.add_triangle(0, 2, 3); p.add(Shape::mesh(m));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn azulejo_emenda_e_e_quase_todo_vazio() {
        for k in [Air::Neve, Air::Chuva, Air::Poeira] { let i = tile(k).unwrap(); let n = i.pixels().iter().filter(|c| c.a() > 0).count(); assert!(n > 200 && n < N * N / 8, "{k:?} {n}"); }
        assert!(tile(Air::Nada).is_none() && tile(Air::Folhas).is_none());
    }
}
