use std::path::{Path, PathBuf};


use egui::{Color32, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Vec2};
use serde::{Deserialize, Serialize};

use crate::audio::{Analyzer, Engine, FxParams};
use crate::library::{self, CoverImage, Track};
use crate::lyrics::{self, Line, Lyrics, LyricsKind};
use crate::theme::{self, Palette};
use crate::util;

const PRESETS: &[(&str, FxParams)] = &[
    ("Выключено", FxParams { bass: 0.0, mid: 0.0, treble: 0.0, surround: 0.0, dyn_amount: 0.0, soft: false, cross: false }),
    ("Мягкое звучание", FxParams { bass: 1.5, mid: 0.0, treble: -3.5, surround: 15.0, dyn_amount: 20.0, soft: true, cross: false }),
    ("Объёмный звук", FxParams { bass: 1.0, mid: 0.0, treble: 0.5, surround: 70.0, dyn_amount: 0.0, soft: false, cross: false }),
    ("Оптимизация звучания", FxParams { bass: 2.0, mid: 0.5, treble: 1.5, surround: 10.0, dyn_amount: 60.0, soft: false, cross: false }),
    ("Бас", FxParams { bass: 6.0, mid: -1.0, treble: 0.0, surround: 0.0, dyn_amount: 0.0, soft: false, cross: false }),
    ("Вокал", FxParams { bass: -1.0, mid: 3.0, treble: 1.0, surround: 0.0, dyn_amount: 20.0, soft: false, cross: false }),
    ("Чёткость", FxParams { bass: -1.0, mid: 0.0, treble: 4.0, surround: 0.0, dyn_amount: 0.0, soft: false, cross: false }),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Songs,
    Albums,
    NowPlaying,
    Settings,
}

impl Page {
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct S {
    pub theme: u8,
    pub reduce_motion: bool,
    pub viz: u32,
    pub preset: String,
    pub bass: f32,
    pub treble: f32,
    pub mid: f32,
    pub surround: f32,
    pub dyn_amount: f32,
    pub soft: bool,
    pub cross: bool,
    pub karaoke: bool,
    pub offset: i32,
    pub volume: f32,
    pub shuffle: bool,
    pub repeat: u32,
    pub viz_logic: u32,
    pub fade: bool,
    pub cover_bg: bool,
    pub paths: Vec<String>,
    pub cur: Option<usize>,
    pub page: u8,
}

impl Default for S {
    fn default() -> Self {
        Self {
            theme: 0,
                viz: 0,
            preset: "Выключено".into(),
            bass: 0.0,
            treble: 0.0,
            mid: 0.0,
            surround: 0.0,
            dyn_amount: 0.0,
            soft: false,
            cross: false,
            karaoke: true,
            offset: 0,
            volume: 80.0,
            reduce_motion: false,
            shuffle: false,
            repeat: 0,
            viz_logic: 0,
            fade: true,
            cover_bg: false,
            paths: Vec::new(),
            cur: None,
            page: 0,
        }
    }
}

pub struct Marble {
    eng: Engine,
    analyzer: Analyzer,
    tracks: Vec<Track>,
    cur: Option<usize>,
    order: Vec<usize>,
    page: Page,
    s: S,
    search: String,
    scrub: Option<f32>,
    scrubbing: bool,
    lyrics: Lyrics,
    karaoke_lines: Vec<Line>,
    aligned_karaoke: bool,
    cover_tex: Option<egui::TextureHandle>,
    cur_cover: Option<std::sync::Arc<CoverImage>>,
    cur_cover_path: String,
    cur_cover_rx: Option<std::sync::mpsc::Receiver<Option<std::sync::Arc<CoverImage>>>>,
    blur_tex: Option<egui::TextureHandle>,
    stretch_tex: Option<egui::TextureHandle>,
    stretch_key: (u32, u32, u64),
    cover_key: u64,
    viz6: [f32; 6],
    viz_spec: Vec<f32>,
    viz_wave: [f32; 128],
    imm: bool,
    bar_vis: f32,
    last_wheel: f32,
    lyrics_user: f32,
    lyr_f: f32,
    lyr_fs: f32,
    fx: FxParams,
    accent: Color32,
    pal: Palette,
    hotkeys: Option<global_hotkey::GlobalHotKeyManager>,
    state_path: PathBuf,
    dt: f32,
    cover_cache: std::collections::HashMap<(String, u32), egui::TextureHandle>,
    cb: f32,
    idle_since: f32,
    veil: f32,
    was_max: bool,
    stage_k: f32,
    stage_prev: i32,
    stage_cur: i32,
    arrow_dir: i32,
    hold_since: Option<f32>,
    scrubbing_rate: bool,
    time_now: f32,
    window_title: String,
}

impl Marble {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let eng = Engine::new();
        let sr = eng.sr();
        let analyzer = Analyzer::new(sr);

        theme::install_fonts(&cc.egui_ctx);

        let state_path = state_path();
        let s = load_state(&state_path);

        let pal = if s.theme == 1 { theme::LIGHT } else { theme::DARK };
        theme::style(&cc.egui_ctx, pal);

        let eng_vol = s.volume / 100.0;
        eng.set_volume(eng_vol * eng_vol);
        eng.set_fade(s.fade, 0.35);

        let hotkeys = register_hotkeys();

        let mut app = Self {
            eng,
            analyzer,
            tracks: Vec::new(),
            cur: None,
            order: Vec::new(),
            page: Page::Songs,
            s,
            search: String::new(),
            scrub: None,
            scrubbing: false,
            lyrics: Lyrics { kind: LyricsKind::None, lines: Vec::new() },
            karaoke_lines: Vec::new(),
            aligned_karaoke: false,
            cover_tex: None,
            cur_cover: None,
            cur_cover_path: String::new(),
            cur_cover_rx: None,
            blur_tex: None,
            stretch_tex: None,
            stretch_key: (0, 0, 0),
            cover_key: 0,
            viz6: [0.0; 6],
            viz_spec: vec![0.0; 48],
            viz_wave: [0.0; 128],
            imm: false,
            bar_vis: 1.0,
            last_wheel: 0.0,
            lyrics_user: 0.0,
            lyr_f: 0.0,
            lyr_fs: 0.0,
            fx: FxParams::default(),
            accent: theme::DARK.accent,
            pal,
            hotkeys,
            state_path,
            dt: 1.0 / 60.0,
        cover_cache: std::collections::HashMap::new(),
        cb: 0.0,
        idle_since: 0.0,
        veil: 0.0,
        was_max: false,
        stage_k: 1.0,
        stage_prev: -2,
        stage_cur: -2,
        arrow_dir: 0,
        hold_since: None,
        scrubbing_rate: false,
        time_now: 0.0,
        window_title: "Marble".to_string(),
        };

        // Restore library paths.
        let paths: Vec<PathBuf> = app.s.paths.iter().map(PathBuf::from).collect();
        app.add_paths(paths);
        app.apply_fx();
        app.accent = library::dominant(app.current_cover()).into_color32();
        app
    }

    fn current_cover(&self) -> Option<&CoverImage> {
        self.cur.and_then(|i| self.tracks.get(i)).and_then(|t| t.cover.as_deref())
    }

    fn pal(&self) -> Palette {
        if self.imm { theme::DARK } else { self.pal }
    }

    fn add_paths(&mut self, paths: Vec<PathBuf>) {
        let mut added = false;
        for p in paths {
            if p.is_dir() {
                if let Ok(rd) = std::fs::read_dir(&p) {
                    let mut children: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
                    children.sort();
                    for c in children {
                        if library::is_audio(&c) {
                            self.push_track(&c);
                            added = true;
                        }
                    }
                }
            } else if library::is_audio(&p) {
                self.push_track(&p);
                added = true;
            }
        }
        if added {
            self.rebuild_order();
        }
        self.s.paths = self.tracks.iter().map(|t| t.path.to_string_lossy().into_owned()).collect();
    }

    fn push_track(&mut self, p: &Path) {
        if self.tracks.iter().any(|t| t.path == p) {
            return;
        }
        if let Some(t) = library::load_track(p) {
            self.tracks.push(t);
        }
    }

    fn rebuild_order(&mut self) {
        let q = self.search.to_lowercase();
        self.order = self.tracks.iter().enumerate()
            .filter(|(_, t)| !t.hidden)
            .filter(|(_, t)| q.is_empty() || format!("{} {} {}", t.title, t.artist, t.album).to_lowercase().contains(&q))
            .map(|(i, _)| i)
            .collect();
        if self.order.is_empty() {
            self.order = self.tracks.iter().enumerate().filter(|(_, t)| !t.hidden).map(|(i, _)| i).collect();
        }
        if self.s.shuffle {
            shuffle(&mut self.order, self.cur);
        }
    }

    fn apply_fx(&mut self) {
        self.fx = FxParams {
            bass: self.s.bass,
            mid: self.s.mid,
            treble: self.s.treble,
            surround: self.s.surround,
            dyn_amount: self.s.dyn_amount,
            soft: self.s.soft,
            cross: self.s.cross,
        };
        self.eng.set_fx(self.fx);
        self.eng.set_fade(self.s.fade, 0.35);
        self.eng.set_volume((self.s.volume / 100.0).powi(2));
    }

    fn set_preset(&mut self, name: &str) {
        if let Some((_, p)) = PRESETS.iter().find(|(n, _)| *n == name) {
            self.s.preset = name.to_string();
            self.s.bass = p.bass;
            self.s.mid = p.mid;
            self.s.treble = p.treble;
            self.s.surround = p.surround;
            self.s.dyn_amount = p.dyn_amount;
            self.s.soft = p.soft;
            self.apply_fx();
        }
    }

    fn play_track(&mut self, ti: usize) {
        if ti >= self.tracks.len() {
            return;
        }
        self.cur = Some(ti);
        let t = self.tracks[ti].clone();
        self.eng.load(&t.path, t.duration);
        self.eng.play();
        self.lyrics = lyrics::parse_lyrics(&t.lyrics);
        self.aligned_karaoke = false;
        self.lyrics_user = 0.0;
        self.lyr_f = 0.0;
        self.lyr_fs = 0.0;
        self.last_wheel = self.time_now;
        self.rebuild_karaoke();
        self.cover_tex = None;
        self.blur_tex = None;
        self.stretch_tex = None;
        self.cur_cover = None;
        self.cur_cover_path.clear();
        self.cur_cover_rx = None;
        self.cover_key = self.cover_key.wrapping_add(1);
        self.accent = library::dominant(t.cover.as_deref()).into_color32();
        self.window_title = format!("{} — {}", t.title, t.artist);
        self.save_state();
    }

    fn rebuild_karaoke(&mut self) {
        let ana = self.eng.analysis();
        self.karaoke_lines = self.lyrics.lines.clone();
        if self.s.karaoke {
            for l in self.karaoke_lines.iter_mut() {
                if !l.real {
                    l.spans = lyrics::audio_words(l, ana.as_deref());
                }
            }
        }
    }

    fn play_from_list(&mut self, ti: usize) {
        self.cur = Some(ti);
        self.rebuild_order();
        self.play_track(ti);
    }

    fn toggle(&mut self) {
        if self.cur.is_none() {
            let visible: Vec<usize> = self.tracks.iter().enumerate().filter(|(_, t)| !t.hidden).map(|(i, _)| i).collect();
            if let Some(&first) = visible.first() { self.play_from_list(first); return; }
            return;
        }
        if self.eng.want_play() { self.eng.pause(); } else { self.eng.play(); }
    }

    fn next(&mut self, auto: bool) {
        if self.tracks.is_empty() {
            return;
        }
        // repeat-one: restart current track
        if auto && self.s.repeat == 2 {
            self.eng.seek(0.0);
            self.eng.play();
            return;
        }
        if self.order.is_empty() {
            return;
        }
        let pos = self.cur.and_then(|c| self.order.iter().position(|&x| x == c)).unwrap_or(0);
        let mut n = pos + 1;
        if n >= self.order.len() {
            if self.s.repeat == 1 || !auto {
                if self.s.shuffle {
                    self.rebuild_order();
                }
                n = 0;
            } else {
                self.eng.pause();
                return;
            }
        }
        self.play_track(self.order[n]);
    }

    fn prev(&mut self) {
        if self.tracks.is_empty() {
            return;
        }
        if self.eng.position() > 3.0 {
            self.eng.seek(0.0);
            return;
        }
        if self.order.is_empty() { return; }
        let pos = self.cur.and_then(|c| self.order.iter().position(|&x| x == c)).unwrap_or(0);
        let prev = if pos > 0 { self.order[pos - 1] } else { *self.order.last().unwrap() };
        self.play_track(prev);
    }

    fn set_shuffle(&mut self) {
        self.s.shuffle = !self.s.shuffle;
        self.rebuild_order();
    }

    fn cycle_repeat(&mut self) {
        self.s.repeat = (self.s.repeat + 1) % 3;
    }

    fn vol_set(&mut self, v: f32) {
        self.s.volume = v.clamp(0.0, 100.0);
        self.eng.set_volume((self.s.volume / 100.0).powi(2));
    }

    fn toggle_mute(&mut self) {
        self.eng.set_muted(!self.eng.muted());
    }

    fn save_state(&self) {
        let _ = save_state(&self.state_path, &self.s);
    }

