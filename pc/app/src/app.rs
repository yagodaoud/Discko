//! Core of the Discko app: brings together room, sound, cloud, bar, library, settings,
//! welcome screen, rest clock, shortcuts, window persistence and the `--photo` mode.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{
    Arc, Mutex, mpsc,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};

use base::{Art, Command, Item, Load, Playback, Pixels, Repeat, Track, Verse, tr, tr1};
use egui::{
    Align2, Area, Color32, ColorImage, CornerRadius, Event, Id, Key, Order, Pos2, Rect, Sense,
    Stroke, TextureHandle, TextureOptions, Vec2, ViewportCommand, pos2, vec2,
};
use cloud::{Cloud, Login, Update};
use room::{Act, Catalog, Room, View, pack::Pack};
use sound::{Players, Source};

use crate::{
    bar::{self, BarAction, BarContext, BarState},
    clock::{self, LocalTime},
    editor::{Editor, EditorOutcome},
    fake::FakeData,
    fonts,
    library::{self, LibraryAction, LibraryData, LibraryState, LibraryTab},
    onboarding::{self, OnboardingAction, OnboardingState, Step},
    platform::{self, DialogKind},
    wall::{self, Cmd, Wall},
    settings::{self, MonitorEntry, SettingsAction, SettingsState, SettingsView},
    theme::{self, CoverCache},
};

const BAR_HIDE_SECS: f32 = 2.5;
/// How long to wait for Explorer to show up, if the app opened along with Windows already as wallpaper.
const WALL_PATIENCE: Duration = Duration::from_secs(15);

pub struct StartupConfig {
    pub photo_dir: Option<PathBuf>,
    pub fake_env: bool,
    pub activate_flag: Arc<AtomicBool>,
    pub pending_open: Arc<Mutex<Option<PathBuf>>>,
    pub egui_ctx_slot: Arc<Mutex<Option<egui::Context>>>,
    pub players: Players,
    pub cloud: Cloud,
}

struct PendingInstall {
    path: PathBuf,
    pack: Pack,
    is_folder: bool,
    overwrite: bool,
}

