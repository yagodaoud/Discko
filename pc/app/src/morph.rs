//! Panel movement: they grow out of the button that opened them, with a spring, and go back to it on closing.
//! The spring and timing numbers are the same as in the Mac version.

use std::sync::atomic::{AtomicBool, Ordering};

use egui::{Context, Id, LayerId, Pos2, Rect, Ui, Vec2, emath::TSTransform};

static STILL: AtomicBool = AtomicBool::new(false);

/// Photo mode: everything already appears in its final place.
pub fn hold_still(on: bool) {
    STILL.store(on, Ordering::Relaxed);
}

pub fn still() -> bool {
    STILL.load(Ordering::Relaxed)
}

/// Leaves fast and lands slowly.
pub fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

fn dt(ctx: &Context) -> f32 {
    ctx.input(|i| i.stable_dt).clamp(0.001, 0.05)
}

/// A real spring: overshoots a touch and settles.
#[derive(Clone, Copy, Debug)]
pub struct Spring {
    pub at: f32,
    speed: f32,
}

impl Spring {
    pub fn new(at: f32) -> Self {
        Self { at, speed: 0.0 }
    }

    /// Moves towards the target; returns `true` while still moving.
    pub fn step(&mut self, dt: f32, target: f32) -> bool {
        const STIFF: f32 = 230.0;
        const DAMP: f32 = 25.0;
        let n = (dt * 240.0).ceil().max(1.0);
        let h = dt / n;
        for _ in 0..n as u32 {
            self.speed += (STIFF * (target - self.at) - DAMP * self.speed) * h;
            self.at += self.speed * h;
        }
        if (self.at - target).abs() < 0.001 && self.speed.abs() < 0.02 {
            *self = Self::new(target);
            return false;
        }
        true
    }
}

const FADE_IN: f32 = 0.16;
const LEAVE: f32 = 0.26;

/// A panel that grows out of a button and shrinks back.
#[derive(Clone, Copy, Debug)]
pub struct Bloom {
    grow: Spring,
    alpha: f32,
    /// Seconds since it started opening (the content appears a little after the background).
    age: f32,
    /// Closing: for how long, and where it started from.
    leaving: Option<(f32, f32, f32)>,
    /// How much of the side space the panel takes (0 to 1), so the bar can recenter.
    pub side: f32,
}

impl Default for Bloom {
    fn default() -> Self {
        Self { grow: Spring::new(0.0), alpha: 0.0, age: 0.0, leaving: None, side: 0.0 }
    }
}

impl Bloom {
    /// Goes straight to open or closed, with no animation.
    pub fn set(&mut self, open: bool) {
        *self = Self::default();
        if open {
            *self = Self { grow: Spring::new(1.0), alpha: 1.0, age: 9.0, leaving: None, side: 1.0 };
        }
    }

    pub fn visible(&self) -> bool {
        self.alpha > 0.0
    }

    /// There is still something to draw or space to give back.
    pub fn busy(&self) -> bool {
        self.visible() || self.side > 0.0
    }

    pub fn alpha(&self) -> f32 {
        self.alpha
    }

    pub fn content_alpha(&self) -> f32 {
        ((self.age - 0.12) / 0.25).clamp(0.0, 1.0)
    }

    pub fn tick(&mut self, ctx: &Context, open: bool) {
        if still() {
            self.set(open);
        } else if self.advance(dt(ctx), open) {
            ctx.request_repaint();
        }
    }

    fn advance(&mut self, dt: f32, open: bool) -> bool {
        let goal = if open { 1.0 } else { 0.0 };
        self.side += (goal - self.side) * (1.0 - (-dt * 14.0).exp());
        if (self.side - goal).abs() <= 0.005 {
            self.side = goal;
        }
        let mut moving = self.side != goal;
        if open {
            self.leaving = None;
            self.age += dt;
            self.alpha = (self.alpha + dt / FADE_IN).min(1.0);
            moving |= self.grow.step(dt, 1.0);
            moving |= self.alpha < 1.0 || self.content_alpha() < 1.0;
        } else if self.alpha > 0.0 {
            let (t, grow, alpha) = self.leaving.unwrap_or((0.0, self.grow.at, self.alpha));
            let t = t + dt / LEAVE;
            self.leaving = Some((t, grow, alpha));
            self.grow = Spring::new(grow * (1.0 - (t * t).min(1.0)));
            self.alpha = (alpha * (1.0 - t)).max(0.0);
            moving = true;
            if self.alpha <= 0.0 {
                self.grow = Spring::new(0.0);
                self.age = 0.0;
                self.leaving = None;
            }
        }
        moving
    }

