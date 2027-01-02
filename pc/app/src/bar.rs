//! Floating control bar at the bottom, in the style of Spotify Desktop.
//! No like button; hides buttons whose features are `None` in `Playback`; appears on mouse movement
//! and fades away after ~2.5 s (unless pinned or with a panel open).

use std::collections::HashMap;

use base::{Playback, Repeat};
use egui::{
    Align2, Area, CornerRadius, CursorIcon, Id, Layout, Order, Rect, ScrollArea, Sense, Stroke,
    StrokeKind, TextureHandle, pos2, vec2,
};

use crate::{fonts, icons, morph, wall, theme};

pub enum BarAction {
    PlayPause,
    Previous,
    Next,
    Seek(u64),
    Volume(u8),
    ToggleMute,
    ToggleShuffle,
    CycleRepeat,
    ToggleLyrics,
    SelectTheme(String),
    NextMonitor,
    ToggleFullscreen,
    ToggleWall,
    TogglePin,
    OpenSearch,
    ToggleLibrary,
    ToggleSettings,
}

pub struct BarState {
    pub theme_popover: bool,
    pub dragging_seek: Option<f32>,
    pub dragging_volume: Option<f32>,
    pub last_rect: Option<Rect>,
    pub popover_rect: Option<Rect>,
    pub popover: morph::Bloom,
    /// Where the buttons that open panels are: that's where the panels grow from.
    pub gear: Option<Rect>,
    pub queue: Option<Rect>,
    pub find: Option<Rect>,
}

impl Default for BarState {
    fn default() -> Self {
        Self {
            theme_popover: false,
            dragging_seek: None,
            dragging_volume: None,
            last_rect: None,
            popover_rect: None,
            popover: morph::Bloom::default(),
            gear: None,
            queue: None,
            find: None,
        }
    }
}

pub struct BarContext<'a> {
    pub now: &'a Playback,
    pub theme_id: &'a str,
    pub themes: &'a [room::ThemeItem],
    pub badges: &'a HashMap<String, TextureHandle>,
    pub show_lyrics: bool,
    pub pinned: bool,
    pub fullscreen: bool,
    pub library_open: bool,
    pub settings_open: bool,
    pub multi_monitor: bool,
    /// Width taken by a side panel on the right (to center the bar in the free space).
    pub right_inset: f32,
    pub alpha: f32,
}

