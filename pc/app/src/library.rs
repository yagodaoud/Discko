//! Library side panel on the right: search, Playlists / Queue / Recents tabs,
//! playlist page with a big cover + Play/Shuffle, and virtualized scrolling (`show_rows`).

use std::time::{Duration, Instant};

use base::{Art, Item, Kind, Load, Playback, Pixels};
use egui::{
    Align2, Area, Color32, CornerRadius, CursorIcon, Id, Layout, Order, Rect, ScrollArea, Sense,
    Stroke, StrokeKind, TextEdit, TextureHandle, Ui, pos2, vec2,
};
use cloud::Login;

use base::tr;
use crate::{fonts, icons, morph, theme};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LibraryTab {
    #[default]
    Playlists,
    Queue,
    Recents,
}

pub enum LibraryAction {
    Close,
    ConnectSpotify,
    CancelConnect,
    PlayTrack { uri: String, context: String },
    PlayPlaylist { uri: String, shuffle: bool },
    PlayFromQueue(usize),
    Enqueue(String),
    RetryPlaylists,
    RetryQueue,
    RetryTracks,
    RetrySearch,
}

pub struct LibraryState {
    pub open: bool,
    pub tab: LibraryTab,
    pub query: String,
    pub debounced_query: String,
    pub last_typed: Option<Instant>,
    pub focus_search: bool,
    pub detail: Option<Item>,
    pub added_feedback: Option<(String, Instant)>,
    pub bloom: morph::Bloom,
    pub last_rect: Option<Rect>,
    /// Opened from the magnifier: the panel grows out of it.
    pub by_search: bool,
    page: Page,
}

/// Transition between the list and the playlist: the cover flies from the row to the top, and back.
#[derive(Default)]
struct Page {
    uri: Option<String>,
    item: Option<Item>,
    row: Option<Rect>,
    hero: Option<Rect>,
    /// 0 = just left, 1 = landed.
    flight: Option<morph::Spring>,
    age: f32,
}

fn clicked_cover() -> Id {
    Id::unique("lib_clicked_cover")
}

impl LibraryState {
    /// Advances the transition; returns how much of the new page already shows.
    fn turn_page(&mut self, ctx: &egui::Context) -> f32 {
        let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
        let page = &mut self.page;
        page.age += dt;
        if self.detail.as_ref().map(|i| &i.uri) != page.uri.as_ref() {
            page.uri = self.detail.as_ref().map(|i| i.uri.clone());
            page.age = 0.0;
            if self.detail.is_some() {
                page.item = self.detail.clone();
                page.row = ctx.data_mut(|d| d.remove_temp::<Option<Rect>>(clicked_cover()).flatten());
                page.hero = None;
            }
            page.flight = page.row.map(|_| morph::Spring::new(0.0));
        }
        if morph::still() || self.bloom.content_alpha() <= 0.0 {
            page.age = 9.0;
            page.flight = None;
        }
        if let Some(f) = &mut page.flight {
            if !f.step(dt, 1.0) {
                page.flight = None;
            }
        }
        let shown = morph::ease_out(page.age / 0.24);
        if shown < 1.0 || page.flight.is_some() {
            ctx.request_repaint();
        }
        shown
    }

    /// The cover mid-flight, on top of the page.
    fn draw_flight(
        &self,
        ui: &Ui,
        covers: &mut theme::CoverCache,
        fetch_cover: &mut impl FnMut(&Art, u32) -> Option<Pixels>,
    ) {
        let p = &self.page;
        let (Some(f), Some(item), Some(row), Some(hero)) = (p.flight, &p.item, p.row, p.hero) else {
            return;
        };
        let t = if self.detail.is_some() { f.at } else { 1.0 - f.at };
        let rect = row.lerp_towards(&hero, t);
        let corner = 4.0 + (theme::RADIUS as f32 - 4.0) * t.clamp(0.0, 1.0);
        let tex = hero_cover(ui, item, covers, fetch_cover);
        theme::draw_cover(ui.painter(), rect, tex, matches!(item.kind, Kind::Artist), corner as u8);
    }
}

/// Big cover; until it arrives, the list thumbnail will do.
fn hero_cover<'a>(
    ui: &Ui,
    item: &Item,
    covers: &'a mut theme::CoverCache,
    fetch_cover: &mut impl FnMut(&Art, u32) -> Option<Pixels>,
) -> Option<&'a TextureHandle> {
    let size = if covers.get_or_upload(ui.ctx(), &item.art, 320, || fetch_cover(&item.art, 320)).is_some() { 320 } else { 96 };
    covers.get_or_upload(ui.ctx(), &item.art, size, || fetch_cover(&item.art, size))
}