#[derive(Clone, Copy)]
enum PhotoScene {
    RoomBar,
    ThemePopover,
    LibraryPlaylists,
    LibraryDetail,
    LibraryQueue,
    LibraryDisconnected,
    LibraryFailed,
    Settings,
    /// The room with a theme.
    Room(&'static str),
    OnboardingWelcome,
    OnboardingSource,
    OnboardingSpotify,
    RestClock,
    Update,
    /// The theme editor: the scene it starts from (empty: no photo yet) and the step.
    Editor(&'static str, usize),
}

struct PhotoShot {
    file: String,
    width: u32,
    height: u32,
    scene: PhotoScene,
}

enum PhotoPhase {
    Warmup(Instant),
    Resize(u8),
    Prepare(u8),
    WaitCapture(Arc<Mutex<Option<Arc<ColorImage>>>>),
}

struct PhotoRunner {
    dir: PathBuf,
    shots: Vec<PhotoShot>,
    index: usize,
    phase: PhotoPhase,
    last_size: (u32, u32),
}

impl PhotoRunner {
    fn new(dir: PathBuf) -> Self {
        let mut shots = Vec::new();

        // 1440x900: full set of screens
        let full_scenes = [
            ("01_sala_barra", PhotoScene::RoomBar),
            ("02_temas", PhotoScene::ThemePopover),
            ("03_biblioteca_playlists", PhotoScene::LibraryPlaylists),
            ("04_biblioteca_playlist_detalhe", PhotoScene::LibraryDetail),
            ("05_biblioteca_fila", PhotoScene::LibraryQueue),
            ("06_biblioteca_desconectada", PhotoScene::LibraryDisconnected),
            ("07_biblioteca_erro", PhotoScene::LibraryFailed),
            ("08_ajustes", PhotoScene::Settings),
            ("09_abertura_boasvindas", PhotoScene::OnboardingWelcome),
            ("10_abertura_apps", PhotoScene::OnboardingSource),
            ("11_abertura_spotify", PhotoScene::OnboardingSpotify),
            ("12_relogio", PhotoScene::RestClock),
            ("13_atualizacao", PhotoScene::Update),
            ("17_editor_vazio", PhotoScene::Editor("", 0)),
            ("18_editor_foto", PhotoScene::Editor("noite", 0)),
            ("19_editor_pecas", PhotoScene::Editor("noite", 1)),
            ("20_editor_salvar", PhotoScene::Editor("noite", 2)),
        ];
        for (name, scene) in full_scenes {
            shots.push(PhotoShot {
                file: format!("1440x900_{name}.png"),
                width: 1440,
                height: 900,
                scene,
            });
        }

        // 1024x640 and 1080x1920: key responsive screens
        let responsive_scenes = [
            ("sala_barra", PhotoScene::RoomBar),
            ("biblioteca_playlists", PhotoScene::LibraryPlaylists),
            ("biblioteca_detalhe", PhotoScene::LibraryDetail),
            ("ajustes", PhotoScene::Settings),
            ("abertura_spotify", PhotoScene::OnboardingSpotify),
            ("relogio", PhotoScene::RestClock),
            ("editor_pecas", PhotoScene::Editor("noite", 1)),
        ];
        for (w, h) in [(1024u32, 640u32), (1080u32, 1920u32)] {
            for (name, scene) in responsive_scenes {
                shots.push(PhotoShot {
                    file: format!("{w}x{h}_{name}.png"),
                    width: w,
                    height: h,
                    scene,
                });
            }
        }

        // Last, because they change the room's photo
        for (file, theme) in [("14_dourada", "dourada"), ("15_neve", "neve"), ("16_cidade", "cidade")] {
            shots.push(PhotoShot {
                file: format!("1440x900_{file}.png"),
                width: 1440,
                height: 900,
                scene: PhotoScene::Room(theme),
            });
        }

        Self {
            dir,
            shots,
            index: 0,
            phase: PhotoPhase::Warmup(Instant::now()),
            last_size: (0, 0),
        }
    }
}

pub struct DisckoApp {
    room: Room,
    players: Players,
    cloud: Cloud,
    fake: Option<FakeData>,
    fake_env: bool,
    winit_window: Option<Arc<winit::window::Window>>,
    activate_flag: Arc<AtomicBool>,
    pending_open: Arc<Mutex<Option<PathBuf>>>,

    // Custom themes & editor
    catalog: Catalog,
    badge_tex: HashMap<String, (String, TextureHandle)>,
    editor: Option<Editor>,
    pending_install: Option<PendingInstall>,
    pending_delete: Option<(String, String)>,
    open_dialog_rx: Option<mpsc::Receiver<Option<PathBuf>>>,
    last_catalog_poll: Instant,

    // Preferences
    theme_id: String,
    decor: room::Decor,
    chosen_source: Option<String>,
    show_lyrics: bool,
    pinned: bool,
    start_fullscreen: bool,
    keep_awake: bool,
    awake: crate::awake::Awake,
    rest_minutes: u32,
    fullscreen: bool,
    full: crate::fullscreen::Full,
    /// Wallpaper, and how the window was before it.
    wall: Wall,
    full_before_wall: bool,
    max_before_wall: bool,
    /// Opened already as wallpaper: frames drawn and since when it has been trying.
    wall_soon: Option<(u8, Instant)>,
    saved_monitor: Option<usize>,

    // Interface state
    bar: BarState,
    library: LibraryState,
    settings: SettingsState,
    onboarding: OnboardingState,
    covers: CoverCache,
    app_icon_tex: Option<TextureHandle>,

    // Visibility of the bar, rest and volume
    bar_alpha: f32,
    last_pointer_activity: Instant,
    last_pointer_pos: Option<Pos2>,
    last_non_zero_volume: u8,
    paused_since: Option<Instant>,
    rest_alpha: f32,
    rest_forced: bool,
    last_track_key: String,
    last_playing: bool,

    // Short notice (`cloud::Cloud::notice`)
    toast: Option<(String, Instant)>,

    // New version button
    update_rect: Option<Rect>,
    photo_update: bool,

    // Window persistence (avoids writing at every pixel)
    last_saved_geom: Option<(i32, i32, u32, u32, bool)>,
    pending_geom_save: Option<Instant>,
    applied_initial_monitor: bool,

    // Automated capture (`--photo`)
    photo: Option<PhotoRunner>,
}

impl DisckoApp {
    pub fn new(cc: &eframe::CreationContext<'_>, cfg: StartupConfig) -> Self {
        fonts::install(&cc.egui_ctx);
        theme::configure_style(&cc.egui_ctx);

        if let Ok(mut slot) = cfg.egui_ctx_slot.lock() {
            *slot = Some(cc.egui_ctx.clone());
        }

        let app_icon_tex = load_embedded_icon_texture(&cc.egui_ctx);
        let winit_window = cc.winit_window().cloned();

        let catalog = Catalog::new(room::themes_dir(&platform::config_dir()));
        let theme_id = cfg
            .cloud
            .pref("tema")
            .filter(|t| room::THEMES.iter().any(|x| x.id == t) || catalog.find(t).is_some())
            .unwrap_or_else(|| "auto".into());
        let mut decor = room::Decor::default();
        for key in room::Decor::KEYS {
            if let Some(v) = cfg.cloud.pref(key) {
                decor.set(key, &v);
            }
        }
        let chosen_source = cfg
            .cloud
            .pref("fonte")
            .filter(|s| !s.is_empty() && s != "auto");
        if let Some(ref src) = chosen_source {
            cfg.players.choose(Some(src.clone()));
        }
        let show_lyrics = cfg.cloud.pref("letra").as_deref() == Some("1");
        let pinned = cfg.cloud.pref("barra_fixa").as_deref() == Some("1");
        let start_fullscreen = cfg.cloud.pref("abrir_tela_cheia").as_deref() == Some("1");
        let keep_awake = cfg.cloud.pref("tela_acesa").as_deref() != Some("0");
        let rest_minutes = cfg
            .cloud
            .pref("descanso_min")
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(10);
        let saved_monitor = cfg
            .cloud
            .pref("win_mon")
            .and_then(|s| s.parse::<usize>().ok());
        let saw_onboarding = cfg.cloud.pref("abertura_vista").as_deref() == Some("1");

        let is_photo = cfg.photo_dir.is_some();
        let photo = cfg.photo_dir.map(PhotoRunner::new);
        let fake = if is_photo || (cfg.fake_env && cfg!(debug_assertions)) {
            Some(FakeData::new())
        } else {
            None
        };

        if !is_photo && !cfg.fake_env {
            cfg.cloud.watch_updates();
        }

        let mut onboarding = OnboardingState::default();
        onboarding.selected_source = chosen_source.clone();
        if !is_photo && !saw_onboarding && !cfg.fake_env {
            onboarding.active = true;
            onboarding.step = Step::Welcome;
        }

        let initial_full = !is_photo
            && (start_fullscreen || cfg.cloud.pref("win_full").as_deref() == Some("1"));

        let wall_soon = (wall::AVAILABLE && !is_photo && !onboarding.active && cfg.cloud.pref("parede").as_deref() == Some("1"))
            .then(|| (0, Instant::now()));
        if let (Some(_), Some(win)) = (wall_soon, &winit_window) {
            wall::cloak(win, true); // doesn't flash as a window before going behind the icons
        }

        Self {
            room: Room::default(),
            players: cfg.players,
            cloud: cfg.cloud,
            fake,
            fake_env: cfg.fake_env,
            winit_window,
            activate_flag: cfg.activate_flag,
            pending_open: cfg.pending_open,

            catalog,
            badge_tex: HashMap::new(),
            editor: None,
            pending_install: None,
            pending_delete: None,
            open_dialog_rx: None,
            last_catalog_poll: Instant::now(),

            theme_id,
            decor,
            chosen_source,
            show_lyrics,
            pinned,
            start_fullscreen,
            keep_awake,
            awake: Default::default(),
            rest_minutes,
            fullscreen: initial_full && wall_soon.is_none(),
            wall: Wall::default(),
            full_before_wall: initial_full,
            max_before_wall: false,
            wall_soon,
            full: Default::default(),
            saved_monitor,

            bar: BarState::default(),
            library: LibraryState::default(),
            settings: SettingsState::default(),
            onboarding,
            covers: CoverCache::default(),
            app_icon_tex,

            bar_alpha: if pinned || is_photo { 1.0 } else { 0.0 },
            last_pointer_activity: Instant::now(),
            last_pointer_pos: None,
            last_non_zero_volume: 65,
            paused_since: None,
            rest_alpha: 0.0,
            rest_forced: false,
            last_track_key: String::new(),
            last_playing: false,
            toast: None,
            update_rect: None,
            photo_update: false,

            last_saved_geom: None,
            pending_geom_save: None,
            applied_initial_monitor: false,

            photo,
        }
    }

    fn open_theme_path(&mut self, path: PathBuf) {
        if self.editor.is_some() {
            return;
        }
        let is_folder = std::fs::symlink_metadata(&path)
            .map(|m| m.is_dir())
            .unwrap_or(false);
        match Pack::open(&path) {
            Ok(pack) => {
                let overwrite = self.catalog.list.iter().any(|p| p.id == pack.id);
                self.pending_install = Some(PendingInstall {
                    path,
                    pack,
                    is_folder,
                    overwrite,
                });
            }
            Err(e) => {
                self.toast = Some((e, Instant::now() + Duration::from_secs(2)));
            }
        }
    }

    fn ensure_badges(&mut self, ctx: &egui::Context, themes: &[room::ThemeItem]) -> HashMap<String, TextureHandle> {
        let mut out = HashMap::new();
        for t in themes {
            let Some(pack) = &t.pack else { continue };
            let mark = pack.mark.clone();
            let valid = self
                .badge_tex
                .get(&t.id)
                .is_some_and(|(m, _)| *m == mark);
            if !valid {
                if let Some(ci) = self.catalog.badge(pack).cloned() {
                    let h = ctx.load_texture(format!("theme_badge_{}_{}", t.id, mark), ci, TextureOptions::LINEAR);
                    self.badge_tex.insert(t.id.clone(), (mark, h));
                }
            }
            if let Some((_, h)) = self.badge_tex.get(&t.id) {
                out.insert(t.id.clone(), h.clone());
            }
        }
        out
    }

    fn use_local_fake(&self) -> bool {
        if self.photo.is_some() {
            return true;
        }
        if self.fake.is_some() && self.fake_env {
            let real_now = self.players.now();
            return real_now.track.is_none() && self.players.sources().is_empty();
        }
        false
    }

    fn current_playback(&self) -> Playback {
        if self.use_local_fake() {
            if let Some(f) = &self.fake {
                return f.playback.clone();
            }
        }
        let mut p = self.players.now();
        // While the queue skips to the target track, already show that one at 0:00 and hide the ones in between.
        if let Some(dest) = self.cloud.jumping() {
            p.track = Some(Track {
                key: dest.uri,
                title: dest.title,
                artist: dest.subtitle,
                album: dest.album,
                art: dest.art,
                duration_ms: dest.duration_ms,
            });
            p.position_ms = 0;
            p.at = Instant::now();
            p.playing = true;
            p.can_seek = false;
        }
        p
    }

    fn current_sources(&self) -> Vec<Source> {
        if self.use_local_fake() {
            if let Some(f) = &self.fake {
                return f.sources.clone();
            }
        }
        self.players.sources()
    }

    fn current_login(&self) -> Login {
        if self.use_local_fake() {
            if let Some(f) = &self.fake {
                return f.login_state();
            }
        }
        self.cloud.login()
    }

    fn send_player(&mut self, cmd: Command) {
        if matches!(cmd, Command::PlayPause | Command::Next | Command::Previous) {
            self.cloud.cancel_jump();
        }
        if self.use_local_fake() {
            if let Some(f) = &mut self.fake {
                f.send(cmd);
                return;
            }
        }
        self.players.send(cmd);
    }

    fn choose_source(&mut self, id: Option<String>) {
        self.chosen_source = id.clone();
        self.cloud
            .set_pref("fonte", id.as_deref().unwrap_or("auto"));
        if self.use_local_fake() {
            if let Some(f) = &mut self.fake {
                f.chosen_source = id;
                return;
            }
        }
        self.players.choose(id);
    }

    fn fetch_cover(&self, art: &Art, max: u32) -> Option<Pixels> {
        if self.use_local_fake() {
            if let Some(f) = &self.fake {
                return f.cover(art);
            }
        }
        self.cloud.cover(art, max)
    }

    /// The cover of what's playing. The browser's, when missing or small, gives way to one looked up by name.
    fn playing_cover(&self, t: &Track, web: bool) -> Option<Pixels> {
        let own = self.fetch_cover(&t.art, 600);
        let good = own.as_ref().is_some_and(|p| p.width().min(p.height()) >= 300);
        if !web || good || self.use_local_fake() || (own.is_none() && t.art != Art::None) {
            return own;
        }
        self.cloud.web_cover(t, 600).or(own)
    }

    fn current_recents(&self) -> Vec<Item> {
        if self.use_local_fake() {
            if let Some(f) = &self.fake {
                return f.recents.clone();
            }
        }
        self.cloud.recents()
    }

    fn current_lyrics(&self, now: &Playback) -> Vec<Verse> {
        if !self.show_lyrics {
            return Vec::new();
        }
        if self.use_local_fake() {
            if let Some(f) = &self.fake {
                return f.lyrics.clone();
            }
        }
        let Some(track) = &now.track else {
            return Vec::new();
        };
        match self.cloud.lyrics(track) {
            Load::Ready(v) => v,
            _ => Vec::new(),
        }
    }

    fn wake_bar(&mut self) {
        self.last_pointer_activity = Instant::now();
        self.rest_forced = false;
        if self.paused_since.is_some() {
            self.paused_since = Some(Instant::now());
        }
    }

    fn wake_from_rest(&mut self) {
        self.rest_forced = false;
        if self.paused_since.is_some() {
            self.paused_since = Some(Instant::now());
        }
    }

    fn toggle_fullscreen(&mut self, ctx: &egui::Context) {
        let target = !self.fullscreen;
        self.set_fullscreen(ctx, target);
    }

    fn set_fullscreen(&mut self, ctx: &egui::Context, on: bool) {
        self.fullscreen = on;
        self.cloud.set_pref("win_full", if on { "1" } else { "0" });
        if let Some(win) = &self.winit_window {
            if on {
                self.full.enter(win);
            } else {
                self.full.leave(win);
            }
        } else {
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(on));
        }
    }

    /// Goes behind the icons. If it can't, stays a window and says so.
    fn enter_wall(&mut self, ctx: &egui::Context) {
        let Some(win) = self.winit_window.clone() else { return };
        self.full_before_wall = self.fullscreen;
        if self.fullscreen {
            self.full.leave(&win);
            self.fullscreen = false;
        }
        self.save_window_geometry_if_needed(ctx, true);
        self.cloud.set_pref("win_full", if self.full_before_wall { "1" } else { "0" });
        self.settings.open = false;
        self.library.open = false;
        self.bar.theme_popover = false;
        if self.embed(ctx, &win) {
            self.cloud.set_pref("parede", "1");
        } else {
            self.wall_failed(ctx);
        }
    }

    fn embed(&mut self, ctx: &egui::Context, win: &winit::window::Window) -> bool {
        self.max_before_wall |= win.is_maximized();
        win.set_maximized(false);
        let ok = self.wall.enter(win, ctx, &self.cloud.pref("parede_mon").unwrap_or_default(), self.wall_soon.is_some(), self.wall_ambient());
        if ok {
            // stays on screen for 8 s, twice as long as an ordinary notice
            self.toast = Some(("Pra sair, use o ícone do Discko perto do relógio ou abra o Discko de novo".into(), Instant::now() + Duration::from_secs(4)));
            self.bar_alpha = 0.0;
            self.rest_alpha = 0.0;
            self.rest_forced = false;
            ctx.request_repaint();
        }
        ok
    }

    fn wall_failed(&mut self, ctx: &egui::Context) {
        self.cloud.set_pref("parede", "0");
        self.toast = Some(("O Windows não deixou a sala virar papel de parede, então ela ficou na janela.".into(), Instant::now() + Duration::from_secs(4)));
        self.back_from_wall(ctx);
    }

    fn back_from_wall(&mut self, ctx: &egui::Context) {
        if std::mem::take(&mut self.max_before_wall)
            && let Some(win) = &self.winit_window
        {
            win.set_maximized(true);
        }
        if self.full_before_wall {
            self.set_fullscreen(ctx, true);
        }
        ctx.request_repaint();
    }

    /// Goes back to being the window (or full screen) from before.
    fn leave_wall(&mut self, ctx: &egui::Context) {
        let Some(win) = self.winit_window.clone().filter(|_| self.wall.on()) else { return };
        self.cloud.set_pref("parede", "0");
        self.wall.leave(&win, ctx);
        self.toast = None;
        if self.paused_since.is_some() {
            self.paused_since = Some(Instant::now());
        }
        self.wake_bar();
        self.back_from_wall(ctx);
    }

    /// Runs even without drawing: the icon near the clock has to work with the room covered.
    fn tend_wall(&mut self, ctx: &egui::Context) {
        if !self.wall.on() {
            return;
        }
        for cmd in self.wall.cmds() {
            match cmd {
                Cmd::PlayPause => self.send_player(Command::PlayPause),
                Cmd::Next => self.send_player(Command::Next),
                Cmd::Previous => self.send_player(Command::Previous),
                Cmd::NextMonitor => {
                    if let Some(name) = self.wall.next_monitor() {
                        self.cloud.set_pref("parede_mon", &name);
                    }
                }
                Cmd::Ambient => self.cloud.set_pref("parede_tocando", if self.wall_ambient() { "0" } else { "1" }),
                Cmd::Leave => self.leave_wall(ctx),
                Cmd::Update => {
                    self.leave_wall(ctx);
                    self.cloud.install_update();
                }
                Cmd::Quit => ctx.send_viewport_cmd(ViewportCommand::Close),
            }
        }
        if let Some(win) = self.winit_window.clone() {
            self.wall.follow(&win, ctx);
        }
        self.wall.tell(self.current_playback().playing, matches!(self.cloud.update(), Update::Ready | Update::Failed), self.wall_ambient());
    }

    /// The wallpaper only appears with music playing.
    fn wall_ambient(&self) -> bool { self.cloud.pref("parede_tocando").as_deref() == Some("1") }

    fn list_monitors(&self) -> Vec<MonitorEntry> {
        if self.photo.is_some() {
            return vec![
                MonitorEntry { index: 0, label: "Monitor 1 (1920×1080)".into(), current: true },
                MonitorEntry { index: 1, label: "Monitor 2 (2560×1440)".into(), current: false },
            ];
        }
        let Some(win) = &self.winit_window else {
            return Vec::new();
        };
        let current = win.current_monitor();
        let current_pos = current.as_ref().map(|m| m.position());
        win.available_monitors()
            .enumerate()
            .map(|(i, m)| {
                let size = m.size();
                // on Windows the name comes as \\.\DISPLAY1, which means nothing to anyone
                let short = m
                    .name()
                    .map(|s| s.trim().to_owned())
                    .filter(|s| !s.is_empty() && !s.starts_with('\\') && s.chars().count() <= 16)
                    .unwrap_or_else(|| base::tr1("Monitor {}", i + 1));
                MonitorEntry {
                    index: i,
                    label: format!("{short} ({}×{})", size.width, size.height),
                    current: current_pos == Some(m.position()),
                }
            })
            .collect()
    }

    fn move_to_monitor(&mut self, ctx: &egui::Context, target_idx: usize) {
        let Some(win) = &self.winit_window else {
            return;
        };
        let monitors: Vec<_> = win.available_monitors().collect();
        let Some(mon) = monitors.get(target_idx) else {
            return;
        };
        let pos = mon.position();
        let size = mon.size();
        self.saved_monitor = Some(target_idx);
        self.cloud.set_pref("win_mon", &target_idx.to_string());

        if self.fullscreen {
            // returns to window size on the new display, so leaving full screen already happens there
            self.full.leave(win);
            let inside = win.outer_size();
            win.set_outer_position(centered(pos, size, inside));
            self.full.enter(win);
        } else {
            win.set_outer_position(centered(pos, size, win.outer_size()));
        }
        ctx.request_repaint();
    }

    /// Returns to the place where the window was closed, in real pixels (each display may have its own scale).
    /// If that display is no longer connected, centers on the one the system chose.
    fn restore_place(&mut self, ctx: &egui::Context) {
        let Some(win) = &self.winit_window else {
            return;
        };
        let pref = |k: &str| self.cloud.pref(k).and_then(|s| s.parse::<f32>().ok()).map(|v| v as i32);
        if let (Some(x), Some(y)) = (pref("win_x"), pref("win_y")) {
            let size = win.outer_size();
            let (cx, cy) = (x + size.width as i32 / 2, y + 20);
            let visible = win.available_monitors().any(|m| {
                let (p, s) = (m.position(), m.size());
                cx >= p.x && cx < p.x + s.width as i32 && cy >= p.y && cy < p.y + s.height as i32
            });
            if visible {
                win.set_outer_position(winit::dpi::PhysicalPosition::new(x, y));
                return;
            }
        }
        if let Some(i) = self.saved_monitor.filter(|&i| i < win.available_monitors().count()) {
            self.move_to_monitor(ctx, i);
        }
    }

    fn next_monitor(&mut self, ctx: &egui::Context) {
        let mons = self.list_monitors();
        if mons.len() <= 1 {
            return;
        }
        let cur = mons.iter().position(|m| m.current).unwrap_or(0);
        let next = (cur + 1) % mons.len();
        self.move_to_monitor(ctx, next);
    }

    fn save_window_geometry_if_needed(&mut self, ctx: &egui::Context, force: bool) {
        if self.photo.is_some() || self.wall.on() || self.wall_soon.is_some() {
            return;
        }
        let Some(win) = &self.winit_window else {
            return;
        };
        if win.is_minimized() == Some(true) {
            return;
        }
        self.full.follow(win);
        let is_full = self.full.on(win);
        self.fullscreen = is_full;
        if is_full {
            if force {
                self.cloud.set_pref("win_full", "1");
            }
            return;
        }
        let Ok(pos) = win.outer_position() else {
            return;
        };
        let sz = win.inner_size();
        if sz.width < 320 || sz.height < 240 {
            return;
        }
        let cur = (pos.x, pos.y, sz.width, sz.height, is_full);
        if self.last_saved_geom != Some(cur) {
            if force {
                self.persist_geom(cur);
            } else if self.pending_geom_save.is_none() {
                self.pending_geom_save = Some(Instant::now());
            }
        }
        if let Some(t) = self.pending_geom_save {
            if force || t.elapsed() >= Duration::from_millis(600) {
                self.persist_geom(cur);
                self.pending_geom_save = None;
            } else {
                ctx.request_repaint_after(Duration::from_millis(600) - t.elapsed());
            }
        }
    }

    fn persist_geom(&mut self, g: (i32, i32, u32, u32, bool)) {
        self.last_saved_geom = Some(g);
        let scale = self
            .winit_window
            .as_ref()
            .map(|w| w.scale_factor())
            .unwrap_or(1.0)
            .max(0.5);
        let lw = (g.2 as f64 / scale).round() as u32;
        let lh = (g.3 as f64 / scale).round() as u32;
        self.cloud.set_pref("win_x", &g.0.to_string());
        self.cloud.set_pref("win_y", &g.1.to_string());
        self.cloud.set_pref("win_w", &lw.to_string());
        self.cloud.set_pref("win_h", &lh.to_string());
        self.cloud.set_pref("win_full", if g.4 { "1" } else { "0" });
        if let Some(mon) = self.list_monitors().iter().find(|m| m.current) {
            self.cloud.set_pref("win_mon", &mon.index.to_string());
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context, now: &Playback) {
        let text_focused = ctx.egui_wants_keyboard_input();

        let mut toggle_play = false;
        let mut next_track = false;
        let mut prev_track = false;
        let mut vol_delta: i32 = 0;
        let mut toggle_full = false;
        let mut toggle_lyrics = false;
        let mut toggle_queue = false;
        let mut open_search = false;
        let mut toggle_settings = false;
        let mut pressed_esc = false;
        let mut any_key = false;

        ctx.input(|i| {
            for ev in &i.events {
                if let Event::Key {
                    key,
                    pressed: true,
                    repeat,
                    modifiers,
                    ..
                } = ev
                {
                    any_key = true;
                    let cmd = modifiers.command || modifiers.ctrl;
                    if *key == Key::Escape && !*repeat {
                        pressed_esc = true;
                        continue;
                    }
                    if cmd && *key == Key::K && !*repeat {
                        open_search = true;
                        continue;
                    }
                    if cmd && *key == Key::Comma && !*repeat {
                        toggle_settings = true;
                        continue;
                    }
                    if *key == Key::F11 && !*repeat {
                        toggle_full = true;
                        continue;
                    }
                    if text_focused || cmd || modifiers.alt {
                        continue;
                    }
                    match key {
                        Key::Space if !*repeat => toggle_play = true,
                        Key::ArrowRight if !*repeat => next_track = true,
                        Key::ArrowLeft if !*repeat => prev_track = true,
                        Key::ArrowUp => vol_delta += 5,
                        Key::ArrowDown => vol_delta -= 5,
                        Key::F if !*repeat => toggle_full = true,
                        Key::L if !*repeat => toggle_lyrics = true,
                        Key::Q if !*repeat => toggle_queue = true,
                        _ => {}
                    }
                }
            }
        });

        if any_key && self.rest_alpha > 0.05 {
            self.wake_from_rest();
            return;
        }

        // a question is open: it takes Esc, and the room must not react behind it
        if self.pending_install.is_some() || self.pending_delete.is_some() {
            return;
        }

        if pressed_esc {
            if self.bar.theme_popover {
                self.bar.theme_popover = false;
            } else if self.settings.open {
                self.settings.open = false;
            } else if self.library.back_or_close() {
                // closed or went back one level
            } else if self.onboarding.active {
                self.onboarding.active = false;
                self.cloud.set_pref("abertura_vista", "1");
            } else if self.fullscreen {
                self.set_fullscreen(ctx, false);
            }
            ctx.request_repaint();
            return;
        }

        if self.onboarding.active {
            return;
        }

        if open_search {
            self.settings.open = false;
            self.library.open = true;
            self.library.detail = None;
            self.library.focus_search = true;
            self.wake_bar();
        }
        if toggle_settings {
            self.settings.open = !self.settings.open;
            if self.settings.open {
                self.library.open = false;
            }
            self.wake_bar();
        }
        if toggle_queue {
            if self.library.open && self.library.tab == LibraryTab::Queue && self.library.detail.is_none() {
                self.library.open = false;
            } else {
                self.settings.open = false;
                self.library.open = true;
                self.library.tab = LibraryTab::Queue;
                self.library.detail = None;
                self.cloud.refresh_queue();
            }
            self.wake_bar();
        }
        if toggle_lyrics {
            self.show_lyrics = !self.show_lyrics;
            self.cloud.set_pref("letra", if self.show_lyrics { "1" } else { "0" });
            self.wake_bar();
        }
        if toggle_full {
            self.toggle_fullscreen(ctx);
        }
        if toggle_play {
            self.send_player(Command::PlayPause);
            self.wake_bar();
        }
        if next_track {
            self.send_player(Command::Next);
            self.wake_bar();
        }
        if prev_track {
            self.send_player(Command::Previous);
            self.wake_bar();
        }
        if vol_delta != 0 {
            if let Some(v) = now.volume {
                let next_v = (v as i32 + vol_delta).clamp(0, 100) as u8;
                if next_v > 0 {
                    self.last_non_zero_volume = next_v;
                }
                self.send_player(Command::Volume(next_v));
                self.wake_bar();
            }
        }
    }

    fn apply_photo_scene(&mut self, scene: PhotoScene) {
        crate::morph::hold_still(true);
        self.onboarding.active = false;
        self.library.open = false;
        self.library.bloom.set(false);
        self.library.detail = None;
        self.library.query.clear();
        self.library.debounced_query.clear();
        self.settings.open = false;
        self.settings.bloom.set(false);
        self.bar.theme_popover = false;
        self.bar_alpha = 1.0;
        self.rest_forced = false;
        self.rest_alpha = 0.0;
        self.show_lyrics = true;
        self.pinned = false;
        self.photo_update = false;
        if !matches!(scene, PhotoScene::Editor(..)) {
            self.editor = None;
        }
        self.theme_id = "noite".into();
        self.decor = room::Decor::default();

        if let Some(f) = &mut self.fake {
            f.force_disconnected = false;
            f.force_failed_tracks = false;
            f.playback.playing = true;
        }

        match scene {
            PhotoScene::RoomBar => {}
            PhotoScene::Room(theme) => self.theme_id = theme.into(),
            PhotoScene::Update => self.photo_update = true,
            PhotoScene::Editor(from, step) => {
                if self.editor.as_ref().is_none_or(|e| e.shown != Some((from, step))) {
                    self.editor = Some(Editor::sample(from, step));
                }
            }
            PhotoScene::ThemePopover => {
                self.bar.theme_popover = true;
            }
            PhotoScene::LibraryPlaylists => {
                self.library.open = true;
                self.library.bloom.set(true);
                self.library.tab = LibraryTab::Playlists;
            }
            PhotoScene::LibraryDetail => {
                self.library.open = true;
                self.library.bloom.set(true);
                self.library.tab = LibraryTab::Playlists;
                if let Some(f) = &self.fake {
                    self.library.detail = f.playlists.first().cloned();
                }
            }
            PhotoScene::LibraryQueue => {
                self.library.open = true;
                self.library.bloom.set(true);
                self.library.tab = LibraryTab::Queue;
            }
            PhotoScene::LibraryDisconnected => {
                self.library.open = true;
                self.library.bloom.set(true);
                self.library.tab = LibraryTab::Playlists;
                if let Some(f) = &mut self.fake {
                    f.force_disconnected = true;
                }
            }
            PhotoScene::LibraryFailed => {
                self.library.open = true;
                self.library.bloom.set(true);
                self.library.tab = LibraryTab::Playlists;
                if let Some(f) = &mut self.fake {
                    f.force_failed_tracks = true;
                    self.library.detail = f.playlists.first().cloned();
                }
            }
            PhotoScene::Settings => {
                self.settings.open = true;
                self.settings.bloom.set(true);
            }
            PhotoScene::OnboardingWelcome => {
                self.onboarding.active = true;
                self.onboarding.step = Step::Welcome;
                self.bar_alpha = 0.0;
            }
            PhotoScene::OnboardingSource => {
                self.onboarding.active = true;
                self.onboarding.step = Step::Source;
                self.onboarding.selected_source = Some("spotify".into());
                self.bar_alpha = 0.0;
            }
            PhotoScene::OnboardingSpotify => {
                self.onboarding.active = true;
                self.onboarding.step = Step::Spotify(2);
                self.bar_alpha = 0.0;
            }
            PhotoScene::RestClock => {
                self.bar_alpha = 0.0;
                self.rest_forced = true;
                self.rest_alpha = 1.0;
                if let Some(f) = &mut self.fake {
                    f.playback.playing = false;
                }
            }
        }
    }

    fn step_photo_runner(&mut self, ctx: &egui::Context) {
        let Some(mut runner) = self.photo.take() else {
            return;
        };

        if runner.index >= runner.shots.len() {
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }

        let shot_w = runner.shots[runner.index].width;
        let shot_h = runner.shots[runner.index].height;
        let shot_scene = runner.shots[runner.index].scene;
        let shot_file = runner.shots[runner.index].file.clone();

        match &mut runner.phase {
            PhotoPhase::Warmup(started) => {
                if runner.last_size != (shot_w, shot_h) {
                    runner.last_size = (shot_w, shot_h);
                    ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(
                        shot_w as f32,
                        shot_h as f32,
                    )));
                }
                self.apply_photo_scene(shot_scene);
                // Gives the `room` crate time to bake the background scene before the first capture
                let warmup_ms = if cfg!(debug_assertions) { 3600 } else { 1500 };
                if started.elapsed() >= Duration::from_millis(warmup_ms) {
                    runner.phase = PhotoPhase::Resize(2);
                    ctx.request_repaint();
                } else {
                    ctx.request_repaint_after(Duration::from_millis(80));
                }
            }
            PhotoPhase::Resize(left) => {
                if runner.last_size != (shot_w, shot_h) {
                    runner.last_size = (shot_w, shot_h);
                    ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(
                        shot_w as f32,
                        shot_h as f32,
                    )));
                }
                self.apply_photo_scene(shot_scene);
                if *left == 0 {
                    // If the operating system limited the window's height (e.g. 1080x1920 on a 1080p screen),
                    // adjusts the zoom to fit the exact layout wanted.
                    let cur = ctx.viewport_rect().size();
                    if cur.x > 10.0 && cur.y > 10.0 {
                        let scale = (cur.x / shot_w as f32).min(cur.y / shot_h as f32);
                        if scale < 0.96 {
                            ctx.set_zoom_factor(scale.max(0.35));
                        } else {
                            ctx.set_zoom_factor(1.0);
                        }
                    }
                    runner.phase = PhotoPhase::Prepare(3);
                } else {
                    *left -= 1;
                }
                ctx.request_repaint();
            }
            PhotoPhase::Prepare(left) => {
                self.apply_photo_scene(shot_scene);
                if *left == 0 {
                    let slot: Arc<Mutex<Option<Arc<ColorImage>>>> = Arc::new(Mutex::new(None));
                    let slot_cb = Arc::clone(&slot);
                    let wake = ctx.clone();
                    ctx.request_screenshot(move |img| {
                        if let Ok(mut g) = slot_cb.lock() {
                            *g = Some(img);
                        }
                        wake.request_repaint();
                    });
                    runner.phase = PhotoPhase::WaitCapture(slot);
                } else {
                    *left -= 1;
                    ctx.request_repaint();
                }
            }
            PhotoPhase::WaitCapture(slot) => {
                let captured = slot.lock().ok().and_then(|mut g| g.take());
                if let Some(img) = captured {
                    let _ = std::fs::create_dir_all(&runner.dir);
                    let path = runner.dir.join(&shot_file);
                    let _ = save_color_image_png(&img, &path);
                    runner.index += 1;
                    if runner.index >= runner.shots.len() {
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                        return;
                    }
                    let next = &runner.shots[runner.index];
                    runner.phase = if matches!(next.scene, PhotoScene::Room(_) | PhotoScene::Editor(..)) {
                        // waits for the new photo to bake and the transition to end
                        PhotoPhase::Warmup(Instant::now() + Duration::from_secs(2))
                    } else if runner.last_size == (next.width, next.height) {
                        PhotoPhase::Prepare(2)
                    } else {
                        PhotoPhase::Resize(5)
                    };
                    ctx.request_repaint();
                } else {
                    ctx.request_repaint_after(Duration::from_millis(30));
                }
            }
        }

        self.photo = Some(runner);
    }
}

