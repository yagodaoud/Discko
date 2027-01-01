//! Visual system in the style of Spotify Desktop: solid dark surfaces (#121212, #181818, #282828),
//! 8 px corners, pills, a light round play button and accent green only where something is on/playing.

use std::collections::{HashMap, VecDeque};

use base::{Art, Pixels};
use egui::{
    Align2, Color32, ColorImage, CornerRadius, CursorIcon, FontId, Id, LayerId, Order, Painter,
    Rect, Response, Sense, Shadow, Stroke, StrokeKind, TextureHandle, TextureOptions, Ui, pos2,
    vec2,
};

use crate::{fonts, icons};

pub const BG_BASE: Color32 = Color32::from_rgb(0x12, 0x12, 0x12);
pub const BG_ELEVATED: Color32 = Color32::from_rgb(0x18, 0x18, 0x18);
pub const BG_HIGHLIGHT: Color32 = Color32::from_rgb(0x28, 0x28, 0x28);
pub const BG_HOVER: Color32 = Color32::from_rgb(0x2E, 0x2E, 0x2E);
pub const BG_INPUT: Color32 = Color32::from_rgb(0x24, 0x24, 0x24);
pub const BORDER: Color32 = Color32::from_rgb(0x2A, 0x2A, 0x2A);

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(0xB3, 0xB3, 0xB3);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(0x7A, 0x7A, 0x7A);

pub const ACCENT: Color32 = Color32::from_rgb(0x1D, 0xB9, 0x54);
pub const ACCENT_HOVER: Color32 = Color32::from_rgb(0x1E, 0xD7, 0x60);
pub const PLAY_BG: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);
pub const PLAY_BG_HOVER: Color32 = Color32::from_rgb(0xF0, 0xF0, 0xF0);
pub const DANGER: Color32 = Color32::from_rgb(0xE8, 0x55, 0x55);

pub const RADIUS: u8 = 8;

/// Sets up egui's global style so nothing looks like default egui.
pub fn configure_style(ctx: &egui::Context) {
    let mut style = (*ctx.global_style()).clone();
    style.spacing.item_spacing = vec2(8.0, 8.0);
    style.spacing.button_padding = vec2(12.0, 6.0);
    style.spacing.scroll.bar_width = 6.0;
    style.spacing.scroll.bar_inner_margin = 4.0;
    style.spacing.scroll.bar_outer_margin = 3.0;
    style.spacing.scroll.floating = true;
    style.spacing.scroll.foreground_color = false;
    style.interaction.tooltip_delay = 0.25;

    let mut v = egui::Visuals::dark();
    v.override_text_color = Some(TEXT_PRIMARY);
    v.panel_fill = BG_BASE;
    v.window_fill = BG_BASE;
    v.extreme_bg_color = BG_INPUT;
    v.faint_bg_color = BG_ELEVATED;
    v.window_corner_radius = CornerRadius::same(RADIUS);
    v.menu_corner_radius = CornerRadius::same(RADIUS);
    v.window_stroke = Stroke::new(1.0, BORDER);
    v.window_shadow = panel_shadow();
    v.popup_shadow = panel_shadow();
    v.selection.bg_fill = ACCENT.gamma_multiply(0.35);
    v.selection.stroke = Stroke::new(1.5, TEXT_PRIMARY);
    v.text_cursor.stroke = Stroke::new(1.5, TEXT_PRIMARY);

    v.widgets.noninteractive.bg_fill = BG_ELEVATED;
    v.widgets.noninteractive.weak_bg_fill = BG_ELEVATED;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT_SECONDARY);
    v.widgets.noninteractive.corner_radius = CornerRadius::same(RADIUS);

    v.widgets.inactive.bg_fill = BG_HIGHLIGHT;
    v.widgets.inactive.weak_bg_fill = BG_HIGHLIGHT;
    v.widgets.inactive.bg_stroke = Stroke::NONE;
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    v.widgets.inactive.corner_radius = CornerRadius::same(RADIUS);

    v.widgets.hovered.bg_fill = BG_HOVER;
    v.widgets.hovered.weak_bg_fill = BG_HOVER;
    v.widgets.hovered.bg_stroke = Stroke::NONE;
    v.widgets.hovered.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    v.widgets.hovered.corner_radius = CornerRadius::same(RADIUS);

    v.widgets.active.bg_fill = BG_HOVER;
    v.widgets.active.weak_bg_fill = BG_HOVER;
    v.widgets.active.bg_stroke = Stroke::NONE;
    v.widgets.active.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    v.widgets.active.corner_radius = CornerRadius::same(RADIUS);

    style.visuals = v;
    ctx.set_global_style(style);
}

