//! The Carnatic suite (carnatic/{index,shruti,talam,talas}.js): a shruti
//! box (the plucked tanpura looped and varispeeded to Sa, or synthesised
//! reeds) and a talam metronome with a sound per kriya.

use std::collections::VecDeque;
use std::sync::Arc;

use iced::Task;
use serde_json::{json, Value};

use crate::app::Message;
use crate::audio::graph::AudioCmd;
use crate::ctx::{Ctx, Waiter};
use crate::dsp::fx::{Biquad, FilterType, Param};
use crate::dsp::voice::{lcg_noise, Bus, Drone, OneShot, Wave};
use crate::lehra::sounds::style_key;

pub const SETTINGS_KEY: &str = "carnatic_settings_v1";
const AHEAD_SEC: f64 = 0.12;
const FADE_IN: f64 = 0.6;
const FADE_OUT: f64 = 0.4;
const DRONE_BASE_ID: u32 = 1000;

pub const JATIS: [(&str, u32); 5] = [("tisra", 3), ("chatusra", 4), ("khanda", 5), ("misra", 7), ("sankeerna", 9)];
pub const FAMILIES: [(&str, &[char]); 7] = [
    ("dhruva", &['I', 'O', 'I', 'I']),
    ("matya", &['I', 'O', 'I']),
    ("rupaka", &['O', 'I']),
    ("jhampa", &['I', 'U', 'O']),
    ("triputa", &['I', 'O', 'O']),
    ("ata", &['I', 'I', 'O', 'O']),
    ("eka", &['I']),
];
const FINGERS: [&str; 5] = ["little", "ring", "middle", "index", "thumb"];