    fn handle_hotkeys(&mut self, ctx: &egui::Context) {
        // Global hotkeys
        if let Some(mgr) = &self.hotkeys {
            let _ = mgr;
            while let Ok(ev) = global_hotkey::GlobalHotKeyEvent::receiver().try_recv() {
                if ev.state == global_hotkey::HotKeyState::Pressed {
                    match ev.id {
                        id if id == HOTKEY_PLAYPAUSE => self.toggle(),
                        id if id == HOTKEY_NEXT => self.next(false),
                        id if id == HOTKEY_PREV => self.prev(),
                        id if id == HOTKEY_STOP => { self.eng.pause(); self.eng.seek(0.0); }
                        _ => {}
                    }
                }
            }
        }

        let input = ctx.input(|i| i.clone());
        let focused = ctx.memory(|m| m.focused().is_some());
        if !focused {
            let ctrl = input.modifiers.ctrl;
            if input.key_pressed(egui::Key::Space) { self.toggle(); }
            if input.key_pressed(egui::Key::M) { self.toggle_mute(); }
            if input.key_pressed(egui::Key::S) { self.set_shuffle(); }
            if input.key_pressed(egui::Key::R) { self.cycle_repeat(); }
            if input.key_pressed(egui::Key::C) { self.s.cover_bg = !self.s.cover_bg; }
            if input.key_pressed(egui::Key::F11) || (input.key_pressed(egui::Key::F) && !ctrl) { self.toggle_imm(ctx); }
            if input.key_pressed(egui::Key::Escape) && self.imm { self.toggle_imm(ctx); }
            if input.key_pressed(egui::Key::N) { self.next(false); }
            if input.key_pressed(egui::Key::P) { self.prev(); }
            // volume: up/down on Now Playing; ctrl+up/down anywhere
            let vol_page = self.page == Page::NowPlaying;
            if (vol_page && input.key_pressed(egui::Key::ArrowUp)) || (ctrl && input.key_pressed(egui::Key::ArrowUp)) { self.vol_set(self.s.volume + 5.0); }
            if (vol_page && input.key_pressed(egui::Key::ArrowDown)) || (ctrl && input.key_pressed(egui::Key::ArrowDown)) { self.vol_set(self.s.volume - 5.0); }
            // ctrl+arrows track
            if ctrl && input.key_pressed(egui::Key::ArrowRight) { self.next(false); }
            if ctrl && input.key_pressed(egui::Key::ArrowLeft) { self.prev(); }
            if ctrl && input.key_pressed(egui::Key::O) && let Some(paths) = rfd::FileDialog::new().add_filter("Audio", library::EXTS).pick_files() { self.add_paths(paths); }
            if ctrl && input.key_pressed(egui::Key::F) { self.page = Page::Songs; }
            if ctrl && input.key_pressed(egui::Key::Comma) { self.page = Page::Settings; }

            // ←/→ tap = track; hold 280ms = scrub with acceleration (FlatPlayer `arrow`)
            if !ctrl && self.page != Page::Songs {
                let left = input.key_pressed(egui::Key::ArrowLeft);
                let right = input.key_pressed(egui::Key::ArrowRight);
                let down_l = input.key_down(egui::Key::ArrowLeft);
                let down_r = input.key_down(egui::Key::ArrowRight);
                let rel_l = input.key_released(egui::Key::ArrowLeft);
                let rel_r = input.key_released(egui::Key::ArrowRight);
                if left && self.arrow_dir != 1 && self.hold_since.is_none() { self.arrow_dir = -1; self.hold_since = Some(self.time_now); self.scrubbing_rate = false; }
                if right && self.arrow_dir != -1 && self.hold_since.is_none() { self.arrow_dir = 1; self.hold_since = Some(self.time_now); self.scrubbing_rate = false; }
                if let Some(t0) = self.hold_since {
                    let d = self.arrow_dir as f32;
                    let held = self.time_now - t0;
                    if held >= 0.28 { self.scrubbing_rate = true; }
                    if self.scrubbing_rate && (d < 0.0 && down_l || d > 0.0 && down_r) {
                        let sp = (4.0 + (held - 0.28) * 7.0).min(24.0);
                        self.eng.set_rate(d * sp);
                        if !self.eng.want_play() { let p = self.eng.position(); self.eng.seek((p + d * sp * self.dt).max(0.0)); }
                    }
                }
                let rel = (rel_l && self.arrow_dir == -1) || (rel_r && self.arrow_dir == 1);
                if rel {
                    if self.scrubbing_rate { self.eng.set_rate(1.0); } else if self.arrow_dir > 0 { self.next(false); } else if self.arrow_dir < 0 { self.prev(); }
                    self.scrubbing_rate = false; self.hold_since = None; self.arrow_dir = 0;
                }
            }
        }
    }

        fn toggle_imm(&mut self, ctx: &egui::Context) {
        // Veil darkening underlay (160ms in -> swap -> 320ms out); reduce_motion -> instant
        self.veil = if self.s.reduce_motion { 0.0 } else { 1.0 };
        let on = !self.imm;
        self.imm = on;
        self.page = Page::NowPlaying;
        self.was_max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(on));
        ctx.send_viewport_cmd(egui::ViewportCommand::CursorVisible(true));
        // bar slide-in
        self.bar_vis = 1.0;
        self.idle_since = self.time_now;
    }
}

// global hotkey ids
const HOTKEY_PLAYPAUSE: u32 = 1;
const HOTKEY_NEXT: u32 = 2;
const HOTKEY_PREV: u32 = 3;
const HOTKEY_STOP: u32 = 4;

fn register_hotkeys() -> Option<global_hotkey::GlobalHotKeyManager> {
    use global_hotkey::hotkey::{Code, HotKey};
    let mgr = global_hotkey::GlobalHotKeyManager::new().ok()?;
    let keys = [
        HotKey::new(None, Code::MediaPlayPause),
        HotKey::new(None, Code::MediaTrackNext),
        HotKey::new(None, Code::MediaTrackPrevious),
        HotKey::new(None, Code::MediaStop),
    ];
    for k in keys {
        let _ = mgr.register(k);
    }
    Some(mgr)
}

fn shuffle(v: &mut [usize], keep_first: Option<usize>) {
    // Fisher-Yates with a simple LCG (no external rand dependency).
    let mut seed = 0x9E3779B97F4A7C15u64;
    let n = v.len();
    for i in (1..n).rev() {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let j = (seed >> 33) as usize % (i + 1);
        v.swap(i, j);
    }
    if let Some(k) = keep_first
        && let Some(pos) = v.iter().position(|&x| x == k) {
            v.swap(0, pos);
        }
}

fn state_path() -> PathBuf {
    let base = std::env::var("APPDATA").map(PathBuf::from).unwrap_or_else(|_| {
        std::env::var("HOME").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("."))
    });
    let dir = base.join("Marble");
    let _ = std::fs::create_dir_all(&dir);
    dir.join("state.json")
}

fn load_state(p: &Path) -> S {
    // Import from old FlatPlayer/state.json if Marble has no state yet.
    let mut s = std::fs::read_to_string(p)
        .ok()
        .and_then(|t| serde_json::from_str::<S>(&t).ok())
        .unwrap_or_default();
    if !p.exists()
        && let Ok(old) = std::env::var("APPDATA") {
            let oldp = PathBuf::from(old).join("FlatPlayer").join("state.json");
            if let Ok(t) = std::fs::read_to_string(oldp)
                && let Ok(old_s) = serde_json::from_str::<serde_json::Value>(&t) {
                    s.import_old(&old_s);
                }
        }
    s
}

fn save_state(p: &Path, s: &S) -> anyhow::Result<()> {
    let txt = serde_json::to_string_pretty(s)?;
    std::fs::write(p, txt)?;
    Ok(())
}

impl S {
    fn import_old(&mut self, v: &serde_json::Value) {
        if let Some(x) = v.get("theme").and_then(|x| x.as_u64()) { self.theme = x as u8; }
        if let Some(x) = v.get("reduce_motion").and_then(|x| x.as_bool()) { self.reduce_motion = x; }
        if let Some(x) = v.get("viz").and_then(|x| x.as_u64()) { self.viz = x as u32; }
        if let Some(x) = v.get("preset").and_then(|x| x.as_str()) { self.preset = x.to_string(); }
        if let Some(x) = v.get("bass").and_then(|x| x.as_f64()) { self.bass = x as f32; }
        if let Some(x) = v.get("treble").and_then(|x| x.as_f64()) { self.treble = x as f32; }
        if let Some(x) = v.get("mid").and_then(|x| x.as_f64()) { self.mid = x as f32; }
        if let Some(x) = v.get("surround").and_then(|x| x.as_f64()) { self.surround = x as f32; }
        if let Some(x) = v.get("dyn").and_then(|x| x.as_f64()) { self.dyn_amount = x as f32; }
        if let Some(x) = v.get("soft").and_then(|x| x.as_bool()) { self.soft = x; }
        if let Some(x) = v.get("cross").and_then(|x| x.as_bool()) { self.cross = x; }
        if let Some(x) = v.get("karaoke").and_then(|x| x.as_bool()) { self.karaoke = x; }
        if let Some(x) = v.get("offset").and_then(|x| x.as_i64()) { self.offset = x as i32; }
        if let Some(x) = v.get("volume").and_then(|x| x.as_f64()) { self.volume = x as f32; }
        if let Some(x) = v.get("shuffle").and_then(|x| x.as_bool()) { self.shuffle = x; }
        if let Some(x) = v.get("repeat").and_then(|x| x.as_u64()) { self.repeat = x as u32; }
        if let Some(x) = v.get("viz_logic").and_then(|x| x.as_u64()) { self.viz_logic = x as u32; }
        if let Some(x) = v.get("fade").and_then(|x| x.as_bool()) { self.fade = x; }
        if let Some(x) = v.get("cover_bg").and_then(|x| x.as_bool()) { self.cover_bg = x; }
    }
}

trait IntoColor32 {
    fn into_color32(self) -> Color32;
}
impl IntoColor32 for library::Rgb {
    fn into_color32(self) -> Color32 {
        Color32::from_rgb(self.r, self.g, self.b)
    }
}

impl eframe::App for Marble {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.dt = ctx.input(|i| i.stable_dt).min(0.1);
        let dark = match self.s.theme { 2 => true, 1 => false, _ => ctx.theme() == egui::Theme::Dark };
        self.pal = if dark { theme::DARK } else { theme::LIGHT };
        theme::style(&ctx, self.pal);
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(if self.window_title.is_empty() { "Marble".to_string() } else { self.window_title.clone() }));


        #[cfg(windows)] set_dwm_dark(frame, dark);
        // Keep requesting repaint for animations/visualizer.
        ctx.request_repaint();

        // Bound the cover-texture cache; entries are cheap to rebuild.
        if self.cover_cache.len() > 512 {
            self.cover_cache.clear();
        }

        // cover_bg crossfade cb (450ms in original; reduce_motion -> instant)
        let cb_target = if self.s.cover_bg { 1.0 } else { 0.0 };
        if self.s.reduce_motion { self.cb = cb_target; } else { self.cb += (cb_target - self.cb) * (1.0 - (-8.0 * self.dt).exp()); }

        // time for animations
        self.time_now += self.dt;
        // veil decay (320ms out)
        if self.veil > 0.0 { self.veil = (self.veil - self.dt / if self.s.reduce_motion { 0.001 } else { 0.32 }).max(0.0); }

        // Tick / auto-next
        if self.eng.finished() {
            self.next(true);
        }

        self.handle_hotkeys(&ctx);

        // Visualizer feed (see FlatPlayer `Viz.feed`)
        let frame = self.analyzer.frame(&self.eng, self.s.viz_logic);
        let dt = self.dt;
        let reduce = self.s.reduce_motion;
        let logic = self.s.viz_logic;
        feed_viz(&mut self.viz6, &mut self.viz_spec, &mut self.viz_wave, frame.as_ref(), dt, reduce, logic);

        // re-align karaoke once full-track analysis is ready
        if self.s.karaoke && !self.aligned_karaoke && self.eng.analysis().is_some() {
            self.rebuild_karaoke();
            self.aligned_karaoke = true;
        }

        let pal = self.pal();

        if self.imm {
            self.draw_immersive(ui, pal);
            // Fullscreen veil overlay
            let full = ctx.viewport_rect();
            // veil: darkening underlay fades out after swap (Veil 160ms->320ms); reduce_motion -> instant
            let full2 = full;
            egui::Area::new(egui::Id::unique("veil"))
                .fixed_pos(full2.min)
                .order(egui::Order::Foreground)
                .show(&ctx, |ui| {
                    ui.set_min_size(full2.size());
                    ui.painter().rect_filled(full2, egui::CornerRadius::ZERO, Color32::from_black_alpha((self.veil.clamp(0.0,1.0) * 255.0) as u8));
                });
            // bar_vis / idle
            return;
        }

        // Bottom bar spans the full window width (FlatPlayer: bar at x=0, width=root).
        egui::Panel::bottom("bar")
            .exact_size(theme::BARH)
            .resizable(false)
            .frame(egui::Frame::NONE.fill(pal.bar))
            .show(ui, |ui| self.draw_bar(ui, pal));

        // Sidebar
        egui::Panel::left("nav")
            .exact_size(theme::SIDEW)
            .resizable(false)
            .frame(egui::Frame::NONE.fill(pal.side))
            .show(ui, |ui| self.draw_nav(ui, pal));

        // Central
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(pal.bg))
            .show(ui, |ui| self.draw_page(ui, pal));
    }

    fn on_exit(&mut self) {
        self.save_state();
    }
}