    /// Takes the already drawn layer to its point on the way between the button and the final place.
    pub fn place(&self, ctx: &Context, layer: LayerId, rect: Rect, from: Option<Rect>) {
        ctx.transform_layer_shapes_after_rounding(layer, self.transform(ctx.viewport_rect(), rect, from));
    }

    fn transform(&self, screen: Rect, rect: Rect, from: Option<Rect>) -> TSTransform {
        if self.grow.at == 1.0 {
            return TSTransform::IDENTITY;
        }
        let from = from.unwrap_or_else(|| {
            Rect::from_center_size(screen.right_bottom() - Vec2::splat(56.0), Vec2::splat(32.0))
        });
        let small = (from.width() / rect.width()).clamp(0.04, 1.0);
        let scale = (small + (1.0 - small) * self.grow.at).max(0.01);
        let center = from.center() + (rect.center() - from.center()) * self.grow.at;
        TSTransform::new(center - rect.center().to_vec2() * scale - Pos2::ZERO, scale)
    }
}

/// How long a list has been on screen (restarts when it goes away and comes back).
pub fn seen_for(ctx: &Context, id: Id) -> f32 {
    if still() {
        return 9.0;
    }
    let (pass, now) = (ctx.cumulative_pass_nr(), ctx.input(|i| i.time));
    ctx.data_mut(|d| {
        let e = d.get_temp_mut_or_insert_with::<(u64, f64)>(id, || (pass, now));
        if e.0 + 1 < pass {
            e.1 = now;
        }
        e.0 = pass;
        (now - e.1) as f32
    })
}

/// List row coming in as a cascade: rises a little and appears, one after another.
pub fn cascade<R>(ui: &mut Ui, since: f32, order: usize, add: impl FnOnce(&mut Ui) -> R) -> R {
    let t = ease_out((since - 0.06 - order.min(14) as f32 * 0.028) / 0.28);
    if t >= 1.0 {
        return add(ui);
    }
    ui.ctx().request_repaint();
    ui.scope(|ui| {
        ui.multiply_opacity(t);
        ui.with_visual_transform(TSTransform::from_translation(Vec2::new(0.0, (1.0 - t) * 16.0)), add).inner
    })
    .inner
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{pos2, vec2};

    const SCREEN: Rect = Rect { min: Pos2::ZERO, max: Pos2::new(1280.0, 800.0) };

    #[test]
    fn opens_and_closes_all_the_way() {
        let mut b = Bloom::default();
        let mut n = 0;
        while b.advance(1.0 / 60.0, true) {
            n += 1;
            assert!(n < 120, "did not settle within 2 s");
            assert!(b.grow.at < 1.05, "overshot too much");
        }
        assert_eq!((b.grow.at, b.alpha, b.side, b.content_alpha()), (1.0, 1.0, 1.0, 1.0));
        let mut last = 1.0;
        n = 0;
        while b.advance(1.0 / 60.0, false) {
            n += 1;
            assert!(n < 120);
            assert!(b.grow.at <= last);
            last = b.grow.at;
        }
        assert!(!b.busy());
    }

    #[test]
    fn reopening_midway_does_not_jump() {
        let mut b = Bloom::default();
        b.set(true);
        for _ in 0..8 {
            b.advance(1.0 / 60.0, false);
        }
        let (g, a) = (b.grow.at, b.alpha);
        assert!(g > 0.0 && g < 1.0);
        b.advance(1.0 / 60.0, true);
        assert!((b.grow.at - g).abs() < 0.1 && b.alpha >= a);
    }

    #[test]
    fn starts_on_the_button_and_lands_in_place() {
        let button = Rect::from_center_size(pos2(900.0, 740.0), vec2(30.0, 30.0));
        let panel = Rect::from_min_size(pos2(884.0, 12.0), vec2(384.0, 776.0));
        let mut b = Bloom::default();
        let at = b.transform(SCREEN, panel, Some(button)) * panel.center();
        assert!(at.distance(button.center()) < 0.5);
        b.set(true);
        assert_eq!(b.transform(SCREEN, panel, Some(button)), TSTransform::IDENTITY);
    }
}