impl Default for LibraryState {
    fn default() -> Self {
        Self {
            open: false,
            tab: LibraryTab::Playlists,
            query: String::new(),
            debounced_query: String::new(),
            last_typed: None,
            focus_search: false,
            detail: None,
            added_feedback: None,
            bloom: morph::Bloom::default(),
            last_rect: None,
            by_search: false,
            page: Page::default(),
        }
    }
}

impl LibraryState {
    /// Updates the search debounce; returns `Some(delay)` if a future repaint is needed.
    pub fn tick_debounce(&mut self) -> Option<Duration> {
        if self.query == self.debounced_query {
            self.last_typed = None;
            return None;
        }
        let trimmed = self.query.trim().to_string();
        if trimmed.is_empty() {
            self.debounced_query.clear();
            self.last_typed = None;
            return None;
        }
        let wait = Duration::from_millis(320);
        if let Some(t) = self.last_typed {
            let elapsed = t.elapsed();
            if elapsed >= wait {
                self.debounced_query = trimmed;
                self.last_typed = None;
                None
            } else {
                Some(wait - elapsed)
            }
        } else {
            self.last_typed = Some(Instant::now());
            Some(wait)
        }
    }

    pub fn back_or_close(&mut self) -> bool {
        if self.detail.is_some() {
            self.detail = None;
            return true;
        }
        if !self.query.is_empty() {
            self.query.clear();
            self.debounced_query.clear();
            return true;
        }
        if self.open {
            self.open = false;
            return true;
        }
        false
    }
}

pub struct LibraryData<'a> {
    pub now: &'a Playback,
    pub login: Login,
    pub playlists: Load<Vec<Item>>,
    pub queue: Load<Vec<Item>>,
    pub recents: Vec<Item>,
    pub detail_tracks: Option<Load<Vec<Item>>>,
    pub search_results: Option<Load<Vec<Item>>>,
}

pub fn show(
    ctx: &egui::Context,
    state: &mut LibraryState,
    data: &LibraryData<'_>,
    from: Option<Rect>,
    covers: &mut theme::CoverCache,
    mut fetch_cover: impl FnMut(&Art, u32) -> Option<Pixels>,
    actions: &mut Vec<LibraryAction>,
) -> f32 {
    state.bloom.tick(ctx, state.open);
    let turned = state.turn_page(ctx);
    if !state.open {
        state.by_search = false;
    }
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

    let area = Area::new(Id::unique("discko_library"))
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
                ui.scope(|ui| {
                    ui.multiply_opacity(turned);
                    if let Some(playlist) = state.detail.clone() {
                        show_detail(ui, state, &playlist, data, covers, &mut fetch_cover, actions);
                    } else {
                        show_root(ui, state, data, covers, &mut fetch_cover, actions);
                    }
                });
                state.draw_flight(ui, covers, &mut fetch_cover);
            });
        });

    bloom.place(ctx, area.response.layer_id, rect, from);

    inset(ctx) * bloom.side
}

/// Space the panel takes on the right.
fn inset(ctx: &egui::Context) -> f32 {
    (ctx.viewport_rect().width() - 24.0).clamp(300.0, 384.0) + 24.0
}