impl Marble {
    fn draw_nav(&mut self, ui: &mut egui::Ui, pal: Palette) {
        let full = ui.max_rect();
        let painter = ui.painter_at(full);
        painter.rect_filled(full, egui::CornerRadius::ZERO, pal.side);
        painter.line_segment([egui::Pos2::new(full.right() - 1.0, full.top()), egui::Pos2::new(full.right() - 1.0, full.bottom())], egui::Stroke::new(1.0, pal.sep));
        let w = full.width(); let h = full.height(); let rm = self.s.reduce_motion;
        let mut pending_page: Option<Page> = None; let mut pending_add = false;

        // build rects (FlatPlayer `Nav.rects`)
        struct Item { kind: u8, label: &'static str, glyph: &'static str, page: Option<Page>, y: f32 }
        let mut items: Vec<Item> = Vec::new();
        let mut y = 22.0;
        // header 0
        items.push(Item { kind: 0, label: "Медиатека", glyph: "", page: None, y }); y += 24.0;
        items.push(Item { kind: 1, label: "Песни", glyph: theme::icons::NOTE, page: Some(Page::Songs), y }); y += 38.0;
        items.push(Item { kind: 1, label: "Альбомы", glyph: theme::icons::ALBUM, page: Some(Page::Albums), y }); y += 38.0;
        items.push(Item { kind: 0, label: "Воспроизведение", glyph: "", page: None, y: y + 10.0 }); y = y + 10.0 + 24.0;
        items.push(Item { kind: 1, label: "Сейчас играет", glyph: theme::icons::PLAY, page: Some(Page::NowPlaying), y });
        // bottom buttons
        let by0 = h - 14.0 - 38.0 * 2.0;
        items.push(Item { kind: 2, label: "Добавить музыку", glyph: theme::icons::ADD, page: None, y: by0 });
        items.push(Item { kind: 2, label: "Настройки", glyph: theme::icons::GEAR, page: Some(Page::Settings), y: by0 + 38.0 });

        let rect_of = |it: &Item, w: f32| -> egui::Rect {
            match it.kind {
                0 => egui::Rect::from_min_size(egui::Pos2::new(full.left() + 18.0, full.top() + it.y), egui::vec2(w - 36.0, 22.0)),
                _ => egui::Rect::from_min_size(egui::Pos2::new(full.left() + 10.0, full.top() + it.y), egui::vec2(w - 20.0, 36.0)),
            }
        };

        // current page row
        let cur_page = self.page;
        let sel_idx = items.iter().position(|it| it.page == Some(cur_page));
        let sy_target = sel_idx.map(|i| items[i].y).unwrap_or(22.0);
        let sy = if rm { sy_target } else { ui.ctx().animate_value_with_time(egui::Id::unique("nav_sy"), sy_target, 0.26) };

        // paint sliding selection pill first
        painter.add(egui::Shape::convex_polygon(squircle(egui::Rect::from_min_size(egui::Pos2::new(full.left() + 10.0, full.top() + sy), egui::vec2(w - 20.0, 36.0)), 8.0), pal.sel, egui::Stroke::NONE));

        // reserve full area then render
        ui.allocate_ui_with_layout(full.size(), egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.set_min_size(full.size());
            for (k, it) in items.iter().enumerate() {
                let rc = rect_of(it, w);
                let resp = ui.allocate_rect(rc, egui::Sense::click());
                let p = ui.painter_at(rc);
                if it.kind == 0 {
                    p.text(egui::Pos2::new(rc.left(), rc.center().y), egui::Align2::LEFT_CENTER, it.label, egui::FontId::new(12.0, theme::font_family_semibold()), pal.label2);
                    continue;
                }
                let on = it.page == Some(cur_page);
                let hov = resp.hovered() && !on;
                if hov { p.add(egui::Shape::convex_polygon(squircle(rc, 8.0), pal.hover, egui::Stroke::NONE)); }
                let accent_glyph = on || it.kind == 2;
                p.text(egui::Pos2::new(rc.left() + 10.0 + 13.0, rc.center().y), egui::Align2::CENTER_CENTER, it.glyph, egui::FontId::new(15.0, theme::font_family_icons()), if accent_glyph { pal.accent } else { pal.label2 });
                p.text(egui::Pos2::new(rc.left() + 44.0, rc.center().y), egui::Align2::LEFT_CENTER, it.label, egui::FontId::new(14.0, if on { theme::font_family_semibold() } else { theme::font_family_ui() }), pal.label);
                if resp.clicked() {
                    if it.kind == 2 && it.page.is_none() { pending_add = true; } else if let Some(pg) = it.page { pending_page = Some(pg); }
                }
                let _ = k;
            }
        });