pub enum TalaDef {
    Suladi { family: &'static str, jati: &'static str },
    Chapu(&'static [u32]),
}

/// (id, name, definition): the talas offered by name.
pub const TALAS: [(&str, &str, TalaDef); 11] = [
    ("adi", "Adi", TalaDef::Suladi { family: "triputa", jati: "chatusra" }),
    ("rupaka", "Rupaka", TalaDef::Suladi { family: "rupaka", jati: "chatusra" }),
    ("misraChapu", "Misra Chapu", TalaDef::Chapu(&[3, 2, 2])),
    ("khandaChapu", "Khanda Chapu", TalaDef::Chapu(&[2, 3])),
    ("tisraTriputa", "Tisra Triputa", TalaDef::Suladi { family: "triputa", jati: "tisra" }),
    ("khandaAta", "Khanda Ata", TalaDef::Suladi { family: "ata", jati: "khanda" }),
    ("misraJhampa", "Misra Jhampa", TalaDef::Suladi { family: "jhampa", jati: "misra" }),
    ("chatusraMatya", "Chatusra Matya", TalaDef::Suladi { family: "matya", jati: "chatusra" }),
    ("chatusraDhruva", "Chatusra Dhruva", TalaDef::Suladi { family: "dhruva", jati: "chatusra" }),
    ("chatusraEka", "Chatusra Eka", TalaDef::Suladi { family: "eka", jati: "chatusra" }),
    ("tisraEka", "Tisra Eka", TalaDef::Suladi { family: "eka", jati: "tisra" }),
];

/// Shruti names: kattai → (note, Sa in Hz).
pub const KATTAI: [(&str, &str, f64); 12] = [
    ("1", "C", 130.81),
    ("1½", "C#", 138.59),
    ("2", "D", 146.83),
    ("2½", "D#", 155.56),
    ("3", "E", 164.81),
    ("4", "F", 174.61),
    ("4½", "F#", 185.0),
    ("5", "G", 196.0),
    ("5½", "G#", 207.65),
    ("6", "A", 220.0),
    ("6½", "A#", 233.08),
    ("7", "B", 246.94),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Clap,
    Wave,
    Finger,
    Count,
    Hold,
}

#[derive(Clone, Debug)]
pub struct Kriya {
    pub kind: Kind,
    pub finger: Option<&'static str>,
    pub anga: usize,
    pub first: bool,
}

#[derive(Clone, Debug)]
pub struct Anga {
    pub symbol: String,
    pub start: usize,
    pub length: usize,
}

#[derive(Clone, Debug)]
pub struct TalaStructure {
    pub name: String,
    pub beats: Vec<Kriya>,
    pub angas: Vec<Anga>,
    pub notation: String,
}

fn cap(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

fn subscript(n: u32) -> &'static str {
    match n {
        3 => "₃",
        4 => "₄",
        5 => "₅",
        7 => "₇",
        9 => "₉",
        _ => "",
    }
}

/// The beats of a tala with its angas and a display name.
pub fn tala_structure(name: Option<&str>, def: &TalaDef, kalai: usize) -> TalaStructure {
    let mut beats: Vec<Kriya> = Vec::new();
    let mut angas: Vec<Anga> = Vec::new();
    let push = |beats: &mut Vec<Kriya>, angas: &[Anga], kind: Kind, finger: Option<&'static str>, anga: usize| {
        let first = beats.len() == angas[anga].start;
        beats.push(Kriya { kind, finger, anga, first });
        for _ in 1..kalai {
            beats.push(Kriya { kind: Kind::Hold, finger: None, anga, first: false });
        }
    };
    match def {
        TalaDef::Chapu(groups) => {
            for (g, &len) in groups.iter().enumerate() {
                angas.push(Anga { symbol: len.to_string(), start: beats.len(), length: len as usize * kalai });
                for i in 0..len {
                    push(&mut beats, &angas, if i == 0 { Kind::Clap } else { Kind::Count }, None, g);
                }
            }
            let notation = groups.iter().map(u32::to_string).collect::<Vec<_>>().join("+");
            TalaStructure { name: name.unwrap_or("").to_string(), beats, angas, notation }
        }
        TalaDef::Suladi { family, jati } => {
            let n = JATIS.iter().find(|j| j.0 == *jati).map_or(4, |j| j.1);
            let symbols = FAMILIES.iter().find(|f| f.0 == *family).map_or(&['I'][..], |f| f.1);
            for (a, &symbol) in symbols.iter().enumerate() {
                let count = match symbol {
                    'I' => n as usize,
                    'O' => 2,
                    _ => 1,
                };
                let sym = if symbol == 'I' { format!("I{}", subscript(n)) } else { symbol.to_string() };
                angas.push(Anga { symbol: sym, start: beats.len(), length: count * kalai });
                push(&mut beats, &angas, Kind::Clap, None, a);
                if symbol == 'I' {
                    for i in 1..n as usize {
                        push(&mut beats, &angas, Kind::Finger, Some(FINGERS[(i - 1) % FINGERS.len()]), a);
                    }
                }
                if symbol == 'O' {
                    push(&mut beats, &angas, Kind::Wave, None, a);
                }
            }
            let notation = angas.iter().map(|a| a.symbol.clone()).collect::<Vec<_>>().join(" ");
            let name = name.map(str::to_string).unwrap_or_else(|| format!("{} jati {}", cap(jati), cap(family)));
            TalaStructure { name, beats, angas, notation }
        }
    }
}

/// What a beat is shown as, e.g. "Clap", "Wave", "Ring finger", "·".
pub fn kriya_label(b: &Kriya) -> String {
    match b.kind {
        Kind::Clap => "Clap".into(),
        Kind::Wave => "Wave".into(),
        Kind::Finger => {
            let f = b.finger.unwrap_or("");
            if f == "thumb" {
                cap(f)
            } else {
                format!("{} finger", cap(f))
            }
        }
        Kind::Hold => "(hold)".into(),
        Kind::Count => "·".into(),
    }
}

/// The short label in a kriya cell.
pub fn kriya_short(b: &Kriya) -> String {
    match b.kind {
        Kind::Finger => b.finger.unwrap_or("").to_string(),
        Kind::Count => "·".into(),
        Kind::Hold => "–".into(),
        _ => kriya_label(b).to_lowercase(),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub tala: String,
    pub family: String,
    pub jati: String,
    pub kalai: u32,
    pub bpm: u32,
    pub nadai: u32,
    pub kattai: usize,
    pub fine_hz: Option<f64>,
    pub sound: String,
    pub first: String,
    pub pace: String,
    pub shruti_vol: u32,
    pub talam_vol: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            tala: "adi".into(),
            family: "triputa".into(),
            jati: "chatusra".into(),
            kalai: 1,
            bpm: 80,
            nadai: 1,
            kattai: 2,
            fine_hz: None,
            sound: "tanpura".into(),
            first: "pa".into(),
            pace: "medium".into(),
            shruti_vol: 70,
            talam_vol: 80,
        }
    }
}