fn show_root(
    ui: &mut Ui,
    state: &mut LibraryState,
    data: &LibraryData<'_>,
    covers: &mut theme::CoverCache,
    fetch_cover: &mut impl FnMut(&Art, u32) -> Option<Pixels>,
    actions: &mut Vec<LibraryAction>,
) {
    // Header
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(tr("Biblioteca"))
                .font(fonts::bold(20.0))
                .color(theme::TEXT_PRIMARY),
        );
        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
            if theme::icon_button(ui, 30.0, 15.0, icons::Icon::Close, false, false, "Fechar (Esc)")
                .clicked()
            {
                actions.push(LibraryAction::Close);
            }
        });
    });

    ui.add_space(10.0);

    // Pill-shaped search box
    let search_w = ui.available_width();
    let (search_rect, _) = ui.allocate_exact_size(vec2(search_w, 38.0), Sense::hover());
    let has_text = !state.query.is_empty();
    let edit_id = Id::unique("discko_lib_search");
    let focused = ui.ctx().memory(|m| m.has_focus(edit_id));

    let bg = if focused {
        theme::BG_HIGHLIGHT
    } else {
        theme::BG_INPUT
    };
    ui.painter().rect_filled(search_rect, CornerRadius::same(19), bg);
    if focused {
        ui.painter().rect_stroke(
            search_rect,
            CornerRadius::same(19),
            Stroke::new(1.5, theme::TEXT_PRIMARY),
            StrokeKind::Inside,
        );
    }

    let lens_r = Rect::from_center_size(
        pos2(search_rect.left() + 19.0, search_rect.center().y),
        vec2(16.0, 16.0),
    );
    icons::draw(ui.painter(), lens_r, icons::Icon::Search, theme::TEXT_SECONDARY);

    let text_rect = Rect::from_min_max(
        pos2(search_rect.left() + 36.0, search_rect.top() + 7.0),
        pos2(search_rect.right() - if has_text { 34.0 } else { 14.0 }, search_rect.bottom() - 5.0),
    );
    ui.scope_builder(egui::UiBuilder::new().max_rect(text_rect), |ui| {
        let resp = ui.add(
            TextEdit::singleline(&mut state.query)
                .id(edit_id)
                .frame(egui::Frame::NONE)
                .font(fonts::regular(13.5))
                .text_color(theme::TEXT_PRIMARY)
                .hint_text(
                    egui::RichText::new(tr("Buscar músicas, artistas ou playlists"))
                        .font(fonts::regular(13.5))
                        .color(theme::TEXT_MUTED),
                )
                .desired_width(text_rect.width()),
        );
        if state.focus_search {
            resp.request_focus();
            state.focus_search = false;
        }
        if resp.changed() {
            state.last_typed = Some(Instant::now());
        }
    });

    if has_text {
        let clear_r = Rect::from_center_size(
            pos2(search_rect.right() - 18.0, search_rect.center().y),
            vec2(24.0, 24.0),
        );
        let resp = ui.interact(clear_r, Id::unique("lib_clear_search"), Sense::click());
        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        icons::draw(
            ui.painter(),
            Rect::from_center_size(clear_r.center(), vec2(13.0, 13.0)),
            icons::Icon::Close,
            if resp.hovered() { theme::TEXT_PRIMARY } else { theme::TEXT_SECONDARY },
        );
        if resp.clicked() {
            state.query.clear();
            state.debounced_query.clear();
        }
    }

    ui.add_space(10.0);

    // While searching, shows the search results
    if !state.query.trim().is_empty() {
        show_search_results(ui, state, data, covers, fetch_cover, actions);
        return;
    }

    // Pill tabs: Playlists / Queue / Recents
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        for (tab, label) in [
            (LibraryTab::Playlists, "Playlists"),
            (LibraryTab::Queue, "Fila"),
            (LibraryTab::Recents, "Recentes"),
        ] {
            let style = if state.tab == tab {
                theme::PillStyle::ActiveWhite
            } else {
                theme::PillStyle::Secondary
            };
            if theme::pill_button(ui, label, None, style, 30.0).clicked() {
                state.tab = tab;
            }
        }
    });

    ui.add_space(10.0);

    let logged_in = matches!(data.login, Login::On);
    let current_key = data.now.track.as_ref().map(|t| t.key.as_str()).unwrap_or("");

    match state.tab {
        LibraryTab::Playlists => {
            if !logged_in {
                show_login_empty(ui, &data.login, "Suas playlists aqui", "Conecte sua conta do Spotify para navegar pelas playlists, ver a fila e buscar músicas.", actions);
                return;
            }
            match &data.playlists {
                Load::Loading => draw_skeleton_rows(ui, 7),
                Load::Failed(msg) => show_error_state(ui, msg, || actions.push(LibraryAction::RetryPlaylists)),
                Load::Ready(list) if list.is_empty() => {
                    show_note_state(ui, "Nenhuma playlist encontrada na sua conta.");
                }
                Load::Ready(list) => {
                    show_virtual_list(
                        ui,
                        "lib_playlists",
                        list,
                        current_key,
                        false,
                        false,
                        state.added_feedback.as_ref(),
                        covers,
                        fetch_cover,
                        |ev| match ev {
                            RowEvent::Primary(idx) => {
                                state.detail = Some(list[idx].clone());
                            }
                            RowEvent::PlayCover(idx) => {
                                actions.push(LibraryAction::PlayPlaylist {
                                    uri: list[idx].uri.clone(),
                                    shuffle: false,
                                });
                            }
                            RowEvent::Enqueue(_) => {}
                        },
                    );
                }
            }
        }
        LibraryTab::Queue => {
            if !logged_in {
                show_login_empty(ui, &data.login, "Veja o que vem a seguir", "Conecte sua conta do Spotify para acompanhar e pular músicas direto na fila.", actions);
                return;
            }
            if let Some(track) = &data.now.track {
                ui.label(
                    egui::RichText::new(tr("TOCANDO AGORA"))
                        .font(fonts::bold(11.0))
                        .color(theme::TEXT_SECONDARY),
                );
                ui.add_space(4.0);
                let now_item = Item {
                    uri: track.key.clone(),
                    title: track.title.clone(),
                    subtitle: track.artist.clone(),
                    album: track.album.clone(),
                    art: track.art.clone(),
                    kind: Kind::Track,
                    duration_ms: track.duration_ms,
                };
                draw_item_row(
                    ui,
                    Id::unique("queue_now"),
                    &now_item,
                    true,
                    false,
                    false,
                    false,
                    covers,
                    fetch_cover,
                );
                ui.add_space(10.0);
                ui.label(
                    egui::RichText::new(tr("A SEGUIR"))
                        .font(fonts::bold(11.0))
                        .color(theme::TEXT_SECONDARY),
                );
                ui.add_space(4.0);
            }
            match &data.queue {
                Load::Loading => draw_skeleton_rows(ui, 6),
                Load::Failed(msg) => show_error_state(ui, msg, || actions.push(LibraryAction::RetryQueue)),
                Load::Ready(list) if list.is_empty() => {
                    show_note_state(ui, "A fila aparece aqui quando tiver música tocando.");
                }
                Load::Ready(list) => {
                    show_virtual_list(
                        ui,
                        "lib_queue",
                        list,
                        "",
                        false,
                        false,
                        state.added_feedback.as_ref(),
                        covers,
                        fetch_cover,
                        |ev| match ev {
                            RowEvent::Primary(idx) | RowEvent::PlayCover(idx) => {
                                actions.push(LibraryAction::PlayFromQueue(idx));
                            }
                            RowEvent::Enqueue(_) => {}
                        },
                    );
                }
            }
        }
        LibraryTab::Recents => {
            if data.recents.is_empty() {
                show_note_state(ui, "Nada por aqui ainda. O que você ouvir vai aparecer na lista e na prateleira.");
            } else {
                let added_snap = state.added_feedback.clone();
                show_virtual_list(
                    ui,
                    "lib_recents",
                    &data.recents,
                    current_key,
                    logged_in,
                    false,
                    added_snap.as_ref(),
                    covers,
                    fetch_cover,
                    |ev| match ev {
                        RowEvent::Primary(idx) | RowEvent::PlayCover(idx) => {
                            let item = &data.recents[idx];
                            actions.push(LibraryAction::PlayTrack {
                                uri: item.uri.clone(),
                                context: String::new(),
                            });
                        }
                        RowEvent::Enqueue(idx) => {
                            let uri = data.recents[idx].uri.clone();
                            state.added_feedback = Some((uri.clone(), Instant::now()));
                            actions.push(LibraryAction::Enqueue(uri));
                        }
                    },
                );
            }
        }
    }
}

