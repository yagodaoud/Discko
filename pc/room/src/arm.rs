//! The turntable's arm: 3D geometry projected onto the photo's camera, drawn straight as a mesh (nothing is baked while it moves).
use std::sync::Arc;
use crate::{camera::Camera, paint::*};
use egui::{Color32, Mesh, Pos2, Vec2, epaint::Vertex, epaint::WHITE_UV, pos2, vec2};

pub const H: f32 = 0.05;
pub const L: f32 = 1.25;
/// Radii on the record: rest, start and end of the track.
pub const REST: f32 = 1.15;
pub const START: f32 = 0.95;
pub const END: f32 = 0.45;

pub struct Arm { cam: Arc<Camera>, p: Pos2, reach: f32, dir: f32 }

impl Arm {
    pub fn new(v: Arc<Camera>) -> Self {
        let w0 = 1. - v.k2 * H; let dy = v.hole.y - v.cy; let z = (dy * w0 + v.e * H) / (v.b + dy * v.k);
        let p = pos2(((v.hole.x - v.cx) * (w0 - v.k * z) - v.d * z) / v.a, z);
        Self { cam: v, p, reach: p.to_vec2().length(), dir: (-p.y).atan2(-p.x) }
    }
    pub fn base(&self) -> Pos2 { self.p }
    /// Angle that puts the needle on this radius of the record.
    pub fn angle(&self, r: f32) -> f32 {
        let cos = ((self.reach * self.reach + L * L - r * r) / (2. * self.reach * L)).clamp(-1., 1.);
        self.dir - cos.acos()
    }
    /// How far the tip moves on screen, in photo pixels, for this difference in angle.
    pub fn travel(&self, d: f32) -> f32 { d.abs() * self.cam.a * L }