pub fn show(
    ctx: &egui::Context,
    state: &mut BarState,
    bc: &BarContext<'_>,
    actions: &mut Vec<BarAction>,
) {
    if bc.alpha <= 0.01 {
        state.last_rect = None;
        state.popover_rect = None;
        state.theme_popover = false;
        state.popover.set(false);
        (state.gear, state.queue, state.find) = (None, None, None);
        return;
    }

    let screen = ctx.viewport_rect();
    let avail_w = (screen.width() - bc.right_inset).max(320.0);
    let bar_w = (avail_w - 36.0).clamp(300.0, 860.0);
    let bar_h = 84.0;
    let center_x = screen.left() + avail_w * 0.5;
    let bar_rect = Rect::from_min_size(
        pos2((center_x - bar_w * 0.5).round(), (screen.bottom() - bar_h - 20.0).round()),
        vec2(bar_w, bar_h),
    );
    state.last_rect = Some(bar_rect);

    let compact = bar_w < 680.0;
    let very_narrow = bar_w < 500.0;
    let mut themes_anchor: Option<Rect> = None;

    Area::new(Id::unique("discko_bar"))
        .order(Order::Foreground)
        .fade_in(false)
        .fixed_pos(bar_rect.min)
        .interactable(bc.alpha > 0.25)
        .show(ctx, |ui| {
            ui.set_min_size(bar_rect.size());
            ui.set_max_size(bar_rect.size());
            ui.multiply_opacity(bc.alpha);

            let cr = CornerRadius::same(theme::RADIUS);
            let painter = ui.painter();
            painter.add(theme::bar_shadow().as_shape(bar_rect, cr));
            painter.rect_filled(bar_rect, cr, theme::BG_BASE);
            painter.rect_stroke(
                bar_rect,
                cr,
                Stroke::new(1.0, theme::BORDER),
                StrokeKind::Inside,
            );

            let pad_x = if compact { 12.0 } else { 18.0 };
            let inner = bar_rect.shrink2(vec2(pad_x, 8.0));

            let left_w = if very_narrow {
                0.0
            } else if compact {
                138.0
            } else if wall::AVAILABLE && bc.multi_monitor {
                207.0
            } else {
                172.0
            };
            let right_w = if very_narrow {
                96.0
            } else if compact {
                134.0
            } else {
                168.0
            };
            let gap = if compact { 10.0 } else { 18.0 };
            let center_left = inner.left() + if left_w > 0.0 { left_w + gap } else { 0.0 };
            let center_right = inner.right() - right_w - gap;
            let center_rect = Rect::from_min_max(
                pos2(center_left, inner.top()),
                pos2(center_right.max(center_left + 160.0), inner.bottom()),
            );

            // Left column: Lyrics, Themes, Display, Full screen, Wallpaper, Pin
            if left_w > 0.0 {
                let left_rect = Rect::from_min_max(
                    pos2(inner.left(), inner.top()),
                    pos2(inner.left() + left_w, inner.bottom()),
                );
                ui.scope_builder(egui::UiBuilder::new().max_rect(left_rect), |ui| {
                    let btn_s = if compact { 26.0 } else { 32.0 };
                    let ic_s = if compact { 15.0 } else { 17.0 };
                    ui.with_layout(Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = if compact { 1.0 } else { 3.0 };

                        if theme::icon_button(
                            ui,
                            btn_s,
                            ic_s,
                            icons::Icon::Lyrics,
                            bc.show_lyrics,
                            true,
                            if bc.show_lyrics { "Esconder letra (L)" } else { "Letra na parede (L)" },
                        )
                        .clicked()
                        {
                            actions.push(BarAction::ToggleLyrics);
                        }

                        let themes_resp = theme::icon_button(
                            ui,
                            btn_s,
                            ic_s,
                            icons::Icon::Palette,
                            state.theme_popover,
                            false,
                            if state.theme_popover { "" } else { "Temas da sala" },
                        );
                        themes_anchor = Some(themes_resp.rect);
                        if themes_resp.clicked() {
                            state.theme_popover = !state.theme_popover;
                        }

                        if bc.multi_monitor {
                            if theme::icon_button(
                                ui,
                                btn_s,
                                ic_s,
                                icons::Icon::Monitor,
                                false,
                                false,
                                "Mover para o próximo monitor",
                            )
                            .clicked()
                            {
                                actions.push(BarAction::NextMonitor);
                            }
                        }

                        if theme::icon_button(
                            ui,
                            btn_s,
                            ic_s,
                            if bc.fullscreen {
                                icons::Icon::ExitFullscreen
                            } else {
                                icons::Icon::Fullscreen
                            },
                            bc.fullscreen,
                            false,
                            if bc.fullscreen { "Sair da tela cheia (F)" } else { "Tela cheia (F)" },
                        )
                        .clicked()
                        {
                            actions.push(BarAction::ToggleFullscreen);
                        }

                        if wall::AVAILABLE
                            && !compact
                            && theme::icon_button(ui, btn_s, ic_s, icons::Icon::Wallpaper, false, false, "Papel de parede: atrás dos ícones").clicked()
                        {
                            actions.push(BarAction::ToggleWall);
                        }

                        if theme::icon_button(
                            ui,
                            btn_s,
                            ic_s,
                            icons::Icon::Pin,
                            bc.pinned,
                            true,
                            if bc.pinned { "Soltar a barra" } else { "Fixar a barra" },
                        )
                        .clicked()
                        {
                            actions.push(BarAction::TogglePin);
                        }
                    });
                });
            }

            // Center column: transport on top + time/progress below
            let top_center = Rect::from_min_max(
                center_rect.min,
                pos2(center_rect.right(), center_rect.top() + 40.0),
            );
            let bot_center = Rect::from_min_max(
                pos2(center_rect.left(), center_rect.top() + 42.0),
                center_rect.max,
            );

            ui.scope_builder(egui::UiBuilder::new().max_rect(top_center), |ui| {
                let has_shuffle = bc.now.shuffle.is_some();
                let has_repeat = bc.now.repeat.is_some();
                let btn_s = 32.0;
                let play_s = 36.0;
                let sp = 10.0;
                let count_side = (has_shuffle as usize) + (has_repeat as usize);
                let total_w = play_s + (2 + count_side) as f32 * btn_s + (2 + count_side) as f32 * sp;
                let start_x = (top_center.center().x - total_w * 0.5).max(top_center.left());
                let row_rect = Rect::from_min_size(
                    pos2(start_x, top_center.top()),
                    vec2(total_w, top_center.height()),
                );
                ui.scope_builder(egui::UiBuilder::new().max_rect(row_rect), |ui| {
                    ui.with_layout(Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = sp;

                        if let Some(shuf) = bc.now.shuffle {
                            if theme::icon_button(
                                ui,
                                btn_s,
                                16.0,
                                icons::Icon::Shuffle,
                                shuf,
                                true,
                                if shuf { "Aleatório ligado" } else { "Aleatório" },
                            )
                            .clicked()
                            {
                                actions.push(BarAction::ToggleShuffle);
                            }
                        }

                        if theme::icon_button(
                            ui,
                            btn_s,
                            17.0,
                            icons::Icon::Prev,
                            false,
                            false,
                            "Anterior (←)",
                        )
                        .clicked()
                        {
                            actions.push(BarAction::Previous);
                        }

                        if theme::play_circle_button(
                            ui,
                            play_s,
                            bc.now.playing,
                            if bc.now.playing { "Pausar (Espaço)" } else { "Tocar (Espaço)" },
                        )
                        .clicked()
                        {
                            actions.push(BarAction::PlayPause);
                        }

                        if theme::icon_button(
                            ui,
                            btn_s,
                            17.0,
                            icons::Icon::Next,
                            false,
                            false,
                            "Próxima (→)",
                        )
                        .clicked()
                        {
                            actions.push(BarAction::Next);
                        }

                        if let Some(rep) = bc.now.repeat {
                            let (ic, on, tip) = match rep {
                                Repeat::Off => (icons::Icon::Repeat, false, "Repetir"),
                                Repeat::All => (icons::Icon::Repeat, true, "Repetindo a lista"),
                                Repeat::One => (icons::Icon::RepeatOne, true, "Repetindo esta música"),
                            };
                            if theme::icon_button(ui, btn_s, 16.0, ic, on, true, tip).clicked() {
                                actions.push(BarAction::CycleRepeat);
                            }
                        }
                    });
                });
            });

            // Progress line and times
            ui.scope_builder(egui::UiBuilder::new().max_rect(bot_center), |ui| {
                let dur = bc.now.track.as_ref().map_or(0, |t| t.duration_ms);
                let live_pos = bc.now.position();
                let frac = state.dragging_seek.unwrap_or_else(|| {
                    if dur > 0 {
                        (live_pos as f32 / dur as f32).clamp(0.0, 1.0)
                    } else {
                        0.0
                    }
                });
                let shown_ms = if let Some(f) = state.dragging_seek {
                    (f * dur as f32).round() as u64
                } else {
                    live_pos
                };

                let time_w = 38.0;
                let left_t = Rect::from_min_size(bot_center.min, vec2(time_w, bot_center.height()));
                let right_t = Rect::from_min_size(
                    pos2(bot_center.right() - time_w, bot_center.top()),
                    vec2(time_w, bot_center.height()),
                );
                let slider_r = Rect::from_min_max(
                    pos2(left_t.right() + 8.0, bot_center.top()),
                    pos2(right_t.left() - 8.0, bot_center.bottom()),
                );

                ui.painter().text(
                    pos2(left_t.right(), left_t.center().y),
                    Align2::RIGHT_CENTER,
                    theme::format_ms(shown_ms),
                    fonts::mono(11.0),
                    theme::TEXT_SECONDARY,
                );
                ui.painter().text(
                    pos2(right_t.left(), right_t.center().y),
                    Align2::LEFT_CENTER,
                    theme::format_ms(dur),
                    fonts::mono(11.0),
                    theme::TEXT_SECONDARY,
                );

                ui.scope_builder(egui::UiBuilder::new().max_rect(slider_r), |ui| {
                    let (new_v, changed, released) = theme::spotify_slider(
                        ui,
                        Id::unique("seek_slider"),
                        slider_r.width(),
                        slider_r.height(),
                        frac,
                        bc.now.can_seek && dur > 0,
                    );
                    if changed {
                        state.dragging_seek = Some(new_v);
                    }
                    if released {
                        if let Some(f) = state.dragging_seek.take() {
                            actions.push(BarAction::Seek((f * dur as f32).round() as u64));
                        }
                    }
                });
            });

            // Right column: Search / Queue / Settings on top + Volume below (if available)
            let right_rect = Rect::from_min_max(
                pos2(inner.right() - right_w, inner.top()),
                inner.max,
            );
            let top_right = Rect::from_min_max(
                right_rect.min,
                pos2(right_rect.right(), right_rect.top() + 40.0),
            );
            let bot_right = Rect::from_min_max(
                pos2(right_rect.left(), right_rect.top() + 42.0),
                right_rect.max,
            );

            ui.scope_builder(egui::UiBuilder::new().max_rect(top_right), |ui| {
                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let r = theme::icon_button(
                        ui,
                        30.0,
                        16.0,
                        icons::Icon::Settings,
                        bc.settings_open,
                        true,
                        "Ajustes (Ctrl+,)",
                    );
                    state.gear = Some(r.rect);
                    if r.clicked() {
                        actions.push(BarAction::ToggleSettings);
                    }
                    let r = theme::icon_button(
                        ui,
                        30.0,
                        16.0,
                        icons::Icon::Queue,
                        bc.library_open,
                        true,
                        "Biblioteca e fila (Q)",
                    );
                    state.queue = Some(r.rect);
                    if r.clicked() {
                        actions.push(BarAction::ToggleLibrary);
                    }
                    let r = theme::icon_button(
                        ui,
                        30.0,
                        16.0,
                        icons::Icon::Search,
                        false,
                        false,
                        "Buscar (Ctrl+K)",
                    );
                    state.find = Some(r.rect);
                    if r.clicked() {
                        actions.push(BarAction::OpenSearch);
                    }
                });
            });

            if let Some(vol) = bc.now.volume {
                ui.scope_builder(egui::UiBuilder::new().max_rect(bot_right), |ui| {
                    let frac = state.dragging_volume.unwrap_or(vol as f32 / 100.0);
                    let display_v = (frac * 100.0).round() as u8;
                    let vol_icon = if display_v == 0 {
                        icons::Icon::VolumeMute
                    } else if display_v < 50 {
                        icons::Icon::VolumeLow
                    } else {
                        icons::Icon::VolumeHigh
                    };

                    let slider_w = (bot_right.width() - 32.0).max(48.0);
                    ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let (new_v, changed, released) = theme::spotify_slider(
                            ui,
                            Id::unique("vol_slider"),
                            slider_w,
                            bot_right.height(),
                            frac,
                            true,
                        );
                        if changed {
                            state.dragging_volume = Some(new_v);
                            actions.push(BarAction::Volume((new_v * 100.0).round() as u8));
                        }
                        if released {
                            state.dragging_volume = None;
                        }
                        if theme::icon_button(
                            ui,
                            24.0,
                            15.0,
                            vol_icon,
                            false,
                            false,
                            if display_v == 0 { "Ligar o som" } else { "Mudo" },
                        )
                        .clicked()
                        {
                            actions.push(BarAction::ToggleMute);
                        }
                    });
                });
            }
        });

    // Theme popover above the palette button: grows out of it and goes back to it
    if themes_anchor.is_none() {
        state.theme_popover = false;
        state.popover.set(false);
    }
    state.popover.tick(ctx, state.theme_popover);
    state.popover_rect = None;
    if let (Some(anchor), true) = (themes_anchor, state.popover.visible()) {
        show_theme_popover(ctx, state, anchor, bc, actions);
    }
}