fn show_search_results(
    ui: &mut Ui,
    state: &mut LibraryState,
    data: &LibraryData<'_>,
    covers: &mut theme::CoverCache,
    fetch_cover: &mut impl FnMut(&Art, u32) -> Option<Pixels>,
    actions: &mut Vec<LibraryAction>,
) {
    let logged_in = matches!(data.login, Login::On);
    let current_key = data.now.track.as_ref().map(|t| t.key.as_str()).unwrap_or("");

    if !logged_in {
        // Filters the local recents and offers to connect
        let q = state.query.trim().to_lowercase();
        let local: Vec<Item> = data
            .recents
            .iter()
            .filter(|i| i.title.to_lowercase().contains(&q) || i.subtitle.to_lowercase().contains(&q))
            .cloned()
            .collect();
        if !local.is_empty() {
            ui.label(
                egui::RichText::new(tr("NOS SEUS RECENTES"))
                    .font(fonts::bold(11.0))
                    .color(theme::TEXT_SECONDARY),
            );
            ui.add_space(4.0);
            show_virtual_list(
                ui,
                "lib_search_local",
                &local,
                current_key,
                false,
                false,
                state.added_feedback.as_ref(),
                covers,
                fetch_cover,
                |ev| match ev {
                    RowEvent::Primary(idx) | RowEvent::PlayCover(idx) => {
                        actions.push(LibraryAction::PlayTrack {
                            uri: local[idx].uri.clone(),
                            context: String::new(),
                        });
                    }
                    RowEvent::Enqueue(_) => {}
                },
            );
        } else {
            show_login_empty(
                ui,
                &data.login,
                "Buscar no Spotify",
                "Conecte sua conta do Spotify para pesquisar qualquer música, álbum ou playlist.",
                actions,
            );
        }
        return;
    }

    if state.debounced_query.is_empty() || state.debounced_query != state.query.trim() {
        draw_skeleton_rows(ui, 6);
        return;
    }

    match &data.search_results {
        None | Some(Load::Loading) => draw_skeleton_rows(ui, 6),
        Some(Load::Failed(msg)) => {
            show_error_state(ui, msg, || actions.push(LibraryAction::RetrySearch));
        }
        Some(Load::Ready(list)) if list.is_empty() => {
            show_note_state(ui, "Nada encontrado com esse nome. Confira se escreveu certo.");
        }
        Some(Load::Ready(list)) => {
            let added_snap = state.added_feedback.clone();
            show_virtual_list(
                ui,
                "lib_search_remote",
                list,
                current_key,
                true,
                false,
                added_snap.as_ref(),
                covers,
                fetch_cover,
                |ev| match ev {
                    RowEvent::Primary(idx) => {
                        let item = &list[idx];
                        if matches!(item.kind, Kind::Playlist | Kind::Album) {
                            state.detail = Some(item.clone());
                        } else {
                            actions.push(LibraryAction::PlayTrack {
                                uri: item.uri.clone(),
                                context: String::new(),
                            });
                        }
                    }
                    RowEvent::PlayCover(idx) => {
                        let item = &list[idx];
                        actions.push(LibraryAction::PlayTrack {
                            uri: item.uri.clone(),
                            context: String::new(),
                        });
                    }
                    RowEvent::Enqueue(idx) => {
                        let uri = list[idx].uri.clone();
                        state.added_feedback = Some((uri.clone(), Instant::now()));
                        actions.push(LibraryAction::Enqueue(uri));
                    }
                },
            );
        }
    }
}

