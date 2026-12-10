//! Riyaz games (games/*.js): Swar Pehchaan (hear a swar against Sa, name it)
//! and Sam Pakdo (the lehra plays; tap exactly on sam).

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::{Duration, Instant};

use iced::Task;
use serde_json::{json, Value};

use crate::app::Message;
use crate::audio::graph::AudioCmd;
use crate::catalogue::{self, Taal};
use crate::ctx::{Ctx, Waiter};
use crate::dsp::voice::{Bus, Drone};
use crate::lehra::engine::Params;
use crate::lehra::sounds::{BASE_HZ, TANPURA_BASE_HZ};
use crate::synth::play_swar;

pub const PROGRESS_KEY: &str = "swaralaya_games_v1";

// ── Rules (rules.js) ─────────────────────────────────────────────────

/// (id, name, qualifier, just ratio)
pub const SWARAS: [(char, &str, Option<&str>, f64); 12] = [
    ('S', "Sa", None, 1.0),
    ('r', "Re", Some("komal"), 16.0 / 15.0),
    ('R', "Re", None, 9.0 / 8.0),
    ('g', "Ga", Some("komal"), 6.0 / 5.0),
    ('G', "Ga", None, 5.0 / 4.0),
    ('M', "Ma", None, 4.0 / 3.0),
    ('m', "Ma", Some("tivra"), 45.0 / 32.0),
    ('P', "Pa", None, 3.0 / 2.0),
    ('d', "Dha", Some("komal"), 8.0 / 5.0),
    ('D', "Dha", None, 5.0 / 3.0),
    ('n', "Ni", Some("komal"), 16.0 / 9.0),
    ('N', "Ni", None, 15.0 / 8.0),
];

pub fn swar(id: char) -> &'static (char, &'static str, Option<&'static str>, f64) {
    SWARAS.iter().find(|s| s.0 == id).unwrap_or(&SWARAS[0])
}

pub fn swar_label(id: char) -> String {
    let s = swar(id);
    match s.2 {
        Some(q) => format!("{q} {}", s.1),
        None => s.1.to_string(),
    }
}

pub struct SwarLevel {
    pub name: &'static str,
    pub pool: &'static [char],
    pub octaves: &'static [i32],
}

const ALL: [char; 12] = ['S', 'r', 'R', 'g', 'G', 'M', 'm', 'P', 'd', 'D', 'n', 'N'];
pub const SWAR_LEVELS: [SwarLevel; 5] = [
    SwarLevel { name: "Bhupali", pool: &['S', 'R', 'G', 'P', 'D'], octaves: &[0] },
    SwarLevel { name: "Shuddha", pool: &['S', 'R', 'G', 'M', 'P', 'D', 'N'], octaves: &[0] },
    SwarLevel { name: "Komal Re, Ga", pool: &['S', 'r', 'R', 'g', 'G', 'M', 'P', 'D', 'N'], octaves: &[0] },
    SwarLevel { name: "All twelve", pool: &ALL, octaves: &[0] },
    SwarLevel { name: "Three saptaks", pool: &ALL, octaves: &[-1, 0, 1] },
];
pub const CORRECT_PER_LEVEL: u32 = 5;
pub const LIVES: u32 = 3;
const NOTE_SEC: f64 = 1.3;
pub const INTRO: &str = "A drone plays Sa; then listen for the mystery swar and find it on the keyboard.";
pub const WHITE: [char; 7] = ['S', 'R', 'G', 'M', 'P', 'D', 'N'];
/// Black keys sit on the boundary after this many white keys.
pub const BLACK: [(char, u32); 5] = [('r', 1), ('g', 2), ('m', 4), ('d', 5), ('n', 6)];

pub fn swar_level(correct: u32) -> usize {
    ((correct / CORRECT_PER_LEVEL) as usize).min(SWAR_LEVELS.len() - 1)
}

pub fn next_question(level: usize, previous: Option<char>, random: &mut impl FnMut() -> f64) -> (char, i32) {
    let l = &SWAR_LEVELS[level];
    let choices: Vec<char> = if l.pool.len() > 1 { l.pool.iter().copied().filter(|c| Some(*c) != previous).collect() } else { l.pool.to_vec() };
    let id = choices[((random() * choices.len() as f64) as usize).min(choices.len() - 1)];
    let octave = l.octaves[((random() * l.octaves.len() as f64) as usize).min(l.octaves.len() - 1)];
    (id, octave)
}

pub fn swar_hz(sa: f64, id: char, octave: i32) -> f64 {
    sa * swar(id).3 * 2f64.powi(octave)
}

pub fn multiplier(streak: u32) -> u32 {
    (1 + streak / 3).min(4)
}