impl Settings {
    fn load(v: Option<&Value>) -> Settings {
        let mut s = Settings::default();
        let parsed = match v {
            Some(Value::String(t)) => serde_json::from_str::<Value>(t).ok(),
            Some(o @ Value::Object(_)) => Some(o.clone()),
            _ => None,
        };
        let Some(Value::Object(o)) = parsed else { return s };
        let st = |k: &str| o.get(k).and_then(Value::as_str).map(str::to_string);
        let n = |k: &str| o.get(k).and_then(Value::as_f64);
        if let Some(v) = st("tala") {
            s.tala = v;
        }
        if let Some(v) = st("family").filter(|v| FAMILIES.iter().any(|f| f.0 == v)) {
            s.family = v;
        }
        if let Some(v) = st("jati").filter(|v| JATIS.iter().any(|j| j.0 == v)) {
            s.jati = v;
        }
        if let Some(v) = n("kalai").filter(|v| *v == 1.0 || *v == 2.0) {
            s.kalai = v as u32;
        }
        if let Some(v) = n("bpm") {
            s.bpm = (v.round() as i64).clamp(20, 300) as u32;
        }
        if let Some(v) = n("nadai").filter(|v| [1.0, 2.0, 3.0, 4.0, 5.0, 7.0, 9.0].contains(v)) {
            s.nadai = v as u32;
        }
        if let Some(v) = n("kattai").filter(|v| *v >= 0.0 && (*v as usize) < KATTAI.len()) {
            s.kattai = v as usize;
        }
        s.fine_hz = n("fineHz").filter(|v| (60.0..=520.0).contains(v));
        if let Some(v) = st("sound").filter(|v| v == "tanpura" || v == "reed") {
            s.sound = v;
        }
        if let Some(v) = st("first").filter(|v| v == "pa" || v == "ma" || v == "ni") {
            s.first = v;
        }
        if let Some(v) = st("pace").filter(|v| v == "slow" || v == "medium" || v == "fast") {
            s.pace = v;
        }
        if let Some(v) = n("shrutiVol") {
            s.shruti_vol = v.clamp(0.0, 100.0) as u32;
        }
        if let Some(v) = n("talamVol") {
            s.talam_vol = v.clamp(0.0, 100.0) as u32;
        }
        if s.tala != "custom" && !TALAS.iter().any(|t| t.0 == s.tala) {
            s.tala = "adi".into();
        }
        s
    }

    fn to_json(&self) -> Value {
        json!({
            "tala": self.tala, "family": self.family, "jati": self.jati, "kalai": self.kalai,
            "bpm": self.bpm, "nadai": self.nadai, "kattai": self.kattai, "fineHz": self.fine_hz,
            "sound": self.sound, "first": self.first, "pace": self.pace,
            "shrutiVol": self.shruti_vol, "talamVol": self.talam_vol,
        })
    }
}

#[derive(Clone, Debug)]
pub enum Msg {
    ToggleShruti,
    ToggleTalam,
    Kattai(usize),
    FineInput(String),
    FineSubmit,
    Sound(String),
    First(String),
    Pace(String),
    ShrutiVol(u32),
    TalamVol(u32),
    Tala(String),
    Family(String),
    Jati(String),
    Kalai(u32),
    Nadai(u32),
    BpmInput(String),
    BpmSubmit,
    BpmStep(i32),
    Undo,
    Redo,
}

pub struct Carnatic {
    pub s: Settings,
    pub fine_text: String,
    pub bpm_text: String,
    pub shruti_status: String,
    /// on from the request, even while the tanpura loads
    shruti_active: bool,
    shruti_wanted: Option<String>,
    drone: Option<u32>,
    next_drone: u32,
    pub structure: TalaStructure,
    talam_running: bool,
    next_time: f64,
    beat: usize,
    sub: u32,
    cycle: u32,
    queue: VecDeque<(f64, usize, u32)>,
    /// (beat, avartanam) being heard
    pub current: Option<(usize, u32)>,
    noise: Option<(f64, Arc<Vec<f32>>)>,
}

