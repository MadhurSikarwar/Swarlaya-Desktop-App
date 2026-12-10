//! The Lehra player: selection, tempo, Sa, transport, metronome scheduling,
//! tanpura, laya trainer, practice timer, presets and the saved setup.
//! A port of js/lehra/{player,selection,controls,scheduler,metronome,laya,
//! practice,settings,tanpura}.js.

pub mod engine;
pub mod export;
pub mod finder;
pub mod recorder;
pub mod sounds;

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};

use iced::Task;
use serde_json::{json, Map, Value};

use crate::app::Message;
use crate::audio::graph::AudioCmd;
use crate::catalogue::{self, short_taal, Taal};
use crate::ctx::{Ctx, Page, ToastKind, Waiter};
use crate::dsp::voice::Bus;
use crate::riyaz;
use engine::{EngineEvent, Params};
use sounds::{click_voice, style_key, ClickSound, BASE_HZ, FINE_TUNE_MAX_HZ, FINE_TUNE_MIN_HZ, TANPURA_BASE_HZ};

pub const PITCHES: [(&str, &str); 14] = [
    ("92.5", "F# (low)"),
    ("98.0", "G"),
    ("103.83", "G#"),
    ("110.0", "A"),
    ("116.54", "A#"),
    ("123.47", "B"),
    ("130.81", "C"),
    ("138.59", "C#"),
    ("146.83", "D (Original)"),
    ("155.56", "D#"),
    ("164.81", "E"),
    ("174.61", "F"),
    ("185.0", "F# (high)"),
    ("196.0", "G (high)"),
];

pub const TANPURA_STYLES: [(&str, &str); 4] =
    [("classic", "Classic recording"), ("auto", "Plucked · auto"), ("male", "Plucked · male (Sa C#)"), ("female", "Plucked · female (Sa G#)")];
pub const TANPURA_FIRSTS: [(&str, &str); 3] = [("pa", "1st string Pa"), ("ma", "1st string Ma"), ("ni", "1st string Ni")];
pub const PACES: [(&str, &str); 3] = [("slow", "Slow"), ("medium", "Medium"), ("fast", "Fast")];
pub const SUBDIVISIONS: [(u32, &str); 4] = [(1, "1x"), (2, "2x"), (3, "3x (Triplets)"), (4, "4x")];
pub const PT_UNITS: [(&str, &str); 3] = [("off", "— off —"), ("min", "minutes"), ("cycles", "cycles")];

const SLIDER_STEPS: f64 = 210.0;
const SCHEDULE_AHEAD_SEC: f64 = 0.1;
const MEDIA_START_WAIT: Duration = Duration::from_millis(800);
const MIN_LEAD_SEC: f64 = 0.15;
const SETTINGS_KEY: &str = "lehra_settings_v1";
pub const PRESETS_KEY: &str = "lehra_presets_v1";
const MAX_PRESETS: usize = 50;
const SETUP_APP: &str = "swaralaya-lehra";

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum StatusKind {
    #[default]
    Idle,
    Playing,
    Loading,
}

#[derive(Clone, Debug)]
pub enum Msg {
    SelectInstrument(String),
    SelectTaal(String),
    SelectRaag(String),
    TogglePlay,
    #[cfg(windows)]
    MediaPlay,
    #[cfg(windows)]
    MediaPause,
    Stop,
    ToggleLoop,
    TempoSlider(f64),
    TempoHold(i32),
    TempoRelease,
    TempoPreset(u32),
    TempoInput(String),
    TempoSubmit,
    Tap,
    Pitch(String),
    FineTune(String),
    FineTuneSubmit,
    LehraVol(u32),
    TanpuraVol(u32),
    MetronomeVol(u32),
    FxBass(i32),
    FxTreble(i32),
    FxReverb(u32),
    TanpuraStyle(String),
    TanpuraFirst(String),
    TanpuraPace(String),
    Metronome(bool),
    MetronomeSound(ClickSound),
    Subdivision(u32),
    Accents(bool),
    CountIn(bool),
    WakeLock(bool),
    MediaOutput(bool),
    Search(String),
    SearchMove(i32),
    SearchPick(Option<usize>),
    SearchClear,
    Chip(String),
    ToggleFavourite,
    Lt(LtField, String),
    LtToggle,
    PtUnit(String),
    PtAmount(String),
    PresetName(String),
    PresetSave,
    PresetApply(String),
    PresetDelete(String),
    PresetDeleteConfirm(Option<String>),
    ShareCopy,
    ShareInput(String),
    ShareOpen,
    Export(export::Msg),
    Rec(recorder::Msg),
    Scrolled(f32),
    /// Open the output with the player's mixer and tanpura (the Sam game plays on this engine).
    PrepareEngine,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LtField {
    Start,
    Target,
    Step,
    Every,
}

struct LayaRun {
    start: i64,
    target: i64,
    step: i64,
    every: i64,
    expected: i64,
    base: Option<i64>,
    taal: Option<&'static Taal>,
}

struct PracticeSession {
    unit: String,
    amount: u32,
    sam_time: f64,
    ending: bool,
}

/// A start waiting (at most 800 ms) for the tanpura and count-in click.
struct PendingStart {
    fetch: u64,
    id: u64,
    deadline: Instant,
}

pub struct Lehra {
    pub instrument: Option<String>,
    pub taal: Option<String>,
    pub raag: Option<String>,
    pub bpm: u32,
    pub pitch_hz: f64,
    pub pitch_preset: String,
    pub custom_pitch: bool,
    pub is_playing: bool,
    pub is_looping: bool,
    pub loading: bool,
    fetch_id: u64,
    pub playing_taal: Option<&'static Taal>,
    pub count_in_beats: u32,
    riyaz_start: Option<Instant>,
    pending: Option<PendingStart>,
    count_in_until: Option<f64>,

    // mixer and options
    pub lehra_vol: u32,
    pub tanpura_vol: u32,
    pub metronome_vol: u32,
    pub fx_bass: i32,
    pub fx_treble: i32,
    pub fx_reverb: u32,
    pub tanpura_style: String,
    pub tanpura_first: String,
    pub tanpura_pace: String,
    tanpura_applied: Option<String>,
    tanpura_wanted: Option<String>,
    pub metronome: bool,
    pub metronome_sound: ClickSound,
    pub subdivision: u32,
    pub accents: bool,
    pub count_in: bool,
    pub wake_lock: bool,
    pub media_output: bool,
    awake: Option<keepawake::KeepAwake>,

    // what the page shows
    pub status: String,
    pub status_kind: StatusKind,
    pub badge: String,
    pub badge_loading: bool,
    pub fine_tune_text: String,
    pub tempo_text: String,
    tap_times: Vec<Instant>,
    hold: Option<(i32, Instant)>,
    pub search: String,
    pub search_active: Option<usize>,
    pub scroll_y: f32,

    // scheduler and the beat display
    sched_last_beat: Option<f64>,
    notes: VecDeque<(usize, f64)>,
    pub beat_index: Option<usize>,
    pub matra_count: u32,

    // laya trainer
    pub lt_start: String,
    pub lt_target: String,
    pub lt_step: String,
    pub lt_every: String,
    lt_run: Option<LayaRun>,
    pub lt_status: String,
    pub lt_bar: f32,

    // practice timer
    pub pt_unit: String,
    pub pt_amount: String,
    pt_session: Option<PracticeSession>,
    pt_sam_time: f64,
    pub pt_status: String,
    pub pt_bar: f32,

    // presets and share
    pub preset_name: String,
    pub preset_confirm: Option<String>,
    pub share_code: String,
    pub share_input: String,
    pub share_status: String,