    /// `to`: photo point → window point; `k`: scale; `soft`: one pixel, in window points.
    pub fn mesh(&self, angle: f32, raised: f32, to: impl Fn(Pos2) -> Pos2, k: f32, soft: f32, light: (Rgb, f32)) -> Mesh {
        let v = &self.cam; let (n, c) = angle.sin_cos(); let lift = raised * 0.075; let t = v.a * 0.031;
        // u: along the arm; v: towards the outside of the record
        let at = |u: f32, s: f32, h: f32| v.at(self.p.x + u * c + s * n, self.p.y + u * n - s * c, h + lift * u.max(0.) / L);
        let mut m = Pen { mesh: Mesh::default(), soft };
        let tone = |v: u32| ink(mix(hex(v), light.0, light.1), 1.);
        let line = |m: &mut Pen, pts: &[Pos2], w: f32, color: u32, dy: f32, round: bool| {
            let pts: Vec<Pos2> = pts.iter().map(|p| to(*p + vec2(0., dy))).collect(); m.line(&pts, w * k, tone(color), round);
        };
        // straight, with a gentle curve before the cartridge
        let path: Vec<(f32, f32)> = (0..=24).map(|i| { let u = i as f32 / 24. * 1.04; let q = ((u - 0.72) / 0.32).max(0.); (u, 0.085 * (u / 0.72).min(1.) - 0.03 * q * q) }).collect();
        // shadow on the record and the tabletop
        let drop = |u: f32, s: f32| to(at(u, s, 0.) + vec2(11. + 13. * raised, 5. + 9. * raised + lift * v.e * u / L));
        let mut shadow: Vec<(Pos2, f32)> = path.iter().map(|p| (drop(p.0, p.1), t * 0.95 * k)).collect();
        shadow.push((drop(1.06, 0.045), t * 2. * k)); shadow.push((drop(L, 0.), t * 2. * k));
        m.shadow(&shadow, (7. + 12. * raised) * k / 2., 0.6, light);
        let steel = |m: &mut Pen, pts: &[Pos2], w: f32| for (s, c, dy) in [(1., 0x24211f, 0.), (0.8, 0x8d8780, -0.03), (0.42, 0xc9c2b8, -0.14), (0.13, 0xfff7ea, -0.24)] { line(m, pts, w * s, c, w * dy, true) };
        // the flange is fixed to the column and the arm grows out of it
        for prof in [&[(-0.012, 0.043), (0.022, 0.043), (0.03, 0.038)], &[(0.03, 0.027), (0.05, 0.027), (0.14, 0.0175)]] { m.lathe(prof, |u, a, b| to(at(u, u * 0.118 + a, H + b)), |c| ink(mix(c, light.0, light.1), 1.), t * 0.09 * k) }
        steel(&mut m, &path.iter().filter(|p| p.0 > 0.12).map(|p| at(p.0, p.1, H)).collect::<Vec<_>>(), t);
        // head: a metal blade carrying the golden cartridge underneath
        let (a0, tip) = (path[24], (L + 0.035, -0.012)); let (dx, dy) = (tip.0 - a0.0, tip.1 - a0.1); let len = dx.hypot(dy); let (ux, uy) = (dx / len, dy / len);
        let slab = |m: &mut Pen, (from, w0): (f32, f32), (end, w1): (f32, f32), low: f32, high: f32, lid: [u32; 4], side: (u32, u32), edge: u32| {
            let face = |z: f32| [(from, w0), (end, w1), (end, -w1), (from, -w0)].map(|(l, w)| at(a0.0 + ux * l - uy * w, a0.1 + uy * l + ux * w, z));
            let (top, base) = (face(H + high), face(H + low));
            let mut sides = [(0, 1), (1, 2), (2, 3), (3, 0)]; sides.sort_by(|a, b| (top[a.0].y + top[a.1].y).total_cmp(&(top[b.0].y + top[b.1].y)));
            for (i, j) in sides { m.fill(&[top[i], top[j], base[j], base[i]].map(&to), &[side.0, side.0, side.1, side.1].map(tone)) }
            m.fill(&top.map(&to), &lid.map(tone)); line(m, &[top[0], top[1], top[2]], t * 0.1, edge, 0., false);
        };
        line(&mut m, &[at(L, 0., H - 0.012), at(L, 0., 0.002)], t * 0.2, 0xe8dfd0, 0., true);
        slab(&mut m, (len * 0.42, 0.027), (len * 0.97, 0.027), -0.022, 0.006, [0xc49a4c, 0xa78240, 0x8a6a30, 0xa78240], (0xb58c42, 0x4d3a1b), 0xe2c07d);
        slab(&mut m, (-0.012, 0.02), (len, 0.036), 0.006, 0.013, [0xe9e2d7, 0xaaa298, 0x8b847b, 0xc0b8ad], (0x8d867d, 0x4a4540), 0xf3ebdf);
        for u in [0.45, 0.72] { let c = at(a0.0 + dx * u, a0.1 + dy * u, H + 0.014); line(&mut m, &[c - vec2(0.5, 0.), c + vec2(0.5, 0.)], t * 0.22, 0x3a3632, 0., true) }
        line(&mut m, &[at(L - 0.02, 0.034, H + 0.012), at(L - 0.005, 0.07, H + 0.016), at(L, 0.09, H + 0.03)], t * 0.24, 0xd8cdbd, 0., true);
        m.mesh
    }
}