fn show_detail(
    ui: &mut Ui,
    state: &mut LibraryState,
    playlist: &Item,
    data: &LibraryData<'_>,
    covers: &mut theme::CoverCache,
    fetch_cover: &mut impl FnMut(&Art, u32) -> Option<Pixels>,
    actions: &mut Vec<LibraryAction>,
) {
    // Top: Back + title of the origin + Close
    ui.horizontal(|ui| {
        if theme::icon_button(ui, 30.0, 15.0, icons::Icon::Back, false, false, "Voltar (Esc)")
            .clicked()
        {
            state.detail = None;
        }
        let parent = match state.tab {
            LibraryTab::Playlists => "Playlists",
            LibraryTab::Queue => "Fila",
            LibraryTab::Recents => "Recentes",
        };
        ui.label(
            egui::RichText::new(tr(parent))
                .font(fonts::semibold(13.5))
                .color(theme::TEXT_SECONDARY),
        );
        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
            if theme::icon_button(ui, 30.0, 15.0, icons::Icon::Close, false, false, "Fechar")
                .clicked()
            {
                actions.push(LibraryAction::Close);
            }
        });
    });

    ui.add_space(6.0);

    // Playlist hero: big cover, title, subtitle and Play + Shuffle buttons
    let cover_s = if ui.available_height() < 520.0 { 112.0 } else { 152.0 };
    let w = ui.available_width();
    let (hero_cover_rect, _) = ui.allocate_exact_size(vec2(w, cover_s), Sense::hover());
    let art_rect = Rect::from_center_size(hero_cover_rect.center(), vec2(cover_s, cover_s));
    state.page.hero = Some(art_rect);
    if state.page.flight.is_none() {
        let tex = hero_cover(ui, playlist, covers, fetch_cover);
        ui.painter()
            .add(theme::bar_shadow().as_shape(art_rect, CornerRadius::same(theme::RADIUS)));
        theme::draw_cover(
            ui.painter(),
            art_rect,
            tex,
            matches!(playlist.kind, Kind::Artist),
            theme::RADIUS,
        );
    }

    ui.add_space(10.0);
    ui.vertical_centered(|ui| {
        ui.label(
            egui::RichText::new(&playlist.title)
                .font(fonts::bold(18.0))
                .color(theme::TEXT_PRIMARY),
        );
        if !playlist.subtitle.is_empty() {
            ui.label(
                egui::RichText::new(&playlist.subtitle)
                    .font(fonts::regular(12.5))
                    .color(theme::TEXT_SECONDARY),
            );
        }
    });

    ui.add_space(12.0);
    ui.vertical_centered(|ui| {
        ui.horizontal(|ui| {
            let btns_w = 104.0 + 10.0 + 124.0;
            let pad = ((ui.available_width() - btns_w) * 0.5).max(0.0);
            ui.add_space(pad);
            ui.spacing_mut().item_spacing.x = 10.0;
            if theme::pill_button(
                ui,
                "Tocar",
                Some(icons::Icon::Play),
                theme::PillStyle::Accent,
                36.0,
            )
            .clicked()
            {
                actions.push(LibraryAction::PlayPlaylist {
                    uri: playlist.uri.clone(),
                    shuffle: false,
                });
            }
            if theme::pill_button(
                ui,
                "Aleatório",
                Some(icons::Icon::Shuffle),
                theme::PillStyle::Secondary,
                36.0,
            )
            .clicked()
            {
                actions.push(LibraryAction::PlayPlaylist {
                    uri: playlist.uri.clone(),
                    shuffle: true,
                });
            }
        });
    });

    ui.add_space(12.0);
    let (sep_rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(sep_rect, 0.0, theme::BORDER);
    ui.add_space(6.0);

    let current_key = data.now.track.as_ref().map(|t| t.key.as_str()).unwrap_or("");
    let logged_in = matches!(data.login, Login::On);

    match &data.detail_tracks {
        None | Some(Load::Loading) => draw_skeleton_rows(ui, 6),
        Some(Load::Failed(msg)) => {
            show_error_state(ui, msg, || actions.push(LibraryAction::RetryTracks));
        }
        Some(Load::Ready(tracks)) if tracks.is_empty() => {
            show_note_state(ui, "Nenhuma música nesta lista.");
        }
        Some(Load::Ready(tracks)) => {
            let ctx_uri = playlist.uri.clone();
            let added_snap = state.added_feedback.clone();
            show_virtual_list(
                ui,
                ("lib_detail", &playlist.uri),
                tracks,
                current_key,
                logged_in,
                true,
                added_snap.as_ref(),
                covers,
                fetch_cover,
                |ev| match ev {
                    RowEvent::Primary(idx) | RowEvent::PlayCover(idx) => {
                        actions.push(LibraryAction::PlayTrack {
                            uri: tracks[idx].uri.clone(),
                            context: ctx_uri.clone(),
                        });
                    }
                    RowEvent::Enqueue(idx) => {
                        let uri = tracks[idx].uri.clone();
                        state.added_feedback = Some((uri.clone(), Instant::now()));
                        actions.push(LibraryAction::Enqueue(uri));
                    }
                },
            );
        }
    }
}