pub fn swar_points(seconds: f64, streak: u32) -> u32 {
    let speed = (50.0 * (1.0 - (seconds - 1.0) / 4.0).clamp(0.0, 1.0)).round() as u32;
    100 * multiplier(streak) + speed
}

/// The swaras most often mistaken: (asked, answered, times), most frequent first.
pub fn trickiest(mistakes: &[(char, char)], limit: usize) -> Vec<(char, char, u32)> {
    let mut counts: Vec<((char, char), u32)> = Vec::new();
    for m in mistakes {
        match counts.iter_mut().find(|c| c.0 == *m) {
            Some(c) => c.1 += 1,
            None => counts.push((*m, 1)),
        }
    }
    counts.sort_by(|a, b| b.1.cmp(&a.1)); // stable: first seen wins ties, as in JS
    counts.into_iter().take(limit).map(|((a, b), n)| (a, b, n)).collect()
}

pub struct SamStage {
    pub id: &'static str,
    pub title: &'static str,
    pub sub: &'static str,
    pub taal: &'static str,
    pub bpm: u32,
    pub cycles: u32,
    pub hide: bool,
    pub speed_up: f64,
}

pub const SAM_STAGES: [SamStage; 6] = [
    SamStage { id: "teen-see", title: "Teentaal", sub: "Watch the hand, tap on sam", taal: "Teentaal", bpm: 80, cycles: 6, hide: false, speed_up: 0.0 },
    SamStage { id: "teen-count", title: "Teentaal · by ear", sub: "The hand vanishes — count the 16 matras", taal: "Teentaal", bpm: 90, cycles: 6, hide: true, speed_up: 0.0 },
    SamStage { id: "jhap", title: "Jhaptaal", sub: "10 matras: 2 + 3 + 2 + 3", taal: "Jhaptaal", bpm: 110, cycles: 8, hide: true, speed_up: 0.0 },
    SamStage { id: "roopak", title: "Roopak", sub: "7 matras — and sam is khali", taal: "Roopak", bpm: 100, cycles: 8, hide: true, speed_up: 0.0 },
    SamStage { id: "ek", title: "Ektaal", sub: "12 matras at madhya laya", taal: "Ektaal", bpm: 120, cycles: 8, hide: true, speed_up: 0.0 },
    SamStage { id: "drut", title: "Teentaal · drut", sub: "It speeds up every cycle", taal: "Teentaal", bpm: 120, cycles: 8, hide: true, speed_up: 0.05 },
];

pub const WINDOWS: [(&str, f64, u32); 3] = [("Perfect", 0.045, 100), ("Great", 0.09, 70), ("Good", 0.15, 40)];
pub const GOOD_WINDOW: f64 = 0.15;
const LEAD_SEC: f64 = 0.35;

pub fn judge_tap(error: f64) -> Option<(&'static str, u32)> {
    WINDOWS.iter().find(|w| error.abs() <= w.1).map(|w| (w.0, w.2))
}

pub fn combo_points(points: u32, combo: u32) -> u32 {
    (points as f64 * (1.0 + (0.1 * combo.saturating_sub(1) as f64).min(0.5))).round() as u32
}

pub fn stars(accuracy: f64) -> u32 {
    if accuracy >= 0.85 {
        3
    } else if accuracy >= 0.6 {
        2
    } else if accuracy >= 0.3 {
        1
    } else {
        0
    }
}

pub fn stage_unlocked(i: usize, stars: &BTreeMap<String, u32>) -> bool {
    SAM_STAGES[..i].iter().all(|s| stars.get(s.id).copied().unwrap_or(0) > 0)
}

pub fn describe_offset(error: f64) -> String {
    let ms = (error.abs() * 1000.0).round() as i64;
    if ms < 5 {
        return "spot on".into();
    }
    format!("{ms} ms {}", if error < 0.0 { "early" } else { "late" })
}

// ── Progress (store.js) ──────────────────────────────────────────────

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Progress {
    pub swar_best: u32,
    pub sam_stars: BTreeMap<String, u32>,
    pub sam_best: BTreeMap<String, u32>,
}

impl Progress {
    pub fn parse(raw: Option<&Value>) -> Progress {
        let mut out = Progress::default();
        let v = match raw {
            Some(Value::String(s)) => serde_json::from_str::<Value>(s).ok(),
            Some(o @ Value::Object(_)) => Some(o.clone()),
            _ => None,
        };
        let Some(Value::Object(p)) = v else { return out };
        let count = |x: &Value| x.as_f64().filter(|x| x.is_finite() && *x >= 0.0).map_or(0, |x| x.round() as u32);
        out.swar_best = p.get("swarBest").map_or(0, count);
        for (key, map) in [("samStars", &mut out.sam_stars), ("samBest", &mut out.sam_best)] {
            if let Some(Value::Object(o)) = p.get(key) {
                for (id, v) in o {
                    let n = count(v);
                    if n > 0 {
                        map.insert(id.clone(), if key == "samStars" { n.min(3) } else { n });
                    }
                }
            }
        }
        out
    }

