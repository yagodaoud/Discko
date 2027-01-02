//! Settings side panel on the right: themes with color swatches, music app, lyrics,
//! rest clock, always visible bar, opening in full screen, display and account.

use std::collections::HashMap;

use egui::{
    Align2, Area, CornerRadius, CursorIcon, Id, Layout, Order, Rect, ScrollArea, Sense, Stroke,
    StrokeKind, TextureHandle, Ui, pos2, vec2,
};
use cloud::Login;
use sound::Source;

use base::tr;
use crate::{fonts, icons, morph, theme};

pub const REST_PRESETS: &[u32] = &[0, 1, 2, 5, 10, 15, 30, 60];

#[derive(Clone, Debug)]
pub struct MonitorEntry {
    pub index: usize,
    pub label: String,
    pub current: bool,
}

pub enum SettingsAction {
    Close,
    SelectTheme(String),
    CreateTheme,
    OpenThemeFile,
    OpenThemeFolder,
    EditTheme(String),
    DeleteTheme(String),
    /// Room details; `true` when it's time to save (the slider was already released).
    SetDecor(room::Decor, bool),
    SelectSource(Option<String>),
    SetLyrics(bool),
    SetRestMinutes(u32),
    SetPinned(bool),
    SetStartFullscreen(bool),
    SetAwake(bool),
    EnterWall,
    SetWallAmbient(bool),
    SelectMonitor(usize),
    NextMonitor,
    ConnectSpotify,
    DisconnectSpotify,
    ReplayOnboarding,
    PreviewRestClock,
    /// "auto", "pt" or "en".
    SetLanguage(&'static str),
}

pub struct SettingsState {
    pub open: bool,
    pub bloom: morph::Bloom,
    pub last_rect: Option<Rect>,
}

impl Default for SettingsState {
    fn default() -> Self {
        Self {
            open: false,
            bloom: morph::Bloom::default(),
            last_rect: None,
        }
    }
}

pub struct SettingsView<'a> {
    pub theme_id: &'a str,
    pub themes: &'a [room::ThemeItem],
    pub badges: &'a HashMap<String, TextureHandle>,
    pub broken_themes: &'a [(String, String)],
    pub is_custom_theme: bool,
    pub decor: room::Decor,
    pub chosen_source: Option<&'a str>,
    pub sources: &'a [Source],
    pub show_lyrics: bool,
    pub rest_minutes: u32,
    pub pinned: bool,
    pub start_fullscreen: bool,
    pub keep_awake: bool,
    pub wall_ambient: bool,
    pub monitors: &'a [MonitorEntry],
    pub login: &'a Login,
    pub language: &'a str,
}