        if let Some(pg) = pending_page { self.page = pg; }
        if pending_add { if let Some(paths) = rfd::FileDialog::new().add_filter("Audio", library::EXTS).pick_files() { self.add_paths(paths); } else if let Some(p) = rfd::FileDialog::new().pick_folder() { self.add_paths(vec![p]); } }
    }
    fn draw_page(&mut self, ui: &mut egui::Ui, pal: Palette) {
        match self.page {
            Page::Songs => self.draw_songs(ui, pal),
            Page::Albums => self.draw_albums(ui, pal),
            Page::NowPlaying => self.draw_now_playing(ui, pal),
            Page::Settings => self.draw_settings(ui, pal),
        }
    }

    fn draw_songs(&mut self, ui: &mut egui::Ui, pal: Palette) {
        // header: title 32 bold + count + search (240x32)
        let q = self.search.trim().to_lowercase();
        let n_all = self.tracks.iter().filter(|t| !t.hidden).count() as i64;
        let visible: Vec<usize> = self.tracks.iter().enumerate()
            .filter(|(_, t)| !t.hidden && (q.is_empty() || t.search_key.contains(&q)))
            .map(|(i, _)| i).collect();

        ui.add_space(28.0);
        ui.horizontal(|ui| {
            ui.add_space(24.0);
            ui.vertical(|ui| {
                ui.label(RichText::new("Песни").font(FontId::new(32.0, theme::font_family_bold())).color(pal.label));
                if n_all > 0 {
                    ui.label(RichText::new(format!("{} {}", n_all, util::plural(n_all, "композиция", "композиции", "композиций"))).font(FontId::new(13.0, theme::font_family_ui())).color(pal.label2));
                }
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(24.0);
                let (rect, _) = ui.allocate_exact_size(egui::vec2(240.0, 32.0), egui::Sense::hover());
                let p = ui.painter_at(rect);
                p.add(egui::Shape::rect_filled(rect, egui::CornerRadius::same(8), pal.fill));
                p.text(egui::Pos2::new(rect.left() + 10.0, rect.center().y), egui::Align2::LEFT_CENTER, theme::icons::SEARCH, egui::FontId::new(12.0, theme::font_family_icons()), pal.label2);
                let mut te = egui::TextEdit::singleline(&mut self.search).desired_width(200.0).margin(egui::Margin::symmetric(8, 4)).hint_text("\u{41F}\u{43E}\u{438}\u{441}\u{43A}");
                te = te.frame(egui::Frame::NONE);
                let inner = egui::Rect::from_min_max(egui::Pos2::new(rect.left() + 28.0, rect.top() + 1.0), egui::Pos2::new(rect.right() - 6.0, rect.bottom() - 1.0));
                ui.put(inner.translate(egui::vec2(0.0, 4.0)), te);
            });
        });
        ui.add_space(14.0);

        if visible.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space(60.0);
                ui.label(RichText::new(theme::icons::NOTE).font(FontId::new(44.0, theme::font_family_icons())).color(pal.label3));
                ui.add_space(6.0);
                ui.label(RichText::new("Здесь пока нет музыки").font(FontId::new(20.0, theme::font_family_semibold())).color(pal.label));
                ui.label(RichText::new("Добавьте файлы или папку — либо перетащите их в окно").font(FontId::new(14.0, theme::font_family_ui())).color(pal.label2));
                ui.add_space(10.0);
                if ui.add(egui::Button::new(RichText::new("Добавить музыку").color(pal.label)).fill(pal.accent)).clicked() {
                    if let Some(paths) = rfd::FileDialog::new().add_filter("Audio", library::EXTS).pick_files() { self.add_paths(paths); }
                    else if let Some(p) = rfd::FileDialog::new().pick_folder() { self.add_paths(vec![p]); }
                }
            });
            return;
        }

        let now = self.eng.position();
        let want_play = self.eng.want_play();
        let ctx = ui.ctx().clone();
        let mut pending_play: Option<usize> = None;
        let mut pending_hide: Option<usize> = None;

        egui::ScrollArea::vertical().show(ui, |ui| {
            let total_w = ui.available_width();
            for &ti in &visible {
                let (title, artist, album, dur) = {
                    let t = &self.tracks[ti];
                    (t.title.clone(), t.artist.clone(), t.album.clone(), t.duration)
                };
                let playing = self.cur == Some(ti);
                let row_h = 56.0;
                let (rect, resp) = ui.allocate_exact_size(egui::vec2((total_w - 16.0).max(1.0), row_h), egui::Sense::click());
                let row = rect.shrink2(egui::vec2(8.0, 2.0));
                let p = ui.painter_at(rect);
                let hv = if self.s.reduce_motion { if resp.hovered() { 1.0 } else { 0.0 } } else { ui.ctx().animate_bool_with_time(egui::Id::unique(("song_hv", ti)), resp.hovered(), 0.12) };
                let hv = hv.clamp(0.0, 1.0);
                if resp.clicked_by(egui::PointerButton::Secondary) {
                    // context menu marker: select
                }
                if resp.double_clicked() { pending_play = Some(ti); }
                // right-click -> play (context menu simplified to select; see context_menu below)
                resp.context_menu(|ui| {
                    if ui.button("Воспроизвести").clicked() { pending_play = Some(ti); ui.close(); }
                    ui.separator();
                    if ui.button("Убрать из медиатеки").clicked() { pending_hide = Some(ti); ui.close(); }
                });
                if playing { convex(&p, squircle(row, 8.0), pal.sel); }
                else if hv > 0.0 { convex(&p, squircle(row, 8.0), util::alpha(pal.hover, hv)); }

                // art 40x40 squircle 6
                let ar = egui::Rect::from_min_size(egui::Pos2::new(rect.left() + 20.0, rect.top() + 8.0), egui::vec2(40.0, 40.0));
                if let Some(id) = self.pix(&ctx, ti, 40) {
                    draw_tex_rounded(&p, ar, id, 6.0);
                } else {
                    convex(&p, squircle(ar, 6.0), if pal.dark { Color32::from_rgb(0x2C,0x2C,0x2E) } else { pal.card });
                    p.text(ar.center(), egui::Align2::CENTER_CENTER, theme::icons::NOTE, egui::FontId::new(40.0 * 0.3, theme::font_family_icons()), pal.label3);
                }
                // now-playing overlay + animated bars
                if playing || hv > 0.0 {
                    convex(&p, squircle(ar, 6.0), Color32::from_black_alpha(if playing { 120 } else { (110.0 * hv) as u8 }));
                    if playing && want_play {
                        let phase = ui.ctx().input(|i| i.time) as f32;
                        for k in 0..4 {
                            let h = 6.0 + 14.0 * (phase * (4.0 + k as f32 * 1.3) + k as f32).sin().abs();
                            let bar = egui::Rect::from_min_size(egui::Pos2::new(ar.left() + 7.0 + k as f32 * 7.0, ar.center().y + 12.0 - h), egui::vec2(4.0, h));
                            p.add(egui::Shape::rect_filled(bar, egui::CornerRadius::same(2), Color32::WHITE));
                        }
                    } else {
                        let op = if playing { 1.0 } else { hv };
                        p.text(ar.center(), egui::Align2::CENTER_CENTER, theme::icons::PLAY, egui::FontId::new(14.0, theme::font_family_icons()), Color32::from_white_alpha((op * 255.0) as u8));
                    }
                }

                // text columns
                let total = rect.width() - 140.0;
                let x = rect.left() + 76.0;
                let title_color = if playing { pal.accent } else { pal.label };
                p.text(egui::Pos2::new(x, rect.top() + 8.0), egui::Align2::LEFT_TOP, truncate(&title, (total * 0.46) as usize / 7 + 1), egui::FontId::new(14.0, theme::font_family_semibold()), title_color);
                p.text(egui::Pos2::new(x, rect.top() + 27.0), egui::Align2::LEFT_TOP, truncate(&artist, (total * 0.46) as usize / 7 + 1), egui::FontId::new(13.0, theme::font_family_ui()), pal.label2);
                p.text(egui::Pos2::new(x + (total * 0.5), rect.top() + 24.0), egui::Align2::LEFT_TOP, truncate(&album, (total * 0.42) as usize / 7 + 1), egui::FontId::new(13.0, theme::font_family_ui()), pal.label2);
                p.text(egui::Pos2::new(rect.right() - 28.0, rect.center().y), egui::Align2::RIGHT_CENTER, util::fmt(dur), egui::FontId::new(13.0, theme::font_family_ui()), pal.label3);
                // separator
                p.line_segment([egui::Pos2::new(x, rect.bottom()), egui::Pos2::new(rect.right() - 20.0, rect.bottom())], egui::Stroke::new(1.0, pal.sep));
                let _ = now;
            }
        });

        if let Some(ti) = pending_play { self.play_from_list(ti); }
        if let Some(ti) = pending_hide && ti < self.tracks.len() { self.tracks[ti].hidden = true; self.rebuild_order(); }
    }

    fn draw_albums(&mut self, ui: &mut egui::Ui, pal: Palette) {
        ui.add_space(28.0);
        ui.horizontal(|ui| { ui.add_space(24.0); ui.label(RichText::new("Альбомы").font(FontId::new(32.0, theme::font_family_bold())).color(pal.label)); });
        ui.add_space(14.0);
        // albums keyed by (album, artist)
        let mut albums: Vec<(String, String, usize, usize)> = Vec::new();
        for (i, t) in self.tracks.iter().enumerate() {
            if t.hidden { continue; }
            if let Some(a) = albums.iter_mut().find(|a| a.0 == t.album && a.1 == t.artist) { a.2 += 1; }
            else { albums.push((t.album.clone(), t.artist.clone(), 1, i)); }
        }
        let ctx = ui.ctx().clone();
        let mut pending_album: Option<usize> = None;
        let mut pending_search: Option<String> = None;
        let rm = self.s.reduce_motion;
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.add_space(4.0);
            let cols = ((ui.available_width() - 24.0) / 204.0).floor().max(1.0) as usize;
            egui::Grid::new("albums").num_columns(cols).spacing([4.0, 4.0]).min_col_width(200.0).show(ui, |ui| {
                for (k, (name, artist, _count, first)) in albums.iter().enumerate() {
                    let cell = egui::vec2(200.0, 246.0);
                    let (rect, resp) = ui.allocate_exact_size(cell, egui::Sense::click());
                    let hv = if rm { if resp.hovered() { 1.0 } else { 0.0 } } else { ui.ctx().animate_bool_with_time(egui::Id::unique(("alb_hv", k)), resp.hovered(), 0.12).clamp(0.0,1.0) };
                    let p = ui.painter().clone();
                    let center = egui::Pos2::new(rect.center().x, rect.top() + 8.0 + 88.0);
                    // hover scale 1.035
                    let sc = 1.0 + 0.035 * hv;
                    let cover_s = egui::Rect::from_center_size(center, egui::vec2(176.0 * sc, 176.0 * sc));
                    // paint on a transformed painter
                    let ps = p.with_clip_rect(cover_s.expand(4.0));
                    if let Some(id) = self.pix(&ctx, *first, 176) { draw_tex_rounded(&ps, cover_s, id, 17.0); }
                    else { ps.add(egui::Shape::convex_polygon(squircle(cover_s, 17.0), pal.card, egui::Stroke::NONE)); ps.text(center, egui::Align2::CENTER_CENTER, theme::icons::ALBUM, egui::FontId::new(44.0, theme::font_family_icons()), pal.label3); }
                    if hv > 0.0 {
                        convex(&p, squircle(cover_s, 17.0), Color32::from_black_alpha((80.0 * hv) as u8));
                        p.circle_filled(center, 26.0 * (0.85 + 0.15 * hv), Color32::from_rgba_unmultiplied(255,255,255, (235.0 * hv) as u8));
                        p.text(center, egui::Align2::CENTER_CENTER, theme::icons::PLAY, egui::FontId::new(18.0, theme::font_family_icons()), Color32::from_rgba_unmultiplied(0x1C,0x1C,0x1E, (hv*255.0) as u8));
                    }
                    // title + artist
                    let tx = rect.left() + 12.0;
                    p.text(egui::Pos2::new(tx, rect.top() + 198.0), egui::Align2::LEFT_TOP, truncate(name, 22), egui::FontId::new(14.0, theme::font_family_semibold()), pal.label);
                    p.text(egui::Pos2::new(tx, rect.top() + 216.0), egui::Align2::LEFT_TOP, truncate(artist, 24), egui::FontId::new(13.0, theme::font_family_ui()), pal.label2);
                    // click on play circle -> play album; else filter songs
                    let on_circle = resp.interact_pointer_pos().map(|q| (q - center).length() <= 30.0).unwrap_or(false);
                    if resp.clicked() {
                        if on_circle { pending_album = Some(*first); }
                        else { pending_search = Some(name.clone()); }
                    }
                    let _ = p;
                    if (k + 1) % cols == 0 { ui.end_row(); }
                }
            });
            ui.add_space(16.0);
        });
        if let Some(ti) = pending_album { let name = albums.iter().find(|a| a.3 == ti).map(|a| a.0.clone()).unwrap_or_default(); self.play_album(&name); }
        if let Some(name) = pending_search { self.search = name; self.page = Page::Songs; }
    }

    fn play_album(&mut self, name: &str) {
        let ids: Vec<usize> = self.tracks.iter().enumerate().filter(|(_, t)| t.album == name && !t.hidden).map(|(i, _)| i).collect();
        if let Some(&first) = ids.first() { self.order = ids; self.cur = Some(first); self.play_track(first); }
    }
    fn draw_now_playing(&mut self, ui: &mut egui::Ui, _pal: Palette) {
        let pal = theme::DARK;
        let track = self.cur.and_then(|i| self.tracks.get(i)).cloned();
        self.draw_cover_bg(ui, pal);
        self.ensure_cover_tex(ui.ctx());

        let full = ui.max_rect();
        // _np_page: contentsMargins(56, 40, 40, 28), spacing 40, left 4 / right 6
        let content = egui::Rect::from_min_max(
            egui::Pos2::new(full.left() + 56.0, full.top() + 40.0),
            egui::Pos2::new(full.right() - 40.0, full.bottom() - 28.0),
        );
        let gap = 40.0;
        let left_w = ((content.width() - gap) * 0.4).clamp(120.0, 480.0);
        let right_w = (content.width() - gap - left_w).max(80.0);
        let left = egui::Rect::from_min_size(content.min, egui::vec2(left_w, content.height()));
        let right = egui::Rect::from_min_size(
            egui::Pos2::new(left.right() + gap, content.top()),
            egui::vec2(right_w, content.height()),
        );

        let op = (1.0 - self.cb).clamp(0.0, 1.0);
        let interactive = self.cb < 0.5;

        let Some(t) = track else {
            let p = ui.painter_at(full);
            p.text(full.center(), egui::Align2::CENTER_CENTER, "Ничего не играет", FontId::new(22.0, theme::font_family_semibold()), Color32::from_white_alpha(120));
            return;
        };

        let p = ui.painter_at(full);

        // ---- left column: art (stretch) + meta row + tinted button ----
        let meta_h = 48.0;
        let btn_h = 34.0;
        let art_h = (left.height() - (18.0 + meta_h + 16.0 + btn_h)).max(60.0);
        let side = left.width().min(art_h);
        let scale = if self.s.reduce_motion {
            if self.eng.want_play() { 1.0 } else { 0.84 }
        } else {
            0.84 + 0.16 * ui.ctx().animate_bool_with_time(egui::Id::unique("art_scale"), self.eng.want_play(), 0.42)
        };
        let art_center = egui::Pos2::new(left.center().x, left.top() + art_h / 2.0);
        let art = egui::Rect::from_center_size(art_center, Vec2::splat(side * scale));
        for (i, a) in [(3u8, 14u8), (2, 18), (1, 22)] {
            let sh = egui::Rect::from_min_max(
                egui::Pos2::new(art.left() - i as f32 * 2.0, art.top() + side * 0.02),
                egui::Pos2::new(art.right() + i as f32 * 2.0, art.bottom() + i as f32 * 6.0 + side * 0.02),
            );
            p.add(egui::Shape::convex_polygon(util::squircle(sh, 16.0 + i as f32 * 2.0), Color32::from_black_alpha((a as f32 * op) as u8), egui::Stroke::NONE));
        }
        if let Some(tex) = &self.cover_tex {
            draw_tex_rounded_tint(&p, art, tex.id(), 16.0, Color32::from_white_alpha((255.0 * op) as u8));
        } else {
            p.add(egui::Shape::convex_polygon(util::squircle(art, 16.0), Color32::from_rgba_unmultiplied(0x2C, 0x2C, 0x2E, (255.0 * op) as u8), egui::Stroke::NONE));
            p.text(art.center(), egui::Align2::CENTER_CENTER, theme::icons::NOTE, FontId::new(art.width() * 0.3, theme::font_family_icons()), Color32::from_rgba_unmultiplied(0x63, 0x63, 0x66, (255.0 * op) as u8));
        }

        let row_y = left.top() + art_h + 18.0;
        let title_font = FontId::new(22.0, theme::font_family_bold());
        let artist_font = FontId::new(17.0, theme::font_family_ui());
        let viz_r = egui::Rect::from_min_size(egui::Pos2::new(left.right() - 52.0, row_y + (meta_h - 32.0) / 2.0), egui::vec2(52.0, 32.0));
        let text_w = (left.width() - 52.0 - 8.0).max(20.0);
        let title = elide_ui(ui, &t.title, &title_font, text_w);
        let artist = elide_ui(ui, &t.artist, &artist_font, text_w);
        p.text(egui::Pos2::new(left.left(), row_y), egui::Align2::LEFT_TOP, title, title_font, util::alpha(pal.label, op));
        p.text(egui::Pos2::new(left.left(), row_y + 27.0), egui::Align2::LEFT_TOP, artist, artist_font, Color32::from_rgba_unmultiplied(255, 255, 255, (170.0 * op) as u8));
        draw_viz(&p, viz_r, self.s.viz, Color32::from_white_alpha((255.0 * op) as u8), &self.viz6, &self.viz_spec, &self.viz_wave);

        let btn_text = "Загрузить текст";
        let bf = FontId::new(13.0, theme::font_family_semibold());
        let bw = ui.painter().layout_no_wrap(btn_text.to_string(), bf.clone(), Color32::WHITE).rect.width() + 36.0;
        let brect = egui::Rect::from_min_size(egui::Pos2::new(left.left(), row_y + meta_h + 16.0), egui::vec2(bw, btn_h));
        let mut bclick = false;
        let mut bhover = false;
        if interactive {
            let bresp = ui.interact(brect, egui::Id::unique("load_lrc"), Sense::click());
            bclick = bresp.clicked();
            bhover = bresp.hovered();
        }
        let tint = if bhover { 62.0 } else { 36.0 };
        p.add(egui::Shape::convex_polygon(util::squircle(brect, btn_h / 2.0), Color32::from_rgba_unmultiplied(255, 255, 255, (tint * op) as u8), egui::Stroke::NONE));
        p.text(brect.center(), egui::Align2::CENTER_CENTER, btn_text, bf, Color32::from_white_alpha((255.0 * op) as u8));
        if bclick
            && let Some(f) = rfd::FileDialog::new().add_filter("Lyrics", &["lrc", "txt"]).pick_file()
                && let Some(i) = self.cur
                    && i < self.tracks.len() {
                        self.tracks[i].lyrics = library::read_text(&f);
                        self.lyrics = lyrics::parse_lyrics(&self.tracks[i].lyrics.clone());
                        self.aligned_karaoke = false;
                        self.lyrics_user = 0.0;
                        self.lyr_f = 0.0;
                        self.lyr_fs = 0.0;
                        self.rebuild_karaoke();
                    }

        // ---- right column: lyrics ----
        let mut lyr_ui = ui.new_child(egui::UiBuilder::new().max_rect(right).layout(egui::Layout::top_down(egui::Align::Min)));
        lyr_ui.set_opacity(op);
        self.draw_lyrics(&mut lyr_ui, pal, interactive);

        if self.s.cover_bg || self.cb > 0.001 {
            self.draw_stage(ui, pal);
        }

        // top-right buttons: fbtn at w-52, cbtn at w-94, y = 14, box 36 (raised above stage)
        let fbtn = egui::Rect::from_min_size(egui::Pos2::new(full.right() - 52.0, full.top() + 14.0), Vec2::splat(36.0));
        let cbtn = egui::Rect::from_min_size(egui::Pos2::new(full.right() - 94.0, full.top() + 14.0), Vec2::splat(36.0));
        if icon_btn_at(ui, pal, fbtn, "np_full", theme::icons::FULL, 16.0, pal.label).clicked() {
            let ctx = ui.ctx().clone();
            self.toggle_imm(&ctx);
        }
        let cc = if self.s.cover_bg { pal.accent } else { pal.label };
        if icon_btn_at(ui, pal, cbtn, "np_cover", theme::icons::PIC, 16.0, cc).clicked() {
            self.s.cover_bg = !self.s.cover_bg;
        }
    }

    fn draw_lyrics(&mut self, ui: &mut egui::Ui, pal: Palette, interactive: bool) {
        let pos = self.eng.position() + self.s.offset as f32 / 1000.0;
        let dur = self.cur.and_then(|i| self.tracks.get(i)).map(|t| t.duration).unwrap_or(0.0).max(1.0);
        let pad = 40.0;
        let rect = ui.max_rect();
        match self.lyrics.kind {
            LyricsKind::None => {
                let p = ui.painter_at(rect);
                p.text(egui::Pos2::new(rect.center().x, rect.center().y - 13.0), egui::Align2::CENTER_CENTER, "Текст недоступен", FontId::new(22.0, theme::font_family_semibold()), Color32::from_white_alpha(190));
                p.text(egui::Pos2::new(rect.center().x, rect.center().y + 20.0), egui::Align2::CENTER_CENTER, "Положите .lrc рядом с файлом или загрузите вручную", FontId::new(14.0, theme::font_family_ui()), Color32::from_white_alpha(110));
            }
            LyricsKind::Plain | LyricsKind::Line => {
                let line_mode = self.lyrics.kind == LyricsKind::Line;
                let lines: &[Line] = if line_mode && self.s.karaoke { &self.karaoke_lines } else { &self.lyrics.lines };
                if lines.is_empty() {
                    return;
                }
                let hgt = rect.height();
                let px = ((rect.width() / 15.0).floor()).clamp(30.0, 54.0);
                let font = FontId::new(px, theme::font_family_bold());
                let tw = (rect.width() - 2.0 * pad).max(120.0);
                let p = ui.painter_at(rect);
                let sense = if interactive { Sense::click() } else { Sense::hover() };
                let resp = ui.interact(rect, egui::Id::unique("lyrics_area"), sense);

                let mut hs: Vec<f32> = Vec::with_capacity(lines.len());
                let mut ys: Vec<f32> = Vec::with_capacity(lines.len());
                let mut y = 0.0f32;
                for l in lines {
                    let g = p.layout(l.text.clone(), font.clone(), Color32::WHITE, tw);
                    let h = g.rect.height().max(1.0);
                    hs.push(h);
                    ys.push(y);
                    y += h + px * 0.8;
                }
                let n = lines.len();
                let dt = ui.ctx().input(|i| i.stable_dt).min(0.1);
                let idx: i32 = if line_mode {
                    let mut k = -1i32;
                    for (i, l) in lines.iter().enumerate() {
                        if l.t <= pos + 0.06 { k = i as i32; } else { break; }
                    }
                    k
                } else {
                    -1
                };
                if line_mode {
                    let tgt = idx.max(0) as f32;
                    if self.s.reduce_motion {
                        self.lyr_f = tgt;
                        self.lyr_fs = tgt;
                    } else {
                        self.lyr_f += (tgt - self.lyr_f) * (1.0 - (-dt * 9.0).exp());
                        self.lyr_fs += (tgt - self.lyr_fs) * (1.0 - (-dt * 5.5).exp());
                    }
                } else {
                    let tgt = ((pos - 0.06 * dur) / (0.88 * dur)).clamp(0.0, 1.0) * (n as f32 - 1.0);
                    if self.s.reduce_motion {
                        self.lyr_f = tgt;
                        self.lyr_fs = tgt;
                    } else {
                        self.lyr_f += (tgt - self.lyr_f) * (1.0 - (-dt * 2.5).exp());
                        self.lyr_fs = self.lyr_f;
                    }
                }

                if resp.hovered() {
                    let dy = ui.ctx().input(|i| i.smooth_scroll_delta.y);
                    if dy.abs() > 0.01 {
                        self.lyrics_user += dy * 0.7;
                        self.last_wheel = self.time_now;
                    }
                }
                if self.time_now - self.last_wheel > 2.5 {
                    self.lyrics_user *= (-dt * 6.0).exp();
                }

                let center = |f: f32| -> f32 {
                    if n == 0 { return 0.0; }
                    let i = (f.floor() as i32).clamp(0, n as i32 - 1) as usize;
                    let j = (i + 1).min(n - 1);
                    let ci = ys[i] + hs[i] / 2.0;
                    let cj = ys[j] + hs[j] / 2.0;
                    ci + (cj - ci) * (f - i as f32)
                };
                let base_i = idx.max(0);
                for i in 0..n {
                    let fi = if line_mode {
                        self.lyr_fs + (self.lyr_f - self.lyr_fs)
                            * if i as i32 <= base_i { 1.0 } else { (-((i as i32 - base_i) as f32) * 0.55).exp() }
                    } else {
                        self.lyr_f
                    };
                    let top = ys[i] + hgt * 0.5 - center(fi) + self.lyrics_user;
                    if top > hgt + 40.0 || top + hs[i] < -40.0 {
                        continue;
                    }
                    let dist = (i as f32 - self.lyr_f).abs();
                    let em = if line_mode { (1.0 - dist).max(0.0) } else { 0.85 };
                    let far = (-(dist - 1.15).max(0.0)).exp();
                    let sc = if line_mode { 0.84 + 0.16 * em } else { 1.0 };
                    let active = line_mode && i as i32 == idx && self.s.karaoke && !lines[i].spans.is_empty();
                    let lop = if line_mode {
                        if active { 0.38 } else { 0.38 * far + 0.62 * em }
                    } else {
                        0.85 * far
                    };
                    let sfont = FontId::new(px * sc, theme::font_family_bold());
                    let gal = p.layout(lines[i].text.clone(), sfont, Color32::WHITE, tw * sc);
                    let gh = gal.rect.height();
                    let cy = top + hs[i] / 2.0;
                    let dp = egui::Pos2::new(rect.left() + pad, cy - gh / 2.0);
                    p.add(egui::Shape::galley_with_override_text_color(dp, gal.clone(), Color32::from_white_alpha((lop.clamp(0.0, 1.0) * 255.0) as u8)));
                    if active {
                        let rects = sweep_rects(&gal, &lines[i].text, &lines[i].spans, pos, dp, rect);
                        for clip in rects {
                            p.with_clip_rect(clip).add(egui::Shape::galley_with_override_text_color(dp, gal.clone(), Color32::WHITE));
                        }
                    }
                }

                if interactive && line_mode && resp.clicked()
                    && let Some(pp) = resp.interact_pointer_pos() {
                        let yy = pp.y - (hgt * 0.5 - center(self.lyr_f) + self.lyrics_user);
                        for i in 0..n {
                            if ys[i] - 14.0 <= yy && yy <= ys[i] + hs[i] + 14.0 {
                                self.eng.seek(lines[i].t);
                                break;
                            }
                        }
                    }
                let _ = pal;
            }
        }
    }

    fn draw_bar(&mut self, ui: &mut egui::Ui, pal: Palette) {
        let track = self.cur.and_then(|i| self.tracks.get(i)).cloned();
        let rm = self.s.reduce_motion;
        let full = ui.max_rect();
        let p = ui.painter_at(full);
        p.line_segment(
            [egui::Pos2::new(full.left(), full.top() + 0.5), egui::Pos2::new(full.right(), full.top() + 0.5)],
            egui::Stroke::new(1.0, pal.sep),
        );

        // Bar: contentsMargins(20, 8, 20, 8), spacing 16
        let top = full.top() + 8.0;
        let inner_h = (full.height() - 16.0).max(0.0);
        let left = egui::Rect::from_min_size(egui::Pos2::new(full.left() + 20.0, top), egui::vec2(320.0, inner_h));
        let mid = egui::Rect::from_min_max(
            egui::Pos2::new(left.right() + 16.0, top),
            egui::Pos2::new(full.right() - 20.0 - 320.0 - 16.0, top + inner_h),
        );
        let right = egui::Rect::from_min_size(egui::Pos2::new(full.right() - 20.0 - 320.0, top), egui::vec2(320.0, inner_h));

        let dur = track.as_ref().map(|t| t.duration).unwrap_or(1.0).max(0.001);
        let pos = self.scrub.unwrap_or_else(|| self.eng.position());
        let frac = (pos / dur).clamp(0.0, 1.0);

        // ---- left: mini art 56 (squircle 7) + title/artist + viz 22x16 ----
        let art = egui::Rect::from_center_size(egui::Pos2::new(left.left() + 28.0, left.center().y), Vec2::splat(56.0));
        let art_resp = ui.interact(art, egui::Id::unique("bar_art"), Sense::click());
        let ctx = ui.ctx().clone();
        if let Some(ti) = self.cur {
            if let Some(id) = self.pix(&ctx, ti, 56) {
                draw_tex_rounded(&p, art, id, 7.0);
            } else {
                p.add(egui::Shape::convex_polygon(util::squircle(art, 7.0), pal.card, egui::Stroke::NONE));
                p.text(art.center(), egui::Align2::CENTER_CENTER, theme::icons::NOTE, FontId::new(18.0, theme::font_family_icons()), pal.label3);
            }
        } else {
            p.add(egui::Shape::convex_polygon(util::squircle(art, 7.0), pal.card, egui::Stroke::NONE));
            p.text(art.center(), egui::Align2::CENTER_CENTER, theme::icons::NOTE, FontId::new(18.0, theme::font_family_icons()), pal.label3);
        }
        if art_resp.clicked() {
            self.page = if self.page == Page::NowPlaying { Page::Songs } else { Page::NowPlaying };
        }

        let tx = left.left() + 56.0 + 12.0;
        let tw = (left.right() - 22.0 - 12.0 - tx).max(40.0);
        let tf = FontId::new(14.0, theme::font_family_semibold());
        let af = FontId::new(12.0, theme::font_family_ui());
        match &track {
            Some(t) => {
                let title = elide_ui(ui, &t.title, &tf, tw);
                let sub = elide_ui(ui, &format!("{} — {}", t.artist, t.album), &af, tw);
                p.text(egui::Pos2::new(tx, left.center().y - 18.0), egui::Align2::LEFT_TOP, title, tf, pal.label);
                p.text(egui::Pos2::new(tx, left.center().y + 1.0), egui::Align2::LEFT_TOP, sub, af, pal.label2);
            }
            None => {
                p.text(egui::Pos2::new(tx, left.center().y - 9.0), egui::Align2::LEFT_TOP, "Не воспроизводится", tf, pal.label);
            }
        }
        let viz_mode = if self.s.viz == 0 || self.s.viz == 1 { self.s.viz } else { 0 };
        let vr = egui::Rect::from_min_size(egui::Pos2::new(left.right() - 22.0, left.center().y - 8.0), egui::vec2(22.0, 16.0));
        draw_viz(&p, vr, viz_mode, pal.label, &self.viz6, &self.viz_spec, &self.viz_wave);

        // ---- middle: transport row (44) + seek row (22) ----
        let row_h = 44.0;
        let ty = top + ((inner_h - row_h - 22.0) / 2.0).max(0.0);
        let total = 36.0 * 4.0 + 44.0 + 4.0 * 4.0;
        let mut x = mid.center().x - total / 2.0;
        let iy = ty + (row_h - 36.0) / 2.0;
        let sh_col = if self.s.shuffle { pal.accent } else { pal.label2 };
        if icon_btn_at(ui, pal, egui::Rect::from_min_size(egui::Pos2::new(x, iy), Vec2::splat(36.0)), "bar_sh", theme::icons::SHUFFLE, 15.0, sh_col).clicked() { self.set_shuffle(); }
        x += 40.0;
        if icon_btn_at(ui, pal, egui::Rect::from_min_size(egui::Pos2::new(x, iy), Vec2::splat(36.0)), "bar_pv", theme::icons::PREV, 17.0, pal.label).clicked() { self.prev(); }
        x += 40.0;
        let play_glyph = if self.eng.want_play() { theme::icons::PAUSE } else { theme::icons::PLAY };
        if icon_btn_at(ui, pal, egui::Rect::from_min_size(egui::Pos2::new(x, ty), Vec2::splat(44.0)), "bar_pp", play_glyph, 22.0, pal.label).clicked() { self.toggle(); }
        x += 44.0;
        if icon_btn_at(ui, pal, egui::Rect::from_min_size(egui::Pos2::new(x, iy), Vec2::splat(36.0)), "bar_nx", theme::icons::NEXT, 17.0, pal.label).clicked() { self.next(false); }
        x += 40.0;
        let rep = if self.s.repeat == 2 { theme::icons::REP1 } else { theme::icons::REP };
        let rp_col = if self.s.repeat > 0 { pal.accent } else { pal.label2 };
        if icon_btn_at(ui, pal, egui::Rect::from_min_size(egui::Pos2::new(x, iy), Vec2::splat(36.0)), "bar_rp", rep, 15.0, rp_col).clicked() { self.cycle_repeat(); }

        let sy = ty + row_h;
        let cf = FontId::new(11.0, theme::font_family_ui());
        p.text(egui::Pos2::new(mid.left() + 36.0, sy + 11.0), egui::Align2::RIGHT_CENTER, util::fmt(pos), cf.clone(), pal.label2);
        p.text(egui::Pos2::new(mid.right() - 36.0, sy + 11.0), egui::Align2::LEFT_CENTER, util::fmt(dur), cf, pal.label2);
        let seek_r = egui::Rect::from_min_max(
            egui::Pos2::new(mid.left() + 36.0 + 8.0, sy),
            egui::Pos2::new(mid.right() - 36.0 - 8.0, sy + 22.0),
        );
        if let Some(nv) = w_slider01_at(ui, seek_r, pal, frac, false, false, egui::Id::unique("bar_seek"), rm) {
            self.scrub = Some(nv * dur);
            self.scrubbing = true;
            self.eng.seek(nv * dur);
        } else if self.scrubbing && ui.ctx().input(|i| i.pointer.any_released()) {
            self.scrub = None;
            self.scrubbing = false;
        }

        // ---- right: mute icon + volume slider 96 + fullscreen ----
        let fs_r = egui::Rect::from_min_size(egui::Pos2::new(right.right() - 36.0, right.center().y - 18.0), Vec2::splat(36.0));
        let fs_glyph = if self.imm { theme::icons::BACK } else { theme::icons::FULL };
        if icon_btn_at(ui, pal, fs_r, "bar_fs", fs_glyph, 15.0, pal.label).clicked() {
            let ctx = ui.ctx().clone();
            self.toggle_imm(&ctx);
        }
        let vol_r = egui::Rect::from_min_size(egui::Pos2::new(fs_r.left() - 2.0 - 96.0, right.center().y - 11.0), egui::vec2(96.0, 22.0));
        if let Some(nv) = w_slider01_at(ui, vol_r, pal, (self.s.volume / 100.0).clamp(0.0, 1.0), false, false, egui::Id::unique("bar_vol"), rm) {
            self.vol_set(nv * 100.0);
        }
        let mute_r = egui::Rect::from_min_size(egui::Pos2::new(vol_r.left() - 2.0 - 36.0, right.center().y - 18.0), Vec2::splat(36.0));
        let mute_glyph = if self.eng.muted() || self.s.volume <= 0.0 { theme::icons::MUTE } else { theme::icons::VOL };
        if icon_btn_at(ui, pal, mute_r, "bar_mute", mute_glyph, 15.0, pal.label).clicked() {
            self.toggle_mute();
        }
    }

    fn draw_immersive(&mut self, ui: &mut egui::Ui, pal: Palette) {
        let full = ui.ctx().viewport_rect();
        let p = ui.painter_at(full);
        // background: cover smart-stretch or dominant
        p.rect_filled(full, CornerRadius::ZERO, Color32::BLACK);
        if let Some(tex) = &self.cover_tex {
            p.image(tex.id(), full, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        }
        // dark veil
        p.rect_filled(full, CornerRadius::ZERO, Color32::from_black_alpha((0.45 * 255.0) as u8));

        let track = self.cur.and_then(|i| self.tracks.get(i)).cloned();
        if let Some(t) = track {
            p.text(Pos2::new(full.center().x, full.top() + 60.0), egui::Align2::CENTER_TOP, &t.title, FontId::new(40.0, theme::font_family_bold()), pal.label);
            p.text(Pos2::new(full.center().x, full.top() + 110.0), egui::Align2::CENTER_TOP, &t.artist, FontId::new(20.0, theme::font_family_ui()), pal.label2);
        }
        // karaoke in immersive
        let pos = self.eng.position() + self.s.offset as f32 / 1000.0;
        let cur_idx = self.karaoke_lines.iter().rposition(|l| l.t <= pos).unwrap_or(0);
        if let Some(l) = self.karaoke_lines.get(cur_idx) {
            let sweep = sweep_fraction(l, pos);
            let pad = 96.0;
            let maxw = (full.width() - 2.0 * pad).max(200.0);
            let px = (maxw / 14.0).clamp(40.0, 80.0);
            let font = FontId::new(px, theme::font_family_bold());
            let p = ui.painter_at(full);
            let gal = p.layout(l.text.clone(), font, Color32::WHITE, maxw);
            let origin = Pos2::new(
                full.center().x - gal.rect.width() / 2.0,
                full.center().y - gal.rect.height() / 2.0,
            );
            p.add(egui::Shape::galley_with_override_text_color(origin, gal.clone(), Color32::from_white_alpha(115)));
            if sweep > 0.0 {
                if l.spans.is_empty() {
                    let clip = Rect::from_min_max(origin, Pos2::new(origin.x + gal.rect.width() * sweep, origin.y + gal.rect.height()));
                    p.with_clip_rect(clip)
                        .add(egui::Shape::galley_with_override_text_color(origin, gal.clone(), Color32::WHITE));
                } else {
                    for clip in sweep_rects(&gal, &l.text, &l.spans, pos, origin, full) {
                        p.with_clip_rect(clip)
                            .add(egui::Shape::galley_with_override_text_color(origin, gal.clone(), Color32::WHITE));
                    }
                }
            }
        }
        // controls hint
        p.text(Pos2::new(full.center().x, full.bottom() - 24.0), egui::Align2::CENTER_BOTTOM, "Esc — выйти", FontId::new(12.0, theme::font_family_ui()), pal.label3);
    }

    fn draw_settings(&mut self, ui: &mut egui::Ui, pal: Palette) {
        let rm = self.s.reduce_motion;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let avail = ui.available_width();
            let colw = avail.min(660.0);
            let pad = ((avail - colw) / 2.0).max(0.0);
            let inner_w = (colw - 48.0).max(120.0);

            ui.add_space(28.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_space(pad + 24.0);
                ui.label(RichText::new("Настройки").font(FontId::new(32.0, theme::font_family_bold())).color(pal.label));
            });
            ui.add_space(8.0);

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_space(pad + 24.0);
                ui.vertical(|ui| {
                    ui.set_width(inner_w);
                    ui.spacing_mut().item_spacing.y = 0.0;

                    card_group(ui, pal, "Оформление", None, |ui| {
                        card_row(ui, pal, "Тема", None, 205.0, |ui| {
                            if let Some(i) = w_segmented(ui, pal, &["Авто", "Светлое", "Тёмное"], self.s.theme as u32, egui::Id::unique("set_theme"), rm) { self.s.theme = i as u8; }
                        });
                        card_row(ui, pal, "Уменьшить движение", Some("Отключает плавные переходы и анимации"), 42.0, |ui| {
                            if w_switch(ui, pal, self.s.reduce_motion, egui::Id::unique("set_rm"), rm) { self.s.reduce_motion = !self.s.reduce_motion; }
                        });
                    });

                    card_group(ui, pal, "Экран «Сейчас играет»", None, |ui| {
                        card_row(ui, pal, "Обложка на весь экран", Some("Обложка растягивается с учётом содержимого, внизу — текущая строка"), 42.0, |ui| {
                            if w_switch(ui, pal, self.s.cover_bg, egui::Id::unique("set_cb"), rm) { self.s.cover_bg = !self.s.cover_bg; }
                        });
                        card_row(ui, pal, "Визуализатор", Some("В режимах «Полосы» и «iPhone» слева направо: бас → высокие"), 314.0, |ui| {
                            if let Some(i) = w_segmented(ui, pal, &["Полосы", "iPhone", "Спектр", "Волна", "Круг"], self.s.viz, egui::Id::unique("set_viz"), rm) { self.s.viz = i; }
                        });
                        card_row(ui, pal, "Логика визуализатора", Some("Адаптивная подстраивается под громкость трека"), 210.0, |ui| {
                            if let Some(i) = w_segmented(ui, pal, &["Адаптивная", "Как на iPhone"], self.s.viz_logic, egui::Id::unique("set_viz_logic"), rm) { self.s.viz_logic = i; }
                        });
                    });

                    card_group(ui, pal, "Звук", Some("Обработка выполняется на лету для воспроизводимого трека."), |ui| {
                        card_row(ui, pal, "Плавная пауза и воспроизведение", Some("Звук затухает и нарастает вместо резкой остановки"), 42.0, |ui| {
                            if w_switch(ui, pal, self.s.fade, egui::Id::unique("set_fade"), rm) { self.s.fade = !self.s.fade; self.apply_fx(); }
                        });
                        card_row(ui, pal, "Пресет", None, 190.0, |ui| {
                            let mut items: Vec<String> = PRESETS.iter().map(|p| p.0.to_string()).collect();
                            items.push("Своя настройка".to_string());
                            if let Some(name) = w_picker(ui, pal, &items, &self.s.preset.clone(), "set_preset", 190.0) { self.set_preset(&name); }
                        });
                        card_row(ui, pal, "Низкие частоты", None, 242.0, |ui| {
                            if let Some(v) = w_valslider(ui, pal, -8.0, 8.0, self.s.bass, &|v| format!("{:+.1} дБ", v), egui::Id::unique("set_bass"), rm) { self.s.bass = v; self.s.preset = "Своя настройка".to_string(); self.apply_fx(); }
                        });
                        card_row(ui, pal, "Высокие частоты", None, 242.0, |ui| {
                            if let Some(v) = w_valslider(ui, pal, -8.0, 8.0, self.s.treble, &|v| format!("{:+.1} дБ", v), egui::Id::unique("set_treble"), rm) { self.s.treble = v; self.s.preset = "Своя настройка".to_string(); self.apply_fx(); }
                        });
                        card_row(ui, pal, "Объёмный звук", None, 242.0, |ui| {
                            if let Some(v) = w_valslider(ui, pal, 0.0, 100.0, self.s.surround, &|v| format!("{:.0}%", v), egui::Id::unique("set_surround"), rm) { self.s.surround = v; self.s.preset = "Своя настройка".to_string(); self.apply_fx(); }
                        });
                        card_row(ui, pal, "Выравнивание динамики", None, 242.0, |ui| {
                            if let Some(v) = w_valslider(ui, pal, 0.0, 100.0, self.s.dyn_amount, &|v| format!("{:.0}%", v), egui::Id::unique("set_dyn"), rm) { self.s.dyn_amount = v; self.s.preset = "Своя настройка".to_string(); self.apply_fx(); }
                        });
                        card_row(ui, pal, "Мягкое звучание", Some("Смягчает высокие и добавляет тёплую насыщенность"), 42.0, |ui| {
                            if w_switch(ui, pal, self.s.soft, egui::Id::unique("set_soft"), rm) { self.s.soft = !self.s.soft; self.s.preset = "Своя настройка".to_string(); self.apply_fx(); }
                        });
                        card_row(ui, pal, "Для наушников", Some("Подмешивает каналы, как при прослушивании колонок"), 42.0, |ui| {
                            if w_switch(ui, pal, self.s.cross, egui::Id::unique("set_cross"), rm) { self.s.cross = !self.s.cross; self.apply_fx(); }
                        });
                    });

                    card_group(ui, pal, "Тексты", Some("Для песен без пословных меток тайминги слов определяются по самому звуку: вокальному диапазону и атакам."), |ui| {
                        card_row(ui, pal, "Подсветка слов", Some("Работает и с обычными .lrc"), 42.0, |ui| {
                            if w_switch(ui, pal, self.s.karaoke, egui::Id::unique("set_kar"), rm) { self.s.karaoke = !self.s.karaoke; self.rebuild_karaoke(); }
                        });
                        card_row(ui, pal, "Сдвиг времени", Some("Положительное значение — текст появляется раньше"), 242.0, |ui| {
                            if let Some(v) = w_valslider(ui, pal, -1000.0, 1000.0, self.s.offset as f32, &|v| format!("{:+.0} мс", v), egui::Id::unique("set_off"), rm) { self.s.offset = v.round() as i32; }
                        });
                    });

                    card_group(ui, pal, "Клавиши", Some("←/→ — коснуться: трек, удерживать: перемотка с ускорением · ↑/↓ — громкость (в «Сейчас играет») · Пробел — пауза · M — без звука · S — перемешать · R — повтор · C — обложка · F11 / F — весь экран"), |_ui| {});

                    ui.add_space(40.0);
                });
            });
        });
    }
}