fn show_theme_popover(
    ctx: &egui::Context,
    state: &mut BarState,
    anchor: Rect,
    bc: &BarContext<'_>,
    actions: &mut Vec<BarAction>,
) {
    let cols = 4usize;
    let cell_w = 82.0;
    let cell_h = 72.0;
    let rows = (bc.themes.len() + cols - 1) / cols;
    let vis_rows = rows.min(4).max(1);
    let pop_w = cols as f32 * cell_w + 24.0;
    let pop_h = vis_rows as f32 * cell_h + 44.0;

    let screen = ctx.viewport_rect();
    let x = (anchor.center().x - pop_w * 0.5).clamp(screen.left() + 12.0, screen.right() - pop_w - 12.0);
    let y = (anchor.top() - pop_h - 14.0).max(screen.top() + 12.0);
    let pop_rect = Rect::from_min_size(pos2(x.round(), y.round()), vec2(pop_w, pop_h));
    state.popover_rect = state.theme_popover.then_some(pop_rect);
    let bloom = state.popover;

    let area = Area::new(Id::unique("discko_theme_popover"))
        .order(Order::Tooltip)
        .fade_in(false)
        .fixed_pos(pop_rect.min)
        .interactable(state.theme_popover)
        .show(ctx, |ui| {
            ui.set_min_size(pop_rect.size());
            ui.set_max_size(pop_rect.size());
            ui.multiply_opacity(bloom.alpha());
            let cr = CornerRadius::same(theme::RADIUS);
            let painter = ui.painter();
            painter.add(theme::panel_shadow().as_shape(pop_rect, cr));
            painter.rect_filled(pop_rect, cr, theme::BG_ELEVATED);
            painter.rect_stroke(
                pop_rect,
                cr,
                Stroke::new(1.0, theme::BORDER),
                StrokeKind::Inside,
            );

            painter.text(
                pos2(pop_rect.left() + 14.0, pop_rect.top() + 18.0),
                Align2::LEFT_CENTER,
                base::tr("TEMAS DA SALA"),
                fonts::bold(11.0),
                theme::TEXT_SECONDARY,
            );

            let body_rect = Rect::from_min_max(
                pos2(pop_rect.left() + 12.0, pop_rect.top() + 34.0),
                pos2(pop_rect.right() - 12.0, pop_rect.bottom() - 8.0),
            );
            ui.scope_builder(egui::UiBuilder::new().max_rect(body_rect), |ui| {
                ScrollArea::vertical()
                    .id_salt("pop_themes_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let (grid_rect, _) = ui.allocate_exact_size(
                            vec2(cols as f32 * cell_w, rows as f32 * cell_h),
                            Sense::hover(),
                        );
                        for (i, t) in bc.themes.iter().enumerate() {
                            let col = i % cols;
                            let row = i / cols;
                            let cell = Rect::from_min_size(
                                pos2(
                                    grid_rect.left() + col as f32 * cell_w,
                                    grid_rect.top() + row as f32 * cell_h,
                                ),
                                vec2(cell_w, cell_h),
                            );
                            let resp = ui.interact(cell, Id::unique(("pop_theme", &t.id)), Sense::click());
                            if resp.hovered() {
                                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                                ui.painter().rect_filled(
                                    cell.shrink(2.0),
                                    CornerRadius::same(theme::RADIUS),
                                    theme::BG_HIGHLIGHT,
                                );
                            }
                            let active = t.id == bc.theme_id;
                            let tex = bc.badges.get(&t.id).map(|h| h.id());
                            icons::draw_badge(
                                ui.painter(),
                                pos2(cell.center().x, cell.top() + 26.0),
                                17.0,
                                tex,
                                t.swatch,
                                active,
                            );
                            let label = truncate_title(&t.title, 12);
                            ui.painter().text(
                                pos2(cell.center().x, cell.bottom() - 12.0),
                                Align2::CENTER_CENTER,
                                label,
                                if active { fonts::semibold(11.0) } else { fonts::regular(11.0) },
                                if active { theme::TEXT_PRIMARY } else { theme::TEXT_SECONDARY },
                            );
                            if resp.clicked() {
                                actions.push(BarAction::SelectTheme(t.id.clone()));
                                state.theme_popover = false;
                            }
                        }
                    });
            });
        });
    bloom.place(ctx, area.response.layer_id, pop_rect, Some(anchor));
}

fn truncate_title(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}