    pub fn load(ctx: &Ctx) -> Progress {
        Progress::parse(ctx.store.get(PROGRESS_KEY))
    }

    pub fn save(&self, ctx: &mut Ctx) {
        ctx.store.set(PROGRESS_KEY, json!({"swarBest": self.swar_best, "samStars": self.sam_stars, "samBest": self.sam_best}));
    }

    pub fn earned_stars(&self) -> u32 {
        SAM_STAGES.iter().map(|s| self.sam_stars.get(s.id).copied().unwrap_or(0)).sum()
    }
}

// ── State ────────────────────────────────────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Panel {
    Hub,
    Swar,
    Sam,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mark {
    Right,
    Wrong,
}

#[derive(Clone, Copy, Debug)]
enum Later {
    Ask,
    Finish,
}

pub struct SwarGame {
    pub score: u32,
    pub streak: u32,
    pub lives: u32,
    pub correct: u32,
    pub level: usize,
    pub question: Option<(char, i32)>,
    asked_at: Option<Instant>,
    pub locked: bool,
    mistakes: Vec<(char, char)>,
}

pub struct SwarResults {
    pub score: u32,
    pub best: String,
    pub new_best: bool,
    pub stats: String,
    pub tricky: Vec<String>,
}

pub struct Hit {
    pub grade: &'static str,
    pub error: Option<f64>,
    pub base: u32,
}

pub struct Round {
    pub stage_index: usize,
    pub lehra_raag: String,
    pub lehra_instrument: String,
    pub taal: &'static Taal,
    pub cycle_beats: u32,
    pub cycles: u32,
    pub bpm: f64,
    pub next: u32,
    pub score: u32,
    pub combo: u32,
    pub max_combo: u32,
    pub hits: Vec<Hit>,
    speed_at: Option<f64>,
    pub playing: bool,
}

pub struct SamResults {
    pub stage_index: usize,
    pub stars: u32,
    pub score: u32,
    pub best: String,
    pub new_best: bool,
    pub stats: String,
    pub timing: String,
    pub next_open: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SamScreen {
    Stages,
    Play,
    Results,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Open(Panel),
    Back,
    SwarStart,
    SwarAnswer(char),
    SwarReplay,
    SwarHearSa,
    SamStart(usize),
    SamTap,
    SamQuit,
    Undo,
    Redo,
}

pub struct Games {
    pub panel: Panel,
    pub progress: Progress,
    /// Sa (the Lehra player's)
    pub sa: f64,
    rng: u64,
    // Swar Pehchaan
    pub swar: Option<SwarGame>,
    pub swar_results: Option<SwarResults>,
    pub prompt: String,
    pub orb: String,
    pub orb_mark: Option<Mark>,
    pub orb_pulse: Option<Instant>,
    pub marks: HashMap<char, Mark>,
    pub pool_level: usize,
    timers: Vec<(Instant, Later)>,
    drone: Option<u32>,
    next_drone: u32,
    // Sam Pakdo
    pub sam_screen: SamScreen,
    pub round: Option<Round>,
    pub sam_results: Option<SamResults>,
    pub sam_stage_name: String,
    pub sam_prompt: String,
    /// (grade, detail, when)
    pub feedback: Option<(String, String, Instant)>,
    pub hit_flash: Option<Instant>,
    /// hand position in the cycle (0–1), the matra lit, hand hidden
    pub hand: Option<(f64, u32, bool)>,
    loading: u64,
    pending_stage: Option<(u64, usize, String, String, &'static Taal)>,
}

impl Games {
    pub fn new(ctx: &Ctx) -> Self {
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64) | 1;
        Games {
            panel: Panel::Hub,
            progress: Progress::load(ctx),
            sa: BASE_HZ,
            rng: seed,
            swar: None,
            swar_results: None,
            prompt: INTRO.into(),
            orb: "?".into(),
            orb_mark: None,
            orb_pulse: None,
            marks: HashMap::new(),
            pool_level: 0,
            timers: Vec::new(),
            drone: None,
            next_drone: 2000,
            sam_screen: SamScreen::Stages,
            round: None,
            sam_results: None,
            sam_stage_name: String::new(),
            sam_prompt: String::new(),
            feedback: None,
            hit_flash: None,
            hand: None,
            loading: 0,
            pending_stage: None,
        }
    }