impl Carnatic {
    pub fn new(ctx: &Ctx) -> Self {
        let s = Settings::load(ctx.store.get(SETTINGS_KEY));
        let mut c = Carnatic {
            fine_text: s.fine_hz.map(|v| format!("{v:.2}")).unwrap_or_default(),
            bpm_text: s.bpm.to_string(),
            s,
            shruti_status: String::new(),
            shruti_active: false,
            shruti_wanted: None,
            drone: None,
            next_drone: DRONE_BASE_ID,
            structure: tala_structure(Some("Adi"), &TALAS[0].2, 1),
            talam_running: false,
            next_time: 0.0,
            beat: 0,
            sub: 0,
            cycle: 0,
            queue: VecDeque::new(),
            current: None,
            noise: None,
        };
        c.show_tala();
        c
    }

    pub fn sa_hz(&self) -> f64 {
        self.s.fine_hz.unwrap_or(KATTAI[self.s.kattai].2)
    }

    pub fn sa_label(&self) -> String {
        let (k, note, _) = KATTAI[self.s.kattai];
        match self.s.fine_hz {
            Some(_) => format!("Sa = {:.2} Hz (fine-tuned)", self.sa_hz()),
            None => format!("Sa = {note} · {k} kattai · {:.2} Hz", self.sa_hz()),
        }
    }

    pub fn shruti_playing(&self) -> bool {
        self.shruti_active
    }

    pub fn talam_running(&self) -> bool {
        self.talam_running
    }

    pub fn animating(&self) -> bool {
        self.talam_running || self.shruti_wanted.is_some()
    }

    pub fn save(&mut self, ctx: &mut Ctx) {
        ctx.store.set(SETTINGS_KEY, self.s.to_json());
    }

    fn show_tala(&mut self) {
        let kalai = self.s.kalai.max(1) as usize;
        self.structure = if self.s.tala == "custom" {
            let family = FAMILIES.iter().find(|f| f.0 == self.s.family).map_or("triputa", |f| f.0);
            let jati = JATIS.iter().find(|j| j.0 == self.s.jati).map_or("chatusra", |j| j.0);
            tala_structure(None, &TalaDef::Suladi { family, jati }, kalai)
        } else {
            let t = TALAS.iter().find(|t| t.0 == self.s.tala).unwrap_or(&TALAS[0]);
            tala_structure(Some(t.1), &t.2, kalai)
        };
        self.beat = 0;
        self.sub = 0;
        self.cycle = 0;
        self.queue.clear();
    }

    fn apply_volumes(&self, ctx: &mut Ctx) {
        ctx.send(AudioCmd::BusGain(Bus::Shruti, self.s.shruti_vol as f32 / 100.0));
        ctx.send(AudioCmd::BusGain(Bus::Talam, self.s.talam_vol as f32 / 100.0));
    }

    fn outputs(&mut self, ctx: &mut Ctx) -> bool {
        let fresh = ctx.audio.is_none();
        if !ctx.ensure_audio() {
            return false;
        }
        if fresh || self.noise.is_none() {
            self.apply_volumes(ctx);
        }
        true
    }

    // ── Shruti ───────────────────────────────────────────────────────

    fn play_shruti(&mut self, ctx: &mut Ctx) -> Task<Message> {
        if !self.outputs(ctx) {
            return Task::none();
        }
        self.apply_volumes(ctx);
        self.shruti_active = true;
        if self.s.sound == "reed" {
            self.shruti_wanted = None;
            self.shruti_status.clear();
            self.start_voice(ctx, None);
            return Task::none();
        }
        let key = style_key("auto", &self.s.first, &self.s.pace, self.sa_hz());
        if ctx.drones.contains_key(&key) {
            self.shruti_wanted = None;
            self.shruti_status.clear();
            self.start_voice(ctx, Some(&key));
            return Task::none();
        }
        self.shruti_status = "Tuning the tanpura…".into();
        self.shruti_wanted = Some(key.clone());
        ctx.request_drone(&key)
    }