enum RowEvent {
    Primary(usize),
    PlayCover(usize),
    Enqueue(usize),
}

#[allow(clippy::too_many_arguments)]
fn show_virtual_list(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    items: &[Item],
    current_key: &str,
    can_enqueue: bool,
    show_duration: bool,
    added_feedback: Option<&(String, Instant)>,
    covers: &mut theme::CoverCache,
    fetch_cover: &mut impl FnMut(&Art, u32) -> Option<Pixels>,
    mut on_event: impl FnMut(RowEvent),
) {
    let row_h = 56.0;
    let since = morph::seen_for(ui.ctx(), Id::unique(("list", &id_salt)));
    ScrollArea::vertical()
        .id_salt(id_salt)
        .auto_shrink([false, false])
        .show_rows(ui, row_h, items.len(), |ui, range| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let first = range.start;
            for idx in range {
                let item = &items[idx];
                let playing = !current_key.is_empty() && item.uri == current_key;
                let allow_add = can_enqueue && matches!(item.kind, Kind::Track);
                let recently_added = added_feedback
                    .map(|(u, t)| u == &item.uri && t.elapsed() < Duration::from_secs(2))
                    .unwrap_or(false);

                let hit = morph::cascade(ui, since, idx - first, |ui| draw_item_row(
                    ui,
                    Id::unique(("row", idx, &item.uri)),
                    item,
                    playing,
                    allow_add,
                    recently_added,
                    show_duration || item.duration_ms > 0,
                    covers,
                    fetch_cover,
                ));
                match hit {
                    RowHit::None => {}
                    RowHit::Row => on_event(RowEvent::Primary(idx)),
                    RowHit::Cover => on_event(RowEvent::PlayCover(idx)),
                    RowHit::Enqueue => on_event(RowEvent::Enqueue(idx)),
                }
            }
        });
}

enum RowHit {
    None,
    Row,
    Cover,
    Enqueue,
}