    fn random(&mut self) -> f64 {
        // xorshift64*
        self.rng ^= self.rng >> 12;
        self.rng ^= self.rng << 25;
        self.rng ^= self.rng >> 27;
        (self.rng.wrapping_mul(0x2545F4914F6CDD1D) >> 11) as f64 / (1u64 << 53) as f64
    }

    pub fn animating(&self) -> bool {
        self.swar.is_some() || !self.timers.is_empty() || self.round.is_some() || self.pending_stage.is_some() || self.feedback.is_some()
    }

    pub fn swar_pool(&self) -> &'static [char] {
        SWAR_LEVELS[self.pool_level].pool
    }

    // ── Swar Pehchaan ────────────────────────────────────────────────

    fn sing(&self, ctx: &mut Ctx, hz: f64, delay: f64, dur: f64) {
        let t = ctx.now() + 0.05 + delay;
        let sr = ctx.sr();
        ctx.send(AudioCmd::Shot(Box::new(play_swar(Bus::Game, hz, t, dur, None, sr))));
    }

    fn start_drone(&mut self, ctx: &mut Ctx) {
        let sr = ctx.sr();
        self.next_drone += 1;
        let id = self.next_drone;
        let mut d = Drone::new(id, Bus::Game, self.sa, sr, ctx.now(), 0.8);
        for (ratio, level) in [(0.5, 0.07f32), (0.75, 0.05), (1.0, 0.06)] {
            for cents in [-5.0, 5.0] {
                d = d.reed(ratio, cents, level);
            }
        }
        d = d.with_lowpass(sr, 1400.0, 1.0);
        ctx.send(AudioCmd::DroneStart(Box::new(d)));
        self.drone = Some(id);
    }

    fn stop_drone(&mut self, ctx: &mut Ctx) {
        if let Some(id) = self.drone.take() {
            ctx.send(AudioCmd::DroneStop { id, fade: 0.5 });
        }
    }

    fn later(&mut self, what: Later, ms: u64) {
        self.timers.push((Instant::now() + Duration::from_millis(ms), what));
    }

    fn reset_swar_view(&mut self) {
        self.swar_results = None;
        self.orb = "?".into();
        self.orb_mark = None;
        self.orb_pulse = None;
        self.marks.clear();
        self.pool_level = 0;
        self.prompt = INTRO.into();
    }

    fn start_swar(&mut self, ctx: &mut Ctx) {
        self.stop_swar(ctx);
        if !ctx.ensure_audio() {
            return;
        }
        self.swar = Some(SwarGame { score: 0, streak: 0, lives: LIVES, correct: 0, level: 0, question: None, asked_at: None, locked: true, mistakes: Vec::new() });
        self.swar_results = None;
        self.marks.clear();
        self.pool_level = 0;
        self.orb = "?".into();
        self.orb_mark = None;
        self.prompt = "The drone is Sa. Listen for the mystery swar…".into();
        self.start_drone(ctx);
        self.later(Later::Ask, 1400);
    }

    fn stop_swar(&mut self, ctx: &mut Ctx) {
        self.timers.clear();
        self.stop_drone(ctx);
        if self.swar.is_some() {
            self.reset_swar_view();
        }
        self.swar = None;
    }

    fn ask(&mut self, ctx: &mut Ctx) {
        let level = match &self.swar {
            Some(g) => g.level,
            None => return,
        };
        let prev = self.swar.as_ref().and_then(|g| g.question.map(|q| q.0));
        let mut r = || self.random();
        let mut seq = [0.0f64; 2];
        seq[0] = r();
        seq[1] = r();
        let mut i = 0;
        let q = next_question(level, prev, &mut || {
            let v = seq[i.min(1)];
            i += 1;
            v
        });
        if let Some(g) = &mut self.swar {
            g.question = Some(q);
            g.locked = false;
        }
        self.pool_level = level;
        self.marks.clear();
        self.orb_mark = None;
        self.orb = "?".into();
        self.prompt = "Which swar is this?".into();
        self.replay(ctx);
    }

    fn replay(&mut self, ctx: &mut Ctx) {
        let Some(g) = &mut self.swar else { return };
        let Some((id, octave)) = g.question else { return };
        if g.asked_at.is_none() {
            g.asked_at = Some(Instant::now());
        }
        if g.locked {
            return;
        }
        self.orb_pulse = Some(Instant::now());
        let hz = swar_hz(self.sa, id, octave);
        self.sing(ctx, hz, 0.0, NOTE_SEC);
    }