    pub fn on_drone_loaded(&mut self, ctx: &mut Ctx, key: &str, ok: bool) -> Task<Message> {
        if self.shruti_wanted.as_deref() != Some(key) {
            return Task::none();
        }
        self.shruti_wanted = None;
        if !ok {
            self.shruti_status = "Couldn't load the tanpura.".into();
            self.shruti_active = false;
            return Task::none();
        }
        self.shruti_status.clear();
        if self.shruti_active {
            self.start_voice(ctx, Some(key));
        }
        Task::none()
    }

    /// Start a drone voice, crossfading from the one sounding.
    fn start_voice(&mut self, ctx: &mut Ctx, tanpura: Option<&str>) {
        let sr = ctx.sr();
        let now = ctx.now();
        let sa = self.sa_hz();
        self.next_drone = self.next_drone.wrapping_add(1).max(DRONE_BASE_ID);
        let id = self.next_drone;
        let mut d = Drone::new(id, Bus::Shruti, sa, sr, now, FADE_IN);
        match tanpura.and_then(|k| ctx.drones.get(k)) {
            Some(t) => d.set_looped(t.core.clone(), t.sa, 1.4),
            None => {
                let first = match self.s.first.as_str() {
                    "ma" => 4.0 / 3.0,
                    "ni" => 15.0 / 8.0,
                    _ => 1.5,
                };
                for (ratio, level) in [(1.0, 0.22f32), (first, 0.16), (2.0, 0.12)] {
                    for cents in [-4.0, 4.0] {
                        d = d.reed(ratio, cents, level);
                    }
                }
                d = d.with_lowpass(sr, 1800.0, 0.5);
                d.set_breath(0.22, 0.06, 0.9);
            }
        }
        if let Some(old) = self.drone.replace(id) {
            ctx.send(AudioCmd::DroneStop { id: old, fade: FADE_OUT });
        }
        ctx.send(AudioCmd::DroneStart(Box::new(d)));
    }

    fn stop_shruti(&mut self, ctx: &mut Ctx) {
        self.shruti_active = false;
        self.shruti_wanted = None;
        if let Some(id) = self.drone.take() {
            ctx.send(AudioCmd::DroneStop { id, fade: FADE_OUT });
        }
    }

    /// Sa glides on the voice sounding (shruti.js setShrutiSa).
    fn set_sa(&mut self, ctx: &mut Ctx) -> Task<Message> {
        if let Some(id) = self.drone {
            ctx.send(AudioCmd::DroneSa { id, hz: self.sa_hz() });
        }
        Task::none()
    }

    // ── Talam ────────────────────────────────────────────────────────

    fn noise(&mut self, sr: f64) -> Arc<Vec<f32>> {
        match &self.noise {
            Some((r, n)) if *r == sr => n.clone(),
            _ => {
                let n = Arc::new(lcg_noise(99, (sr * 0.2).round() as usize));
                self.noise = Some((sr, n.clone()));
                n
            }
        }
    }

    fn start_talam(&mut self, ctx: &mut Ctx) {
        if self.talam_running || !self.outputs(ctx) {
            return;
        }
        self.talam_running = true;
        self.beat = 0;
        self.sub = 0;
        self.cycle = 0;
        self.queue.clear();
        self.next_time = ctx.now() + 0.06;
        self.schedule(ctx);
    }

    fn stop_talam(&mut self) {
        self.talam_running = false;
        self.queue.clear();
        self.current = None;
    }

    fn schedule(&mut self, ctx: &mut Ctx) {
        if !self.talam_running || self.structure.beats.is_empty() {
            return;
        }
        let now = ctx.now();
        let horizon = now + AHEAD_SEC;
        if self.next_time < now - 0.1 {
            self.next_time = now + 0.02;
        }
        let sr = ctx.sr();
        let noise = self.noise(sr);
        let nadai = self.s.nadai.max(1);
        while self.next_time < horizon {
            let t = self.next_time;
            if self.sub == 0 {
                let b = self.structure.beats[self.beat].kind;
                for v in kriya_sound(b, t, self.beat == 0, &noise, sr) {
                    ctx.send(AudioCmd::Shot(Box::new(v)));
                }
                self.queue.push_back((t, self.beat, self.cycle));
                while self.queue.len() > 64 {
                    self.queue.pop_front();
                }
            } else {
                ctx.send(AudioCmd::Shot(Box::new(tone(t, 2600.0, 0.07, 0.012))));
            }
            self.next_time += 60.0 / self.s.bpm as f64 / nadai as f64;
            self.sub += 1;
            if self.sub >= nadai {
                self.sub = 0;
                self.beat += 1;
                if self.beat >= self.structure.beats.len() {
                    self.beat = 0;
                    self.cycle += 1;
                }
            }
        }
    }