impl eframe::App for DisckoApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.activate_flag.swap(false, Ordering::SeqCst) {
            ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(ViewportCommand::Focus);
            ctx.request_repaint();
        }
        if let Some(path) = self.pending_open.lock().ok().and_then(|mut g| g.take()).or_else(crate::single::take_pending_open) {
            self.wake_from_rest();
            self.open_theme_path(path);
            ctx.request_repaint();
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            if let Some(ed) = &mut self.editor {
                if ed.dirty {
                    ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                    ed.confirm_close = true;
                }
            }
        }
        if self.cloud.update() == Update::Closing {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        self.tend_wall(ctx);
        // runs even without drawing: minimized or covered, the screen may turn off
        let hidden = ctx.input(|i| i.viewport().minimized == Some(true) || i.viewport().occluded == Some(true));
        self.awake.want(self.keep_awake && self.fullscreen && !hidden && self.photo.is_none() && self.current_playback().playing);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        // Applies the initial display and full screen on first show
        if !self.applied_initial_monitor {
            self.applied_initial_monitor = true;
            if self.photo.is_none() {
                self.restore_place(&ctx);
                if self.fullscreen {
                    self.set_fullscreen(&ctx, true);
                }
            }
        }

        // Opened as wallpaper: waits for the first frame (winit redoes the window style when showing it) and for Explorer
        if let (Some((frames, since)), Some(win)) = (self.wall_soon, self.winit_window.clone()) {
            self.wall_soon = Some((frames.saturating_add(1), since));
            if frames < 2 {
                ctx.request_repaint();
            } else if self.embed(&ctx, &win) {
                self.wall_soon = None;
            } else if since.elapsed() > WALL_PATIENCE {
                self.wall_soon = None;
                wall::cloak(&win, false);
                self.wall_failed(&ctx);
            } else {
                ctx.request_repaint_after(Duration::from_millis(500));
            }
        }

        // A minimized or covered window doesn't draw (except in `--photo` mode)
        let hidden = ctx.input(|i| {
            let vp = i.viewport();
            vp.minimized == Some(true) || vp.occluded == Some(true)
        });
        if hidden && self.photo.is_none() {
            return;
        }

        // Poll async file-open dialog ("Abrir tema" in Settings)
        if let Some(rx) = self.open_dialog_rx.take() {
            match rx.try_recv() {
                Ok(Some(path)) => self.open_theme_path(path),
                Ok(None) | Err(mpsc::TryRecvError::Disconnected) => {}
                Err(mpsc::TryRecvError::Empty) => self.open_dialog_rx = Some(rx),
            }
        }

        // Poll themes folder for external edits (cheap when folder doesn't exist)
        if self.photo.is_none() && self.last_catalog_poll.elapsed() >= Duration::from_millis(1500) {
            self.last_catalog_poll = Instant::now();
            if self.catalog.poll_changes() {
                if self.theme_id.starts_with("tema:") && self.catalog.find(&self.theme_id).is_none() {
                    self.theme_id = "auto".into();
                }
            }
        }

        // Full-window Theme Editor mode
        if self.photo.is_some() && self.editor.is_some() {
            self.step_photo_runner(&ctx); // may close the editor, for the next picture
        }
        if let Some(mut ed) = self.editor.take() {
            let outcome = ed.show(ui, &mut self.catalog);
            match outcome {
                EditorOutcome::Open => self.editor = Some(ed),
                EditorOutcome::Close => {
                    self.catalog.reload();
                    ctx.request_repaint();
                }
                EditorOutcome::UseTheme(tid) => {
                    self.theme_id = tid.clone();
                    self.cloud.set_pref("tema", &tid);
                    self.editor = Some(ed);
                    ctx.request_repaint();
                }
            }
            self.save_window_geometry_if_needed(&ctx, false);
            return;
        }

        // Drag-and-drop `.disckotheme` file or theme folder onto the room window
        if self.photo.is_none() && !self.onboarding.active && self.pending_install.is_none() && self.pending_delete.is_none() {
            let dropped: Vec<PathBuf> = ctx.input(|i| {
                i.raw
                    .dropped_files
                    .iter()
                    .map(|f| f.path().to_path_buf())
                    .filter(|p| !p.as_os_str().is_empty())
                    .collect()
            });
            if let Some(p) = dropped.into_iter().next() {
                let is_theme = p.extension().and_then(|s| s.to_str()).is_some_and(|e| e.eq_ignore_ascii_case(room::pack::EXT))
                    || p.join(room::pack::FILE).is_file();
                if is_theme {
                    self.open_theme_path(p);
                }
            }
        }

        // Screen capture (`--photo`)
        if self.photo.is_some() {
            self.step_photo_runner(&ctx);
        }

        let now = self.current_playback();
        if let Some(v) = now.volume {
            if v > 0 {
                self.last_non_zero_volume = v;
            }
        }

        // Tells `cloud` the player's real state (not the one overridden by `jumping`)
        let raw_now = if self.use_local_fake() {
            now.clone()
        } else {
            self.players.now()
        };
        let track_key = raw_now.track.as_ref().map(|t| t.key.clone()).unwrap_or_default();
        if track_key != self.last_track_key || raw_now.playing != self.last_playing {
            self.last_track_key = track_key;
            self.last_playing = raw_now.playing;
            if !self.use_local_fake() {
                self.cloud.note(&raw_now);
                self.cloud.refresh_queue();
            }
            if raw_now.playing {
                self.paused_since = None;
                self.rest_forced = false;
            } else {
                self.paused_since = Some(Instant::now());
            }
        } else if !now.playing && self.paused_since.is_none() {
            self.paused_since = Some(Instant::now());
        }

        // Short notice from `cloud` (error playing, queueing, etc.)
        if let Some(msg) = self.cloud.notice() {
            self.toast = Some((msg, Instant::now()));
        }

        // Closes the welcome screen by itself when the Spotify login completes
        if self.onboarding.active
            && matches!(self.onboarding.step, Step::Spotify(_))
            && matches!(self.current_login(), Login::On)
            && self.photo.is_none()
        {
            self.onboarding.active = false;
            self.cloud.set_pref("abertura_vista", "1");
        }

        // Keyboard shortcuts
        if self.photo.is_none() {
            self.handle_shortcuts(&ctx, &now);
        }

        // Detects mouse movement/clicks to wake the bar and leave the rest screen
        let (pointer_pos, pointer_pressed, scroll_y) = ctx.input(|i| {
            let pos = i.pointer.hover_pos().or_else(|| i.pointer.interact_pos());
            let pressed = i.pointer.any_pressed();
            let scroll = i.smooth_scroll_delta.y;
            (pos, pressed, scroll)
        });
        let moved = match (pointer_pos, self.last_pointer_pos) {
            (Some(a), Some(b)) => a.distance(b) > 1.5,
            (Some(_), None) => true,
            _ => false,
        };
        if moved {
            self.last_pointer_pos = pointer_pos;
            if self.photo.is_none() {
                self.wake_bar();
            }
        } else if pointer_pressed && self.photo.is_none() {
            self.wake_bar();
        }

        // Scrolling in the room changes the volume (outside panels/welcome)
        let pointer_on_panel = pointer_pos
            .map(|p| {
                self.library.last_rect.map_or(false, |r| r.contains(p))
                    || self.settings.last_rect.map_or(false, |r| r.contains(p))
                    || self.bar.popover_rect.map_or(false, |r| r.contains(p))
            })
            .unwrap_or(false);
        if self.photo.is_none()
            && !self.onboarding.active
            && !pointer_on_panel
            && scroll_y.abs() > 1.5
        {
            if let Some(v) = now.volume {
                let delta = (scroll_y / 12.0).round() as i32;
                let step = if delta == 0 {
                    if scroll_y > 0.0 { 2 } else { -2 }
                } else {
                    delta.clamp(-8, 8)
                };
                let next_v = (v as i32 + step).clamp(0, 100) as u8;
                if next_v != v {
                    if next_v > 0 {
                        self.last_non_zero_volume = next_v;
                    }
                    self.send_player(Command::Volume(next_v));
                    self.wake_bar();
                }
            }
        }

        // Clicking the room closes open popovers or panels
        let pointer_on_bar = pointer_pos
            .map(|p| [self.bar.last_rect, self.update_rect].iter().flatten().any(|r| r.contains(p)))
            .unwrap_or(false);
        if self.photo.is_none()
            && pointer_pressed
            && !self.onboarding.active
            && !pointer_on_panel
            && !pointer_on_bar
        {
            if self.bar.theme_popover {
                self.bar.theme_popover = false;
            } else if self.settings.open {
                self.settings.open = false;
            } else if self.library.open {
                self.library.open = false;
            }
        }

        // 1. Room layer (takes the whole window)
        let full_rect = ui.max_rect();
        ui.painter()
            .rect_filled(full_rect, 0.0, Color32::from_rgb(0x0B, 0x0F, 0x10));

        let cover = now
            .track
            .as_ref()
            .and_then(|t| self.playing_cover(t, sound::web(&now.app)));
        let recents = self.current_recents();
        let shelf: Vec<(Item, Option<Pixels>)> = recents
            .iter()
            .take(8)
            .cloned()
            .map(|item| {
                let px = self.fetch_cover(&item.art, 256);
                (item, px)
            })
            .collect();
        let verses = self.current_lyrics(&now);

        let look = self.wall.look();
        let active_pack = self.catalog.find(&self.theme_id);
        let room_act = {
            let view = View {
                now: &now,
                cover,
                shelf: &shelf,
                theme: &self.theme_id,
                pack: active_pack.clone(),
                keep_plate: false,
                demo: false,
                decor: self.decor,
                verses: &verses,
                fps: look.fps,
                clear: look.clear,
            };
            self.room.show(ui, &view)
        };

        if self.photo.is_none() && !self.onboarding.active && !pointer_on_panel && !pointer_on_bar {
            match room_act {
                Act::None => {}
                Act::Shelf(idx) => {
                    if let Some((item, _)) = shelf.get(idx) {
                        if !item.uri.is_empty() {
                            self.cloud.cancel_jump();
                            if self.use_local_fake() {
                                if let Some(f) = &mut self.fake {
                                    f.play_item(item);
                                }
                            } else {
                                self.cloud.play(&item.uri, "");
                            }
                        }
                    }
                }
                Act::Seek(ms) => self.send_player(Command::Seek(ms)),
                Act::Title | Act::Artist | Act::Album => self.send_player(Command::Open),
            }
        }

        // 2. Rest clock (when the music has been stopped for the configured time)
        let rest_target = if self.photo.is_some() {
            if self.rest_forced { 1.0 } else { 0.0 }
        } else if self.wall.on() {
            0.0 // resting is for full screen; on the desktop a still room is rest enough
        } else if self.rest_forced {
            1.0
        } else if self.rest_minutes > 0 && !now.playing && !self.onboarding.active && !self.library.open && !self.settings.open {
            if let Some(since) = self.paused_since {
                let wait = Duration::from_secs(self.rest_minutes as u64 * 60);
                if since.elapsed() >= wait {
                    1.0
                } else {
                    ctx.request_repaint_after(wait - since.elapsed());
                    0.0
                }
            } else {
                0.0
            }
        } else {
            0.0
        };

        let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
        if self.photo.is_none() {
            if (self.rest_alpha - rest_target).abs() > 0.005 {
                let speed = if rest_target > self.rest_alpha { 3.2 } else { 10.0 };
                self.rest_alpha += (rest_target - self.rest_alpha) * (1.0 - (-dt * speed).exp());
                if (self.rest_alpha - rest_target).abs() <= 0.005 {
                    self.rest_alpha = rest_target;
                } else {
                    ctx.request_repaint();
                }
            } else {
                self.rest_alpha = rest_target;
            }
        }

        if self.rest_alpha > 0.01 {
            let time = if self.photo.is_some() {
                LocalTime {
                    hour: 21,
                    minute: 45,
                    second: 0,
                    weekday: 3,
                    day: 30,
                    month: 12,
                }
            } else {
                let t = LocalTime::now();
                ctx.request_repaint_after(Duration::from_secs(t.secs_until_next_minute()));
                t
            };
            let paused_hint = now
                .track
                .as_ref()
                .map(|t| (t.title.as_str(), t.artist.as_str()));
            clock::draw_rest_clock(ui, full_rect, time, paused_hint, self.rest_alpha);
            if self.rest_alpha > 0.5 && self.photo.is_none() {
                return;
            }
        }

        // 3. Library side panel
        if let Some(delay) = self.library.tick_debounce() {
            ctx.request_repaint_after(delay);
        }
        let mut lib_actions = Vec::new();
        let lib_inset = if self.library.open || self.library.bloom.busy() {
            let login = self.current_login();
            let playlists = if self.use_local_fake() {
                Load::Ready(self.fake.as_ref().map_or(vec![], |f| f.playlists.clone()))
            } else {
                self.cloud.playlists()
            };
            let queue = if self.use_local_fake() {
                Load::Ready(self.fake.as_ref().map_or(vec![], |f| f.queue.clone()))
            } else {
                self.cloud.queue()
            };
            let detail_tracks = self.library.detail.as_ref().map(|d| {
                if self.use_local_fake() {
                    self.fake
                        .as_ref()
                        .map_or(Load::Loading, |f| f.tracks(&d.uri))
                } else {
                    self.cloud.tracks(&d.uri)
                }
            });
            let search_results = if !self.library.debounced_query.is_empty() {
                if self.use_local_fake() {
                    Some(
                        self.fake
                            .as_ref()
                            .map_or(Load::Loading, |f| f.search(&self.library.debounced_query)),
                    )
                } else {
                    Some(self.cloud.search(&self.library.debounced_query))
                }
            } else {
                None
            };

            let data = LibraryData {
                now: &now,
                login,
                playlists,
                queue,
                recents,
                detail_tracks,
                search_results,
            };
            let use_fake = self.use_local_fake();
            let fake_ref = self.fake.as_ref();
            let cloud_ref = &self.cloud;
            let lib_from = if self.library.by_search { self.bar.find } else { self.bar.queue };
            library::show(
                &ctx,
                &mut self.library,
                &data,
                lib_from,
                &mut self.covers,
                |art, max| {
                    if use_fake {
                        fake_ref.and_then(|f| f.cover(art))
                    } else {
                        cloud_ref.cover(art, max)
                    }
                },
                &mut lib_actions,
            )
        } else {
            0.0
        };

        for act in lib_actions {
            match act {
                LibraryAction::Close => self.library.open = false,
                LibraryAction::ConnectSpotify => {
                    self.library.open = false;
                    self.onboarding.active = true;
                    self.onboarding.step = Step::Spotify(1);
                }
                LibraryAction::CancelConnect => {
                    self.cloud.disconnect();
                }
                LibraryAction::PlayTrack { uri, context } => {
                    self.cloud.cancel_jump();
                    if self.use_local_fake() {
                        if let Some(f) = &mut self.fake {
                            f.send(Command::Play(uri));
                        }
                    } else {
                        self.cloud.play(&uri, &context);
                    }
                }
                LibraryAction::PlayPlaylist { uri, shuffle } => {
                    self.cloud.cancel_jump();
                    self.send_player(Command::Shuffle(shuffle));
                    if self.use_local_fake() {
                        if let Some(f) = &mut self.fake {
                            if let Some(first) = f.playlist_tracks.first().cloned() {
                                f.play_item(&first);
                            }
                        }
                    } else {
                        self.cloud.play(&uri, "");
                    }
                }
                LibraryAction::PlayFromQueue(idx) => {
                    if self.use_local_fake() {
                        if let Some(f) = &mut self.fake {
                            if let Some(item) = f.queue.get(idx).cloned() {
                                f.play_item(&item);
                            }
                        }
                    } else {
                        self.cloud.play_from_queue(idx);
                    }
                }
                LibraryAction::Enqueue(uri) => {
                    if !self.use_local_fake() {
                        self.cloud.enqueue(&uri);
                    }
                    ctx.request_repaint_after(Duration::from_secs(2));
                }
                LibraryAction::RetryPlaylists | LibraryAction::RetryQueue => {
                    if let Some(f) = &mut self.fake {
                        f.force_failed_tracks = false;
                    }
                    self.cloud.refresh_queue();
                    ctx.request_repaint();
                }
                LibraryAction::RetryTracks | LibraryAction::RetrySearch => {
                    if let Some(f) = &mut self.fake {
                        f.force_failed_tracks = false;
                    }
                    ctx.request_repaint();
                }
            }
        }

        // 4. Settings side panel
        let mut set_actions = Vec::new();
        let monitors = self.list_monitors();
        let sources = self.current_sources();
        let login = self.current_login();
        let need_themes_ui = self.settings.open
            || self.settings.bloom.busy()
            || self.bar.theme_popover
            || self.bar.popover.visible();
        let shown_themes = if need_themes_ui { self.catalog.shown() } else { Vec::new() };
        let theme_badges = if need_themes_ui {
            self.ensure_badges(&ctx, &shown_themes)
        } else {
            HashMap::new()
        };
        let is_custom_theme = active_pack.is_some();

        let set_inset = if self.settings.open || self.settings.bloom.busy() {
            let language = self.cloud.pref("idioma").unwrap_or_else(|| "auto".into());
            let sview = SettingsView {
                language: &language,
                theme_id: &self.theme_id,
                themes: &shown_themes,
                badges: &theme_badges,
                broken_themes: &self.catalog.broken,
                is_custom_theme,
                decor: self.decor,
                chosen_source: self.chosen_source.as_deref(),
                sources: &sources,
                show_lyrics: self.show_lyrics,
                rest_minutes: self.rest_minutes,
                pinned: self.pinned,
                start_fullscreen: self.start_fullscreen,
                keep_awake: self.keep_awake,
                wall_ambient: self.wall_ambient(),
                monitors: &monitors,
                login: &login,
            };
            settings::show(&ctx, &mut self.settings, &sview, self.bar.gear, &mut set_actions)
        } else {
            0.0
        };

        for act in set_actions {
            match act {
                SettingsAction::Close => self.settings.open = false,
                SettingsAction::SelectTheme(id) => {
                    self.theme_id = id.clone();
                    self.cloud.set_pref("tema", &id);
                }
                SettingsAction::CreateTheme => {
                    self.settings.open = false;
                    self.library.open = false;
                    self.bar.theme_popover = false;
                    self.editor = Some(Editor::new(None));
                }
                SettingsAction::OpenThemeFile => {
                    if self.open_dialog_rx.is_none() {
                        let (tx, rx) = mpsc::channel();
                        let wake = ctx.clone();
                        std::thread::spawn(move || {
                            let res = platform::run_dialog(DialogKind::PickThemeFile);
                            let _ = tx.send(res);
                            wake.request_repaint();
                        });
                        self.open_dialog_rx = Some(rx);
                    }
                }
                SettingsAction::OpenThemeFolder => {
                    platform::open_folder(&self.catalog.home);
                }
                SettingsAction::EditTheme(id) => {
                    if let Some(p) = self.catalog.find(&id) {
                        self.settings.open = false;
                        self.library.open = false;
                        self.bar.theme_popover = false;
                        self.editor = Some(Editor::new(Some((*p).clone())));
                    }
                }
                SettingsAction::DeleteTheme(id) => {
                    if let Some(p) = self.catalog.find(&id) {
                        if !p.stock {
                            self.pending_delete = Some((id, p.name.clone()));
                        }
                    }
                }
                SettingsAction::SetDecor(d, keep) => {
                    self.decor = d;
                    if keep {
                        for key in room::Decor::KEYS {
                            self.cloud.set_pref(key, &d.get(key));
                        }
                    }
                }
                SettingsAction::SelectSource(id) => self.choose_source(id),
                SettingsAction::SetLyrics(on) => {
                    self.show_lyrics = on;
                    self.cloud.set_pref("letra", if on { "1" } else { "0" });
                }
                SettingsAction::SetRestMinutes(m) => {
                    self.rest_minutes = m;
                    self.cloud.set_pref("descanso_min", &m.to_string());
                }
                SettingsAction::SetPinned(on) => {
                    self.pinned = on;
                    self.cloud.set_pref("barra_fixa", if on { "1" } else { "0" });
                }
                SettingsAction::SetStartFullscreen(on) => {
                    self.start_fullscreen = on;
                    self.cloud
                        .set_pref("abrir_tela_cheia", if on { "1" } else { "0" });
                }
                SettingsAction::SetAwake(on) => {
                    self.keep_awake = on;
                    self.cloud.set_pref("tela_acesa", if on { "1" } else { "0" });
                }
                SettingsAction::EnterWall => self.enter_wall(&ctx),
                SettingsAction::SetWallAmbient(on) => self.cloud.set_pref("parede_tocando", if on { "1" } else { "0" }),
                SettingsAction::SelectMonitor(idx) => self.move_to_monitor(&ctx, idx),
                SettingsAction::NextMonitor => self.next_monitor(&ctx),
                SettingsAction::ConnectSpotify => {
                    self.settings.open = false;
                    self.onboarding.active = true;
                    self.onboarding.step = Step::Spotify(1);
                }
                SettingsAction::DisconnectSpotify => {
                    if let Some(f) = &mut self.fake {
                        f.force_disconnected = true;
                    }
                    self.cloud.disconnect();
                }
                SettingsAction::ReplayOnboarding => {
                    self.settings.open = false;
                    self.onboarding.active = true;
                    self.onboarding.step = Step::Welcome;
                }
                SettingsAction::SetLanguage(id) => {
                    self.cloud.set_pref("idioma", id);
                    base::language::choose(id);
                    self.cloud.retell();
                    ctx.request_repaint();
                }
                SettingsAction::PreviewRestClock => {
                    self.settings.open = false;
                    self.rest_forced = true;
                }
            }
        }

        // 5. Visibility and fade of the control bar at the bottom
        let keep_bar_alive = self.pinned
            || self.library.open
            || self.settings.open
            || self.bar.theme_popover
            || self.bar.dragging_seek.is_some()
            || self.bar.dragging_volume.is_some()
            || pointer_on_bar;

        let bar_target = if self.photo.is_some() {
            self.bar_alpha
        } else if self.onboarding.active || self.rest_alpha > 0.2 || self.wall.on() || self.wall_soon.is_some() {
            0.0
        } else if keep_bar_alive {
            1.0
        } else {
            let elapsed = self.last_pointer_activity.elapsed().as_secs_f32();
            if elapsed < BAR_HIDE_SECS {
                let rem = Duration::from_secs_f32((BAR_HIDE_SECS - elapsed).max(0.05));
                ctx.request_repaint_after(rem);
                1.0
            } else {
                0.0
            }
        };

        if self.photo.is_none() {
            if (self.bar_alpha - bar_target).abs() > 0.008 {
                let speed = if bar_target > self.bar_alpha { 14.0 } else { 7.5 };
                self.bar_alpha += (bar_target - self.bar_alpha) * (1.0 - (-dt * speed).exp());
                if (self.bar_alpha - bar_target).abs() <= 0.008 {
                    self.bar_alpha = bar_target;
                } else {
                    ctx.request_repaint();
                }
            } else {
                self.bar_alpha = bar_target;
            }
        }

        // Only updates the bar's progress clock while it is visible and playing
        if self.photo.is_none() && self.bar_alpha > 0.05 && now.playing {
            ctx.request_repaint_after(Duration::from_millis(250));
        }

        let right_inset = lib_inset.max(set_inset);
        // On wide screens, centers the bar in the free space to the left of the side panel
        let effective_right_inset = if full_rect.width() - right_inset >= 560.0 {
            right_inset
        } else {
            0.0
        };

        let mut bar_actions = Vec::new();
        let bc = BarContext {
            now: &now,
            theme_id: &self.theme_id,
            themes: &shown_themes,
            badges: &theme_badges,
            show_lyrics: self.show_lyrics,
            pinned: self.pinned,
            fullscreen: self.fullscreen,
            library_open: self.library.open,
            settings_open: self.settings.open,
            multi_monitor: monitors.len() > 1,
            right_inset: effective_right_inset,
            alpha: self.bar_alpha,
        };
        bar::show(&ctx, &mut self.bar, &bc, &mut bar_actions);

        for act in bar_actions {
            self.wake_bar();
            match act {
                BarAction::PlayPause => self.send_player(Command::PlayPause),
                BarAction::Previous => self.send_player(Command::Previous),
                BarAction::Next => self.send_player(Command::Next),
                BarAction::Seek(ms) => self.send_player(Command::Seek(ms)),
                BarAction::Volume(v) => {
                    if v > 0 {
                        self.last_non_zero_volume = v;
                    }
                    self.send_player(Command::Volume(v));
                }
                BarAction::ToggleMute => {
                    let cur = now.volume.unwrap_or(50);
                    let target = if cur > 0 {
                        0
                    } else {
                        self.last_non_zero_volume.max(25)
                    };
                    self.send_player(Command::Volume(target));
                }
                BarAction::ToggleShuffle => {
                    let cur = now.shuffle.unwrap_or(false);
                    self.send_player(Command::Shuffle(!cur));
                }
                BarAction::CycleRepeat => {
                    let next = match now.repeat.unwrap_or(Repeat::Off) {
                        Repeat::Off => Repeat::All,
                        Repeat::All => Repeat::One,
                        Repeat::One => Repeat::Off,
                    };
                    self.send_player(Command::Repeat(next));
                }
                BarAction::ToggleLyrics => {
                    self.show_lyrics = !self.show_lyrics;
                    self.cloud
                        .set_pref("letra", if self.show_lyrics { "1" } else { "0" });
                }
                BarAction::SelectTheme(id) => {
                    self.theme_id = id.clone();
                    self.cloud.set_pref("tema", &id);
                }
                BarAction::NextMonitor => self.next_monitor(&ctx),
                BarAction::ToggleFullscreen => self.toggle_fullscreen(&ctx),
                BarAction::ToggleWall => self.enter_wall(&ctx),
                BarAction::TogglePin => {
                    self.pinned = !self.pinned;
                    self.cloud
                        .set_pref("barra_fixa", if self.pinned { "1" } else { "0" });
                }
                BarAction::OpenSearch => {
                    self.library.by_search = !self.library.open;
                    self.settings.open = false;
                    self.library.open = true;
                    self.library.detail = None;
                    self.library.focus_search = true;
                }
                BarAction::ToggleLibrary => {
                    self.library.open = !self.library.open;
                    if self.library.open {
                        self.settings.open = false;
                        self.cloud.refresh_queue();
                    }
                }
                BarAction::ToggleSettings => {
                    self.settings.open = !self.settings.open;
                    if self.settings.open {
                        self.library.open = false;
                    }
                }
            }
        }

        // New version: button in the top corner, which comes and goes with the bar
        let update = if self.photo_update { Update::Ready } else { self.cloud.update() };
        self.update_rect = None;
        if update != Update::None && self.bar_alpha > 0.01 {
            let (resp, live) = draw_update(&ctx, update, self.bar_alpha);
            self.update_rect = Some(resp.rect);
            if live && resp.clicked() {
                self.cloud.install_update();
            }
        }

        // 6. Welcome (first time or Spotify connection)
        let mut onb_actions = Vec::new();
        onboarding::show(
            &ctx,
            &mut self.onboarding,
            &sources,
            self.cloud.redirect(),
            &login,
            self.app_icon_tex.as_ref(),
            &mut onb_actions,
        );
        for act in onb_actions {
            match act {
                OnboardingAction::ChooseSource(id) => self.choose_source(id),
                OnboardingAction::ConnectSpotify(cid) => {
                    if let Some(f) = &mut self.fake {
                        f.force_disconnected = false;
                        f.login = Login::On;
                    }
                    self.cloud.connect(&cid);
                }
                OnboardingAction::Finish => {
                    self.onboarding.active = false;
                    self.cloud.set_pref("abertura_vista", "1");
                }
            }
        }

        // 7. Install / Delete theme confirmation modals
        if let Some(inst) = self.pending_install.take() {
            match draw_install_modal(&ctx, &inst) {
                InstallChoice::Pending => self.pending_install = Some(inst),
                InstallChoice::Cancel => {}
                InstallChoice::OpenInEditor => {
                    self.settings.open = false;
                    self.library.open = false;
                    self.editor = Some(Editor::new(Some(inst.pack)));
                }
                InstallChoice::Install => match self.catalog.install(&inst.path) {
                    Ok(saved) => {
                        let tid = format!("tema:{}", saved.id);
                        self.theme_id = tid.clone();
                        self.cloud.set_pref("tema", &tid);
                        self.toast = Some((tr1("Tema “{}” instalado.", &saved.name), Instant::now()));
                    }
                    Err(e) => {
                        self.toast = Some((e, Instant::now() + Duration::from_secs(2)));
                    }
                },
            }
        }

        if let Some((del_id, del_name)) = self.pending_delete.take() {
            match draw_delete_modal(&ctx, &del_name) {
                DeleteChoice::Pending => self.pending_delete = Some((del_id, del_name)),
                DeleteChoice::Cancel => {}
                DeleteChoice::Confirm => {
                    if let Some(p) = self.catalog.find(&del_id) {
                        if let Some(home) = &p.home {
                            let _ = platform::trash_folder(home);
                        }
                    }
                    self.catalog.reload();
                    if self.theme_id == del_id {
                        self.theme_id = "auto".into();
                        self.cloud.set_pref("tema", "auto");
                    }
                }
            }
        }

        // 8. Short notice (toast from `cloud.notice()`)
        if let Some((msg, shown_at)) = &self.toast {
            let total = Duration::from_secs(4);
            let elapsed = shown_at.elapsed(); // zero while `shown_at` is in the future
            if elapsed >= total {
                self.toast = None;
            } else {
                let rem = total - elapsed + shown_at.saturating_duration_since(Instant::now());
                let alpha = if rem < Duration::from_millis(350) {
                    rem.as_secs_f32() / 0.35
                } else {
                    1.0
                };
                if rem < Duration::from_millis(350) {
                    ctx.request_repaint();
                } else {
                    ctx.request_repaint_after(rem - Duration::from_millis(350));
                }
                draw_toast(&ctx, base::tr(msg), alpha, look.clear.top);
            }
        }

        // Saves the window's position/size once it settles
        // in full screen, an idle cursor goes away along with the bar
        if self.fullscreen && self.photo.is_none() && self.bar_alpha <= 0.0 && !self.onboarding.active {
            ctx.set_cursor_icon(egui::CursorIcon::None);
        }

        self.save_window_geometry_if_needed(&ctx, false);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if self.wall.on() || self.wall_soon.is_some() {
            self.wall.bye(); // the window's place and size were already saved on entering
            return;
        }
        if let Some(win) = &self.winit_window {
            if let (Ok(pos), sz) = (win.outer_position(), win.inner_size()) {
                let is_full = self.full.on(win);
                if sz.width >= 320 && sz.height >= 240 && !is_full {
                    self.persist_geom((pos.x, pos.y, sz.width, sz.height, false));
                } else {
                    self.cloud
                        .set_pref("win_full", if is_full { "1" } else { "0" });
                }
            }
        }
    }
}