    fn answer(&mut self, ctx: &mut Ctx, id: char) {
        let sa = self.sa;
        let Some(g) = &mut self.swar else { return };
        if g.locked || !SWAR_LEVELS[g.level].pool.contains(&id) {
            return;
        }
        let Some((qid, octave)) = g.question else { return };
        g.locked = true;
        let secs = g.asked_at.take().map_or(0.0, |t| t.elapsed().as_secs_f64());
        self.orb = swar(qid).1.to_string();
        if id == qid {
            let pts = swar_points(secs, g.streak);
            g.score += pts;
            g.streak += 1;
            g.correct += 1;
            let before = g.level;
            g.level = swar_level(g.correct);
            let up = g.level > before;
            self.marks.insert(id, Mark::Right);
            self.orb_mark = Some(Mark::Right);
            self.prompt = if up { format!("+{pts} · Level up! {}", SWAR_LEVELS[g.level].name) } else { format!("{} — +{pts}", swar_label(qid)) };
            self.later(Later::Ask, if up { 1600 } else { 900 });
        } else {
            g.streak = 0;
            g.lives = g.lives.saturating_sub(1);
            g.mistakes.push((qid, id));
            let alive = g.lives > 0;
            self.marks.insert(id, Mark::Wrong);
            self.marks.insert(qid, Mark::Right);
            self.orb_mark = Some(Mark::Wrong);
            self.prompt = format!("It was {} — you chose {}. Listen to both…", swar_label(qid), swar_label(id));
            self.sing(ctx, swar_hz(sa, qid, octave), 0.1, 0.9);
            self.sing(ctx, swar_hz(sa, id, octave), 1.1, 0.9);
            self.later(if alive { Later::Ask } else { Later::Finish }, 2600);
        }
    }

    fn finish_swar(&mut self, ctx: &mut Ctx) {
        let Some(g) = self.swar.take() else { return };
        self.timers.clear();
        self.stop_drone(ctx);
        let mut progress = Progress::load(ctx);
        let best = g.score > progress.swar_best;
        if best {
            progress.swar_best = g.score;
            progress.save(ctx);
        }
        let tricky = trickiest(&g.mistakes, 3)
            .into_iter()
            .map(|(a, b, n)| format!("{} — you heard {}{}", swar_label(a), swar_label(b), if n > 1 { format!(" ({n}×)") } else { String::new() }))
            .collect();
        self.swar_results = Some(SwarResults {
            score: g.score,
            best: if best { "New best score!".into() } else { format!("Best: {}", progress.swar_best) },
            new_best: best,
            stats: format!("{} right · reached level {} ({})", g.correct, g.level + 1, SWAR_LEVELS[g.level].name),
            tricky,
        });
        self.progress = progress;
    }

    // ── Sam Pakdo ────────────────────────────────────────────────────

    fn lehra_for(&mut self, stage: &SamStage) -> Option<(String, &'static Taal, String, String, f64)> {
        for inst in catalogue::instruments() {
            for taal in &inst.taals {
                if !taal.name.starts_with(stage.taal) || taal.cycles > 1 || stage.bpm < taal.min || stage.bpm > taal.max || taal.raags.is_empty() {
                    continue;
                }
                let i = ((self.random() * taal.raags.len() as f64) as usize).min(taal.raags.len() - 1);
                let r = &taal.raags[i];
                return Some((inst.name.clone(), taal, r.name.clone(), r.file.clone(), inst.tuning));
            }
        }
        None
    }

    fn sam_time(ctx: &Ctx, round: &Round, k: u32) -> Option<f64> {
        ctx.engine.time_of_beat(k as f64 * round.cycle_beats as f64)
    }

    fn start_stage(&mut self, ctx: &mut Ctx, i: usize) -> Task<Message> {
        self.stop_sam(ctx, false);
        let stage = &SAM_STAGES[i];
        let Some((instrument, taal, raag, file, tuning)) = self.lehra_for(stage) else { return Task::none() };
        self.loading += 1;
        let id = self.loading;
        self.sam_screen = SamScreen::Play;
        self.sam_results = None;
        self.sam_stage_name = format!("{} · {raag} on {instrument}", stage.title);
        self.feedback = None;
        self.hand = None;
        self.sam_prompt = "Tuning the lehra…".into();
        // the Lehra player's engine (with its tanpura) plays the stage
        let prepare = Task::done(Message::Lehra(crate::lehra::Msg::PrepareEngine));
        if !ctx.ensure_audio() {
            self.sam_prompt = format!("Couldn't start the lehra: {}", ctx.audio_error.clone().unwrap_or_default());
            return Task::none();
        }
        self.pending_stage = Some((id, i, instrument, raag, taal));
        let (_, load) = ctx.request_raag(Waiter::Sam(id), &file, taal, tuning);
        Task::batch([prepare, load])
    }