fn icon_btn_at(ui: &mut egui::Ui, pal: Palette, rect: Rect, salt: &str, glyph: &str, size: f32, color: Color32) -> egui::Response {
    let resp = ui.interact(rect, egui::Id::unique(salt), Sense::click());
    let hv = ui.ctx().animate_bool_with_time(egui::Id::unique((salt, "hover")), resp.hovered(), 0.12);
    let p = ui.painter_at(rect);
    if hv > 0.01 {
        p.add(egui::Shape::convex_polygon(util::squircle(rect.shrink(1.0), 9.0), util::alpha(pal.hover, hv), egui::Stroke::NONE));
    }
    p.text(rect.center(), egui::Align2::CENTER_CENTER, glyph, FontId::new(size, theme::font_family_icons()), color);
    resp
}

fn elide_ui(ui: &egui::Ui, text: &str, font: &FontId, max_w: f32) -> String {
    let measure = |s: &str| ui.painter().layout_no_wrap(s.to_string(), font.clone(), Color32::WHITE).rect.width();
    if measure(text) <= max_w {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut lo = 0usize;
    let mut hi = chars.len();
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let mut s: String = chars[..mid].iter().collect();
        s.push('…');
        if measure(&s) <= max_w { lo = mid; } else { hi = mid - 1; }
    }
    let mut s: String = chars[..lo].iter().collect();
    s.push('…');
    s
}