fn centered(
    at: winit::dpi::PhysicalPosition<i32>,
    size: winit::dpi::PhysicalSize<u32>,
    win: winit::dpi::PhysicalSize<u32>,
) -> winit::dpi::PhysicalPosition<i32> {
    winit::dpi::PhysicalPosition::new(
        at.x + ((size.width as i32 - win.width as i32) / 2).max(0),
        at.y + ((size.height as i32 - win.height as i32) / 2).max(0),
    )
}

/// Returns the button and whether it takes clicks.
fn draw_update(ctx: &egui::Context, step: Update, alpha: f32) -> (egui::Response, bool) {
    let live = matches!(step, Update::Ready | Update::Failed);
    let label = match step {
        Update::Loading(n) => base::tr1("Baixando… {}", format!("{n}%")),
        Update::Closing => "Reiniciando…".into(),
        Update::Failed => "Baixar pelo site".into(),
        _ => "Atualização disponível".into(),
    };
    let style = if live { theme::PillStyle::ActiveWhite } else { theme::PillStyle::Secondary };
    let resp = Area::new(Id::unique("discko_update"))
        .order(Order::Foreground)
        .fade_in(false)
        .fixed_pos(ctx.viewport_rect().min + vec2(20.0, 20.0))
        .interactable(alpha > 0.25)
        .show(ctx, |ui| {
            ui.multiply_opacity(alpha);
            theme::pill_button(ui, &label, None, style, 34.0)
        });
    (resp.inner, live)
}