    pub fn on_raag_ready(&mut self, ctx: &mut Ctx, raag_id: u64, waiter: Waiter, result: Result<(), Arc<str>>) -> Task<Message> {
        let Waiter::Sam(id) = waiter else { return Task::none() };
        let Some((pid, i, instrument, raag, taal)) = self.pending_stage.take() else { return Task::none() };
        if pid != id || id != self.loading {
            return Task::none();
        }
        if let Err(e) = result {
            self.sam_prompt = format!("Couldn't start the lehra: {e}");
            return Task::none();
        }
        let stage = &SAM_STAGES[i];
        let Some(out) = &mut ctx.audio else { return Task::none() };
        ctx.engine.play(out, raag_id, stage.bpm as f64, self.sa / BASE_HZ, self.sa / TANPURA_BASE_HZ, true, LEAD_SEC, 0.0);
        self.round = Some(Round {
            stage_index: i,
            lehra_raag: raag,
            lehra_instrument: instrument,
            taal,
            cycle_beats: taal.beats,
            cycles: stage.cycles,
            bpm: stage.bpm as f64,
            next: 1,
            score: 0,
            combo: 0,
            max_combo: 0,
            hits: Vec::new(),
            speed_at: None,
            playing: true,
        });
        Task::none()
    }

    fn feedback(&mut self, grade: &str, detail: String) {
        self.feedback = Some((grade.to_string(), detail, Instant::now()));
    }