fn draw_tex_rounded_tint(p: &egui::Painter, rect: egui::Rect, id: egui::TextureId, radius: f32, tint: Color32) {
    let r = egui::epaint::RectShape::filled(rect, egui::CornerRadius::same(radius.round().clamp(0.0, 255.0) as u8), tint).with_texture(id, egui::Rect::from_min_max(egui::Pos2::ZERO, egui::Pos2::new(1.0, 1.0)));
    p.add(egui::Shape::Rect(r));
}

fn truncate(s: &str, max_chars: usize) -> String {
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i >= max_chars { out.push('…'); break; }
        out.push(c);
    }
    out
}

fn byte_to_char(text: &str, byte: usize) -> usize {
    text.char_indices().take_while(|(b, _)| *b < byte).count()
}

fn word_rect(gal: &egui::Galley, text: &str, a: usize, b: usize) -> Option<Rect> {
    let sa = byte_to_char(text, a);
    let sb = byte_to_char(text, b);
    if sa >= sb { return None; }
    let mut c0 = egui::text::CCursor::new(sa); c0.prefer_next_row = true; let r0 = gal.pos_from_cursor(c0);
    let r1 = gal.pos_from_cursor(egui::text::CCursor::new(sb));
    if (r0.top() - r1.top()).abs() < 0.5 && (r0.bottom() - r1.bottom()).abs() < 0.5 {
        let x0 = r0.left().min(r1.left());
        let x1 = r0.left().max(r1.left());
        let w = (x1 - x0).max(1.0);
        Some(Rect::from_min_max(egui::pos2(x0, r0.top()), egui::pos2(x0 + w, r0.bottom())))
    } else {
        None
    }
}

fn sweep_rects(gal: &egui::Galley, text: &str, spans: &[(usize, usize, f32, f32)], t: f32, dp: egui::Pos2, clip: Rect) -> Vec<Rect> {
    let mut out = Vec::new();
    for &(a, b, t0, t1) in spans {
        let fr = ((t - t0) / (t1 - t0).max(0.05)).clamp(0.0, 1.0);
        if fr <= 0.0 { continue; }
        if let Some(r) = word_rect(gal, text, a, b) {
            let x = r.left() + dp.x;
            let y = r.top() + dp.y;
            let rect = Rect::from_min_max(egui::pos2(x, y), egui::pos2(x + r.width() * fr, y + r.height()));
            out.push(rect.intersect(clip));
        }
    }
    out
}
fn sweep_fraction(l: &Line, pos: f32) -> f32 {
    // Word-sweep karaoke: swept character count over total, driven by word spans.
    let total_chars = l.text.chars().count().max(1) as f32;
    if !l.spans.is_empty() {
        let mut swept = 0.0f32;
        // map byte offsets to char counts
        for &(a, b, t0, t1) in &l.spans {
            let word_chars = char_count_between(&l.text, a, b);
            if pos >= t1 {
                swept += word_chars;
            } else if pos > t0 {
                swept += word_chars * ((pos - t0) / (t1 - t0).max(1e-3)).clamp(0.0, 1.0);
            }
        }
        return (swept / total_chars).clamp(0.0, 1.0);
    }
    let dur = (l.end - l.t).max(0.001);
    ((pos - l.t) / dur).clamp(0.0, 1.0)
}

fn char_count_between(s: &str, a: usize, b: usize) -> f32 {
    if a >= b || a >= s.len() { return 0.0; }
    let b = b.min(s.len());
    // count chars in byte range [a, b)
    let mut a = a;
    while a < b && !s.is_char_boundary(a) { a += 1; }
    let mut b = b;
    while b > a && !s.is_char_boundary(b) { b -= 1; }
    s[a..b].chars().count() as f32
}



pub fn feed_viz(
    viz6: &mut [f32; 6],
    viz_spec: &mut [f32],
    viz_wave: &mut [f32; 128],
    d: Option<&crate::audio::Frame>,
    dt: f32,
    reduce_motion: bool,
    logic: u32,
) {
    let fall = if logic == 0 { 3.4 } else { 2.3 };
    let dt = if reduce_motion { 1.0 } else { dt };

    // b6
    let tgt6: [f32; 6] = d.map(|f| f.b6).unwrap_or([0.0; 6]);
    for k in 0..6 {
        let old = viz6[k];
        let tgt = tgt6[k];
        let new = if logic == 1 && !reduce_motion {
            if tgt > old { old + (tgt - old) * (1.0_f32).min(dt * 30.0) } else { tgt.max(old - dt * fall) }
        } else if reduce_motion { tgt } else { tgt.max(old - dt * fall) };
        viz6[k] = new.max(0.0);
    }

    // spec
    let tgt_spec: Vec<f32> = d.map(|f| f.spec.clone()).unwrap_or_else(|| vec![0.0; viz_spec.len()]);
    for (k, slot) in viz_spec.iter_mut().enumerate() {
        let old = *slot;
        let tgt = tgt_spec.get(k).copied().unwrap_or(0.0);
        let new = if reduce_motion { tgt } else { tgt.max(old - dt * fall) };
        *slot = new.max(0.0);
    }

    // wave
    let tgt_wave: [f32; 128] = d.map(|f| f.wave).unwrap_or([0.0; 128]);
    if reduce_motion {
        *viz_wave = tgt_wave;
    } else {
        for k in 0..128 {
            viz_wave[k] = viz_wave[k] * 0.45 + tgt_wave[k] * 0.55;
        }
    }
}