fn draw_toast(ctx: &egui::Context, msg: &str, alpha: f32, top: f32) {
    Area::new(Id::unique("discko_toast"))
        .order(Order::Tooltip)
        .fade_in(false)
        .anchor(Align2::CENTER_TOP, vec2(0.0, 20.0 + top))
        .interactable(false)
        .show(ctx, |ui| {
            ui.multiply_opacity(alpha.clamp(0.0, 1.0));
            egui::Frame::NONE
                .fill(theme::BG_HIGHLIGHT)
                .corner_radius(CornerRadius::same(theme::RADIUS))
                .stroke(Stroke::new(1.0, Color32::from_rgb(0x3D, 0x3D, 0x3D)))
                .shadow(theme::bar_shadow())
                .inner_margin(egui::Margin::symmetric(16, 10))
                .show(ui, |ui| {
                    ui.label(
                        egui::RichText::new(msg)
                            .font(fonts::semibold(13.0))
                            .color(theme::TEXT_PRIMARY),
                    );
                });
        });
}

fn load_embedded_icon_texture(ctx: &egui::Context) -> Option<TextureHandle> {
    let bytes = include_bytes!("../resources/discko.png");
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    let color = ColorImage::from_rgba_unmultiplied([w as usize, h as usize], img.as_raw());
    Some(ctx.load_texture("discko_app_icon", color, TextureOptions::LINEAR))
}

