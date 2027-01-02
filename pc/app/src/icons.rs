//! Vector icons drawn with clean strokes in code (zero emoji).

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use egui::{Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2, pos2, vec2};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Play,
    Pause,
    Next,
    Prev,
    Shuffle,
    Repeat,
    RepeatOne,
    Lyrics,
    Palette,
    Monitor,
    Fullscreen,
    ExitFullscreen,
    Wallpaper,
    Pin,
    Search,
    Queue,
    Settings,
    VolumeHigh,
    VolumeLow,
    VolumeMute,
    Close,
    Back,
    Check,
    Copy,
    Plus,
    ExternalLink,
    Disc,
    MusicNote,
    ChevronRight,
    Equalizer,
    Minus,
    Folder,
    Upload,
    Undo,
    Redo,
    Sun,
    Arm,
    Cover,
    Shelf,
    Front,
    Wand,
    Target,
    Clipboard,
    Trash,
}

pub fn draw(painter: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let c = rect.center();
    let s = rect.width().min(rect.height());
    let u = s / 20.0; // 20x20 grid unit
    let sw = (1.65 * u).max(1.25);
    let stroke = Stroke::new(sw, color);
    let pt = |x: f32, y: f32| pos2(c.x + (x - 10.0) * u, c.y + (y - 10.0) * u);

    match icon {
        Icon::Play => {
            let poly = vec![pt(6.6, 4.2), pt(15.8, 10.0), pt(6.6, 15.8)];
            painter.add(Shape::convex_polygon(poly, color, Stroke::NONE));
        }
        Icon::Pause => {
            let r1 = Rect::from_min_max(pt(5.5, 4.4), pt(8.6, 15.6));
            let r2 = Rect::from_min_max(pt(11.4, 4.4), pt(14.5, 15.6));
            let cr = CornerRadius::same((1.2 * u).round().max(1.0) as u8);
            painter.rect_filled(r1, cr, color);
            painter.rect_filled(r2, cr, color);
        }
        Icon::Next => {
            let tri = vec![pt(4.8, 5.0), pt(12.8, 10.0), pt(4.8, 15.0)];
            painter.add(Shape::convex_polygon(tri, color, Stroke::NONE));
            let bar = Rect::from_min_max(pt(13.6, 5.0), pt(15.8, 15.0));
            painter.rect_filled(bar, CornerRadius::same(1), color);
        }
        Icon::Prev => {
            let tri = vec![pt(15.2, 5.0), pt(7.2, 10.0), pt(15.2, 15.0)];
            painter.add(Shape::convex_polygon(tri, color, Stroke::NONE));
            let bar = Rect::from_min_max(pt(4.2, 5.0), pt(6.4, 15.0));
            painter.rect_filled(bar, CornerRadius::same(1), color);
        }
        Icon::Shuffle => {
            // Two crossing curves with arrowheads on the right
            let top_path = vec![pt(3.5, 6.2), pt(7.2, 6.2), pt(12.8, 13.8), pt(16.2, 13.8)];
            let bot_path = vec![pt(3.5, 13.8), pt(7.2, 13.8), pt(12.8, 6.2), pt(16.2, 6.2)];
            painter.add(Shape::line(top_path, stroke));
            painter.add(Shape::line(bot_path, stroke));
            // Arrows
            painter.line_segment([pt(14.2, 4.1), pt(16.5, 6.2)], stroke);
            painter.line_segment([pt(14.2, 8.3), pt(16.5, 6.2)], stroke);
            painter.line_segment([pt(14.2, 11.7), pt(16.5, 13.8)], stroke);
            painter.line_segment([pt(14.2, 15.9), pt(16.5, 13.8)], stroke);
        }
        Icon::Repeat | Icon::RepeatOne => {
            // Top and bottom loop with rounded corners
            let top = vec![pt(4.2, 9.2), pt(4.2, 6.6), pt(6.0, 5.5), pt(15.4, 5.5)];
            let bot = vec![pt(15.8, 10.8), pt(15.8, 13.4), pt(14.0, 14.5), pt(4.6, 14.5)];
            painter.add(Shape::line(top, stroke));
            painter.add(Shape::line(bot, stroke));
            // Arrows
            painter.line_segment([pt(13.4, 3.6), pt(15.8, 5.5)], stroke);
            painter.line_segment([pt(13.4, 7.4), pt(15.8, 5.5)], stroke);
            painter.line_segment([pt(6.6, 12.6), pt(4.2, 14.5)], stroke);
            painter.line_segment([pt(6.6, 16.4), pt(4.2, 14.5)], stroke);
            if matches!(icon, Icon::RepeatOne) {
                // Small "1" in the center
                let s1 = Stroke::new((1.5 * u).max(1.2), color);
                painter.line_segment([pt(10.2, 7.8), pt(10.2, 12.2)], s1);
                painter.line_segment([pt(9.0, 8.8), pt(10.2, 7.8)], s1);
            }
        }
        Icon::Lyrics => {
            // Clean balloon with two lines of text
            let box_r = Rect::from_min_max(pt(3.4, 4.0), pt(16.6, 13.6));
            painter.rect_stroke(
                box_r,
                CornerRadius::same((2.6 * u).round().max(2.0) as u8),
                stroke,
                StrokeKind::Middle,
            );
            painter.line_segment([pt(6.4, 13.6), pt(5.4, 16.4)], stroke);
            painter.line_segment([pt(5.4, 16.4), pt(9.0, 13.6)], stroke);
            let thin = Stroke::new((1.4 * u).max(1.1), color);
            painter.line_segment([pt(6.4, 7.6), pt(13.6, 7.6)], thin);
            painter.line_segment([pt(6.4, 10.4), pt(11.6, 10.4)], thin);
        }
        Icon::Palette => {
            // Circle with 3 inner color dots (minimalist palette)
            painter.circle_stroke(c, 6.4 * u, stroke);
            let r = (1.15 * u).max(1.1);
            painter.circle_filled(pt(7.6, 8.0), r, color);
            painter.circle_filled(pt(12.2, 7.6), r, color);
            painter.circle_filled(pt(7.8, 12.2), r, color);
            painter.circle_filled(pt(12.6, 12.0), r * 1.15, color);
        }
        Icon::Monitor => {
            let screen = Rect::from_min_max(pt(3.2, 4.4), pt(16.8, 13.2));
            painter.rect_stroke(
                screen,
                CornerRadius::same((1.6 * u).round().max(1.0) as u8),
                stroke,
                StrokeKind::Middle,
            );
            painter.line_segment([pt(10.0, 13.2), pt(10.0, 16.0)], stroke);
            painter.line_segment([pt(6.8, 16.0), pt(13.2, 16.0)], stroke);
        }
        Icon::Fullscreen => {
            // Four corners pointing outwards
            let corners = [
                (pt(4.2, 8.0), pt(4.2, 4.2), pt(8.0, 4.2)),
                (pt(12.0, 4.2), pt(15.8, 4.2), pt(15.8, 8.0)),
                (pt(4.2, 12.0), pt(4.2, 15.8), pt(8.0, 15.8)),
                (pt(12.0, 15.8), pt(15.8, 15.8), pt(15.8, 12.0)),
            ];
            for (a, b, d) in corners {
                painter.add(Shape::line(vec![a, b, d], stroke));
            }
        }
        Icon::ExitFullscreen => {
            let corners = [
                (pt(4.0, 7.8), pt(7.8, 7.8), pt(7.8, 4.0)),
                (pt(12.2, 4.0), pt(12.2, 7.8), pt(16.0, 7.8)),
                (pt(4.0, 12.2), pt(7.8, 12.2), pt(7.8, 16.0)),
                (pt(12.2, 16.0), pt(12.2, 12.2), pt(16.0, 12.2)),
            ];
            for (a, b, d) in corners {
                painter.add(Shape::line(vec![a, b, d], stroke));
            }
        }
        Icon::Wallpaper => {
            // Screen with the taskbar at the bottom
            let screen = Rect::from_min_max(pt(3.2, 4.4), pt(16.8, 15.6));
            painter.rect_stroke(screen, CornerRadius::same((1.6 * u).round().max(1.0) as u8), stroke, StrokeKind::Middle);
            painter.rect_filled(Rect::from_min_max(pt(6.2, 11.6), pt(13.8, 13.6)), CornerRadius::same(1), color);
        }
        Icon::Pin => {
            // Clean tilted pin
            painter.line_segment([pt(11.6, 4.2), pt(15.8, 8.4)], stroke);
            painter.line_segment([pt(12.5, 5.1), pt(8.4, 9.2)], stroke);
            painter.line_segment([pt(14.9, 7.5), pt(10.8, 11.6)], stroke);
            painter.line_segment([pt(6.6, 8.6), pt(11.4, 13.4)], stroke);
            painter.line_segment([pt(8.8, 11.2), pt(4.4, 15.6)], stroke);
        }
        Icon::Search => {
            painter.circle_stroke(pt(8.8, 8.8), 4.8 * u, stroke);
            painter.line_segment([pt(12.3, 12.3), pt(16.2, 16.2)], stroke);
        }
        Icon::Queue => {
            // Three lines + a small play arrow
            let tri = vec![pt(3.6, 5.0), pt(7.0, 7.0), pt(3.6, 9.0)];
            painter.add(Shape::convex_polygon(tri, color, Stroke::NONE));
            painter.line_segment([pt(9.0, 7.0), pt(16.4, 7.0)], stroke);
            painter.line_segment([pt(3.8, 11.2), pt(16.4, 11.2)], stroke);
            painter.line_segment([pt(3.8, 15.0), pt(16.4, 15.0)], stroke);
        }
        Icon::Settings => {
            // Clean geometric gear
            painter.circle_stroke(c, 2.7 * u, stroke);
            painter.circle_stroke(c, 5.2 * u, Stroke::new((1.5 * u).max(1.1), color));
            for i in 0..8 {
                let a = (i as f32) * TAU / 8.0;
                let dir = vec2(a.cos(), a.sin());
                painter.line_segment(
                    [c + dir * (5.2 * u), c + dir * (7.0 * u)],
                    Stroke::new((2.1 * u).max(1.5), color),
                );
            }
        }
        Icon::VolumeHigh | Icon::VolumeLow | Icon::VolumeMute => {
            // Solid/outlined speaker
            let cone = vec![
                pt(3.6, 8.0),
                pt(6.6, 8.0),
                pt(10.2, 5.0),
                pt(10.2, 15.0),
                pt(6.6, 12.0),
                pt(3.6, 12.0),
            ];
            painter.add(Shape::closed_line(cone, stroke));
            match icon {
                Icon::VolumeHigh => {
                    draw_arc(painter, pt(10.8, 10.0), 3.0 * u, -0.75, 0.75, stroke);
                    draw_arc(painter, pt(10.8, 10.0), 5.4 * u, -0.85, 0.85, stroke);
                }
                Icon::VolumeLow => {
                    draw_arc(painter, pt(10.8, 10.0), 3.2 * u, -0.75, 0.75, stroke);
                }
                Icon::VolumeMute => {
                    painter.line_segment([pt(13.0, 7.6), pt(16.8, 12.4)], stroke);
                    painter.line_segment([pt(16.8, 7.6), pt(13.0, 12.4)], stroke);
                }
                _ => {}
            }
        }
        Icon::Close => {
            painter.line_segment([pt(5.2, 5.2), pt(14.8, 14.8)], stroke);
            painter.line_segment([pt(14.8, 5.2), pt(5.2, 14.8)], stroke);
        }
        Icon::Back => {
            painter.add(Shape::line(
                vec![pt(12.6, 4.6), pt(7.2, 10.0), pt(12.6, 15.4)],
                stroke,
            ));
        }
        Icon::Check => {
            painter.add(Shape::line(
                vec![pt(4.6, 10.4), pt(8.4, 14.2), pt(15.6, 6.2)],
                stroke,
            ));
        }
        Icon::Copy => {
            let back = Rect::from_min_max(pt(4.2, 4.2), pt(12.4, 12.4));
            let front = Rect::from_min_max(pt(7.6, 7.6), pt(15.8, 15.8));
            let cr = CornerRadius::same((1.6 * u).round().max(1.0) as u8);
            painter.rect_stroke(front, cr, stroke, StrokeKind::Middle);
            painter.add(Shape::line(
                vec![
                    pos2(back.min.x, back.max.y),
                    back.min,
                    pos2(back.max.x, back.min.y),
                ],
                stroke,
            ));
        }
        Icon::Plus => {
            painter.line_segment([pt(10.0, 4.6), pt(10.0, 15.4)], stroke);
            painter.line_segment([pt(4.6, 10.0), pt(15.4, 10.0)], stroke);
        }
        Icon::ExternalLink => {
            painter.add(Shape::line(
                vec![
                    pt(10.4, 5.0),
                    pt(4.6, 5.0),
                    pt(4.6, 15.4),
                    pt(15.0, 15.4),
                    pt(15.0, 9.6),
                ],
                stroke,
            ));
            painter.line_segment([pt(9.6, 10.4), pt(15.8, 4.2)], stroke);
            painter.add(Shape::line(
                vec![pt(11.6, 4.2), pt(15.8, 4.2), pt(15.8, 8.4)],
                stroke,
            ));
        }
        Icon::Disc => {
            painter.circle_stroke(c, 6.8 * u, stroke);
            painter.circle_stroke(c, 4.2 * u, Stroke::new((1.0 * u).max(0.8), color.gamma_multiply(0.5)));
            painter.circle_stroke(c, 2.0 * u, stroke);
            painter.circle_filled(c, 0.9 * u, color);
        }
        Icon::MusicNote => {
            painter.circle_filled(pt(7.2, 14.4), 2.1 * u, color);
            painter.circle_filled(pt(14.2, 13.0), 2.1 * u, color);
            painter.line_segment([pt(9.0, 14.0), pt(9.0, 5.4)], stroke);
            painter.line_segment([pt(16.0, 12.6), pt(16.0, 4.2)], stroke);
            painter.line_segment([pt(9.0, 5.4), pt(16.0, 4.2)], stroke);
        }
        Icon::ChevronRight => {
            painter.add(Shape::line(
                vec![pt(7.6, 4.8), pt(12.8, 10.0), pt(7.6, 15.2)],
                stroke,
            ));
        }
        Icon::Equalizer => {
            let bw = (2.1 * u).max(1.5);
            let cr = CornerRadius::same(1);
            let bars = [(5.4, 9.0, 15.4), (9.9, 4.8, 15.4), (14.4, 7.6, 15.4)];
            for (x, top, bot) in bars {
                let p1 = pt(x, top);
                let p2 = pt(x, bot);
                painter.rect_filled(
                    Rect::from_min_max(pos2(p1.x - bw * 0.5, p1.y), pos2(p2.x + bw * 0.5, p2.y)),
                    cr,
                    color,
                );
            }
        }
        Icon::Minus => {
            painter.line_segment([pt(4.6, 10.0), pt(15.4, 10.0)], stroke);
        }
        Icon::Folder => {
            let path = vec![
                pt(3.5, 6.2),
                pt(3.5, 15.2),
                pt(16.5, 15.2),
                pt(16.5, 7.5),
                pt(10.2, 7.5),
                pt(8.6, 5.4),
                pt(4.2, 5.4),
                pt(3.5, 6.2),
            ];
            painter.add(Shape::line(path, stroke));
        }
        Icon::Upload => {
            painter.line_segment([pt(10.0, 13.0), pt(10.0, 4.5)], stroke);
            painter.add(Shape::line(vec![pt(6.6, 7.8), pt(10.0, 4.4), pt(13.4, 7.8)], stroke));
            painter.add(Shape::line(vec![pt(4.4, 12.2), pt(4.4, 15.4), pt(15.6, 15.4), pt(15.6, 12.2)], stroke));
        }
        Icon::Undo => {
            painter.add(Shape::line(vec![pt(7.2, 5.0), pt(3.8, 8.2), pt(7.2, 11.4)], stroke));
            painter.add(Shape::line(vec![pt(4.2, 8.2), pt(12.8, 8.2), pt(15.6, 10.0), pt(15.6, 13.6), pt(13.2, 15.2), pt(8.6, 15.2)], stroke));
        }
        Icon::Redo => {
            painter.add(Shape::line(vec![pt(12.8, 5.0), pt(16.2, 8.2), pt(12.8, 11.4)], stroke));
            painter.add(Shape::line(vec![pt(15.8, 8.2), pt(7.2, 8.2), pt(4.4, 10.0), pt(4.4, 13.6), pt(6.8, 15.2), pt(11.4, 15.2)], stroke));
        }
        Icon::Sun => {
            painter.circle_stroke(c, 3.3 * u, stroke);
            for i in 0..8 {
                let a = (i as f32) * TAU / 8.0;
                let dir = vec2(a.cos(), a.sin());
                painter.line_segment([c + dir * (5.2 * u), c + dir * (7.1 * u)], stroke);
            }
        }
        Icon::Arm => {
            painter.circle_stroke(pt(14.0, 6.0), 2.1 * u, stroke);
            painter.line_segment([pt(12.6, 7.6), pt(6.2, 14.0)], stroke);
            painter.line_segment([pt(6.2, 14.0), pt(4.8, 12.6)], stroke);
        }
        Icon::Cover => {
            let r = Rect::from_min_max(pt(4.2, 4.2), pt(15.8, 15.8));
            painter.rect_stroke(r, CornerRadius::same((1.8 * u).round().max(1.0) as u8), stroke, StrokeKind::Middle);
            painter.circle_filled(pt(8.0, 8.0), 1.3 * u, color);
            painter.add(Shape::line(vec![pt(5.0, 14.4), pt(9.2, 10.6), pt(12.0, 13.0), pt(13.8, 11.4), pt(15.2, 13.0)], stroke));
        }
        Icon::Shelf => {
            for x in [4.2, 8.2, 12.2] {
                let r = Rect::from_min_max(pt(x, 5.2), pt(x + 3.0, 13.2));
                painter.rect_stroke(r, CornerRadius::same(1), stroke, StrokeKind::Middle);
            }
            painter.line_segment([pt(3.4, 15.4), pt(16.6, 15.4)], stroke);
        }
        Icon::Front => {
            let top = vec![pt(10.0, 4.2), pt(16.2, 7.8), pt(10.0, 11.4), pt(3.8, 7.8)];
            painter.add(Shape::closed_line(top, stroke));
            painter.add(Shape::line(vec![pt(3.8, 11.8), pt(10.0, 15.4), pt(16.2, 11.8)], stroke));
        }
        Icon::Wand => {
            painter.line_segment([pt(4.4, 15.6), pt(13.2, 6.8)], stroke);
            painter.line_segment([pt(14.0, 3.8), pt(14.0, 6.0)], stroke);
            painter.line_segment([pt(12.9, 4.9), pt(15.1, 4.9)], stroke);
            painter.line_segment([pt(15.4, 8.4), pt(15.4, 10.4)], stroke);
            painter.line_segment([pt(14.4, 9.4), pt(16.4, 9.4)], stroke);
        }
        Icon::Target => {
            painter.circle_stroke(c, 5.6 * u, stroke);
            painter.circle_filled(c, 1.5 * u, color);
            painter.line_segment([pt(10.0, 2.8), pt(10.0, 5.2)], stroke);
            painter.line_segment([pt(10.0, 14.8), pt(10.0, 17.2)], stroke);
            painter.line_segment([pt(2.8, 10.0), pt(5.2, 10.0)], stroke);
            painter.line_segment([pt(14.8, 10.0), pt(17.2, 10.0)], stroke);
        }
        Icon::Clipboard => {
            let r = Rect::from_min_max(pt(4.8, 5.2), pt(15.2, 16.0));
            painter.rect_stroke(r, CornerRadius::same((1.6 * u).round().max(1.0) as u8), stroke, StrokeKind::Middle);
            let clip = Rect::from_min_max(pt(7.6, 3.6), pt(12.4, 6.2));
            painter.rect_filled(clip, CornerRadius::same(1), color);
        }
        Icon::Trash => {
            painter.line_segment([pt(4.4, 6.2), pt(15.6, 6.2)], stroke);
            painter.line_segment([pt(8.0, 4.4), pt(12.0, 4.4)], stroke);
            painter.add(Shape::line(vec![pt(5.8, 6.2), pt(6.6, 15.6), pt(13.4, 15.6), pt(14.2, 6.2)], stroke));
        }
    }
}