    pub fn tick(&mut self, ctx: &mut Ctx) -> Task<Message> {
        if !self.talam_running {
            return Task::none();
        }
        self.schedule(ctx);
        let heard = ctx.now() - ctx.latency();
        while let Some(&(t, b, c)) = self.queue.front() {
            if t > heard {
                break;
            }
            self.current = Some((b, c));
            self.queue.pop_front();
        }
        Task::none()
    }

    /// Stop everything (leaving the page).
    pub fn leave(&mut self, ctx: &mut Ctx) {
        self.stop_talam();
        self.stop_shruti(ctx);
    }

    pub fn update(&mut self, msg: Msg, ctx: &mut Ctx) -> Task<Message> {
        let mut task = Task::none();
        match msg {
            Msg::ToggleShruti => {
                if self.shruti_active {
                    self.stop_shruti(ctx);
                } else {
                    task = self.play_shruti(ctx);
                }
            }
            Msg::ToggleTalam => {
                if self.talam_running {
                    self.stop_talam();
                } else {
                    self.start_talam(ctx);
                }
            }
            Msg::Kattai(k) => {
                self.s.kattai = k.min(KATTAI.len() - 1);
                self.s.fine_hz = None;
                self.fine_text.clear();
                task = self.set_sa(ctx);
            }
            Msg::FineInput(t) => self.fine_text = t,
            Msg::FineSubmit => {
                let v = self.fine_text.trim().parse::<f64>().ok();
                self.s.fine_hz = v.filter(|v| (60.0..=520.0).contains(v));
                self.fine_text = self.s.fine_hz.map(|v| format!("{v:.2}")).unwrap_or_default();
                task = self.set_sa(ctx);
            }
            Msg::Sound(v) => {
                self.s.sound = v;
                if self.shruti_active {
                    task = self.play_shruti(ctx);
                }
            }
            Msg::First(v) => {
                self.s.first = v;
                if self.shruti_active {
                    task = self.play_shruti(ctx);
                }
            }
            Msg::Pace(v) => {
                self.s.pace = v;
                if self.shruti_active {
                    task = self.play_shruti(ctx);
                }
            }
            Msg::ShrutiVol(v) => {
                self.s.shruti_vol = v;
                self.apply_volumes(ctx);
            }
            Msg::TalamVol(v) => {
                self.s.talam_vol = v;
                self.apply_volumes(ctx);
            }
            Msg::Tala(v) => {
                self.s.tala = v;
                self.show_tala();
            }
            Msg::Family(v) => {
                self.s.family = v;
                self.show_tala();
            }
            Msg::Jati(v) => {
                self.s.jati = v;
                self.show_tala();
            }
            Msg::Kalai(v) => {
                self.s.kalai = v.clamp(1, 2);
                self.show_tala();
            }
            Msg::Nadai(n) => {
                self.s.nadai = n.max(1);
                self.sub = 0;
            }
            Msg::BpmInput(t) => self.bpm_text = t.chars().filter(char::is_ascii_digit).take(3).collect(),
            Msg::BpmSubmit => {
                let v = self.bpm_text.parse::<i64>().unwrap_or(80);
                self.set_bpm(v);
            }
            Msg::BpmStep(d) => self.set_bpm(self.s.bpm as i64 + d as i64),
            Msg::Undo | Msg::Redo => {}
        }
        self.save(ctx);
        task
    }

    fn set_bpm(&mut self, v: i64) {
        self.s.bpm = v.clamp(20, 300) as u32;
        self.bpm_text = self.s.bpm.to_string();
    }