fn save_color_image_png(img: &ColorImage, path: &std::path::Path) -> Result<(), String> {
    let [w, h] = img.resolution();
    let (w, h) = (w as u32, h as u32);
    let mut raw = Vec::with_capacity((w * h * 4) as usize);
    for px in img.pixels() {
        raw.extend_from_slice(&px.to_srgba_unmultiplied());
    }
    let rgba = image::RgbaImage::from_raw(w, h, raw)
        .ok_or_else(|| "invalid screenshot size".to_string())?;
    rgba.save(path).map_err(|e| e.to_string())
}

#[allow(dead_code)]
fn _unused_helpers(_: Rect, _: Pos2, _: Vec2) {
    let _ = (pos2(0.0, 0.0), vec2(0.0, 0.0));
}

enum InstallChoice {
    Pending,
    Install,
    OpenInEditor,
    Cancel,
}

fn draw_install_modal(ctx: &egui::Context, inst: &PendingInstall) -> InstallChoice {
    let mut choice = if ctx.input(|i| i.key_pressed(Key::Escape)) { InstallChoice::Cancel } else { InstallChoice::Pending };
    let screen = ctx.viewport_rect();
    Area::new(Id::unique("install_backdrop"))
        .order(Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(screen, 0.0, Color32::from_black_alpha(150));
        });
    Area::new(Id::unique("install_modal"))
        .order(Order::Tooltip)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            egui::Frame::NONE
                .fill(theme::BG_ELEVATED)
                .corner_radius(CornerRadius::same(theme::RADIUS))
                .stroke(Stroke::new(1.0, theme::BORDER))
                .shadow(theme::panel_shadow())
                .inner_margin(egui::Margin::same(22))
                .show(ui, |ui| {
                    ui.set_max_width(380.0);
                    ui.label(
                        egui::RichText::new(tr1("Instalar o tema “{}”?", &inst.pack.name))
                            .font(fonts::bold(16.5))
                            .color(theme::TEXT_PRIMARY),
                    );
                    ui.add_space(8.0);
                    let mut lines = Vec::new();
                    if !inst.pack.author.is_empty() {
                        lines.push(tr1("Feito por {}.", &inst.pack.author));
                    }
                    if !inst.pack.license.is_empty() {
                        lines.push(tr1("Licença: {}.", &inst.pack.license));
                    }
                    if inst.overwrite {
                        lines.push(tr("Já existe um tema com este nome: ele será atualizado.").to_string());
                    }
                    if !lines.is_empty() {
                        ui.label(
                            egui::RichText::new(lines.join("\n"))
                                .font(fonts::regular(13.0))
                                .color(theme::TEXT_SECONDARY),
                        );
                        ui.add_space(12.0);
                    }
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                        if theme::pill_button(ui, "Instalar e usar", None, theme::PillStyle::ActiveWhite, 32.0).clicked() {
                            choice = InstallChoice::Install;
                        }
                        if inst.is_folder
                            && theme::pill_button(ui, "Abrir no editor", None, theme::PillStyle::Secondary, 32.0).clicked()
                        {
                            choice = InstallChoice::OpenInEditor;
                        }
                        if theme::pill_button(ui, "Cancelar", None, theme::PillStyle::Ghost, 32.0).clicked() {
                            choice = InstallChoice::Cancel;
                        }
                    });
                });
        });
    choice
}