/// Strokes and shadows with a soft edge.
struct Pen { mesh: Mesh, soft: f32 }
impl Pen {
    fn dot(&mut self, p: Pos2, c: Color32) -> u32 { self.mesh.vertices.push(Vertex { pos: p, uv: WHITE_UV, color: c }); self.mesh.vertices.len() as u32 - 1 }
    fn line(&mut self, pts: &[Pos2], w: f32, c: Color32, round: bool) {
        let (inner, outer) = ((w - self.soft).max(0.) / 2., (w + self.soft) / 2.); let c = if w < self.soft { c.gamma_multiply(w / self.soft) } else { c };
        self.sweep(&pts.iter().map(|p| (*p, 0.)).collect::<Vec<_>>(), &[(0., c), (inner, c), (outer, Color32::TRANSPARENT)], round);
    }
    /// Blurred shadow of a stroke of varying width.
    fn shadow(&mut self, pts: &[(Pos2, f32)], sigma: f32, alpha: f32, light: (Rgb, f32)) {
        let phi = |x: f32| 1. / (1. + (-1.7 * x).exp()); // approximates the cumulative normal curve
        let w = pts[0].1; let tone = mix([0.; 3], light.0, light.1);
        let row: Vec<_> = (0..=8).map(|i| {
            let d = i as f32 / 8. * (w / 2. + 2.6 * sigma); let a = if i == 8 { 0. } else { phi((d + w / 2.) / sigma) - phi((d - w / 2.) / sigma) };
            (d, ink(tone, alpha * a))
        }).collect();
        self.sweep(&pts.iter().map(|p| (p.0, (p.1 - w) / 2.)).collect::<Vec<_>>(), &row, true);
    }
    /// Sweeps a profile (distance from the middle, color) along the path; each point may widen the profile.
    fn sweep(&mut self, pts: &[(Pos2, f32)], row: &[(f32, Color32)], round: bool) {
        let n = pts.len(); let dir = |i: usize| (pts[i + 1].0 - pts[i].0).normalized();
        let side = |i: usize| -> Vec2 {
            if i == 0 { return dir(0).rot90() } if i == n - 1 { return dir(n - 2).rot90() }
            let (a, b) = (dir(i - 1).rot90(), dir(i).rot90()); let m = (a + b).normalized(); m / m.dot(a).max(0.5)
        };
        let r = row.len() as u32;
        for s in [-1., 1.] {
            let mut last = 0;
            for (i, (p, wide)) in pts.iter().enumerate() {
                let v = side(i) * s; let first = self.mesh.vertices.len() as u32;
                for (j, (d, c)) in row.iter().enumerate() { self.dot(*p + v * (d + if j > 0 { *wide } else { 0. }), *c); }
                if i > 0 { self.stitch(last, first, r) }
                last = first;
            }
        }
        for (i, sign) in [(0, -1.), (n - 1, 1.)] {
            let (p, wide) = pts[i]; let out = side(i) * sign; // half a turn around the outside of the tip
            if round {
                const N: usize = 10; let mut last = 0;
                for s in 0..=N {
                    let v = Vec2::angled(out.angle() + s as f32 / N as f32 * std::f32::consts::PI) * out.length(); let first = self.mesh.vertices.len() as u32;
                    for (j, (d, c)) in row.iter().enumerate() { self.dot(p + v * (d + if j > 0 { wide } else { 0. }), *c); }
                    if s > 0 { self.stitch(last, first, r) }
                    last = first;
                }
            }
        }
    }
    fn stitch(&mut self, a: u32, b: u32, r: u32) { for j in 0..r - 1 { self.mesh.add_triangle(a + j, b + j, a + j + 1); self.mesh.add_triangle(b + j, b + j + 1, a + j + 1) } }
    /// Convex polygon, with a color at each corner.
    fn fill(&mut self, q: &[Pos2], c: &[Color32]) {
        let n = q.len(); let area: f32 = (0..n).map(|i| { let (a, b) = (q[i], q[(i + 1) % n]); a.x * b.y - b.x * a.y }).sum(); let s = area.signum() * self.soft / 2.;
        let out: Vec<Vec2> = (0..n).map(|i| {
            let e = |a: Pos2, b: Pos2| { let d = (b - a).normalized(); vec2(d.y, -d.x) }; let (a, b) = (e(q[(i + n - 1) % n], q[i]), e(q[i], q[(i + 1) % n])); let m = (a + b).normalized(); m / m.dot(a).max(0.4) * s
        }).collect();
        let first = self.mesh.vertices.len() as u32; let n = n as u32;
        for ((p, o), c) in q.iter().zip(&out).zip(c) { self.dot(*p, *c); self.dot(*p + *o * 1.7, Color32::TRANSPARENT); } // the soft edge is all on the outside: a thin part doesn't turn inside out
        for i in 1..n - 1 { self.mesh.add_triangle(first, first + i * 2, first + i * 2 + 2) }
        for i in 0..n { let j = (i + 1) % n; self.mesh.add_triangle(first + i * 2, first + i * 2 + 1, first + j * 2); self.mesh.add_triangle(first + i * 2 + 1, first + j * 2 + 1, first + j * 2) }
    }
    /// Turned part: rings around the arm's axis, from farthest to nearest. `prof` says where each ring goes and its radius.
    fn lathe(&mut self, prof: &[(f32, f32)], at: impl Fn(f32, f32, f32) -> Pos2, ink: impl Fn(Rgb) -> Color32, edge: f32) {
        const N: usize = 40; let turn = |i: usize| i as f32 / N as f32 * std::f32::consts::TAU;
        let ring = |q: (f32, f32)| -> Vec<Pos2> { (0..N).map(|i| at(q.0, q.1 * turn(i).cos(), q.1 * turn(i).sin())).collect() };
        for w in prof.windows(2) {
            let (a, b) = (ring(w[0]), ring(w[1])); let k = 1. - ((w[0].1 - w[1].1) / (w[1].0 - w[0].0).max(0.004) * 0.5).clamp(-0.1, 0.3); // a cone catches less ceiling
            let color: Vec<Color32> = (0..N).map(|i| ink(steel(turn(i).to_degrees()).map(|v| v * k))).collect();
            let seen: Vec<_> = (0..N).filter_map(|i| { let j = (i + 1) % N; let (u, v) = (b[i] - a[i], a[j] - a[i]); (u.x * v.y - u.y * v.x > 0.).then_some((i, j)) }).collect();
            // first the soft edge, then the seamless segments on top
            for &(i, j) in &seen { self.fill(&[a[i], b[i], b[j], a[j]], &[color[i], color[i], color[j], color[j]]) }
            for &(i, j) in &seen { let f = self.mesh.vertices.len() as u32; for (p, c) in [(a[i], i), (b[i], i), (b[j], j), (a[j], j)] { self.dot(p, color[c]); } self.mesh.add_triangle(f, f + 1, f + 2); self.mesh.add_triangle(f, f + 2, f + 3) }
        }
        // the front face, with the thread of light on its edge
        let mut p = ring(prof[prof.len() - 1]); let (lo, hi) = p.iter().fold((p[0], p[0]), |(a, b), q| (a.min(*q), b.max(*q))); let d = hi - lo;
        let c: Vec<Color32> = p.iter().map(|q| ink(mix(hex(0xb5ada3), hex(0x5a544e), (*q - lo).dot(d) / d.length_sq().max(1e-6)))).collect();
        self.fill(&p, &c); p.push(p[0]); self.line(&p, edge, ink(hex(0xcdc5ba)), false);
    }
}