pub fn draw_viz(
    p: &egui::Painter,
    rect: egui::Rect,
    mode: u32,
    color: Color32,
    viz6: &[f32; 6],
    viz_spec: &[f32],
    viz_wave: &[f32; 128],
) {
    let w = rect.width();
    let h = rect.height();
    let m = mode;
    match m {
        0 | 1 => {
            let bw = w / (6.0 + 5.0 * 0.6);
            for (i, &v) in viz6.iter().enumerate() {
                let bh = bw.max(h * (0.12 + 0.88 * v));
                let y = if m == 0 { h - bh } else { (h - bh) / 2.0 };
                let r = egui::Rect::from_min_size(egui::Pos2::new(rect.left() + i as f32 * bw * 1.6, rect.top() + y), egui::vec2(bw, bh));
                p.rect_filled(r, egui::CornerRadius::same((bw * 0.5).round().clamp(0.0, 255.0) as u8), color);
            }
        }
        2 => {
            let bw = w / (48.0 * 1.5 - 0.5);
            for (i, &v) in viz_spec.iter().enumerate() {
                let bh = bw.max(h * (0.04 + 0.96 * v));
                let r = egui::Rect::from_min_size(egui::Pos2::new(rect.left() + i as f32 * bw * 1.5, rect.top() + h - bh), egui::vec2(bw, bh));
                p.rect_filled(r, egui::CornerRadius::same((bw * 0.5).round().clamp(0.0, 255.0) as u8), color);
            }
        }
        3 => {
            let n = viz_wave.len();
            let mut pts: Vec<egui::Pos2> = Vec::with_capacity(n);
            for (i, &v) in viz_wave.iter().enumerate() {
                let x = rect.left() + i as f32 * w / (n - 1) as f32;
                let y = rect.top() + h / 2.0 - v * h * 0.45;
                pts.push(egui::Pos2::new(x, y));
            }
            let stroke = egui::Stroke::new(3.0, color);
            p.add(egui::Shape::line(pts, stroke));
        }
        _ => {
            let r0 = w.min(h) * 0.26;
            let cx = rect.center().x;
            let cy = rect.center().y;
            let stroke = egui::Stroke::new((w.min(h) * 0.014).max(2.0), color);
            let n = viz_spec.len().max(1);
            for (i, &v) in viz_spec.iter().enumerate() {
                let a = i as f32 / n as f32 * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
                let r1 = r0 + v * w.min(h) * 0.2 + 2.0;
                let (c, s) = (a.cos(), a.sin());
                p.line_segment(
                    [egui::Pos2::new(cx + r0 * c, cy + r0 * s), egui::Pos2::new(cx + r1 * c, cy + r1 * s)],
                    stroke,
                );
            }
        }
    }
}

impl Marble {
    fn ensure_cover_tex(&mut self, ctx: &egui::Context) {
        self.ensure_cur_cover();
        if self.cover_tex.is_some() { return; }
        // While the large cover decodes, show the library thumbnail.
        let src = self.cur_cover.clone().or_else(|| {
            self.cur.and_then(|i| self.tracks.get(i)).and_then(|t| t.cover.clone())
        });
        if let Some(cov) = src {
            let img = egui::ColorImage::from_rgba_unmultiplied([cov.w as usize, cov.h as usize], &cov.rgba);
            self.cover_tex = Some(ctx.load_texture("cover", img, egui::TextureOptions::LINEAR));
        }
    }

    fn draw_cover_bg(&mut self, ui: &mut egui::Ui, pal: Palette) {
        let full = ui.max_rect();
        self.ensure_cover_tex(ui.ctx());
        self.ensure_blur_tex(ui.ctx());
        let p = ui.painter_at(full);
        // base gradient: dominant.darker(112) -> (12,12,14)
        let top = darker(self.accent, 112.0);
        p.add(egui::Shape::gradient_rect(full, egui::Direction::TopDown, [top, Color32::from_rgb(12, 12, 14)]));
        // blurred cover (downsampled to 20x20 then stretched) opacity .42
        if let Some(tex) = &self.blur_tex {
            p.image(tex.id(), full, egui::Rect::from_min_max(egui::Pos2::ZERO, egui::Pos2::new(1.0, 1.0)), Color32::from_white_alpha((0.42 * 255.0) as u8));
        } else if let Some(tex) = &self.cover_tex {
            p.image(tex.id(), full, egui::Rect::from_min_max(egui::Pos2::ZERO, egui::Pos2::new(1.0, 1.0)), Color32::from_white_alpha((0.42 * 255.0) as u8));
        }
        p.rect_filled(full, egui::CornerRadius::ZERO, Color32::from_black_alpha(64));
        // cover_bg stretched layer with `cb` opacity + 3-stop darkening gradient
        let cb = self.cb.clamp(0.0, 1.0);
        if cb > 0.001 && self.cover_tex.is_some() {
            self.ensure_stretch(ui.ctx(), full);
            if let Some(tex) = &self.stretch_tex {
                p.image(tex.id(), full, egui::Rect::from_min_max(egui::Pos2::ZERO, egui::Pos2::new(1.0, 1.0)), Color32::from_white_alpha((cb * 255.0) as u8));
            }
            // 90 -> .45:20 -> 1:215
            p.add(egui::Shape::gradient_rect(full, egui::Direction::TopDown, [Color32::from_black_alpha((90.0 * cb) as u8), Color32::from_black_alpha((20.0 * cb) as u8)]));
            p.add(egui::Shape::gradient_rect(full, egui::Direction::TopDown, [Color32::from_black_alpha(0), Color32::from_black_alpha((215.0 * cb) as u8)]));
            let _ = pal;
        }
    }

    /// Loads (once per track, off the UI thread) the large cover used by Now
    /// Playing and the fullscreen background. Library entries keep thumbnails.
    fn ensure_cur_cover(&mut self) {
        let path = match self.cur.and_then(|i| self.tracks.get(i)) {
            Some(t) => t.path.clone(),
            None => {
                self.cur_cover = None;
                self.cur_cover_path.clear();
                self.cur_cover_rx = None;
                return;
            }
        };
        let key = path.to_string_lossy().to_string();
        if self.cur_cover_path != key {
            self.cur_cover_path = key;
            self.cur_cover = None;
            self.cover_tex = None;
            let (tx, rx) = std::sync::mpsc::channel();
            self.cur_cover_rx = Some(rx);
            std::thread::spawn(move || {
                let cov = library::load_cover_full(&path).map(std::sync::Arc::new);
                let _ = tx.send(cov);
            });
        }
        let arrived = match &self.cur_cover_rx {
            Some(rx) => rx.try_recv().ok(),
            None => None,
        };
        if let Some(cov) = arrived {
            self.cur_cover = cov;
            self.cur_cover_rx = None;
            self.cover_tex = None;
            self.stretch_tex = None;
            self.cover_key = self.cover_key.wrapping_add(1);
        }
    }

    fn ensure_blur_tex(&mut self, ctx: &egui::Context) {
        if self.blur_tex.is_some() { return; }
        if let Some(cov) = self.cur.and_then(|i| self.tracks.get(i)).and_then(|t| t.cover.as_deref()) {
            let sq = crop_square(cov, 20);
            let img = egui::ColorImage::from_rgba_unmultiplied([sq.w as usize, sq.h as usize], &sq.rgba);
            self.blur_tex = Some(ctx.load_texture("blur20", img, egui::TextureOptions::LINEAR));
        }
    }

    fn ensure_stretch(&mut self, ctx: &egui::Context, full: egui::Rect) {
        self.ensure_cur_cover();
        let key = (full.width().round().max(1.0) as u32, full.height().round().max(1.0) as u32, self.cover_key);
        if self.stretch_tex.is_some() && self.stretch_key == key { return; }
        let stretched = match self.cur_cover.as_deref() {
            Some(c) => library::smart_stretch(c, key.0, key.1),
            None => return,
        };
        let img = egui::ColorImage::from_rgba_unmultiplied([stretched.w as usize, stretched.h as usize], &stretched.rgba);
        self.stretch_tex = Some(ctx.load_texture("stretch", img, egui::TextureOptions::LINEAR));
        self.stretch_key = key;
    }

    fn draw_stage(&mut self, ui: &mut egui::Ui, pal: Palette) {
        let full = ui.max_rect();
        let p = ui.painter_at(full);
        let pad = 72.0;
        let barh = if self.imm { theme::BARH } else { 0.0 };
        let bottom = full.bottom() - (96.0 + barh);
        let px = ((full.width() - 2.0 * pad) / 16.0).clamp(40.0, 74.0);
        let font = FontId::new(px, theme::font_family_bold());
        let op = self.cb.clamp(0.0, 1.0);
        let title = self.cur.and_then(|i| self.tracks.get(i)).map(|t| t.title.clone()).unwrap_or_default();
        let artist = self.cur.and_then(|i| self.tracks.get(i)).map(|t| t.artist.clone()).unwrap_or_default();
        p.text(egui::Pos2::new(full.left() + pad, full.top() + 34.0), egui::Align2::LEFT_TOP, &title, egui::FontId::new(18.0, theme::font_family_semibold()), Color32::from_white_alpha((op * 0.9 * 255.0) as u8));
        p.text(egui::Pos2::new(full.left() + pad, full.top() + 60.0), egui::Align2::LEFT_TOP, &artist, egui::FontId::new(15.0, theme::font_family_ui()), Color32::from_white_alpha((op * 0.6 * 255.0) as u8));
        let pos = self.eng.position() + self.s.offset as f32 / 1000.0;
        let cur_idx: i32 = if self.lyrics.kind == LyricsKind::Line && !self.karaoke_lines.is_empty() {
            self.karaoke_lines.iter().rposition(|l| l.t <= pos).map(|i| i as i32).unwrap_or(-1)
        } else { -1 };
        if cur_idx != self.stage_cur { self.stage_prev = self.stage_cur; self.stage_cur = cur_idx; self.stage_k = if self.s.reduce_motion { 1.0 } else { 0.0 }; }
        if self.stage_k < 1.0 { self.stage_k = (self.stage_k + self.dt / 0.65).min(1.0); }
        let k = util::out_cubic(self.stage_k); let ek = k * k * (3.0 - 2.0 * k);
        let karaoke = self.s.karaoke;
        let lines = self.karaoke_lines.clone();
        let _ = pal;
        if self.lyrics.kind != LyricsKind::Line || cur_idx < 0 || lines.is_empty() {
            p.text(egui::Pos2::new(full.left() + pad, bottom - 150.0), egui::Align2::LEFT_BOTTOM, &title, font.clone(), Color32::from_white_alpha((op * 255.0) as u8));
            p.text(egui::Pos2::new(full.left() + pad, bottom - 60.0), egui::Align2::LEFT_TOP, &artist, egui::FontId::new(px * 0.5, theme::font_family_semibold()), Color32::from_white_alpha((op * 0.65 * 255.0) as u8));
            return;
        }
        let base_x = full.left() + pad;
        let maxw = (full.width() - 2.0 * pad).max(200.0);
        let draw_line = |i: i32, dy: f32, lop: f32, karaoke_on: bool, p: &egui::Painter| {
            if i < 0 || (i as usize) >= lines.len() { return; }
            let l = &lines[i as usize];
            let sweep = sweep_fraction(l, pos);
            let galley = p.layout(l.text.clone(), font.clone(), Color32::WHITE, maxw);
            let h = galley.rect.height();
            let origin = egui::Pos2::new(base_x, bottom + dy - h);
            let a1 = (op * lop * if karaoke_on { 0.42 } else { 1.0 } * 255.0) as u8;
            p.add(egui::Shape::galley_with_override_text_color(origin, galley.clone(), Color32::from_white_alpha(a1)));
            if karaoke_on && sweep > 0.0 {
                let a2 = (op * lop * 255.0) as u8;
                if l.spans.is_empty() {
                    let clip = egui::Rect::from_min_max(origin, egui::Pos2::new(origin.x + galley.rect.width() * sweep, origin.y + h));
                    p.with_clip_rect(clip).add(egui::Shape::galley_with_override_text_color(origin, galley.clone(), Color32::from_white_alpha(a2)));
                } else {
                    for clip in sweep_rects(&galley, &l.text, &l.spans, pos, origin, full) {
                        p.with_clip_rect(clip).add(egui::Shape::galley_with_override_text_color(origin, galley.clone(), Color32::from_white_alpha(a2)));
                    }
                }
            }
        };
        if self.stage_prev >= 0 && k < 1.0 { draw_line(self.stage_prev, -ek * 120.0, (1.0 - ek).powf(1.4) * 0.7, false, &p); }
        draw_line(self.stage_cur, (1.0 - ek) * 64.0, (ek * 1.4).min(1.0), karaoke, &p);
    }

}

fn darker(c: Color32, pct: f32) -> Color32 {
    let f = (100.0 / pct).clamp(0.0, 1.0);
    Color32::from_rgba_unmultiplied((c.r() as f32 * f) as u8, (c.g() as f32 * f) as u8, (c.b() as f32 * f) as u8, c.a())
}

// ───────────────────────── custom widgets (FlatPlayer parity) ─────────────────────────