fn draw_arc(
    painter: &Painter,
    center: Pos2,
    radius: f32,
    start: f32,
    end: f32,
    stroke: Stroke,
) {
    let steps = 10;
    let pts: Vec<Pos2> = (0..=steps)
        .map(|i| {
            let t = i as f32 / steps as f32;
            let a = start + (end - start) * t;
            center + Vec2::new(a.cos(), a.sin()) * radius
        })
        .collect();
    painter.add(Shape::line(pts, stroke));
}

/// Draws a round two-color swatch for a room theme.
pub fn draw_swatch(painter: &Painter, center: Pos2, radius: f32, colors: [u32; 2], active: bool) {
    let c0 = hex(colors[0]);
    let c1 = hex(colors[1]);

    if active {
        painter.circle_stroke(center, radius + 3.5, Stroke::new(2.0, Color32::WHITE));
    }

    // Top left half (c0) and bottom right half (c1) with a smooth polygon
    let n = 28;
    let mut half_a = Vec::with_capacity(n + 1);
    let mut half_b = Vec::with_capacity(n + 1);
    for i in 0..=n {
        let a = -FRAC_PI_2 - PI * 0.25 + PI * (i as f32 / n as f32);
        half_a.push(center + vec2(a.cos(), a.sin()) * radius);
    }
    for i in 0..=n {
        let a = FRAC_PI_2 - PI * 0.25 + PI * (i as f32 / n as f32);
        half_b.push(center + vec2(a.cos(), a.sin()) * radius);
    }
    painter.add(Shape::convex_polygon(half_a, c0, Stroke::NONE));
    painter.add(Shape::convex_polygon(half_b, c1, Stroke::NONE));
    painter.circle_stroke(
        center,
        radius,
        Stroke::new(1.0, Color32::from_white_alpha(55)),
    );
}