#[allow(clippy::too_many_arguments)]
fn draw_item_row(
    ui: &mut Ui,
    id: Id,
    item: &Item,
    playing: bool,
    can_enqueue: bool,
    recently_added: bool,
    show_duration: bool,
    covers: &mut theme::CoverCache,
    fetch_cover: &mut impl FnMut(&Art, u32) -> Option<Pixels>,
) -> RowHit {
    let w = ui.available_width();
    let row_h = 54.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, row_h), Sense::click());
    let hovered = resp.hovered();
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let painter = ui.painter();
    if hovered {
        painter.rect_filled(rect, CornerRadius::same(6), theme::BG_HIGHLIGHT);
    } else if playing {
        painter.rect_filled(rect, CornerRadius::same(6), theme::BG_ELEVATED);
    }

    let cover_s = 42.0;
    let cover_rect = Rect::from_min_size(
        pos2(rect.left() + 6.0, rect.center().y - cover_s * 0.5),
        vec2(cover_s, cover_s),
    );
    let tex = covers.get_or_upload(ui.ctx(), &item.art, 96, || fetch_cover(&item.art, 96));
    let round = matches!(item.kind, Kind::Artist);
    theme::draw_cover(painter, cover_rect, tex, round, 4);

    // On hover: play on the cover; playing without hover: green equalizer
    if hovered {
        let cr = if round { CornerRadius::same(21) } else { CornerRadius::same(4) };
        painter.rect_filled(cover_rect, cr, Color32::from_black_alpha(155));
        let ic_r = Rect::from_center_size(
            pos2(cover_rect.center().x + 1.0, cover_rect.center().y),
            vec2(18.0, 18.0),
        );
        icons::draw(painter, ic_r, icons::Icon::Play, theme::TEXT_PRIMARY);
    } else if playing {
        let cr = if round { CornerRadius::same(21) } else { CornerRadius::same(4) };
        painter.rect_filled(cover_rect, cr, Color32::from_black_alpha(150));
        let ic_r = Rect::from_center_size(cover_rect.center(), vec2(18.0, 18.0));
        icons::draw(painter, ic_r, icons::Icon::Equalizer, theme::ACCENT);
    }

    // Action on the right (duration or the queue + button on hover, or an arrow for a playlist)
    let right_reserve = if matches!(item.kind, Kind::Playlist) {
        28.0
    } else if show_duration || can_enqueue {
        48.0
    } else {
        10.0
    };

    let text_left = cover_rect.right() + 11.0;
    let text_right = (rect.right() - right_reserve).max(text_left + 40.0);

    let title_color = if playing {
        theme::ACCENT
    } else {
        theme::TEXT_PRIMARY
    };

    if item.subtitle.is_empty() {
        let title_r = Rect::from_min_max(
            pos2(text_left, rect.top() + 8.0),
            pos2(text_right, rect.bottom() - 8.0),
        );
        theme::draw_truncated_text(painter, title_r, &item.title, fonts::semibold(13.5), title_color);
    } else {
        let title_r = Rect::from_min_max(
            pos2(text_left, rect.top() + 7.0),
            pos2(text_right, rect.center().y + 1.0),
        );
        let sub_r = Rect::from_min_max(
            pos2(text_left, rect.center().y + 1.0),
            pos2(text_right, rect.bottom() - 7.0),
        );
        theme::draw_truncated_text(painter, title_r, &item.title, fonts::semibold(13.5), title_color);
        theme::draw_truncated_text(
            painter,
            sub_r,
            &item.subtitle,
            fonts::regular(12.0),
            theme::TEXT_SECONDARY,
        );
    }

    let mut hit = RowHit::None;

    if can_enqueue && (hovered || recently_added) {
        let add_r = Rect::from_center_size(
            pos2(rect.right() - 22.0, rect.center().y),
            vec2(28.0, 28.0),
        );
        let add_resp = ui.interact(add_r, id.with("add"), Sense::click());
        if add_resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            ui.painter()
                .circle_filled(add_r.center(), 14.0, Color32::from_white_alpha(24));
            theme::draw_tooltip(
                ui.ctx(),
                add_r,
                if recently_added { "Adicionada à fila" } else { "Colocar na fila" },
            );
        }
        icons::draw(
            ui.painter(),
            Rect::from_center_size(add_r.center(), vec2(15.0, 15.0)),
            if recently_added { icons::Icon::Check } else { icons::Icon::Plus },
            if recently_added {
                theme::ACCENT
            } else if add_resp.hovered() {
                theme::TEXT_PRIMARY
            } else {
                theme::TEXT_SECONDARY
            },
        );
        if add_resp.clicked() {
            return RowHit::Enqueue;
        }
    } else if matches!(item.kind, Kind::Playlist) {
        let chev = Rect::from_center_size(pos2(rect.right() - 16.0, rect.center().y), vec2(14.0, 14.0));
        icons::draw(
            painter,
            chev,
            icons::Icon::ChevronRight,
            if hovered { theme::TEXT_PRIMARY } else { theme::TEXT_MUTED },
        );
    } else if show_duration && item.duration_ms > 0 {
        painter.text(
            pos2(rect.right() - 10.0, rect.center().y),
            Align2::RIGHT_CENTER,
            theme::format_ms(item.duration_ms),
            fonts::mono(11.5),
            theme::TEXT_SECONDARY,
        );
    }

    if resp.clicked() {
        let on_cover = resp
            .interact_pointer_pos()
            .map(|p| cover_rect.expand(4.0).contains(p))
            .unwrap_or(false);
        ui.ctx().data_mut(|d| d.insert_temp(clicked_cover(), Some(cover_rect)));
        hit = if on_cover { RowHit::Cover } else { RowHit::Row };
    }
    hit
}