pub fn show(
    ctx: &egui::Context,
    state: &mut SettingsState,
    view: &SettingsView<'_>,
    from: Option<Rect>,
    actions: &mut Vec<SettingsAction>,
) -> f32 {
    state.bloom.tick(ctx, state.open);
    if !state.bloom.visible() {
        state.last_rect = None;
        return inset(ctx) * state.bloom.side;
    }

    let screen = ctx.viewport_rect();
    let panel_w = (screen.width() - 24.0).clamp(300.0, 384.0);
    let margin = 12.0;
    let x = screen.right() - panel_w - margin;
    let rect = Rect::from_min_size(
        pos2(x.round(), screen.top() + margin),
        vec2(panel_w, (screen.height() - margin * 2.0).max(240.0)),
    );
    state.last_rect = state.open.then_some(rect);
    let bloom = state.bloom;

    let area = Area::new(Id::unique("discko_settings"))
        .order(Order::Middle)
        .fade_in(false)
        .fixed_pos(rect.min)
        .interactable(state.open)
        .show(ctx, |ui| {
            ui.set_min_size(rect.size());
            ui.set_max_size(rect.size());
            ui.set_clip_rect(rect);
            ui.multiply_opacity(bloom.alpha());

            let cr = CornerRadius::same(theme::RADIUS);
            let painter = ui.painter();
            painter.add(theme::panel_shadow().as_shape(rect, cr));
            painter.rect_filled(rect, cr, theme::BG_BASE);
            painter.rect_stroke(
                rect,
                cr,
                Stroke::new(1.0, theme::BORDER),
                StrokeKind::Inside,
            );

            let inner = rect.shrink2(vec2(14.0, 14.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
                ui.multiply_opacity(bloom.content_alpha());
                // Header
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(tr("Ajustes"))
                            .font(fonts::bold(20.0))
                            .color(theme::TEXT_PRIMARY),
                    );
                    ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                        if theme::icon_button(
                            ui,
                            30.0,
                            15.0,
                            icons::Icon::Close,
                            false,
                            false,
                            "Fechar (Esc)",
                        )
                        .clicked()
                        {
                            actions.push(SettingsAction::Close);
                        }
                    });
                });

                ui.add_space(10.0);

                ScrollArea::vertical()
                    .id_salt("settings_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 14.0;

                        // 1. Room theme
                        section_card(ui, "TEMA DA SALA", |ui| {
                            let cols = 4usize;
                            let avail = ui.available_width();
                            let cell_w = (avail / cols as f32).floor();
                            let cell_h = 70.0;
                            let rows = (view.themes.len() + cols - 1) / cols;
                            let (grid_rect, _) = ui.allocate_exact_size(
                                vec2(avail, rows as f32 * cell_h),
                                Sense::hover(),
                            );
                            for (i, t) in view.themes.iter().enumerate() {
                                let col = i % cols;
                                let row = i / cols;
                                let cell = Rect::from_min_size(
                                    pos2(
                                        grid_rect.left() + col as f32 * cell_w,
                                        grid_rect.top() + row as f32 * cell_h,
                                    ),
                                    vec2(cell_w, cell_h),
                                );
                                let resp = ui.interact(
                                    cell,
                                    Id::unique(("set_theme", &t.id)),
                                    Sense::click(),
                                );
                                if resp.hovered() {
                                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                                    ui.painter().rect_filled(
                                        cell.shrink(2.0),
                                        CornerRadius::same(theme::RADIUS),
                                        theme::BG_HIGHLIGHT,
                                    );
                                }
                                let active = t.id == view.theme_id;
                                let tex = view.badges.get(&t.id).map(|h| h.id());
                                icons::draw_badge(
                                    ui.painter(),
                                    pos2(cell.center().x, cell.top() + 25.0),
                                    16.0,
                                    tex,
                                    t.swatch,
                                    active,
                                );
                                let label = if t.title.chars().count() > 11 {
                                    let mut s: String = t.title.chars().take(10).collect();
                                    s.push('…');
                                    s
                                } else {
                                    t.title.clone()
                                };
                                ui.painter().text(
                                    pos2(cell.center().x, cell.bottom() - 12.0),
                                    Align2::CENTER_CENTER,
                                    label,
                                    if active { fonts::semibold(11.0) } else { fonts::regular(11.0) },
                                    if active { theme::TEXT_PRIMARY } else { theme::TEXT_SECONDARY },
                                );
                                if resp.clicked() {
                                    actions.push(SettingsAction::SelectTheme(t.id.clone()));
                                }
                                if t.pack.is_some() {
                                    let tid = t.id.clone();
                                    let is_stock = t.stock;
                                    resp.context_menu(|ui| {
                                        let edit_label = if is_stock {
                                            tr("Editar uma cópia")
                                        } else {
                                            tr("Editar tema")
                                        };
                                        if ui.button(edit_label).clicked() {
                                            actions.push(SettingsAction::EditTheme(tid.clone()));
                                            ui.close();
                                        }
                                        if !is_stock && ui.button(tr("Mover para o Lixo")).clicked() {
                                            actions.push(SettingsAction::DeleteTheme(tid.clone()));
                                            ui.close();
                                        }
                                    });
                                }
                            }

                            hairline(ui);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                                if theme::pill_button(
                                    ui,
                                    "Criar tema",
                                    Some(icons::Icon::Plus),
                                    theme::PillStyle::Secondary,
                                    28.0,
                                )
                                .clicked()
                                {
                                    actions.push(SettingsAction::CreateTheme);
                                }
                                if theme::pill_button(
                                    ui,
                                    "Abrir tema",
                                    Some(icons::Icon::Folder),
                                    theme::PillStyle::Secondary,
                                    28.0,
                                )
                                .clicked()
                                {
                                    actions.push(SettingsAction::OpenThemeFile);
                                }
                                if theme::pill_button(
                                    ui,
                                    "Abrir pasta",
                                    Some(icons::Icon::ExternalLink),
                                    theme::PillStyle::Ghost,
                                    28.0,
                                )
                                .clicked()
                                {
                                    actions.push(SettingsAction::OpenThemeFolder);
                                }
                            });

                            if !view.broken_themes.is_empty() {
                                ui.add_space(2.0);
                                for (id, err) in view.broken_themes {
                                    ui.label(
                                        egui::RichText::new(format!("{id}: {err}"))
                                            .font(fonts::regular(11.0))
                                            .color(theme::DANGER),
                                    );
                                }
                            }
                        });

                        section_card(ui, "DETALHES DA SALA", |ui| {
                            details(ui, view.decor, view.is_custom_theme, actions)
                        });

                        // 2. Music app
                        section_card(ui, "APP DE MÚSICA", |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                                let auto_on = view.chosen_source.is_none();
                                if theme::pill_button(
                                    ui,
                                    "Automático",
                                    None,
                                    if auto_on {
                                        theme::PillStyle::ActiveWhite
                                    } else {
                                        theme::PillStyle::Secondary
                                    },
                                    30.0,
                                )
                                .clicked()
                                {
                                    actions.push(SettingsAction::SelectSource(None));
                                }
                                for s in view.sources {
                                    let on = view.chosen_source == Some(s.id.as_str());
                                    if theme::pill_button(
                                        ui,
                                        &s.name,
                                        None,
                                        if on {
                                            theme::PillStyle::ActiveWhite
                                        } else {
                                            theme::PillStyle::Secondary
                                        },
                                        30.0,
                                    )
                                    .clicked()
                                    {
                                        actions.push(SettingsAction::SelectSource(Some(
                                            s.id.clone(),
                                        )));
                                    }
                                }
                            });
                            if view.sources.is_empty() {
                                ui.add_space(4.0);
                                ui.label(
                                    egui::RichText::new(tr("Abra seu player de música para vê-lo listado aqui."))
                                        .font(fonts::regular(11.5))
                                        .color(theme::TEXT_MUTED),
                                );
                            }
                        });

                        // 3. Room and window
                        section_card(ui, "SALA E JANELA", |ui| {
                            let mut lyrics = view.show_lyrics;
                            if toggle_row(ui, "Letra na parede", Some("Clique num verso para pular até ele"), &mut lyrics) {
                                actions.push(SettingsAction::SetLyrics(lyrics));
                            }
                            hairline(ui);
                            let mut pinned = view.pinned;
                            if toggle_row(ui, "Barra sempre visível", None, &mut pinned) {
                                actions.push(SettingsAction::SetPinned(pinned));
                            }
                            hairline(ui);
                            let mut full = view.start_fullscreen;
                            if toggle_row(ui, "Abrir em tela cheia", None, &mut full) {
                                actions.push(SettingsAction::SetStartFullscreen(full));
                            }
                            hairline(ui);
                            let mut awake = view.keep_awake;
                            if toggle_row(ui, "Manter a tela acesa", Some("Em tela cheia, tocando e na tomada"), &mut awake) {
                                actions.push(SettingsAction::SetAwake(awake));
                            }
                            hairline(ui);
                            if crate::wall::AVAILABLE {
                                let mut wall = false; // with it on, the settings don't show
                                if toggle_row(ui, "Papel de parede", Some("Atrás dos ícones da área de trabalho"), &mut wall) {
                                    actions.push(SettingsAction::EnterWall);
                                }
                                hairline(ui);
                                let mut ambient = view.wall_ambient;
                                if toggle_row(ui, "Papel de parede só com música", Some("Na pausa, volta o seu de sempre"), &mut ambient) {
                                    actions.push(SettingsAction::SetWallAmbient(ambient));
                                }
                                hairline(ui);
                            }

                            // Rest clock
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 1.0;
                                    ui.label(
                                        egui::RichText::new(tr("Relógio de descanso"))
                                            .font(fonts::semibold(13.5))
                                            .color(theme::TEXT_PRIMARY),
                                    );
                                    ui.label(
                                        egui::RichText::new(tr("Com a música parada (0 = nunca)"))
                                            .font(fonts::regular(11.5))
                                            .color(theme::TEXT_SECONDARY),
                                    );
                                });
                                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                                    if theme::pill_button(
                                        ui,
                                        "Testar",
                                        None,
                                        theme::PillStyle::Ghost,
                                        26.0,
                                    )
                                    .clicked()
                                    {
                                        actions.push(SettingsAction::PreviewRestClock);
                                    }
                                });
                            });
                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                                for &m in REST_PRESETS {
                                    let label = match m {
                                        0 => "Nunca".to_string(),
                                        60 => "1h".to_string(),
                                        n => format!("{n} min"),
                                    };
                                    let style = if view.rest_minutes == m {
                                        theme::PillStyle::ActiveWhite
                                    } else {
                                        theme::PillStyle::Secondary
                                    };
                                    if theme::pill_button(ui, &label, None, style, 28.0).clicked() {
                                        actions.push(SettingsAction::SetRestMinutes(m));
                                    }
                                }
                            });

                            hairline(ui);

                            // Monitor
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(tr("Monitor"))
                                        .font(fonts::semibold(13.5))
                                        .color(theme::TEXT_PRIMARY),
                                );
                                if view.monitors.len() > 1 {
                                    ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                                        if theme::pill_button(
                                            ui,
                                            "Próximo",
                                            Some(icons::Icon::Monitor),
                                            theme::PillStyle::Secondary,
                                            26.0,
                                        )
                                        .clicked()
                                        {
                                            actions.push(SettingsAction::NextMonitor);
                                        }
                                    });
                                }
                            });
                            ui.add_space(6.0);
                            if view.monitors.is_empty() {
                                ui.label(
                                    egui::RichText::new(tr("Monitor principal"))
                                        .font(fonts::regular(12.0))
                                        .color(theme::TEXT_SECONDARY),
                                );
                            } else {
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                                    for mon in view.monitors {
                                        let style = if mon.current {
                                            theme::PillStyle::ActiveWhite
                                        } else {
                                            theme::PillStyle::Secondary
                                        };
                                        if theme::pill_button(ui, &mon.label, None, style, 28.0)
                                            .clicked()
                                        {
                                            actions.push(SettingsAction::SelectMonitor(mon.index));
                                        }
                                    }
                                });
                            }
                        });

                        // 4. Spotify account
                        section_card(ui, "CONTA DO SPOTIFY", |ui| {
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 2.0;
                                    let (status_txt, status_col) = match view.login {
                                        Login::On => ("Conectada", theme::ACCENT),
                                        Login::Waiting => ("Aguardando navegador…", theme::ACCENT),
                                        Login::Failed(_) => ("Erro na conexão", theme::DANGER),
                                        Login::Off => ("Desconectada", theme::TEXT_SECONDARY),
                                    };
                                    ui.label(
                                        egui::RichText::new(tr(status_txt))
                                            .font(fonts::semibold(13.5))
                                            .color(status_col),
                                    );
                                    let sub = match view.login {
                                        Login::On => "Playlists, fila e busca liberadas",
                                        Login::Failed(msg) => msg.as_str(),
                                        _ => "Para ver playlists, fila e buscar músicas",
                                    };
                                    ui.label(
                                        egui::RichText::new(tr(sub))
                                            .font(fonts::regular(11.5))
                                            .color(theme::TEXT_SECONDARY),
                                    );
                                });
                                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                                    if matches!(view.login, Login::On) {
                                        if theme::pill_button(
                                            ui,
                                            "Sair",
                                            None,
                                            theme::PillStyle::Secondary,
                                            32.0,
                                        )
                                        .clicked()
                                        {
                                            actions.push(SettingsAction::DisconnectSpotify);
                                        }
                                    } else if theme::pill_button(
                                        ui,
                                        "Conectar",
                                        None,
                                        theme::PillStyle::Accent,
                                        32.0,
                                    )
                                    .clicked()
                                    {
                                        actions.push(SettingsAction::ConnectSpotify);
                                    }
                                });
                            });
                        });

                        // 5. Language
                        section_card(ui, "IDIOMA", |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                                for (id, name) in [("auto", "Automático"), ("pt", "Português"), ("en", "English")] {
                                    let style = if view.language == id {
                                        theme::PillStyle::ActiveWhite
                                    } else {
                                        theme::PillStyle::Secondary
                                    };
                                    if theme::pill_button(ui, name, None, style, 30.0).clicked() {
                                        actions.push(SettingsAction::SetLanguage(id));
                                    }
                                }
                            });
                        });

                        // 6. Geral + atalhos
                        section_card(ui, "GERAL", |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(tr("Tela de abertura"))
                                        .font(fonts::semibold(13.5))
                                        .color(theme::TEXT_PRIMARY),
                                );
                                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                                    if theme::pill_button(
                                        ui,
                                        "Ver de novo",
                                        None,
                                        theme::PillStyle::Secondary,
                                        30.0,
                                    )
                                    .clicked()
                                    {
                                        actions.push(SettingsAction::ReplayOnboarding);
                                    }
                                });
                            });
                            hairline(ui);
                            ui.label(
                                egui::RichText::new(tr(
                                    "Atalhos: Espaço (tocar), ←/→ (faixa), ↑/↓ (volume), F/F11 (tela cheia), L (letra), Q (fila), Ctrl+K (busca), Ctrl+, (ajustes).",
                                ))
                                .font(fonts::regular(11.5))
                                .color(theme::TEXT_MUTED),
                            );
                        });
                        ui.add_space(6.0);
                    });
            });
        });

    bloom.place(ctx, area.response.layer_id, rect, from);

    inset(ctx) * bloom.side
}