pub fn hex(v: u32) -> Color32 {
    Color32::from_rgb(((v >> 16) & 0xff) as u8, ((v >> 8) & 0xff) as u8, (v & 0xff) as u8)
}

/// Draws a circular thumbnail badge for a custom/stock theme, or falls back to the two-color swatch.
pub fn draw_badge(
    painter: &Painter,
    center: Pos2,
    radius: f32,
    tex: Option<egui::TextureId>,
    swatch: [u32; 2],
    active: bool,
) {
    let Some(tid) = tex else {
        draw_swatch(painter, center, radius, swatch, active);
        return;
    };
    if active {
        painter.circle_stroke(center, radius + 3.5, Stroke::new(2.0, Color32::WHITE));
    }
    let n = 32usize;
    let mut mesh = egui::Mesh::with_texture(tid);
    mesh.vertices.push(egui::epaint::Vertex {
        pos: center,
        uv: pos2(0.5, 0.5),
        color: Color32::WHITE,
    });
    for i in 0..=n {
        let a = TAU * (i as f32 / n as f32);
        let (ca, sa) = (a.cos(), a.sin());
        mesh.vertices.push(egui::epaint::Vertex {
            pos: center + vec2(ca, sa) * radius,
            uv: pos2(0.5 + 0.5 * ca, 0.5 + 0.5 * sa),
            color: Color32::WHITE,
        });
    }
    for i in 1..=n as u32 {
        mesh.indices.extend_from_slice(&[0, i, i + 1]);
    }
    painter.add(Shape::mesh(mesh));
    painter.circle_stroke(
        center,
        radius,
        Stroke::new(1.0, Color32::from_white_alpha(60)),
    );
}