/// The metal of the turned parts: the color comes from where each point faces (90 is the ceiling, 0 is the viewer).
fn steel(deg: f32) -> Rgb {
    const S: [(f32, u32); 11] = [(-90., 0x282421), (-45., 0x423a34), (-15., 0x786a5e), (8., 0x3e3834), (30., 0x5c5651), (52., 0xbeb6ad), (66., 0xfaf4ea), (80., 0xcec6bd), (110., 0x8e8780), (150., 0x544f4b), (270., 0x282421)];
    let d = if deg > 270. { deg - 360. } else { deg }; let i = S.iter().position(|s| s.0 >= d).unwrap_or(S.len() - 1).max(1);
    mix(hex(S[i - 1].1), hex(S[i].1), ((d - S[i - 1].0) / (S[i].0 - S[i - 1].0)).clamp(0., 1.))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::{TALL, WIDE};
    #[test]
    fn needle_lands_on_the_asked_radius_and_the_axle_on_the_hole() {
        for cam in [Arc::clone(&WIDE), Arc::clone(&TALL)] {
            let a = Arm::new(Arc::clone(&cam));
            assert!((cam.at(a.p.x, a.p.y, H) - cam.hole).length() < 0.5);
            for r in [REST, START, 0.7, END] {
                let t = a.angle(r); let tip = pos2(a.p.x + L * t.cos(), a.p.y + L * t.sin());
                assert!((tip.to_vec2().length() - r).abs() < 1e-3, "{r}");
            }
            // from the edge to the center, always the same way, and the whole track moves a good deal on screen
            assert!((a.angle(REST) - a.angle(START)).signum() == (a.angle(START) - a.angle(END)).signum());
            assert!(a.travel(a.angle(START) - a.angle(END)) > 100.);
        }
    }
    #[test]
    fn arm_mesh_is_valid() {
        let a = Arm::new(Arc::clone(&WIDE)); let m = a.mesh(a.angle(0.7), 0.5, |p| p, 1., 1., ([0.; 3], 0.));
        assert!(m.is_valid() && m.vertices.len() < 4000 && m.vertices.iter().all(|v| v.pos.is_finite()));
    }
}