    pub export: export::Export,
    pub rec: recorder::Recorder,
}

fn clamp_bpm(t: &Taal, bpm: f64) -> u32 {
    (bpm.round() as i64).clamp(t.min as i64, t.max as i64) as u32
}

pub fn pitch_label(value: &str) -> String {
    PITCHES.iter().find(|p| p.0 == value).map(|p| p.1.replace(" (Original)", "")).unwrap_or_default()
}

impl Lehra {
    pub fn new() -> Self {
        Lehra {
            instrument: None,
            taal: None,
            raag: None,
            bpm: 90,
            pitch_hz: BASE_HZ,
            pitch_preset: "146.83".into(),
            custom_pitch: false,
            is_playing: false,
            is_looping: true,
            loading: false,
            fetch_id: 0,
            playing_taal: None,
            count_in_beats: 0,
            riyaz_start: None,
            pending: None,
            count_in_until: None,
            lehra_vol: 80,
            tanpura_vol: 50,
            metronome_vol: 60,
            fx_bass: 0,
            fx_treble: 0,
            fx_reverb: 0,
            tanpura_style: "classic".into(),
            tanpura_first: "pa".into(),
            tanpura_pace: "medium".into(),
            tanpura_applied: None,
            tanpura_wanted: None,
            metronome: false,
            metronome_sound: ClickSound::Classic,
            subdivision: 1,
            accents: true,
            count_in: false,
            wake_lock: true,
            media_output: true,
            awake: None,
            status: "Ready — select a raag to begin".into(),
            status_kind: StatusKind::Idle,
            badge: "Ready".into(),
            badge_loading: false,
            fine_tune_text: "146.83".into(),
            tempo_text: "90".into(),
            tap_times: Vec::new(),
            hold: None,
            search: String::new(),
            search_active: None,
            scroll_y: 0.0,
            sched_last_beat: None,
            notes: VecDeque::new(),
            beat_index: None,
            matra_count: 0,
            lt_start: "60".into(),
            lt_target: "120".into(),
            lt_step: "5".into(),
            lt_every: "2".into(),
            lt_run: None,
            lt_status: String::new(),
            lt_bar: 0.0,
            pt_unit: "off".into(),
            pt_amount: "10".into(),
            pt_session: None,
            pt_sam_time: 0.0,
            pt_status: String::new(),
            pt_bar: 0.0,
            preset_name: String::new(),
            preset_confirm: None,
            share_code: String::new(),
            share_input: String::new(),
            share_status: String::new(),
            export: export::Export::new(),
            rec: recorder::Recorder::new(),
        }
    }

    pub fn taal_data(&self) -> Option<&'static Taal> {
        catalogue::taal(self.instrument.as_deref()?, self.taal.as_deref()?)
    }

    fn instrument_tuning(&self) -> f64 {
        self.instrument.as_deref().and_then(catalogue::instrument).map_or(1.0, |i| i.tuning)
    }