fn show_login_empty(
    ui: &mut Ui,
    login: &Login,
    title: &str,
    body: &str,
    actions: &mut Vec<LibraryAction>,
) {
    ui.add_space(28.0);
    let card_w = ui.available_width();
    egui::Frame::NONE
        .fill(theme::BG_ELEVATED)
        .corner_radius(CornerRadius::same(theme::RADIUS))
        .stroke(Stroke::new(1.0, theme::BORDER))
        .inner_margin(egui::Margin::same(22))
        .show(ui, |ui| {
            ui.set_width((card_w - 44.0).max(160.0));
            ui.vertical_centered(|ui| {
                let (badge_r, _) = ui.allocate_exact_size(vec2(52.0, 52.0), Sense::hover());
                ui.painter()
                    .circle_filled(badge_r.center(), 26.0, theme::BG_HIGHLIGHT);
                icons::draw(
                    ui.painter(),
                    Rect::from_center_size(badge_r.center(), vec2(26.0, 26.0)),
                    icons::Icon::Disc,
                    theme::ACCENT,
                );
                ui.add_space(12.0);
                ui.label(
                    egui::RichText::new(tr(title))
                        .font(fonts::bold(16.0))
                        .color(theme::TEXT_PRIMARY),
                );
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(tr(body))
                        .font(fonts::regular(13.0))
                        .color(theme::TEXT_SECONDARY),
                );
                ui.add_space(16.0);

                match login {
                    Login::Waiting => {
                        ui.label(
                            egui::RichText::new(tr("Aguardando autorização no navegador…"))
                                .font(fonts::semibold(12.5))
                                .color(theme::ACCENT),
                        );
                        ui.add_space(10.0);
                        if theme::pill_button(ui, "Cancelar", None, theme::PillStyle::Secondary, 34.0)
                            .clicked()
                        {
                            actions.push(LibraryAction::CancelConnect);
                        }
                    }
                    Login::Failed(msg) => {
                        ui.label(
                            egui::RichText::new(tr(msg))
                                .font(fonts::regular(12.5))
                                .color(theme::DANGER),
                        );
                        ui.add_space(10.0);
                        if theme::pill_button(ui, "Tentar de novo", None, theme::PillStyle::Accent, 36.0)
                            .clicked()
                        {
                            actions.push(LibraryAction::ConnectSpotify);
                        }
                    }
                    _ => {
                        if theme::pill_button(ui, "Conectar", None, theme::PillStyle::Accent, 36.0)
                            .clicked()
                        {
                            actions.push(LibraryAction::ConnectSpotify);
                        }
                    }
                }
            });
        });
}

fn show_error_state(ui: &mut Ui, message: &str, on_retry: impl FnOnce()) {
    ui.add_space(28.0);
    egui::Frame::NONE
        .fill(theme::BG_ELEVATED)
        .corner_radius(CornerRadius::same(theme::RADIUS))
        .stroke(Stroke::new(1.0, theme::BORDER))
        .inner_margin(egui::Margin::same(20))
        .show(ui, |ui| {
            ui.set_width((ui.available_width()).max(160.0));
            ui.vertical_centered(|ui| {
                ui.label(
                    egui::RichText::new(tr(message))
                        .font(fonts::regular(13.5))
                        .color(theme::TEXT_SECONDARY),
                );
                ui.add_space(14.0);
                if theme::pill_button(ui, "Tentar de novo", None, theme::PillStyle::Accent, 34.0)
                    .clicked()
                {
                    on_retry();
                }
            });
        });
}

fn show_note_state(ui: &mut Ui, message: &str) {
    ui.add_space(40.0);
    ui.vertical_centered(|ui| {
        ui.label(
            egui::RichText::new(tr(message))
                .font(fonts::regular(13.5))
                .color(theme::TEXT_SECONDARY),
        );
    });
}

fn draw_skeleton_rows(ui: &mut Ui, count: usize) {
    let w = ui.available_width();
    let widths = [0.68, 0.52, 0.74, 0.48, 0.62, 0.58, 0.66];
    for i in 0..count {
        let (rect, _) = ui.allocate_exact_size(vec2(w, 54.0), Sense::hover());
        let p = ui.painter();
        let art = Rect::from_min_size(pos2(rect.left() + 6.0, rect.top() + 6.0), vec2(42.0, 42.0));
        p.rect_filled(art, CornerRadius::same(4), theme::BG_ELEVATED);
        let tw = (w - 86.0) * widths[i % widths.len()];
        p.rect_filled(
            Rect::from_min_size(pos2(art.right() + 12.0, rect.top() + 13.0), vec2(tw, 11.0)),
            CornerRadius::same(4),
            theme::BG_HIGHLIGHT,
        );
        p.rect_filled(
            Rect::from_min_size(pos2(art.right() + 12.0, rect.top() + 31.0), vec2(tw * 0.58, 9.0)),
            CornerRadius::same(4),
            theme::BG_ELEVATED,
        );
    }
}