fn squircle(r: egui::Rect, rad: f32) -> Vec<Pos2> { util::squircle(r, rad) }

fn convex(p: &egui::Painter, pts: Vec<Pos2>, color: Color32) { p.add(egui::Shape::convex_polygon(pts, color, egui::Stroke::NONE)); }

pub fn w_switch(ui: &mut egui::Ui, pal: Palette, on: bool, id: egui::Id, reduce_motion: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(42.0, 26.0), egui::Sense::click());
    let clicked = resp.clicked();
    let target = if clicked { !on } else { on };
    let t = if reduce_motion { if target { 1.0 } else { 0.0 } } else { ui.ctx().animate_bool_with_time(id, target, 0.2) };
    let p = ui.painter_at(rect);
    convex(&p, squircle(rect, 13.0), util::mix(pal.fill, pal.accent, t));
    let knob_c = egui::Pos2::new(rect.left() + 3.0 + 16.0 * t + 10.0, rect.top() + 3.0 + 10.0);
    p.circle_filled(knob_c + egui::vec2(0.0, 1.0), 10.0, Color32::from_black_alpha(40));
    p.circle_filled(knob_c, 10.0, Color32::WHITE);
    clicked
}

pub fn w_segmented(ui: &mut egui::Ui, pal: Palette, items: &[&str], idx: u32, id: egui::Id, reduce_motion: bool) -> Option<u32> {
    let n = items.len().max(1) as f32;
    let avail = ui.available_width().max(4.0);
    let measure = ui.painter();
    let need = items.iter().map(|t| measure.layout_no_wrap((*t).to_string(), FontId::new(12.0, theme::font_family_semibold()), Color32::WHITE).rect.width()).fold(0.0f32, f32::max);
    let sw = (((avail - 4.0) / n).floor()).max(need + 8.0).clamp(0.0, 200.0);
    let total = sw * n + 4.0;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(total, 30.0), Sense::click());
    let mut clicked = None;
    if resp.clicked() {
        let pos = resp.interact_pointer_pos().unwrap_or(rect.min).x;
        let i = ((pos - rect.left() - 2.0) / sw).floor().clamp(0.0, n - 1.0) as u32;
        if i != idx { clicked = Some(i); }
    }
    let target = if let Some(c) = clicked { c } else { idx };
    let px = if reduce_motion { target as f32 } else { ui.ctx().animate_value_with_time(id, target as f32, 0.24) };
    let p = ui.painter_at(rect);
    convex(&p, squircle(rect, 8.0), pal.fill);
    let knob = egui::Rect::from_min_size(egui::Pos2::new(rect.left() + 2.0 + px * sw, rect.top() + 2.0), egui::vec2(sw, 26.0));
    convex(&p, squircle(knob.translate(egui::vec2(0.0, 1.0)), 6.5), Color32::from_black_alpha(30));
    convex(&p, squircle(knob, 6.5), pal.seg);
    let fs = if sw < need + 8.0 { 10.0 } else { 12.0 };
    for (i, t) in items.iter().enumerate() {
        let col = if (i as f32 - px).abs() < 0.5 { pal.label } else { pal.label2 };
        p.text(egui::Pos2::new(rect.left() + 2.0 + i as f32 * sw + sw / 2.0, rect.top() + 2.0 + 13.0), egui::Align2::CENTER_CENTER, *t, egui::FontId::new(fs, theme::font_family_semibold()), col);
    }
    clicked
}

#[allow(clippy::too_many_arguments)]
pub fn w_slider01(ui: &mut egui::Ui, pal: Palette, v: f32, accent: bool, center: bool, width: f32, id: egui::Id, reduce_motion: bool) -> Option<f32> {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 22.0), Sense::hover());
    w_slider01_at(ui, rect, pal, v, accent, center, id, reduce_motion)
}

#[allow(clippy::too_many_arguments)]
pub fn w_slider01_at(ui: &mut egui::Ui, rect: Rect, pal: Palette, v: f32, accent: bool, center: bool, id: egui::Id, reduce_motion: bool) -> Option<f32> {
    let resp = ui.interact(rect, id, Sense::click_and_drag());
    let width = rect.width();
    let mut out = None;
    if resp.dragged() || resp.clicked() {
        let x = resp.interact_pointer_pos().unwrap_or(rect.min).x;
        let w = (width - 14.0).max(1.0);
        let nv = ((x - (rect.left() + 7.0)) / w).clamp(0.0, 1.0);
        out = Some(nv);
    }
    let v = out.unwrap_or(v).clamp(0.0, 1.0);
    let target_hv = resp.hovered() || resp.dragged();
    let hv = if reduce_motion { if target_hv { 1.0 } else { 0.0 } } else { ui.ctx().animate_bool_with_time(id.with("hv"), target_hv, 0.12) };
    let h = 4.0 + 3.0 * hv;
    let y = rect.center().y - h / 2.0;
    let w = (width - 14.0).max(1.0);
    let track = egui::Rect::from_min_size(egui::Pos2::new(rect.left() + 7.0, y), egui::vec2(w, h));
    let p = ui.painter_at(rect);
    p.add(egui::Shape::rect_filled(track, egui::CornerRadius::same((h / 2.0) as u8), pal.fill));
    let col = if accent { pal.accent } else { pal.label };
    let (a, b) = { let mut x = [if center { 0.5 } else { 0.0 }, v]; x.sort_by(|a, b| a.partial_cmp(b).unwrap()); (x[0], x[1]) };
    if b - a > 0.003 || !center {
        let fill = egui::Rect::from_min_size(egui::Pos2::new(rect.left() + 7.0 + w * a, y), egui::vec2((h).max(w * (b - a)), h));
        p.add(egui::Shape::rect_filled(fill, egui::CornerRadius::same((h / 2.0) as u8), col));
    }
    if hv > 0.01 || accent {
        let r = if accent { 7.0 } else { 6.0 * hv };
        let kc = egui::Pos2::new(rect.left() + 7.0 + w * v, rect.center().y);
        let knob_col = if accent { Color32::WHITE } else { col };
        p.circle_filled(kc, r, knob_col);
    }
    out
}

#[allow(clippy::too_many_arguments)]
pub fn w_valslider(ui: &mut egui::Ui, pal: Palette, lo: f32, hi: f32, cur: f32, fmt: &dyn Fn(f32) -> String, id: egui::Id, reduce_motion: bool) -> Option<f32> {
    let span = (hi - lo).max(1e-6);
    let center = lo < 0.0 && hi > 0.0;
    let v01 = ((cur - lo) / span).clamp(0.0, 1.0);
    let mut newv = None;
    ui.horizontal(|ui| {
        let sw = (ui.available_width() - 72.0).clamp(80.0, 170.0);
        if let Some(nv) = w_slider01(ui, pal, v01, true, center, sw, id, reduce_motion) {
            newv = Some(lo + span * nv);
        }
        ui.add_space(8.0);
        let shown = newv.unwrap_or(cur);
        ui.allocate_ui_with_layout(egui::vec2(64.0, 22.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(fmt(shown)).font(FontId::new(13.0, theme::font_family_ui())).color(pal.label2));
        });
    });
    newv
}

pub fn w_picker(ui: &mut egui::Ui, pal: Palette, items: &[String], cur: &str, id_salt: &str, width: f32) -> Option<String> {
    let mut picked = None;
    let cur_owned = cur.to_string();
    ui.spacing_mut().interact_size.y = 30.0;
    let bw = (width - 28.0).max(60.0);
    egui::ComboBox::from_id_salt(id_salt)
        .width(bw)
        .selected_text(RichText::new(cur_owned.clone()).font(FontId::new(13.0, theme::font_family_ui())).color(pal.label))
        .show_ui(ui, |ui| {
            ui.set_min_width(bw);
            for it in items {
                if ui.selectable_label(*it == cur_owned, it.clone()).clicked() {
                    picked = Some(it.clone());
                }
            }
        });
    picked
}

pub fn card_group(ui: &mut egui::Ui, pal: Palette, title: &str, foot: Option<&str>, add: impl FnOnce(&mut egui::Ui)) {
    ui.add_space(16.0);
    ui.label(RichText::new(title).font(FontId::new(13.0, theme::font_family_semibold())).color(pal.label2));
    ui.add_space(8.0);
    let fr = egui::Frame::NONE
        .fill(pal.card)
        .corner_radius(egui::CornerRadius::same(10))
        .inner_margin(egui::Margin::ZERO)
        .outer_margin(egui::Margin::ZERO)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
            ui.set_width(ui.available_width());
            add(ui);
        });
    let r = fr.response.rect;
    if r.height() > 2.0 {
        ui.painter().rect_filled(
            egui::Rect::from_min_max(egui::Pos2::new(r.left() + 16.0, r.bottom() - 1.0), egui::Pos2::new(r.right() - 16.0, r.bottom())),
            egui::CornerRadius::ZERO,
            pal.card,
        );
    }
    if let Some(f) = foot {
        ui.add_space(6.0);
        ui.label(RichText::new(f).font(FontId::new(12.0, theme::font_family_ui())).color(pal.label2));
    }
}

pub fn card_row(ui: &mut egui::Ui, pal: Palette, label: &str, sub: Option<&str>, widget_w: f32, add: impl FnOnce(&mut egui::Ui)) {
    let h = if sub.is_some() { 56.0 } else { 46.0 };
    let w = ui.available_width();
    let (row, _) = ui.allocate_exact_size(egui::vec2(w, h), Sense::hover());
    let p = ui.painter_at(row);
    let ww = widget_w.min((row.width() - 16.0 - 16.0 - 60.0).max(40.0));
    let widget = egui::Rect::from_min_max(
        egui::Pos2::new(row.right() - 16.0 - ww, row.top()),
        egui::Pos2::new(row.right() - 16.0, row.bottom()),
    );
    let label_w = (widget.left() - 8.0 - (row.left() + 16.0)).max(20.0);
    let lf = FontId::new(14.0, theme::font_family_ui());
    if let Some(s) = sub {
        p.text(egui::Pos2::new(row.left() + 16.0, row.top() + 7.0), egui::Align2::LEFT_TOP, elide_ui(ui, label, &lf, label_w), lf, pal.label);
        let sf = FontId::new(12.0, theme::font_family_ui());
        p.text(egui::Pos2::new(row.left() + 16.0, row.top() + 27.0), egui::Align2::LEFT_TOP, elide_ui(ui, s, &sf, label_w), sf, pal.label2);
    } else {
        p.text(egui::Pos2::new(row.left() + 16.0, row.center().y - 10.0), egui::Align2::LEFT_TOP, elide_ui(ui, label, &lf, label_w), lf, pal.label);
    }
    let mut wui = ui.new_child(egui::UiBuilder::new().max_rect(widget).layout(egui::Layout::left_to_right(egui::Align::Center)));
    add(&mut wui);
    p.line_segment(
        [egui::Pos2::new(row.left() + 16.0, row.bottom() - 0.5), egui::Pos2::new(row.right() - 16.0, row.bottom() - 0.5)],
        egui::Stroke::new(1.0, pal.sep),
    );
}

impl Marble {
    pub fn pix(&mut self, ctx: &egui::Context, ti: usize, size: u32) -> Option<egui::TextureId> {
        let t = self.tracks.get(ti)?;
        let key = (t.path.to_string_lossy().to_string(), size);
        if let Some(h) = self.cover_cache.get(&key) { return Some(h.id()); }
        let cov = t.cover.as_ref()?;
        let sq = crop_square(cov, size);
        let img = egui::ColorImage::from_rgba_unmultiplied([sq.w as usize, sq.h as usize], &sq.rgba);
        let h = ctx.load_texture(format!("pix:{}:{}", key.0, size), img, egui::TextureOptions::LINEAR);
        let id = h.id();
        self.cover_cache.insert(key, h);
        Some(id)
    }
}

pub fn crop_square(img: &library::CoverImage, size: u32) -> library::CoverImage {
    let size = size.max(1);
    if img.w == 0 || img.h == 0 { return library::CoverImage { rgba: vec![0; (size * size * 4) as usize], w: size, h: size }; }
    let m = img.w.min(img.h);
    let ox = (img.w - m) / 2; let oy = (img.h - m) / 2;
    let src = image::RgbaImage::from_raw(img.w, img.h, img.rgba.clone()).unwrap_or_else(|| image::RgbaImage::new(img.w, img.h));
    let cropped = image::imageops::crop_imm(&src, ox, oy, m, m).to_image();
    let resized = image::imageops::resize(&cropped, size, size, image::imageops::FilterType::Triangle);
    library::CoverImage { rgba: resized.into_raw(), w: size, h: size }
}

pub fn draw_tex_rounded(p: &egui::Painter, rect: egui::Rect, id: egui::TextureId, radius: f32) {
    let r = egui::epaint::RectShape::filled(rect, egui::CornerRadius::same(radius.round().clamp(0.0,255.0) as u8), Color32::WHITE).with_texture(id, egui::Rect::from_min_max(egui::Pos2::ZERO, egui::Pos2::new(1.0,1.0)));
    p.add(egui::Shape::Rect(r));
}
// ───────────────────────── Windows dark titlebar (DwmSetWindowAttribute) ─────────────────────────
#[cfg(windows)]
pub fn set_dwm_dark(frame: &eframe::Frame, dark: bool) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let raw = match frame.window_handle() { Ok(w) => w.as_raw(), Err(_) => return };
    if let RawWindowHandle::Win32(h) = raw {
        let value: i32 = if dark { 1 } else { 0 };
        let hwnd = windows::Win32::Foundation::HWND(h.hwnd.get() as *mut core::ffi::c_void);
        unsafe { let _ = windows::Win32::Graphics::Dwm::DwmSetWindowAttribute(hwnd, windows::Win32::Graphics::Dwm::DWMWINDOWATTRIBUTE(20), &value as *const i32 as *const core::ffi::c_void, 4); }
    }
}