pub fn panel_shadow() -> Shadow {
    Shadow {
        offset: [0, 10],
        blur: 28,
        spread: 0,
        color: Color32::from_black_alpha(175),
    }
}

pub fn bar_shadow() -> Shadow {
    Shadow {
        offset: [0, 8],
        blur: 24,
        spread: 0,
        color: Color32::from_black_alpha(165),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PillStyle {
    Accent,
    ActiveWhite,
    Secondary,
    Ghost,
}

/// Pill button in the style of Spotify Desktop, with an optional vector icon.
pub fn pill_button(
    ui: &mut Ui,
    label: &str,
    icon: Option<icons::Icon>,
    style: PillStyle,
    height: f32,
) -> Response {
    let label = base::tr(label);
    let font = fonts::semibold(if height >= 36.0 { 13.5 } else { 12.5 });
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), TEXT_PRIMARY);
    let icon_w = if icon.is_some() { 15.0 + 7.0 } else { 0.0 };
    let pad_x = if height >= 36.0 { 20.0 } else { 14.0 };
    let width = (galley.size().x + icon_w + pad_x * 2.0).ceil();

    let (rect, resp) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let (bg, fg, stroke) = match style {
        PillStyle::Accent => (
            if resp.is_pointer_button_down_on() {
                ACCENT.gamma_multiply(0.9)
            } else if resp.hovered() {
                ACCENT_HOVER
            } else {
                ACCENT
            },
            Color32::from_rgb(0x0B, 0x0B, 0x0B),
            Stroke::NONE,
        ),
        PillStyle::ActiveWhite => (
            if resp.hovered() {
                Color32::from_rgb(0xF0, 0xF0, 0xF0)
            } else {
                TEXT_PRIMARY
            },
            Color32::from_rgb(0x12, 0x12, 0x12),
            Stroke::NONE,
        ),
        PillStyle::Secondary => (
            if resp.hovered() {
                Color32::from_rgb(0x36, 0x36, 0x36)
            } else {
                BG_HIGHLIGHT
            },
            TEXT_PRIMARY,
            Stroke::NONE,
        ),
        PillStyle::Ghost => (
            if resp.hovered() {
                Color32::from_white_alpha(20)
            } else {
                Color32::TRANSPARENT
            },
            if resp.hovered() {
                TEXT_PRIMARY
            } else {
                TEXT_SECONDARY
            },
            Stroke::new(1.0, Color32::from_rgb(0x3A, 0x3A, 0x3A)),
        ),
    };

    let cr = CornerRadius::same((height * 0.5).round() as u8);
    let painter = ui.painter();
    painter.rect_filled(rect, cr, bg);
    if stroke != Stroke::NONE {
        painter.rect_stroke(rect, cr, stroke, StrokeKind::Inside);
    }

    let content_w = galley.size().x + icon_w;
    let mut x = rect.center().x - content_w * 0.5;
    if let Some(ic) = icon {
        let icon_rect = Rect::from_center_size(pos2(x + 7.5, rect.center().y), vec2(15.0, 15.0));
        icons::draw(painter, icon_rect, ic, fg);
        x += icon_w;
    }
    painter.text(
        pos2(x, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font,
        fg,
    );

    resp
}

/// Round icon-only button, with an optional green accent and a small active dot below.
pub fn icon_button(
    ui: &mut Ui,
    size: f32,
    icon_size: f32,
    icon: icons::Icon,
    active: bool,
    show_dot: bool,
    tooltip: &str,
) -> Response {
    let tooltip = base::tr(tooltip);
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let painter = ui.painter();
    if resp.hovered() || resp.is_pointer_button_down_on() {
        let alpha = if resp.is_pointer_button_down_on() { 32 } else { 20 };
        painter.circle_filled(rect.center(), size * 0.5, Color32::from_white_alpha(alpha));
    }

    let color = if active {
        if resp.hovered() { ACCENT_HOVER } else { ACCENT }
    } else if resp.hovered() {
        TEXT_PRIMARY
    } else {
        TEXT_SECONDARY
    };

    let icon_rect = Rect::from_center_size(rect.center(), vec2(icon_size, icon_size));
    icons::draw(painter, icon_rect, icon, color);

    if active && show_dot {
        painter.circle_filled(pos2(rect.center().x, rect.bottom() - 2.5), 2.0, ACCENT);
    }

    if resp.hovered() && !tooltip.is_empty() {
        draw_tooltip(ui.ctx(), rect, tooltip);
    }

    resp
}

/// Light round Play/Pause button (a trademark of the Spotify Desktop style).
pub fn play_circle_button(ui: &mut Ui, diameter: f32, playing: bool, tooltip: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(diameter, diameter), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let scale = if resp.is_pointer_button_down_on() {
        0.95
    } else if resp.hovered() {
        1.05
    } else {
        1.0
    };
    let r = (diameter * 0.5) * scale;
    let bg = if resp.hovered() { PLAY_BG_HOVER } else { PLAY_BG };

    let painter = ui.painter();
    painter.circle_filled(rect.center(), r, bg);
    let icon = if playing { icons::Icon::Pause } else { icons::Icon::Play };
    let ic_s = diameter * 0.52;
    let offset_x = if playing { 0.0 } else { diameter * 0.03 };
    let ic_rect = Rect::from_center_size(
        pos2(rect.center().x + offset_x, rect.center().y),
        vec2(ic_s, ic_s),
    );
    icons::draw(painter, ic_rect, icon, Color32::from_rgb(0x12, 0x12, 0x12));

    if resp.hovered() && !tooltip.is_empty() {
        draw_tooltip(ui.ctx(), rect, tooltip);
    }

    resp
}

/// Thin Spotify-style slider (white at rest, green + white knob on hover/drag).
/// Retorna `(valor_0_1, mudou_agora, soltou_arraste)`.
pub fn spotify_slider(
    ui: &mut Ui,
    id: Id,
    width: f32,
    height: f32,
    value: f32,
    interactive: bool,
) -> (f32, bool, bool) {
    let sense = if interactive {
        Sense::click_and_drag()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(width.max(24.0), height), sense);
    let hot = interactive && (resp.hovered() || resp.dragged());
    if hot {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let mut out = value.clamp(0.0, 1.0);
    let mut changed = false;
    let mut released = false;

    if interactive {
        if let Some(pos) = resp.interact_pointer_pos() {
            if resp.clicked() || resp.dragged() {
                let frac = ((pos.x - rect.left()) / rect.width().max(1.0)).clamp(0.0, 1.0);
                out = frac;
                changed = true;
            }
        }
        if resp.drag_stopped() || resp.clicked() {
            released = true;
        }
    }

    let _ = id;
    let painter = ui.painter();
    let rail_h = if hot { 5.0 } else { 4.0 };
    let rail = Rect::from_center_size(rect.center(), vec2(rect.width(), rail_h));
    let cr = CornerRadius::same(3);

    painter.rect_filled(rail, cr, Color32::from_rgb(0x4D, 0x4D, 0x4D));

    let fill_w = (rail.width() * out).max(0.0);
    if fill_w > 0.5 {
        let fill = Rect::from_min_size(rail.min, vec2(fill_w, rail_h));
        let fill_col = if hot { ACCENT } else { TEXT_PRIMARY };
        painter.rect_filled(fill, cr, fill_col);
    }

    if hot {
        let knob_x = (rail.left() + fill_w).clamp(rail.left() + 4.0, rail.right() - 4.0);
        painter.circle_filled(pos2(knob_x, rail.center().y), 6.0, TEXT_PRIMARY);
    }

    (out, changed, released)
}

/// Pill switch in the style of Spotify Desktop.
pub fn spotify_toggle(ui: &mut Ui, on: &mut bool) -> Response {
    let size = vec2(40.0, 22.0);
    let (rect, mut resp) = ui.allocate_exact_size(size, Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }

    let t = ui.ctx().animate_bool_responsive(resp.id, *on);
    let bg = if *on {
        if resp.hovered() { ACCENT_HOVER } else { ACCENT }
    } else if resp.hovered() {
        Color32::from_rgb(0x64, 0x64, 0x64)
    } else {
        Color32::from_rgb(0x53, 0x53, 0x53)
    };

    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(11), bg);
    let knob_x = egui::lerp((rect.left() + 11.0)..=(rect.right() - 11.0), t);
    painter.circle_filled(pos2(knob_x, rect.center().y), 8.0, TEXT_PRIMARY);

    resp
}

/// Spotify-style floating tooltip above the button.
pub fn draw_tooltip(ctx: &egui::Context, anchor: Rect, text: &str) {
    let painter = ctx.layer_painter(LayerId::new(Order::Tooltip, Id::unique("discko_tip")));
    let screen = ctx.viewport_rect();
    let font = fonts::semibold(12.0);
    let galley = painter.layout_no_wrap(text.to_string(), font.clone(), TEXT_PRIMARY);
    let pad = vec2(10.0, 5.0);
    let size = galley.size() + pad * 2.0;

    let above_y = anchor.top() - size.y - 8.0;
    let y = if above_y >= screen.top() + 6.0 {
        above_y
    } else {
        anchor.bottom() + 8.0
    };
    let x = (anchor.center().x - size.x * 0.5).clamp(screen.left() + 8.0, screen.right() - size.x - 8.0);
    let box_rect = Rect::from_min_size(pos2(x, y), size);

    painter.add(bar_shadow().as_shape(box_rect, CornerRadius::same(6)));
    painter.rect_filled(box_rect, CornerRadius::same(6), BG_HIGHLIGHT);
    painter.rect_stroke(
        box_rect,
        CornerRadius::same(6),
        Stroke::new(1.0, Color32::from_white_alpha(22)),
        StrokeKind::Inside,
    );
    painter.text(
        box_rect.center(),
        Align2::CENTER_CENTER,
        text,
        font,
        TEXT_PRIMARY,
    );
}

/// Draws text truncated with an ellipsis on a single line inside `rect`.
pub fn draw_truncated_text(
    painter: &Painter,
    rect: Rect,
    text: &str,
    font: FontId,
    color: Color32,
) {
    let mut job = egui::text::LayoutJob::single_section(
        text.to_string(),
        egui::TextFormat {
            font_id: font,
            color,
            ..Default::default()
        },
    );
    job.wrap = egui::text::TextWrapping {
        max_width: rect.width().max(1.0),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    let galley = painter.layout_job(job);
    let y = rect.center().y - galley.size().y * 0.5;
    painter.galley(pos2(rect.left(), y), galley, color);
}

/// Formats milliseconds as `m:ss`.
pub fn format_ms(ms: u64) -> String {
    let total_s = ms / 1000;
    let m = total_s / 60;
    let s = total_s % 60;
    format!("{m}:{s:02}")
}

/// Light cache of cover textures for the library (keeps memory low).
pub struct CoverCache {
    map: HashMap<(Art, u32), TextureHandle>,
    order: VecDeque<(Art, u32)>,
    max_entries: usize,
}

impl Default for CoverCache {
    fn default() -> Self {
        Self {
            map: HashMap::new(),
            order: VecDeque::new(),
            max_entries: 96,
        }
    }
}

impl CoverCache {
    pub fn get_or_upload(
        &mut self,
        ctx: &egui::Context,
        art: &Art,
        size: u32,
        fetch: impl FnOnce() -> Option<Pixels>,
    ) -> Option<&TextureHandle> {
        if matches!(art, Art::None) {
            return None;
        }
        let key = (art.clone(), size);
        if self.map.contains_key(&key) {
            return self.map.get(&key);
        }
        let pixels = fetch()?;
        let (w, h) = pixels.dimensions();
        let img = ColorImage::from_rgba_unmultiplied([w as usize, h as usize], pixels.as_raw());
        let name = format!("cover-{size}-{}", self.order.len());
        let handle = ctx.load_texture(name, img, TextureOptions::LINEAR);
        self.map.insert(key.clone(), handle);
        self.order.push_back(key.clone());
        while self.order.len() > self.max_entries {
            if let Some(old) = self.order.pop_front() {
                self.map.remove(&old);
            }
        }
        self.map.get(&key)
    }
}

/// Draws a cover with rounded corners (or a circle for artists) and an elegant fallback.
pub fn draw_cover(
    painter: &Painter,
    rect: Rect,
    tex: Option<&TextureHandle>,
    round: bool,
    radius: u8,
) {
    let cr = if round {
        CornerRadius::same((rect.width() * 0.5).round() as u8)
    } else {
        CornerRadius::same(radius)
    };
    if let Some(tex) = tex {
        painter.image(
            tex.id(),
            rect,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
        // If round or with a large radius, masks it visually with a subtle outline
        if round {
            painter.circle_stroke(
                rect.center(),
                rect.width() * 0.5,
                Stroke::new(1.0, Color32::from_white_alpha(24)),
            );
        } else {
            painter.rect_stroke(
                rect,
                cr,
                Stroke::new(1.0, Color32::from_white_alpha(18)),
                StrokeKind::Inside,
            );
        }
    } else {
        painter.rect_filled(rect, cr, BG_HIGHLIGHT);
        let ic_size = (rect.width() * 0.44).clamp(16.0, 44.0);
        let ic_rect = Rect::from_center_size(rect.center(), vec2(ic_size, ic_size));
        icons::draw(painter, ic_rect, icons::Icon::MusicNote, TEXT_MUTED);
    }
}