/// Space the panel takes on the right.
fn inset(ctx: &egui::Context) -> f32 {
    (ctx.viewport_rect().width() - 24.0).clamp(300.0, 384.0) + 24.0
}

fn section_card(ui: &mut Ui, title: &str, body: impl FnOnce(&mut Ui)) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        ui.label(
            egui::RichText::new(tr(title))
                .font(fonts::bold(11.0))
                .color(theme::TEXT_SECONDARY),
        );
        egui::Frame::NONE
            .fill(theme::BG_ELEVATED)
            .corner_radius(CornerRadius::same(theme::RADIUS))
            .stroke(Stroke::new(1.0, theme::BORDER))
            .inner_margin(egui::Margin::same(14))
            .show(ui, |ui| {
                ui.set_width((ui.available_width()).max(180.0));
                ui.spacing_mut().item_spacing.y = 8.0;
                body(ui);
            });
    });
}

/// Lamp, turntable, wood and weather: they apply to every theme, and the room changes right away.
fn details(ui: &mut Ui, now: room::Decor, is_custom: bool, actions: &mut Vec<SettingsAction>) {
    let mut d = now;
    let mut keep = false;
    for (id, title, less, more, value) in [
        ("luz", "Luz do abajur", "Mais fraca", "Mais forte", &mut d.bright),
        ("tom", "Tom do abajur", "Mais frio", "Mais quente", &mut d.warm),
    ] {
        ui.horizontal(|ui| {
            name(ui, title);
            ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                let said = match *value {
                    0 => tr("Da foto").to_string(),
                    n => format!("{} {}%", tr(if n < 0 { less } else { more }), n.abs()),
                };
                note(ui, &said);
            });
        });
        let (f, changed, released) = theme::spotify_slider(
            ui,
            Id::unique(("decor", id)),
            ui.available_width(),
            18.0,
            (*value + 100) as f32 / 200.0,
            true,
        );
        if changed {
            // the middle holds the control: that's the photo as it is
            let n = (f * 200.0).round() as i32 - 100;
            *value = if n.abs() < 7 { 0 } else { n };
        }
        keep |= released;
    }
    if !is_custom {
        hairline(ui);
        for (title, all, value) in [
            ("Toca-discos", &room::DECKS, &mut d.deck),
            ("Madeira", &room::WOODS, &mut d.wood),
        ] {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    name(ui, title);
                    note(ui, tr(all.iter().find(|f| f.id == *value).unwrap_or(&all[0]).title));
                });
                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    for f in all.iter().rev() {
                        let (r, resp) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
                        let p = ui.painter();
                        p.circle(r.center(), 10.0, icons::hex(f.swatch), Stroke::new(1.0, theme::TEXT_MUTED));
                        if f.id == *value {
                            p.circle_stroke(r.center(), 13.5, Stroke::new(2.0, theme::TEXT_PRIMARY));
                        }
                        if resp.on_hover_text(tr(f.title)).on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            *value = f.id;
                            keep = true;
                        }
                    }
                });
            });
        }
    }
    hairline(ui);
    name(ui, "Clima");
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        for (id, title) in room::AIRS {
            let style = if d.air == id {
                theme::PillStyle::ActiveWhite
            } else {
                theme::PillStyle::Secondary
            };
            if theme::pill_button(ui, title, None, style, 28.0).clicked() {
                d.air = id;
                keep = true;
            }
        }
    });
    if now != room::Decor::default() {
        hairline(ui);
        ui.horizontal(|ui| {
            note(ui, tr("Em todos os temas"));
            ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                if theme::pill_button(ui, "Voltar ao padrão", None, theme::PillStyle::Ghost, 28.0).clicked() {
                    d = room::Decor::default();
                    keep = true;
                }
            });
        });
    }
    if d != now || keep {
        actions.push(SettingsAction::SetDecor(d, keep));
    }
}

fn name(ui: &mut Ui, title: &str) {
    ui.label(egui::RichText::new(tr(title)).font(fonts::semibold(13.5)).color(theme::TEXT_PRIMARY));
}

fn note(ui: &mut Ui, text: &str) {
    ui.label(egui::RichText::new(text).font(fonts::regular(11.5)).color(theme::TEXT_SECONDARY));
}

fn toggle_row(ui: &mut Ui, title: &str, subtitle: Option<&str>, value: &mut bool) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.label(
                egui::RichText::new(tr(title))
                    .font(fonts::semibold(13.5))
                    .color(theme::TEXT_PRIMARY),
            );
            if let Some(sub) = subtitle {
                ui.label(
                    egui::RichText::new(tr(sub))
                        .font(fonts::regular(11.5))
                        .color(theme::TEXT_SECONDARY),
                );
            }
        });
        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
            if theme::spotify_toggle(ui, value).changed() {
                changed = true;
            }
        });
    });
    changed
}

fn hairline(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(r, 0.0, theme::BORDER);
}