enum DeleteChoice {
    Pending,
    Confirm,
    Cancel,
}

fn draw_delete_modal(ctx: &egui::Context, name: &str) -> DeleteChoice {
    let mut choice = if ctx.input(|i| i.key_pressed(Key::Escape)) { DeleteChoice::Cancel } else { DeleteChoice::Pending };
    let screen = ctx.viewport_rect();
    Area::new(Id::unique("delete_backdrop"))
        .order(Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(screen, 0.0, Color32::from_black_alpha(150));
        });
    Area::new(Id::unique("delete_modal"))
        .order(Order::Tooltip)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            egui::Frame::NONE
                .fill(theme::BG_ELEVATED)
                .corner_radius(CornerRadius::same(theme::RADIUS))
                .stroke(Stroke::new(1.0, theme::BORDER))
                .shadow(theme::panel_shadow())
                .inner_margin(egui::Margin::same(22))
                .show(ui, |ui| {
                    ui.set_max_width(360.0);
                    ui.label(
                        egui::RichText::new(tr1("Mover o tema “{}” para o Lixo?", name))
                            .font(fonts::bold(16.0))
                            .color(theme::TEXT_PRIMARY),
                    );
                    ui.add_space(14.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if theme::pill_button(ui, "Mover para o Lixo", None, theme::PillStyle::ActiveWhite, 32.0).clicked() {
                            choice = DeleteChoice::Confirm;
                        }
                        if theme::pill_button(ui, "Cancelar", None, theme::PillStyle::Ghost, 32.0).clicked() {
                            choice = DeleteChoice::Cancel;
                        }
                    });
                });
        });
    choice
}