    pub fn shortcut(&mut self, ctx: &mut Ctx, key: &str, _shift: bool, repeat: bool) -> Task<Message> {
        if repeat && key != "up" && key != "down" {
            return Task::none();
        }
        match key {
            "space" | "t" => self.update(Msg::ToggleTalam, ctx),
            "d" => self.update(Msg::ToggleShruti, ctx),
            "up" => self.update(Msg::BpmStep(2), ctx),
            "down" => self.update(Msg::BpmStep(-2), ctx),
            _ => Task::none(),
        }
    }

    pub fn on_raag_ready(&mut self, _ctx: &mut Ctx, _id: u64, _w: Waiter, _r: Result<(), Arc<str>>) -> Task<Message> {
        Task::none()
    }
}

fn burst(t: f64, kind: FilterType, freq: f64, q: f64, level: f32, attack: f64, len: f64, noise: &Arc<Vec<f32>>, sr: f64) -> OneShot {
    let env = Param::constant(0.0).set_at(t, 0.0).linear_to(t + attack, level).exp_to(t + len, 0.001);
    OneShot::buffer(Bus::Talam, noise.clone(), 0, t, t + len + 0.02, env).with_filter(Biquad::new(kind, sr, freq, q, 0.0), 1.0)
}

fn tone(t: f64, freq: f64, level: f32, len: f64) -> OneShot {
    let env = Param::constant(0.0).set_at(t, 0.0).linear_to(t + 0.001, level).exp_to(t + len, 0.001);
    OneShot::osc(Bus::Talam, Wave::Sine, Param::constant(freq as f32), t, t + len + 0.02, env)
}

/// The sound of one kriya at time t (sam louder).
fn kriya_sound(kind: Kind, t: f64, sam: bool, noise: &Arc<Vec<f32>>, sr: f64) -> Vec<OneShot> {
    match kind {
        Kind::Clap => vec![
            burst(t, FilterType::Bandpass, 1400.0, 0.9, if sam { 1.0 } else { 0.75 }, 0.001, 0.07, noise, sr),
            tone(t, if sam { 180.0 } else { 220.0 }, if sam { 0.5 } else { 0.3 }, 0.03),
        ],
        Kind::Wave => vec![burst(t, FilterType::Lowpass, 650.0, 0.7, 0.45, 0.015, 0.13, noise, sr)],
        Kind::Finger => vec![tone(t, 1800.0, 0.28, 0.03)],
        Kind::Count => vec![tone(t, 1200.0, 0.14, 0.02)],
        Kind::Hold => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn structures() {
        let adi = tala_structure(Some("Adi"), &TALAS[0].2, 1);
        assert_eq!(adi.beats.len(), 8);
        assert_eq!(adi.notation, "I₄ O O");
        assert_eq!(kriya_label(&adi.beats[1]), "Little finger");
        assert_eq!(adi.beats[5].kind, Kind::Wave);
        let adi2 = tala_structure(Some("Adi"), &TALAS[0].2, 2);
        assert_eq!(adi2.beats.len(), 16);
        assert_eq!(adi2.beats[1].kind, Kind::Hold);
        let misra = tala_structure(Some("Misra Chapu"), &TALAS[2].2, 1);
        assert_eq!(misra.notation, "3+2+2");
        let claps: Vec<usize> = misra.beats.iter().enumerate().filter(|b| b.1.kind == Kind::Clap).map(|b| b.0).collect();
        assert_eq!(claps, vec![0, 3, 5]);
        let custom = tala_structure(None, &TalaDef::Suladi { family: "jhampa", jati: "misra" }, 1);
        assert_eq!(custom.name, "Misra jati Jhampa");
        assert_eq!(custom.beats.len(), 10);
        let thumb = Kriya { kind: Kind::Finger, finger: Some("thumb"), anga: 0, first: false };
        assert_eq!(kriya_label(&thumb), "Thumb");
    }

    #[test]
    fn settings_round_trip() {
        let s = Settings { tala: "custom".into(), fine_hz: Some(150.0), bpm: 120, ..Default::default() };
        let back = Settings::load(Some(&Value::String(s.to_json().to_string())));
        assert_eq!(back, s);
        assert_eq!(Settings::load(Some(&json!({"tala": "nope", "bpm": 999}))).bpm, 300);
    }
}