    fn raag_file(&self) -> Option<&'static str> {
        catalogue::raag(self.instrument.as_deref()?, self.taal.as_deref()?, self.raag.as_deref()?).map(|r| r.file.as_str())
    }

    pub fn current_key(&self) -> Option<String> {
        Some(finder::entry_key(self.instrument.as_deref()?, self.taal.as_deref()?, self.raag.as_deref()?))
    }

    pub fn pitch_tag(&self) -> String {
        if self.custom_pitch {
            format!("Custom {:.1}Hz", self.pitch_hz)
        } else {
            pitch_label(&self.pitch_preset)
        }
    }

    fn set_status(&mut self, text: impl Into<String>, kind: StatusKind) {
        self.status = text.into();
        self.status_kind = kind;
    }

    fn playing_status(&self) -> String {
        format!("Playing: {} · {} · {} BPM", self.raag.as_deref().unwrap_or(""), self.instrument.as_deref().unwrap_or(""), self.bpm)
    }

    /// Seconds of the session still running.
    pub fn running_seconds(&self) -> u64 {
        match self.riyaz_start {
            Some(t) if self.is_playing => Instant::now().saturating_duration_since(t).as_secs_f64().round() as u64,
            _ => 0,
        }
    }

    fn process_riyaz(&mut self, ctx: &mut Ctx) {
        if let Some(t) = self.riyaz_start.take() {
            let now = Instant::now();
            if now > t {
                riyaz::add_seconds(&mut ctx.store, (now - t).as_secs_f64().round() as u64);
            }
        }
    }

    /// Save the practice so far without ending the session (on quit).
    pub fn checkpoint_riyaz(&mut self, ctx: &mut Ctx) {
        if self.is_playing {
            if let Some(t) = self.riyaz_start {
                let now = Instant::now();
                if now > t {
                    riyaz::add_seconds(&mut ctx.store, (now - t).as_secs_f64().round() as u64);
                    self.riyaz_start = Some(now);
                }
            }
        }
    }

    // ── Audio parameters ─────────────────────────────────────────────

    /// Volumes and effects as they are now (sent when the output opens).
    pub fn push_mixer(&self, ctx: &mut Ctx) {
        ctx.send(AudioCmd::LehraGain(self.lehra_vol as f32 / 100.0));
        ctx.send(AudioCmd::TanpuraGain(self.tanpura_vol as f32 / 100.0));
        ctx.send(AudioCmd::BusGain(Bus::Metronome, self.metronome_vol as f32 / 100.0));
        self.push_fx(ctx);
    }

    fn push_fx(&self, ctx: &mut Ctx) {
        let wet = self.fx_reverb as f32 / 100.0;
        ctx.send(AudioCmd::Fx { bass_db: self.fx_bass as f32, treble_db: self.fx_treble as f32, wet, dry: 1.0 - wet * 0.5 });
    }

    fn lehra_pitch(&self) -> f64 {
        self.pitch_hz / BASE_HZ
    }

    fn tanpura_ratio(&self) -> f64 {
        self.pitch_hz / TANPURA_BASE_HZ
    }

    pub fn tanpura_key(&self) -> String {
        style_key(&self.tanpura_style, &self.tanpura_first, &self.tanpura_pace, self.pitch_hz)
    }

    /// Give the engine the tanpura the options ask for (loading it first if needed).
    fn apply_tanpura(&mut self, ctx: &mut Ctx) -> Task<Message> {
        if ctx.audio.is_none() {
            return Task::none();
        }
        let key = self.tanpura_key();
        if self.tanpura_applied.as_deref() == Some(key.as_str()) {
            self.tanpura_wanted = None;
            return Task::none();
        }
        if let Some(d) = ctx.drones.get(&key).cloned() {
            if let Some(out) = &mut ctx.audio {
                ctx.engine.set_tanpura(out, d.lp.clone(), TANPURA_BASE_HZ / d.sa);
            }
            self.tanpura_applied = Some(key);
            self.tanpura_wanted = None;
            return Task::none();
        }
        self.tanpura_wanted = Some(key.clone());
        ctx.request_drone(&key)
    }

    pub fn on_drone_loaded(&mut self, ctx: &mut Ctx, key: &str, ok: bool) -> Task<Message> {
        if self.tanpura_wanted.as_deref() != Some(key) {
            return Task::none();
        }
        if !ok {
            self.tanpura_wanted = None;
            return Task::none();
        }
        let t = self.apply_tanpura(ctx);
        let s = self.try_start_pending(ctx, false);
        Task::batch([t, s])
    }

    pub fn on_clicks_loaded(&mut self, ctx: &mut Ctx) -> Task<Message> {
        self.try_start_pending(ctx, false)
    }

    fn ensure_engine(&mut self, ctx: &mut Ctx) -> Option<Task<Message>> {
        let fresh = ctx.audio.is_none();
        if !ctx.ensure_audio() {
            return None;
        }
        if fresh {
            self.push_mixer(ctx);
        }
        let clicks = ctx.request_clicks();
        let tan = self.apply_tanpura(ctx);
        Some(Task::batch([clicks, tan]))
    }

    // ── Selection ────────────────────────────────────────────────────

    fn select_instrument(&mut self, name: &str) {
        self.instrument = Some(name.to_string());
        self.taal = None;
        self.raag = None;
        self.beat_index = None;
        self.matra_count = 0;
    }

    fn select_taal(&mut self, name: &str) {
        self.taal = Some(name.to_string());
        self.raag = None;
        self.beat_index = None;
        self.matra_count = 0;
    }

    fn select_raag(&mut self, name: &str, ctx: &mut Ctx) -> Task<Message> {
        self.raag = Some(name.to_string());
        self.set_bpm(self.bpm as f64);
        self.tempo_text = self.bpm.to_string();
        let t = self.apply_tempo(ctx);
        let load = if self.is_playing { self.switch_playing_raag(ctx) } else { self.preload(ctx) };
        Task::batch([t, load])
    }

    /// Select by names, as far as they match (0–3 levels).
    pub fn select_by_names(&mut self, ctx: &mut Ctx, instrument: &str, taal: Option<&str>, raag: Option<&str>, bpm: Option<f64>) -> (u32, Task<Message>) {
        if catalogue::instrument(instrument).is_none() {
            return (0, Task::none());
        }
        self.select_instrument(instrument);
        let Some(t) = taal.and_then(|t| catalogue::taal(instrument, t)) else { return (1, Task::none()) };
        self.select_taal(&t.name);
        let Some(r) = raag.filter(|r| t.raags.iter().any(|x| x.name == *r)) else { return (2, Task::none()) };
        if let Some(b) = bpm.filter(|b| *b > 0.0) {
            self.bpm = b.round() as u32;
        }
        let task = self.select_raag(r, ctx);
        (3, task)
    }

    fn set_bpm(&mut self, bpm: f64) {
        if let Some(t) = self.taal_data() {
            self.bpm = clamp_bpm(t, bpm);
        }
    }

    pub fn change_tempo(&mut self, ctx: &mut Ctx, bpm: f64) -> Task<Message> {
        if self.taal_data().is_none() {
            return Task::none();
        }
        self.set_bpm(bpm);
        self.tempo_text = self.bpm.to_string();
        self.apply_tempo(ctx)
    }

    fn apply_tempo(&mut self, ctx: &mut Ctx) -> Task<Message> {
        if let Some(out) = &mut ctx.audio {
            ctx.engine.set_params(out, Params { bpm: Some(self.bpm as f64), ..Default::default() });
            if self.is_playing && self.status_kind == StatusKind::Playing && self.count_in_until.is_none() {
                self.status = self.playing_status();
            }
        }
        Task::none()
    }

    pub fn bpm_to_progress(&self, bpm: f64) -> f64 {
        match self.taal_data() {
            Some(t) if t.max > t.min => (bpm - t.min as f64) / (t.max - t.min) as f64 * SLIDER_STEPS,
            _ => 0.0,
        }
    }

    fn progress_to_bpm(&self, p: f64) -> f64 {
        match self.taal_data() {
            Some(t) => (t.min as f64 + p / SLIDER_STEPS * (t.max - t.min) as f64).round(),
            None => self.bpm as f64,
        }
    }

    /// The preset tempo nearest the current one (highlighted).
    pub fn nearest_tempo(&self) -> Option<u32> {
        let t = self.taal_data()?;
        t.tempos.iter().copied().reduce(|a, b| if (b as f64 - self.bpm as f64).abs() < (a as f64 - self.bpm as f64).abs() { b } else { a })
    }

    fn apply_pitch(&mut self, ctx: &mut Ctx) -> Task<Message> {
        if let Some(out) = &mut ctx.audio {
            ctx.engine.set_params(out, Params { pitch: Some(self.lehra_pitch()), tanpura_ratio: Some(self.tanpura_ratio()), ..Default::default() });
        }
        // 'auto' tanpura follows Sa
        if self.tanpura_style == "auto" {
            return self.apply_tanpura(ctx);
        }
        Task::none()
    }

    fn set_custom_pitch(&mut self, ctx: &mut Ctx, hz: f64) -> Task<Message> {
        self.pitch_hz = hz;
        self.custom_pitch = true;
        self.apply_pitch(ctx)
    }

    // ── Transport ────────────────────────────────────────────────────

    pub fn toggle_play(&mut self, ctx: &mut Ctx) -> Task<Message> {
        if self.loading {
            self.fetch_id += 1;
            self.loading = false;
            self.pending = None;
            self.set_status("Ready", StatusKind::Idle);
            return Task::none();
        }
        if self.is_playing {
            self.pause(ctx);
            Task::none()
        } else {
            self.load_and_play(ctx)
        }
    }

    fn load_and_play(&mut self, ctx: &mut Ctx) -> Task<Message> {
        let (Some(t), Some(file)) = (self.taal_data(), self.raag_file()) else {
            self.set_status("Select instrument → taal → raag first", StatusKind::Idle);
            ctx.toast("Choose an instrument, a taal and a raag first.", ToastKind::Info);
            return Task::none();
        };
        let Some(prep) = self.ensure_engine(ctx) else {
            self.set_status(format!("Audio error: {}", ctx.audio_error.clone().unwrap_or_default()), StatusKind::Idle);
            self.badge = "Error".into();
            return Task::none();
        };
        self.loading = true;
        self.fetch_id += 1;
        let fetch = self.fetch_id;
        let (id, load) = ctx.request_raag(Waiter::LehraPlay(fetch), file, t, self.instrument_tuning());
        if !ctx.engine.is_loaded(id) {
            self.set_status("Loading audio…", StatusKind::Loading);
            self.badge = "Loading…".into();
            self.badge_loading = true;
        }
        Task::batch([prep, load])
    }

    /// A raag this page asked for is loaded (or failed).
    pub fn on_raag_ready(&mut self, ctx: &mut Ctx, id: u64, waiter: Waiter, result: Result<(), Arc<str>>) -> Task<Message> {
        match waiter {
            Waiter::LehraPlay(fetch) if fetch == self.fetch_id => match result {
                Ok(()) => {
                    self.pending = Some(PendingStart { fetch, id, deadline: Instant::now() + MEDIA_START_WAIT });
                    self.try_start_pending(ctx, false)
                }
                Err(e) => {
                    self.loading = false;
                    self.load_failed(ctx, &e);
                    Task::none()
                }
            },
            Waiter::LehraSwitch(fetch) if fetch == self.fetch_id => {
                match result {
                    Ok(()) if self.is_playing => {
                        let Some(t) = self.taal_data() else { return Task::none() };
                        let reset = self.playing_taal.is_none_or(|p| p.beats != t.beats);
                        if let Some(out) = &mut ctx.audio {
                            ctx.engine.set_params(out, Params { bpm: Some(self.bpm as f64), ..Default::default() });
                            ctx.engine.switch_raag(out, id, reset);
                        }
                        self.playing_taal = Some(t);
                        if reset {
                            self.sched_last_beat = None;
                        }
                        self.set_status(self.playing_status(), StatusKind::Playing);
                        if let Some(k) = self.current_key() {
                            finder::remember_played(&mut ctx.store, &k);
                        }
                    }
                    Ok(()) => {}
                    Err(e) => self.load_failed(ctx, &e),
                }
                Task::none()
            }
            _ => Task::none(),
        }
    }

    fn load_failed(&mut self, ctx: &mut Ctx, e: &str) {
        let raag = self.raag.clone().unwrap_or_default();
        self.set_status(format!("Audio error: {e}"), StatusKind::Idle);
        ctx.toast(&format!("Couldn’t load {raag}: {e}"), ToastKind::Error);
        self.badge = "Error".into();
        self.badge_loading = false;
        self.is_playing = false;
    }

    /// Start once the tanpura (and the count-in's click) are ready, or 800 ms have passed.
    fn try_start_pending(&mut self, ctx: &mut Ctx, timed_out: bool) -> Task<Message> {
        let Some(p) = &self.pending else { return Task::none() };
        if p.fetch != self.fetch_id {
            self.pending = None;
            return Task::none();
        }
        let tanpura_waiting = self.tanpura_wanted.as_ref().is_some_and(|k| ctx.drone_pending(k));
        let clicks_waiting = self.count_in && ctx.clicks_pending();
        if (tanpura_waiting || clicks_waiting) && !timed_out && Instant::now() < p.deadline {
            return Task::none();
        }
        let id = p.id;
        self.pending = None;
        self.start(ctx, id)
    }

    fn start(&mut self, ctx: &mut Ctx, id: u64) -> Task<Message> {
        let Some(t) = self.taal_data() else { return Task::none() };
        let Some(out) = &mut ctx.audio else { return Task::none() };
        let delay = if self.count_in { t.beats as f64 * 60.0 / self.bpm as f64 } else { 0.0 };
        self.count_in_beats = if self.count_in { t.beats } else { 0 };
        let sam = ctx.engine.play(out, id, self.bpm as f64, self.lehra_pitch(), self.tanpura_ratio(), self.is_looping, delay, 0.0);
        self.loading = false;
        self.playing_taal = Some(t);
        self.is_playing = true;
        self.sched_last_beat = None;
        self.notes.clear();
        self.request_wake_lock();
        self.riyaz_start = Some(Instant::now() + Duration::from_secs_f64(delay));
        if self.count_in {
            self.set_status(format!("Count-in: the lehra starts on sam ({} beats)", t.beats), StatusKind::Playing);
            self.count_in_until = Some(sam);
        } else {
            self.set_status(self.playing_status(), StatusKind::Playing);
            self.count_in_until = None;
        }
        self.badge = "Playing".into();
        self.badge_loading = false;
        if let Some(k) = self.current_key() {
            finder::remember_played(&mut ctx.store, &k);
        }
        self.on_playback_started(ctx);
        self.scheduler_tick(ctx);
        Task::none()
    }

    fn switch_playing_raag(&mut self, ctx: &mut Ctx) -> Task<Message> {
        let (Some(t), Some(file)) = (self.taal_data(), self.raag_file()) else { return Task::none() };
        if ctx.audio.is_none() {
            return Task::none();
        }
        self.fetch_id += 1;
        let (id, task) = ctx.request_raag(Waiter::LehraSwitch(self.fetch_id), file, t, self.instrument_tuning());
        if !ctx.engine.is_loaded(id) {
            self.set_status("Loading audio…", StatusKind::Loading);
        }
        task
    }

    fn preload(&mut self, ctx: &mut Ctx) -> Task<Message> {
        let (Some(t), Some(file)) = (self.taal_data(), self.raag_file()) else { return Task::none() };
        let Some(prep) = self.ensure_engine(ctx) else { return Task::none() };
        let (_, task) = ctx.request_raag(Waiter::Preload, file, t, self.instrument_tuning());
        Task::batch([prep, task])
    }

    pub fn pause(&mut self, ctx: &mut Ctx) {
        if !self.is_playing {
            return;
        }
        self.is_playing = false;
        self.process_riyaz(ctx);
        if let Some(out) = &mut ctx.audio {
            ctx.engine.stop(out);
        }
        self.playing_taal = None;
        self.release_wake_lock();
        self.set_status("Paused", StatusKind::Idle);
        self.on_playback_stopped(false);
    }

    pub fn stop(&mut self, ctx: &mut Ctx) {
        let was_loading = self.loading;
        self.loading = false;
        self.pending = None;
        if was_loading {
            self.fetch_id += 1;
        }
        self.is_playing = false;
        self.process_riyaz(ctx);
        if let Some(out) = &mut ctx.audio {
            ctx.engine.stop(out);
        }
        self.playing_taal = None;
        self.release_wake_lock();
        self.set_status("Stopped", StatusKind::Idle);
        self.badge = "Ready".into();
        self.badge_loading = false;
        self.on_playback_stopped(false);
        self.beat_index = None;
        self.matra_count = 0;
    }

    fn on_ended(&mut self, ctx: &mut Ctx) {
        if !self.is_playing {
            return;
        }
        self.is_playing = false;
        self.process_riyaz(ctx);
        self.playing_taal = None;
        self.release_wake_lock();
        self.set_status("Ready", StatusKind::Idle);
        self.on_playback_stopped(true);
    }

    fn on_playback_started(&mut self, ctx: &mut Ctx) {
        // the practice timer measures from the first sam
        self.pt_sam_time = ctx.engine.time_of_beat(0.0).unwrap_or(0.0);
        self.start_practice_session();
    }

    fn on_playback_stopped(&mut self, ended: bool) {
        self.sched_last_beat = None;
        self.notes.clear();
        self.count_in_until = None;
        if self.lt_run.is_some() {
            self.lt_cancel("Trainer stopped with playback.");
        }
        match &self.pt_session {
            Some(s) if ended && s.ending => {
                let d = describe_plan(&s.unit, s.amount);
                self.pt_bar = 1.0;
                self.pt_status = format!("Done: {d} of riyaz, ended on sam.");
            }
            Some(_) => {
                self.pt_bar = 0.0;
                self.pt_status.clear();
            }
            None => {}
        }
        self.pt_session = None;
    }

    pub fn set_looping(&mut self, ctx: &mut Ctx, on: bool) {
        self.is_looping = on;
        if let Some(out) = &mut ctx.audio {
            ctx.engine.set_params(out, Params { looping: Some(on), ..Default::default() });
        }
    }

    fn request_wake_lock(&mut self) {
        if !self.wake_lock || self.awake.is_some() {
            return;
        }
        self.awake = keepawake::Builder::default()
            .display(true)
            .idle(true)
            .reason("A lehra is playing")
            .app_name("Swaralaya")
            .app_reverse_domain("app.swaralaya")
            .create()
            .ok();
    }

    fn release_wake_lock(&mut self) {
        self.awake = None;
    }

    // ── Scheduler (scheduler.js) ─────────────────────────────────────

    /// Called from every UI tick: engine reports, metronome scheduling,
    /// the beat display, laya trainer and practice timer.
    pub fn tick(&mut self, ctx: &mut Ctx) -> Task<Message> {
        let reports = ctx.audio.as_mut().map(|a| a.poll()).unwrap_or_default();
        for r in reports {
            match ctx.engine.on_report(r) {
                Some(EngineEvent::Ended) => self.on_ended(ctx),
                Some(EngineEvent::ClockResumed) => self.scheduler_tick(ctx),
                None => {}
            }
        }
        let mut tasks = Vec::new();
        if self.pending.as_ref().is_some_and(|p| Instant::now() >= p.deadline) {
            tasks.push(self.try_start_pending(ctx, true));
        }
        if let Some((dir, next)) = self.hold {
            if Instant::now() >= next {
                self.hold = Some((dir, next + Duration::from_millis(80)));
                tasks.push(self.change_tempo(ctx, self.bpm as f64 + dir as f64));
            }
        }
        if let Some(sam) = self.count_in_until {
            if self.is_playing && ctx.now() >= sam {
                self.count_in_until = None;
                self.set_status(self.playing_status(), StatusKind::Playing);
            }
        }
        if self.is_playing {
            self.scheduler_tick(ctx);
            self.draw_beats(ctx);
        }
        tasks.push(self.export.tick(ctx));
        self.rec.tick(ctx, self.is_playing);
        Task::batch(tasks)
    }

    fn scheduler_tick(&mut self, ctx: &mut Ctx) {
        if !self.is_playing || ctx.audio.is_none() {
            return;
        }
        let Some(taal) = self.playing_taal else { return };
        let sub = self.subdivision.max(1) as i64;
        let now = ctx.now();
        let horizon = now + SCHEDULE_AHEAD_SEC;
        if let Some(b) = ctx.engine.beat_at(now) {
            self.laya_tick(ctx, b);
            self.practice_tick(ctx, b, now);
        }
        if !self.is_playing {
            return;
        }
        let mut k = match self.sched_last_beat {
            None => {
                let Some(b) = ctx.engine.beat_at(now) else { return };
                (-(self.count_in_beats as i64) * sub).max((b * sub as f64 - 1e-6).ceil() as i64)
            }
            Some(last) => (last * sub as f64 + 1e-6).floor() as i64 + 1,
        };
        let mut guard = 0;
        while guard < 64 {
            guard += 1;
            let beat = k as f64 / sub as f64;
            let Some(t) = ctx.engine.time_of_beat(beat) else { break };
            if t > horizon {
                break;
            }
            if t < now - 0.03 {
                let Some(b) = ctx.engine.beat_at(now) else { break };
                let last = ((b * sub as f64 - 1e-6).ceil() - 1.0) / sub as f64;
                self.sched_last_beat = Some(last);
                k = (last * sub as f64).round() as i64 + 1;
                continue;
            }
            self.sched_last_beat = Some(beat);
            let n = taal.beats as i64;
            let beat_in_cycle = (((beat + 1e-6).floor() as i64) % n + n) % n;
            let sub_beat = (k % sub + sub) % sub;
            self.schedule_note(ctx, beat_in_cycle as usize, sub_beat as u32, t.max(now), beat < -1e-6);
            k += 1;
        }
    }

    fn schedule_note(&mut self, ctx: &mut Ctx, beat: usize, sub_beat: u32, time: f64, count_in: bool) {
        if sub_beat == 0 {
            self.notes.push_back((beat, time));
            while self.notes.len() > 64 {
                self.notes.pop_front();
            }
        }
        if !self.metronome && !(count_in && sub_beat == 0) {
            return;
        }
        let sr = ctx.sr();
        let taal = self.playing_taal.or_else(|| self.taal_data());
        if let Some(v) = click_voice(Bus::Metronome, time, taal, beat as i64, sub_beat, self.metronome_sound, self.accents, ctx.clicks.as_deref(), sr) {
            ctx.send(AudioCmd::Shot(Box::new(v)));
        }
    }

    fn draw_beats(&mut self, ctx: &mut Ctx) {
        let heard = ctx.now() - ctx.latency();
        let mut current = None;
        while let Some(&(note, time)) = self.notes.front() {
            if time > heard {
                break;
            }
            current = Some(note);
            self.notes.pop_front();
        }
        if let Some(n) = current {
            self.beat_index = Some(n);
            self.matra_count = n as u32 + 1;
        }
    }

    /// The cumulative beat being heard now (the taal circle's hand).
    pub fn heard_beat(&self, ctx: &Ctx) -> Option<f64> {
        if !self.is_playing {
            return None;
        }
        ctx.engine.beat_at(ctx.now() - ctx.latency())
    }

    // ── Laya trainer (laya.js) ───────────────────────────────────────

    fn lt_cancel(&mut self, reason: &str) {
        self.lt_run = None;
        self.lt_status = reason.to_string();
    }

    pub fn lt_running(&self) -> bool {
        self.lt_run.is_some()
    }

    fn lt_begin(&mut self, ctx: &mut Ctx) -> Task<Message> {
        let Some(t) = self.taal_data().filter(|_| self.raag.is_some()) else {
            self.lt_status = "Select instrument → taal → raag first.".into();
            return Task::none();
        };
        let read = |s: &str, d: i64| s.trim().parse::<i64>().unwrap_or(d);
        let clamp = |v: i64| v.clamp(t.min as i64, t.max as i64);
        let start = clamp(read(&self.lt_start, self.bpm as i64));
        let target = clamp(read(&self.lt_target, self.bpm as i64));
        let step = read(&self.lt_step, 5).abs().max(1);
        let every = read(&self.lt_every, 2).max(1);
        self.lt_start = start.to_string();
        self.lt_target = target.to_string();
        self.lt_step = step.to_string();
        self.lt_every = every.to_string();
        if start == target {
            self.lt_status = format!("Start and target are the same (this taal plays {}–{} BPM).", t.min, t.max);
            return Task::none();
        }
        let tempo = self.change_tempo(ctx, start as f64);
        self.lt_run = Some(LayaRun { start, target, step, every, expected: self.bpm as i64, base: None, taal: None });
        self.lt_status = format!("Starting at {start} BPM…");
        self.lt_bar = 0.0;
        let play = if !self.is_playing { self.toggle_play(ctx) } else { Task::none() };
        Task::batch([tempo, play])
    }

    fn laya_tick(&mut self, ctx: &mut Ctx, beat: f64) {
        let Some(taal) = self.playing_taal else { return };
        let Some(run) = &mut self.lt_run else { return };
        if self.bpm as i64 != run.expected {
            let msg = format!("Trainer stopped: tempo changed by hand ({} BPM).", self.bpm);
            self.lt_cancel(&msg);
            return;
        }
        if beat < 0.0 {
            return;
        }
        let beats = taal.beats as f64;
        let cycle = (beat / beats + 1e-9).floor() as i64;
        if run.base.is_none() || run.taal.map(|t| t as *const Taal) != Some(taal as *const Taal) {
            let made = ((run.expected - run.start).abs() as f64 / run.step as f64).round() as i64;
            run.base = Some((beat / beats - 0.05).ceil() as i64 - made * run.every);
            run.taal = Some(taal);
        }
        let done = cycle - run.base.unwrap_or(0);
        let bpm = laya_tempo(run.start, run.target, run.step, run.every, done);
        let span = (run.target - run.start).abs() as f32;
        if bpm != run.expected {
            let (s, tg) = (run.start, run.target);
            let _ = (s, tg);
            let _ = self.change_tempo(ctx, bpm as f64);
            if let Some(run) = &mut self.lt_run {
                run.expected = self.bpm as i64;
            }
        }
        let Some(run) = &self.lt_run else { return };
        self.lt_bar = if span > 0.0 { (run.expected - run.start).abs() as f32 / span } else { 1.0 };
        if run.expected == run.target {
            self.lt_run = None;
            self.lt_status = format!("Target {} BPM reached — keep going!", self.bpm);
            self.lt_bar = 1.0;
            return;
        }
        let steps = done.max(0) / run.every;
        let left = (steps + 1) * run.every - done;
        let sign = if run.target > run.start { '+' } else { '−' };
        self.lt_status = format!(
            "{} BPM → {} · next {sign}{} in {left} cycle{}",
            run.expected,
            run.target,
            run.step,
            if left == 1 { "" } else { "s" }
        );
    }

    // ── Practice timer (practice.js) ─────────────────────────────────

    fn pt_plan(&self) -> Option<(String, u32)> {
        if self.pt_unit == "off" {
            return None;
        }
        let amount = self.pt_amount.trim().parse::<u32>().unwrap_or(1).max(1);
        Some((self.pt_unit.clone(), amount))
    }

    fn start_practice_session(&mut self) {
        self.pt_session = self.pt_plan().map(|(unit, amount)| PracticeSession { unit, amount, sam_time: self.pt_sam_time, ending: false });
        if let Some(s) = &self.pt_session {
            self.pt_bar = 0.0;
            self.pt_status = format!("Stops at sam after {}.", describe_plan(&s.unit, s.amount));
        }
    }

    fn practice_replan(&mut self) {
        if !self.is_playing || self.pt_session.as_ref().is_some_and(|s| s.ending) {
            return;
        }
        match self.pt_plan() {
            None => {
                self.pt_session = None;
                self.pt_bar = 0.0;
                self.pt_status.clear();
            }
            Some((unit, amount)) => self.pt_session = Some(PracticeSession { unit, amount, sam_time: self.pt_sam_time, ending: false }),
        }
    }

    fn practice_tick(&mut self, ctx: &mut Ctx, beat: f64, now: f64) {
        let Some(taal) = self.playing_taal else { return };
        let bpm = self.bpm as f64;
        let Some(s) = &mut self.pt_session else { return };
        let beats = taal.beats as f64;
        let elapsed = now - s.sam_time;
        if !s.ending && should_end_now(&s.unit, s.amount, beat, beats, bpm, elapsed) {
            s.ending = true;
            if let Some(out) = &mut ctx.audio {
                ctx.engine.set_params(out, Params { looping: Some(false), ..Default::default() });
            }
        }
        if beat < 0.0 {
            return;
        }
        if s.unit == "min" {
            let total = s.amount as f64 * 60.0;
            self.pt_bar = (elapsed / total).clamp(0.0, 1.0) as f32;
            self.pt_status = if s.ending { "Time is up — finishing on sam…".into() } else { format!("{} left", fmt_clock(total - elapsed)) };
        } else {
            let cycle = (s.amount as f64).min((beat / beats + 1e-9).floor() + 1.0) as u32;
            self.pt_bar = (beat / (s.amount as f64 * beats)).clamp(0.0, 1.0) as f32;
            self.pt_status = format!("Cycle {cycle} of {}{}", s.amount, if s.ending { " — last one" } else { "" });
        }
    }

    // ── Settings, presets, share (settings.js) ───────────────────────

    pub fn snapshot(&self) -> Value {
        let mut c = Map::new();
        let mut put = |k: &str, v: Value| {
            c.insert(k.to_string(), v);
        };
        put("lehraVol", json!(self.lehra_vol.to_string()));
        put("tanpuraVol", json!(self.tanpura_vol.to_string()));
        put("metronomeVol", json!(self.metronome_vol.to_string()));
        put("tanpuraStyleSelect", json!(self.tanpura_style));
        put("tanpuraFirstSelect", json!(self.tanpura_first));
        put("tanpuraPaceSelect", json!(self.tanpura_pace));
        put("fxBass", json!(self.fx_bass.to_string()));
        put("fxTreble", json!(self.fx_treble.to_string()));
        put("fxReverb", json!(self.fx_reverb.to_string()));
        put("metronomeToggle", json!(self.metronome));
        put("metronomeSoundSelect", json!(self.metronome_sound.key()));
        put("metronomeSubdivisionSelect", json!(self.subdivision.to_string()));
        put("metronomeAccentsToggle", json!(self.accents));
        put("countInToggle", json!(self.count_in));
        put("wakeLockToggle", json!(self.wake_lock));
        put("mediaOutputToggle", json!(self.media_output));
        put("ltStart", json!(self.lt_start));
        put("ltTarget", json!(self.lt_target));
        put("ltStep", json!(self.lt_step));
        put("ltEvery", json!(self.lt_every));
        put("ptUnit", json!(self.pt_unit));
        put("ptAmount", json!(self.pt_amount));
        self.export.persist(&mut put);
        json!({
            "v": 1,
            "instrument": self.instrument,
            "taal": self.taal,
            "raag": self.raag,
            "bpm": self.bpm,
            "pitchHz": self.pitch_hz,
            "pitchPreset": self.pitch_preset,
            "loop": self.is_looping,
            "controls": Value::Object(c),
        })
    }

    pub fn save_settings(&self, ctx: &mut Ctx) {
        ctx.store.set(SETTINGS_KEY, self.snapshot());
    }

    pub fn restore(&mut self, ctx: &mut Ctx) -> Task<Message> {
        let Some(s) = ctx.store.get(SETTINGS_KEY).cloned().and_then(|v| parse_settings(&v)) else { return Task::none() };
        let t = self.apply_settings(ctx, &s);
        if self.raag.is_some() {
            self.set_status("Ready — your last setup is restored", StatusKind::Idle);
        }
        t
    }

    fn restore_control(&mut self, id: &str, v: &Value) {
        let s = v.as_str();
        let b = v.as_bool();
        let num = |x: Option<&str>| x.and_then(|x| x.trim().parse::<f64>().ok());
        match id {
            "lehraVol" => if let Some(n) = num(s) { self.lehra_vol = n.clamp(0.0, 100.0) as u32 },
            "tanpuraVol" => if let Some(n) = num(s) { self.tanpura_vol = n.clamp(0.0, 100.0) as u32 },
            "metronomeVol" => if let Some(n) = num(s) { self.metronome_vol = n.clamp(0.0, 100.0) as u32 },
            "tanpuraStyleSelect" => if let Some(x) = s.filter(|x| TANPURA_STYLES.iter().any(|o| o.0 == *x)) { self.tanpura_style = x.into() },
            "tanpuraFirstSelect" => if let Some(x) = s.filter(|x| TANPURA_FIRSTS.iter().any(|o| o.0 == *x)) { self.tanpura_first = x.into() },
            "tanpuraPaceSelect" => if let Some(x) = s.filter(|x| PACES.iter().any(|o| o.0 == *x)) { self.tanpura_pace = x.into() },
            "fxBass" => if let Some(n) = num(s) { self.fx_bass = n.clamp(-12.0, 12.0) as i32 },
            "fxTreble" => if let Some(n) = num(s) { self.fx_treble = n.clamp(-12.0, 12.0) as i32 },
            "fxReverb" => if let Some(n) = num(s) { self.fx_reverb = n.clamp(0.0, 100.0) as u32 },
            "metronomeToggle" => if let Some(x) = b { self.metronome = x },
            "metronomeSoundSelect" => if let Some(x) = s.and_then(ClickSound::from_key) { self.metronome_sound = x },
            "metronomeSubdivisionSelect" => if let Some(n) = num(s).filter(|n| [1.0, 2.0, 3.0, 4.0].contains(n)) { self.subdivision = n as u32 },
            "metronomeAccentsToggle" => if let Some(x) = b { self.accents = x },
            "countInToggle" => if let Some(x) = b { self.count_in = x },
            "wakeLockToggle" => if let Some(x) = b { self.wake_lock = x },
            "mediaOutputToggle" => if let Some(x) = b { self.media_output = x },
            "ltStart" => if let Some(x) = s { self.lt_start = x.into() },
            "ltTarget" => if let Some(x) = s { self.lt_target = x.into() },
            "ltStep" => if let Some(x) = s { self.lt_step = x.into() },
            "ltEvery" => if let Some(x) = s { self.lt_every = x.into() },
            "ptUnit" => if let Some(x) = s.filter(|x| PT_UNITS.iter().any(|o| o.0 == *x)) { self.pt_unit = x.into() },
            "ptAmount" => if let Some(x) = s { self.pt_amount = x.into() },
            other => self.export.restore_control(other, v),
        }
    }

    pub fn apply_settings(&mut self, ctx: &mut Ctx, s: &Settings) -> Task<Message> {
        for (id, v) in &s.controls {
            self.restore_control(id, v);
        }
        self.push_mixer(ctx);
        let mut tasks = Vec::new();
        if let Some(p) = s.pitch_preset.as_deref().filter(|p| PITCHES.iter().any(|x| x.0 == *p)) {
            self.pitch_preset = p.to_string();
            self.pitch_hz = p.parse().unwrap_or(BASE_HZ);
            self.custom_pitch = false;
        }
        if let Some(hz) = s.pitch_hz {
            if (hz - self.pitch_hz).abs() > 1e-6 {
                self.pitch_hz = hz;
                self.custom_pitch = true;
            }
        }
        self.fine_tune_text = format!("{:.2}", self.pitch_hz);
        tasks.push(self.apply_pitch(ctx));
        if let Some(l) = s.looping {
            if l != self.is_looping {
                self.set_looping(ctx, l);
            }
        }
        if let Some(inst) = &s.instrument {
            let (_, t) = self.select_by_names(ctx, inst, s.taal.as_deref(), s.raag.as_deref(), s.bpm);
            tasks.push(t);
        }
        if ctx.audio.is_some() {
            tasks.push(self.apply_tanpura(ctx));
        }
        self.save_settings(ctx);
        Task::batch(tasks)
    }

    pub fn presets(ctx: &Ctx) -> Vec<(String, Settings)> {
        match ctx.store.get(PRESETS_KEY) {
            Some(Value::Array(a)) => a
                .iter()
                .filter_map(|p| {
                    let name = p.get("name")?.as_str().filter(|n| !n.is_empty())?.to_string();
                    Some((name, parse_settings(p.get("settings")?)?))
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    fn store_presets(ctx: &mut Ctx, list: &[(String, Value)]) {
        let arr: Vec<Value> = list.iter().map(|(n, s)| json!({"name": n, "settings": s})).collect();
        ctx.store.set(PRESETS_KEY, Value::Array(arr));
    }

    fn raw_presets(ctx: &Ctx) -> Vec<(String, Value)> {
        match ctx.store.get(PRESETS_KEY) {
            Some(Value::Array(a)) => a
                .iter()
                .filter_map(|p| Some((p.get("name")?.as_str()?.to_string(), p.get("settings")?.clone())))
                .filter(|(n, s)| !n.is_empty() && parse_settings(s).is_some())
                .collect(),
            _ => Vec::new(),
        }
    }

    // ── Update ───────────────────────────────────────────────────────

    pub fn update(&mut self, msg: Msg, ctx: &mut Ctx) -> Task<Message> {
        let task = self.update_inner(msg, ctx);
        self.save_settings(ctx);
        task
    }

    fn update_inner(&mut self, msg: Msg, ctx: &mut Ctx) -> Task<Message> {
        match msg {
            Msg::SelectInstrument(name) => {
                self.select_instrument(&name);
                Task::none()
            }
            Msg::SelectTaal(name) => {
                self.select_taal(&name);
                Task::none()
            }
            Msg::SelectRaag(name) => self.select_raag(&name, ctx),
            Msg::TogglePlay => self.toggle_play(ctx),
            #[cfg(windows)]
            Msg::MediaPlay => {
                if self.is_playing || self.loading { Task::none() } else { self.toggle_play(ctx) }
            }
            #[cfg(windows)]
            Msg::MediaPause => {
                if self.loading { self.stop(ctx); } else { self.pause(ctx); }
                Task::none()
            }
            Msg::Stop => {
                self.stop(ctx);
                Task::none()
            }
            Msg::ToggleLoop => {
                let on = !self.is_looping;
                self.set_looping(ctx, on);
                Task::none()
            }
            Msg::TempoSlider(p) => {
                if self.taal_data().is_none() {
                    return Task::none();
                }
                let bpm = self.progress_to_bpm(p);
                self.change_tempo(ctx, bpm)
            }
            Msg::TempoHold(d) => {
                self.hold = Some((d, Instant::now() + Duration::from_millis(80)));
                self.change_tempo(ctx, self.bpm as f64 + d as f64)
            }
            Msg::TempoRelease => {
                self.hold = None;
                Task::none()
            }
            Msg::TempoPreset(t) => self.change_tempo(ctx, t as f64),
            Msg::TempoInput(s) => {
                self.tempo_text = s.chars().filter(char::is_ascii_digit).take(3).collect();
                if let (Ok(v), Some(t)) = (self.tempo_text.parse::<u32>(), self.taal_data()) {
                    if v >= t.min && v <= t.max {
                        self.bpm = v;
                    }
                }
                Task::none()
            }
            Msg::TempoSubmit => match self.tempo_text.parse::<u32>() {
                Ok(v) => self.change_tempo(ctx, v as f64),
                Err(_) => {
                    self.tempo_text = self.bpm.to_string();
                    Task::none()
                }
            },
            Msg::Tap => {
                if self.taal_data().is_none() {
                    return Task::none();
                }
                let now = Instant::now();
                match self.tap_times.last() {
                    Some(&last) if now.duration_since(last) <= Duration::from_secs(2) => {
                        if now.duration_since(last) < Duration::from_millis(100) {
                            return Task::none();
                        }
                        self.tap_times.push(now);
                        if self.tap_times.len() > 6 {
                            self.tap_times.remove(0);
                        }
                        let n = self.tap_times.len();
                        let total = self.tap_times[n - 1].duration_since(self.tap_times[0]).as_secs_f64() * 1000.0;
                        let t = self.change_tempo(ctx, (60000.0 / (total / (n - 1) as f64)).round());
                        self.set_status(format!("Tap tempo: {} BPM", self.bpm), StatusKind::Idle);
                        t
                    }
                    _ => {
                        self.tap_times = vec![now];
                        self.set_status("Tap again to set tempo…", StatusKind::Idle);
                        Task::none()
                    }
                }
            }
            Msg::Pitch(v) => {
                let Ok(hz) = v.parse::<f64>() else { return Task::none() };
                self.pitch_preset = v;
                self.custom_pitch = false;
                self.fine_tune_text = format!("{hz:.2}");
                if hz == self.pitch_hz {
                    return Task::none();
                }
                self.pitch_hz = hz;
                self.apply_pitch(ctx)
            }
            Msg::FineTune(s) => {
                self.fine_tune_text = s;
                match self.fine_tune_text.trim().parse::<f64>() {
                    Ok(v) if (FINE_TUNE_MIN_HZ..=FINE_TUNE_MAX_HZ).contains(&v) => self.set_custom_pitch(ctx, v),
                    _ => Task::none(),
                }
            }
            Msg::FineTuneSubmit => {
                let v = self.fine_tune_text.trim().parse::<f64>().unwrap_or(self.pitch_hz).clamp(FINE_TUNE_MIN_HZ, FINE_TUNE_MAX_HZ);
                self.fine_tune_text = format!("{v:.2}");
                if v != self.pitch_hz {
                    return self.set_custom_pitch(ctx, v);
                }
                Task::none()
            }
            Msg::LehraVol(v) => {
                self.lehra_vol = v;
                ctx.send(AudioCmd::LehraGain(v as f32 / 100.0));
                Task::none()
            }
            Msg::TanpuraVol(v) => {
                self.tanpura_vol = v;
                ctx.send(AudioCmd::TanpuraGain(v as f32 / 100.0));
                Task::none()
            }
            Msg::MetronomeVol(v) => {
                self.metronome_vol = v;
                ctx.send(AudioCmd::BusGain(Bus::Metronome, v as f32 / 100.0));
                Task::none()
            }
            Msg::FxBass(v) => {
                self.fx_bass = v;
                self.push_fx(ctx);
                Task::none()
            }
            Msg::FxTreble(v) => {
                self.fx_treble = v;
                self.push_fx(ctx);
                Task::none()
            }
            Msg::FxReverb(v) => {
                self.fx_reverb = v;
                self.push_fx(ctx);
                Task::none()
            }
            Msg::TanpuraStyle(s) => {
                self.tanpura_style = s;
                self.apply_tanpura(ctx)
            }
            Msg::TanpuraFirst(s) => {
                self.tanpura_first = s;
                self.apply_tanpura(ctx)
            }
            Msg::TanpuraPace(s) => {
                self.tanpura_pace = s;
                self.apply_tanpura(ctx)
            }
            Msg::Metronome(on) => {
                self.metronome = on;
                Task::none()
            }
            Msg::MetronomeSound(s) => {
                self.metronome_sound = s;
                Task::none()
            }
            Msg::Subdivision(n) => {
                self.subdivision = n.max(1);
                Task::none()
            }
            Msg::Accents(on) => {
                self.accents = on;
                Task::none()
            }
            Msg::CountIn(on) => {
                self.count_in = on;
                Task::none()
            }
            Msg::WakeLock(on) => {
                self.wake_lock = on;
                if !on {
                    self.release_wake_lock();
                } else if self.is_playing {
                    self.request_wake_lock();
                }
                Task::none()
            }
            Msg::MediaOutput(on) => {
                self.media_output = on;
                Task::none()
            }
            Msg::Search(s) => {
                self.search = s;
                self.search_active = if finder::search(&self.search).is_empty() { None } else { Some(0) };
                Task::none()
            }
            Msg::SearchMove(d) => {
                let n = finder::search(&self.search).len() as i32;
                if n > 0 {
                    let cur = self.search_active.map_or(-1, |i| i as i32);
                    self.search_active = Some(((cur + d + n) % n) as usize);
                }
                Task::none()
            }
            Msg::SearchPick(i) => {
                let results = finder::search(&self.search);
                let Some(e) = i.or(self.search_active).and_then(|i| results.get(i)).copied() else { return Task::none() };
                self.search.clear();
                self.search_active = None;
                self.choose(ctx, &e.key)
            }
            Msg::SearchClear => {
                self.search.clear();
                self.search_active = None;
                Task::none()
            }
            Msg::Chip(key) => self.choose(ctx, &key),
            Msg::ToggleFavourite => {
                if let Some(k) = self.current_key() {
                    finder::toggle_favourite(&mut ctx.store, &k);
                }
                Task::none()
            }
            Msg::Lt(field, v) => {
                let v: String = v.chars().filter(char::is_ascii_digit).take(3).collect();
                match field {
                    LtField::Start => self.lt_start = v,
                    LtField::Target => self.lt_target = v,
                    LtField::Step => self.lt_step = v,
                    LtField::Every => self.lt_every = v,
                }
                Task::none()
            }
            Msg::LtToggle => {
                if self.lt_run.is_some() {
                    self.lt_cancel("Trainer stopped.");
                    Task::none()
                } else {
                    self.lt_begin(ctx)
                }
            }
            Msg::PtUnit(u) => {
                self.pt_unit = u;
                self.practice_replan();
                Task::none()
            }
            Msg::PtAmount(a) => {
                self.pt_amount = a.chars().filter(char::is_ascii_digit).take(3).collect();
                self.practice_replan();
                Task::none()
            }
            Msg::PresetName(s) => {
                self.preset_name = s.chars().take(40).collect();
                Task::none()
            }
            Msg::PresetSave => {
                let name = self.preset_name.trim().chars().take(40).collect::<String>();
                if name.is_empty() {
                    return Task::none();
                }
                let mut list = Self::raw_presets(ctx);
                if !list.iter().any(|p| p.0 == name) && list.len() >= MAX_PRESETS {
                    ctx.toast(&format!("You can keep up to {MAX_PRESETS} presets. Delete one first."), ToastKind::Error);
                    return Task::none();
                }
                list.retain(|p| p.0 != name);
                list.push((name.clone(), self.snapshot()));
                list.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
                Self::store_presets(ctx, &list);
                self.preset_name.clear();
                ctx.toast(&format!("Preset “{name}” saved"), ToastKind::Success);
                Task::none()
            }
            Msg::PresetApply(name) => {
                let Some((_, s)) = Self::presets(ctx).into_iter().find(|p| p.0 == name) else { return Task::none() };
                let t = self.apply_settings(ctx, &s);
                self.set_status(format!("Preset “{name}” applied"), if self.is_playing { StatusKind::Playing } else { StatusKind::Idle });
                ctx.toast(&format!("Preset “{name}” applied"), ToastKind::Success);
                Task::batch([t, Task::done(Message::CloseModal)])
            }
            Msg::PresetDelete(name) => {
                let list: Vec<_> = Self::raw_presets(ctx).into_iter().filter(|p| p.0 != name).collect();
                Self::store_presets(ctx, &list);
                self.preset_confirm = None;
                Task::none()
            }
            Msg::PresetDeleteConfirm(name) => {
                self.preset_confirm = name;
                Task::none()
            }
            Msg::ShareCopy => {
                self.share_code = crate::share::encode(&json!({"app": SETUP_APP, "s": self.snapshot()}));
                self.share_status = match arboard::Clipboard::new().and_then(|mut c| c.set_text(self.share_code.clone())) {
                    Ok(()) => "Code copied — whoever opens it in Swaralaya gets this exact setup.".into(),
                    Err(_) => "Copy the code above to share this setup.".into(),
                };
                Task::none()
            }
            Msg::ShareInput(s) => {
                self.share_input = s;
                Task::none()
            }
            Msg::ShareOpen => {
                let parsed = crate::share::payload_from(&self.share_input, "s")
                    .ok_or_else(|| "it isn’t a setup code".to_string())
                    .and_then(|p| crate::share::decode(&p))
                    .and_then(|obj| {
                        (obj.get("app").and_then(Value::as_str) == Some(SETUP_APP))
                            .then(|| obj.get("s").and_then(parse_settings))
                            .flatten()
                            .ok_or_else(|| "it isn’t a Lehra setup".to_string())
                    });
                match parsed {
                    Ok(s) => {
                        self.share_input.clear();
                        let t = self.apply_settings(ctx, &s);
                        let summary = preset_summary(&s);
                        self.set_status(format!("Opened a shared setup: {summary}"), StatusKind::Idle);
                        ctx.toast_for(&format!("Opened a shared setup: {summary}"), ToastKind::Success, Duration::from_secs(6));
                        Task::batch([t, Task::done(Message::CloseModal), Task::done(Message::Nav(Page::Lehra))])
                    }
                    Err(e) => {
                        self.share_status = format!("This code can't be opened: {e}");
                        Task::none()
                    }
                }
            }
            Msg::Export(m) => self.export_update(m, ctx),
            Msg::Rec(m) => {
                let sa = self.pitch_hz;
                let raag = self.raag.clone();
                let playing = self.is_playing;
                self.rec.update(m, ctx, sa, raag, playing)
            }
            Msg::PrepareEngine => self.ensure_engine(ctx).unwrap_or_else(Task::none),
            Msg::Scrolled(y) => {
                self.scroll_y = y;
                Task::none()
            }
        }
    }

    fn export_update(&mut self, m: export::Msg, ctx: &mut Ctx) -> Task<Message> {
        let job = self.export_job(ctx);
        self.export.update(m, ctx, job)
    }

    /// What an export would render now (None until a raag is chosen).
    pub fn export_job(&self, ctx: &Ctx) -> Option<export::Job> {
        let t = self.taal_data()?;
        let file = self.raag_file()?;
        let tanpura = self.export.tanpura && self.tanpura_vol > 0;
        let _ = ctx;
        Some(export::Job {
            raag: self.raag.clone()?,
            instrument: self.instrument.clone()?,
            taal_name: short_taal(self.taal.as_deref()?).to_string(),
            file: file.to_string(),
            tuning: self.instrument_tuning(),
            taal: t,
            bpm: self.bpm,
            pitch_hz: self.pitch_hz,
            sa: if self.custom_pitch { format!("{:.1} Hz", self.pitch_hz) } else { pitch_label(&self.pitch_preset) },
            lehra_vol: self.lehra_vol as f32 / 100.0,
            tanpura_vol: if tanpura { self.tanpura_vol as f32 / 100.0 } else { 0.0 },
            metronome_vol: self.metronome_vol as f32 / 100.0,
            bass: self.fx_bass as f32,
            treble: self.fx_treble as f32,
            reverb: self.fx_reverb as f32 / 100.0,
            tanpura_key: tanpura.then(|| self.tanpura_key()),
            click: self.export.metronome.then_some((self.metronome_sound, self.subdivision.max(1), self.accents)),
        })
    }

    fn choose(&mut self, ctx: &mut Ctx, key: &str) -> Task<Message> {
        if Some(key) == self.current_key().as_deref() {
            return Task::none();
        }
        let Some(e) = finder::by_key(key) else { return Task::none() };
        let (_, t) = self.select_by_names(ctx, &e.instrument.clone(), Some(&e.taal.clone()), Some(&e.raag.clone()), None);
        t
    }

    pub fn is_adjusting_tempo(&self) -> bool {
        self.hold.is_some()
    }

    /// Leaving the Lehra page (lehra/index.js leaveLehra).
    pub fn leave(&mut self, ctx: &mut Ctx) -> Task<Message> {
        self.hold = None;
        let finish = self.rec.stop(ctx);
        if self.is_playing || self.loading {
            self.stop(ctx);
        }
        finish
    }

    /// Keyboard shortcuts on the Lehra page.
    pub fn shortcut(&mut self, ctx: &mut Ctx, key: &str, shift: bool, repeat: bool) -> Option<Task<Message>> {
        match key {
            "space" => Some(self.toggle_play(ctx)),
            // with the finder open, the arrows move through its results
            "up" | "down" if !self.search.trim().is_empty() => Some(self.update(Msg::SearchMove(if key == "up" { -1 } else { 1 }), ctx)),
            "up" | "down" => {
                let d = if key == "up" { 1.0 } else { -1.0 } * if shift { 5.0 } else { 1.0 };
                Some(self.change_tempo(ctx, self.bpm as f64 + d))
            }
            _ if repeat => None,
            "s" => {
                self.stop(ctx);
                Some(Task::none())
            }
            "l" => {
                let on = !self.is_looping;
                self.set_looping(ctx, on);
                Some(Task::none())
            }
            "m" => {
                self.metronome = !self.metronome;
                Some(Task::none())
            }
            "t" => Some(self.update(Msg::Tap, ctx)),
            _ => None,
        }
    }
}

pub fn laya_tempo(start: i64, target: i64, step: i64, every: i64, cycles_done: i64) -> i64 {
    let dir = (target - start).signum();
    let bpm = start + dir * (cycles_done.max(0) / every) * step;
    if dir > 0 {
        bpm.min(target)
    } else {
        bpm.max(target)
    }
}

pub fn should_end_now(unit: &str, amount: u32, beat: f64, beats: f64, bpm: f64, elapsed: f64) -> bool {
    if beat < 0.0 {
        return false;
    }
    let cycle = (beat / beats + 1e-9).floor();
    let to_next_sam = ((cycle + 1.0) * beats - beat) * 60.0 / bpm;
    if to_next_sam < MIN_LEAD_SEC {
        return false;
    }
    match unit {
        "cycles" => cycle >= amount as f64 - 1.0,
        "min" => elapsed >= amount as f64 * 60.0,
        _ => false,
    }
}

fn describe_plan(unit: &str, amount: u32) -> String {
    if unit == "min" {
        format!("{amount} min")
    } else {
        format!("{amount} cycle{}", if amount == 1 { "" } else { "s" })
    }
}

pub fn fmt_clock(sec: f64) -> String {
    let s = sec.max(0.0).ceil() as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// A validated saved setup (settings.js parseSettings).
#[derive(Clone, Debug, Default)]
pub struct Settings {
    pub instrument: Option<String>,
    pub taal: Option<String>,
    pub raag: Option<String>,
    pub bpm: Option<f64>,
    pub pitch_hz: Option<f64>,
    pub pitch_preset: Option<String>,
    pub looping: Option<bool>,
    pub controls: Vec<(String, Value)>,
}

pub fn parse_settings(v: &Value) -> Option<Settings> {
    let v = match v {
        Value::String(s) => serde_json::from_str::<Value>(s).ok()?,
        other => other.clone(),
    };
    let o = v.as_object()?;
    if o.get("v").and_then(Value::as_f64) != Some(1.0) {
        return None;
    }
    let s = |k: &str| o.get(k).and_then(Value::as_str).filter(|x| !x.is_empty()).map(str::to_string);
    let n = |k: &str| o.get(k).and_then(Value::as_f64).filter(|x| x.is_finite());
    let mut out = Settings {
        instrument: s("instrument"),
        taal: s("taal"),
        raag: s("raag"),
        bpm: n("bpm").filter(|b| *b > 0.0),
        pitch_hz: n("pitchHz").filter(|p| (FINE_TUNE_MIN_HZ..=FINE_TUNE_MAX_HZ).contains(p)),
        pitch_preset: s("pitchPreset"),
        looping: o.get("loop").and_then(Value::as_bool),
        controls: Vec::new(),
    };
    if let Some(Value::Object(c)) = o.get("controls") {
        for (k, v) in c {
            if v.is_string() || v.is_boolean() {
                out.controls.push((k.clone(), v.clone()));
            }
        }
    }
    Some(out)
}

pub fn preset_summary(s: &Settings) -> String {
    let parts: Vec<String> = [
        s.instrument.clone(),
        s.taal.as_deref().map(|t| short_taal(t).to_string()),
        s.raag.clone(),
        s.bpm.map(|b| format!("{b} BPM")),
        s.pitch_hz.map(|p| format!("Sa {p:.2} Hz")),
    ]
    .into_iter()
    .flatten()
    .collect();
    if parts.is_empty() {
        "Mixer and options only".into()
    } else {
        parts.join(" · ")
    }
}

impl Default for Lehra {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn repeated_media_play_does_not_cancel_loading_and_pause_cancels_it() {
        let mut ctx = Ctx::new(crate::store::Store::memory());
        let mut player = Lehra::new();
        player.loading = true;
        let fetch = player.fetch_id;
        let _ = player.update(Msg::MediaPlay, &mut ctx);
        let _ = player.update(Msg::MediaPlay, &mut ctx);
        assert!(player.loading);
        assert_eq!(player.fetch_id, fetch);
        let _ = player.update(Msg::MediaPause, &mut ctx);
        assert!(!player.loading);
        assert!(!player.is_playing);
        assert!(player.fetch_id > fetch);
        let _ = player.update(Msg::MediaPause, &mut ctx);
        assert!(!player.is_playing);
    }

    #[test]
    fn laya_ramps_and_stops_at_target() {
        assert_eq!(laya_tempo(60, 80, 5, 2, 0), 60);
        assert_eq!(laya_tempo(60, 80, 5, 2, 3), 65);
        assert_eq!(laya_tempo(60, 80, 5, 2, 100), 80);
        assert_eq!(laya_tempo(120, 100, 7, 1, 2), 106);
        assert_eq!(laya_tempo(120, 100, 7, 1, 9), 100);
    }

    #[test]
    fn practice_ends_on_last_cycle() {
        assert!(!should_end_now("cycles", 2, 10.0, 16.0, 90.0, 0.0));
        assert!(should_end_now("cycles", 2, 17.0, 16.0, 90.0, 0.0));
        // too close to the next sam to stop cleanly
        assert!(!should_end_now("cycles", 2, 31.9, 16.0, 90.0, 0.0));
        assert!(should_end_now("min", 1, 40.0, 16.0, 90.0, 61.0));
        assert!(!should_end_now("min", 1, -1.0, 16.0, 90.0, 61.0));
    }

    #[test]
    fn settings_parse_and_summary() {
        let v = json!({"v": 1, "instrument": "Sarangi", "taal": "Teentaal (16 beats)", "raag": "Yaman", "bpm": 90, "pitchHz": 146.83,
            "pitchPreset": "146.83", "loop": true, "controls": {"lehraVol": "70", "metronomeToggle": true, "bad": 3}});
        let s = parse_settings(&v).unwrap();
        assert_eq!(s.controls.len(), 2);
        assert_eq!(preset_summary(&s), "Sarangi · Teentaal · Yaman · 90 BPM · Sa 146.83 Hz");
        assert!(parse_settings(&json!({"v": 2})).is_none());
        assert_eq!(preset_summary(&Settings::default()), "Mixer and options only");
    }
}