    fn record(&mut self, ctx: &Ctx, k: u32, hit: Option<(&'static str, u32)>, error: f64) {
        let Some(r) = &mut self.round else { return };
        let (grade, detail) = match hit {
            Some((grade, points)) => {
                r.combo += 1;
                let pts = combo_points(points, r.combo);
                r.score += pts;
                r.hits.push(Hit { grade, error: Some(error), base: points });
                self.hit_flash = Some(Instant::now());
                (grade, format!("+{pts} · {}", describe_offset(error)))
            }
            None => {
                r.combo = 0;
                r.hits.push(Hit { grade: "Miss", error: None, base: 0 });
                ("Miss", "sam went by".to_string())
            }
        };
        r.max_combo = r.max_combo.max(r.combo);
        let stage = &SAM_STAGES[r.stage_index];
        if stage.speed_up > 0.0 && k < r.cycles {
            r.speed_at = Self::sam_time(ctx, r, k).map(|t| t + GOOD_WINDOW);
        }
        r.next = k + 1;
        self.feedback(grade, detail);
    }

    fn tick_sam(&mut self, ctx: &mut Ctx) {
        let Some(r) = &self.round else { return };
        if !r.playing {
            return;
        }
        let now = ctx.heard_at(Instant::now());
        let Some(beat) = ctx.engine.beat_at(now) else { return };
        let c = r.cycle_beats as f64;
        let stage = &SAM_STAGES[r.stage_index];

        // the wheel
        let pos = beat.rem_euclid(c);
        let matra = (pos + 1e-6).floor() as u32 + 1;
        self.hand = Some((pos / c, matra, stage.hide && beat >= c - 0.02));

        if let Some(at) = r.speed_at {
            if now >= at {
                let bpm = (r.taal.max as f64).min(r.bpm * (1.0 + stage.speed_up));
                if let Some(r) = &mut self.round {
                    r.speed_at = None;
                    r.bpm = bpm;
                }
                if let Some(out) = &mut ctx.audio {
                    ctx.engine.set_params(out, Params { bpm: Some(bpm), ..Default::default() });
                }
            }
        }

        // a sam whose window passed without a tap is a miss
        loop {
            let Some(r) = &self.round else { return };
            if r.next > r.cycles {
                break;
            }
            match Self::sam_time(ctx, r, r.next) {
                Some(t) if now > t + GOOD_WINDOW => {
                    let k = r.next;
                    self.record(ctx, k, None, 0.0);
                }
                _ => break,
            }
        }
        let Some(r) = &self.round else { return };
        if r.next > r.cycles {
            if Self::sam_time(ctx, r, r.cycles).is_some_and(|t| now > t + GOOD_WINDOW + 0.4) {
                self.finish_sam(ctx);
            }
            return;
        }
        let cb = r.cycle_beats;
        self.sam_prompt = if beat < 0.0 {
            "Here it comes…".into()
        } else if beat < c {
            let left = cb as i64 - beat.floor() as i64;
            if left <= 3 {
                format!("{left}…")
            } else {
                format!("Listen — this cycle has {cb} matras. Tap on the next sam!")
            }
        } else if stage.hide {
            "Count the matras — tap on sam!".into()
        } else {
            "Tap on sam!".into()
        };
    }

    fn tap(&mut self, ctx: &mut Ctx, at: Instant) {
        let Some(r) = &self.round else { return };
        if !r.playing {
            return;
        }
        let now = ctx.heard_at(at);
        let k = r.next;
        let Some(t) = (if k <= r.cycles { Self::sam_time(ctx, r, k) } else { None }) else { return };
        let error = now - t;
        if let Some(hit) = judge_tap(error) {
            self.record(ctx, k, Some(hit), error);
            return;
        }
        if Self::sam_time(ctx, r, 1).is_some_and(|s1| now < s1 - 0.4) {
            self.feedback("Wait", "listen to one cycle first".into());
            return;
        }
        let prev = if k > 1 { Self::sam_time(ctx, r, k - 1).map_or(f64::INFINITY, |p| now - p) } else { f64::INFINITY };
        let late = prev.abs() < error.abs();
        if let Some(r) = &mut self.round {
            r.combo = 0;
        }
        if late {
            self.feedback("Late", format!("{} ms after sam", (prev * 1000.0).round()));
        } else {
            self.feedback("Early", format!("{} ms before sam", (-error * 1000.0).round()));
        }
    }

    fn finish_sam(&mut self, ctx: &mut Ctx) {
        let Some(r) = self.round.take() else { return };
        self.stop_sam(ctx, false);
        let stage = &SAM_STAGES[r.stage_index];
        let base: u32 = r.hits.iter().map(|h| h.base).sum();
        let accuracy = base as f64 / (r.cycles as f64 * 100.0);
        let earned = stars(accuracy);
        let mut progress = Progress::load(ctx);
        let best = r.score > progress.sam_best.get(stage.id).copied().unwrap_or(0);
        let had = progress.sam_stars.get(stage.id).copied().unwrap_or(0);
        if earned.max(had) > 0 {
            progress.sam_stars.insert(stage.id.into(), earned.max(had));
        }
        if best {
            progress.sam_best.insert(stage.id.into(), r.score);
        }
        progress.save(ctx);
        let count = |g: &str| r.hits.iter().filter(|h| h.grade == g).count();
        let errors: Vec<f64> = r.hits.iter().filter_map(|h| h.error).collect();
        let mean = (!errors.is_empty()).then(|| errors.iter().sum::<f64>() / errors.len() as f64);
        let next = r.stage_index + 1;
        self.sam_results = Some(SamResults {
            stage_index: r.stage_index,
            stars: earned,
            score: r.score,
            best: if best { "New best for this stage!".into() } else { format!("Best: {}", progress.sam_best.get(stage.id).copied().unwrap_or(0)) },
            new_best: best,
            stats: format!(
                "{}% accuracy · Perfect {} · Great {} · Good {} · Miss {} · best combo {}",
                (accuracy * 100.0).round(),
                count("Perfect"),
                count("Great"),
                count("Good"),
                count("Miss"),
                r.max_combo
            ),
            timing: match mean {
                None => "Tip: sam is the heavy first beat — the X on the wheel.".into(),
                Some(m) if errors.len() > 1 => format!("On average you tapped {}.", describe_offset(m)),
                Some(_) => String::new(),
            },
            next_open: next < SAM_STAGES.len() && stage_unlocked(next, &progress.sam_stars),
        });
        self.progress = progress;
        self.sam_screen = SamScreen::Results;
    }

    /// Stop the lehra and the round; `to_stages` also returns to the stage list.
    fn stop_sam(&mut self, ctx: &mut Ctx, to_stages: bool) {
        self.loading += 1;
        self.pending_stage = None;
        if self.round.as_ref().is_some_and(|r| r.playing) {
            if let Some(out) = &mut ctx.audio {
                ctx.engine.stop(out);
            }
        }
        self.round = None;
        self.hand = None;
        if to_stages {
            self.progress = Progress::load(ctx);
            self.sam_screen = SamScreen::Stages;
        }
    }

    // ── Plumbing ─────────────────────────────────────────────────────

    pub fn tick(&mut self, ctx: &mut Ctx) -> Task<Message> {
        let now = Instant::now();
        let due: Vec<Later> = self.timers.iter().filter(|t| t.0 <= now).map(|t| t.1).collect();
        self.timers.retain(|t| t.0 > now);
        for d in due {
            match d {
                Later::Ask => self.ask(ctx),
                Later::Finish => self.finish_swar(ctx),
            }
        }
        if self.feedback.as_ref().is_some_and(|f| f.2.elapsed() > Duration::from_millis(1500)) {
            self.feedback = None;
        }
        self.tick_sam(ctx);
        Task::none()
    }

    pub fn leave(&mut self, ctx: &mut Ctx) {
        self.stop_swar(ctx);
        self.stop_sam(ctx, true);
        self.panel = Panel::Hub;
        self.progress = Progress::load(ctx);
    }

    pub fn save(&mut self, _ctx: &mut Ctx) {}

    pub fn update(&mut self, msg: Msg, ctx: &mut Ctx) -> Task<Message> {
        match msg {
            Msg::Open(p) => {
                self.panel = p;
                self.progress = Progress::load(ctx);
                if p == Panel::Sam {
                    self.sam_screen = SamScreen::Stages;
                }
            }
            Msg::Back => {
                self.stop_swar(ctx);
                self.stop_sam(ctx, true);
                self.reset_swar_view();
                self.panel = Panel::Hub;
            }
            Msg::SwarStart => self.start_swar(ctx),
            Msg::SwarAnswer(id) => self.answer(ctx, id),
            Msg::SwarReplay => self.replay(ctx),
            Msg::SwarHearSa => {
                if ctx.ensure_audio() {
                    let sa = self.sa;
                    self.sing(ctx, sa, 0.0, 1.0);
                }
            }
            Msg::SamStart(i) => return self.start_stage(ctx, i),
            Msg::SamTap => self.tap(ctx, Instant::now()),
            Msg::SamQuit => self.stop_sam(ctx, true),
            Msg::Undo | Msg::Redo => {}
        }
        Task::none()
    }

    pub fn shortcut(&mut self, ctx: &mut Ctx, key: &str, shift: bool, repeat: bool) -> Task<Message> {
        if repeat {
            return Task::none();
        }
        if self.round.as_ref().is_some_and(|r| r.playing) && (key == "space" || key == "enter") {
            self.tap(ctx, Instant::now());
            return Task::none();
        }
        if self.panel != Panel::Swar || self.swar.is_none() {
            return Task::none();
        }
        if key == "space" {
            self.replay(ctx);
            return Task::none();
        }
        let id = match (key, shift) {
            ("s", false) => Some('S'),
            ("r", false) => Some('R'),
            ("g", false) => Some('G'),
            ("m", false) => Some('M'),
            ("p", false) => Some('P'),
            ("d", false) => Some('D'),
            ("n", false) => Some('N'),
            ("r", true) => Some('r'),
            ("g", true) => Some('g'),
            ("m", true) => Some('m'),
            ("d", true) => Some('d'),
            ("n", true) => Some('n'),
            _ => None,
        };
        if let Some(id) = id {
            self.answer(ctx, id);
        }
        Task::none()
    }

    pub fn key_released(&mut self, _ctx: &mut Ctx) -> Task<Message> {
        Task::none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swar_rules() {
        assert_eq!(swar_level(0), 0);
        assert_eq!(swar_level(9), 1);
        assert_eq!(swar_level(100), 4);
        assert_eq!(multiplier(0), 1);
        assert_eq!(multiplier(9), 4);
        assert_eq!(multiplier(30), 4);
        assert_eq!(swar_points(1.0, 0), 150);
        assert_eq!(swar_points(5.0, 3), 200);
        let mut seq = [0.99, 0.0].into_iter();
        let q = next_question(0, Some('D'), &mut || seq.next().unwrap());
        assert_eq!(q, ('P', 0));
        assert_eq!(swar_label('m'), "tivra Ma");
        let t = trickiest(&[('R', 'G'), ('M', 'P'), ('R', 'G')], 3);
        assert_eq!(t[0], ('R', 'G', 2));
    }

    #[test]
    fn sam_rules() {
        assert_eq!(judge_tap(-0.03), Some(("Perfect", 100)));
        assert_eq!(judge_tap(0.1), Some(("Good", 40)));
        assert_eq!(judge_tap(0.2), None);
        assert_eq!(combo_points(100, 1), 100);
        assert_eq!(combo_points(100, 3), 120);
        assert_eq!(combo_points(100, 20), 150);
        assert_eq!(stars(0.86), 3);
        assert_eq!(stars(0.29), 0);
        assert_eq!(describe_offset(0.003), "spot on");
        assert_eq!(describe_offset(-0.012), "12 ms early");
        let mut s = BTreeMap::new();
        assert!(stage_unlocked(0, &s));
        assert!(!stage_unlocked(1, &s));
        s.insert("teen-see".to_string(), 1);
        assert!(stage_unlocked(1, &s));
    }

    #[test]
    fn progress_parse() {
        let p = Progress::parse(Some(&Value::String(r#"{"swarBest": 410.4, "samStars": {"jhap": 7, "x": -1}, "samBest": {"jhap": 900}}"#.into())));
        assert_eq!(p.swar_best, 410);
        assert_eq!(p.sam_stars.get("jhap"), Some(&3));
        assert!(!p.sam_stars.contains_key("x"));
        assert_eq!(Progress::parse(None), Progress::default());
    }

    #[test]
    fn every_stage_has_a_lehra() {
        let mut g = Games::new(&Ctx::new(crate::store::Store::memory()));
        for s in &SAM_STAGES {
            assert!(g.lehra_for(s).is_some(), "{}", s.id);
        }
    }
}
