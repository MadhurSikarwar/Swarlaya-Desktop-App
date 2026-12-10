//! Export audio (export.js, export-format.js, export-render.js): the lehra
//! rendered offline by the playback engine's own DSP, through the playback
//! FX chain (volumes → bass/treble → reverb → compressor) with the metronome
//! if chosen, written as a WAV or an MP3 into the Downloads folder.
//! Rendering runs on its own thread, far faster than real time.

use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

use iced::Task;
use serde_json::{json, Value};

use crate::app::Message;
use crate::catalogue::Taal;
use crate::ctx::Ctx;
use crate::dsp::fx::{reverb_impulse, Biquad, Compressor, Convolver, FilterType};
use crate::dsp::lehra::{segment_pad_for, Cmd, Drone, LehraDsp, Raag, DEC, MAX_BLOCK};
use crate::dsp::segments::{build_segments, count_adts_frames, priming_offset};
use crate::dsp::voice::{Bus, OneShot};
use crate::lehra::sounds::{build_drone, click_voice, load_clicks, ClickSound, BASE_HZ, TANPURA_BASE_HZ};

pub const EXPORT_SR: f64 = 44100.0;
pub const MAX_EXPORT_SEC: f64 = 3600.0;
pub const MP3_KBPS: f64 = 192.0;
const LEHRA_END_FADE_SEC: f64 = 0.04;
const DRONE_TAIL_SEC: f64 = 1.5;
const REVERB_TAIL_SEC: f64 = 2.5;
const MIN_TAIL_SEC: f64 = 0.3;
const EXACT_FADE_SEC: f64 = 2.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plan {
    pub on_sam: bool,
    pub cycles: Option<u32>,
    pub end_beat: f64,
    pub end_frame: usize,
    pub total_frames: usize,
}

#[allow(clippy::too_many_arguments)]
pub fn export_plan(bpm: f64, cycle_beats: f64, unit: &str, amount: f64, end_on_sam: bool, tanpura: bool, reverb: bool, sr: f64) -> Plan {
    let cycle_sec = cycle_beats * 60.0 / bpm;
    let max_cycles = ((MAX_EXPORT_SEC / cycle_sec).floor() as u32).max(1);
    let wanted = if amount.is_finite() && amount > 0.0 { amount } else { 1.0 };
    let mut cycles = None;
    let mut end_sec = 0.0;
    if unit == "cycles" {
        cycles = Some((wanted.round().max(1.0) as u32).min(max_cycles));
    } else {
        end_sec = MAX_EXPORT_SEC.min(wanted * 60.0);
        if end_on_sam {
            cycles = Some(((end_sec / cycle_sec - 1e-9).ceil().max(1.0) as u32).min(max_cycles));
        }
    }
    if let Some(c) = cycles {
        let end_frame = (c as f64 * cycle_sec * sr).round() as usize;
        let tail = MIN_TAIL_SEC.max(if tanpura { DRONE_TAIL_SEC } else { 0.0 }).max(if reverb { REVERB_TAIL_SEC } else { 0.0 });
        return Plan { on_sam: true, cycles: Some(c), end_beat: c as f64 * cycle_beats, end_frame, total_frames: end_frame + (tail * sr).round() as usize };
    }
    let end_frame = (end_sec * sr).round() as usize;
    Plan { on_sam: false, cycles: None, end_beat: end_sec * bpm / 60.0, end_frame, total_frames: end_frame }
}

/// Lehra fades over 40 ms into the final sam; the tanpura over the tail after it.
pub fn apply_end_fades(plan: &Plan, sr: f64, start: usize, lehra: &mut [f32], tanpura: Option<&mut [f32]>) {
    if !plan.on_sam {
        return;
    }
    let fade = (LEHRA_END_FADE_SEC * sr).round() as f64;
    let from = plan.end_frame as f64 - fade;
    if (start + lehra.len()) as f64 <= from {
        return;
    }
    let tail = (plan.total_frames - plan.end_frame).max(1) as f64;
    let first = (from - start as f64).max(0.0) as usize;
    for i in first..lehra.len() {
        let f = (start + i) as f64;
        lehra[i] *= ((plan.end_frame as f64 - f) / fade).max(0.0) as f32;
    }
    if let Some(t) = tanpura {
        for (i, x) in t.iter_mut().enumerate().skip(first) {
            let f = (start + i) as f64;
            if f >= plan.end_frame as f64 {
                *x *= (((f - plan.end_frame as f64) / tail).min(1.0) * std::f64::consts::FRAC_PI_2).cos() as f32;
            }
        }
    }
}

/// An exact-length export fades out over its last seconds.
pub fn apply_output_fade(plan: &Plan, sr: f64, start: usize, channels: &mut [Vec<f32>]) {
    if plan.on_sam {
        return;
    }
    let len = ((EXACT_FADE_SEC * sr).round() as usize).min(plan.total_frames / 4).max(1);
    let from = plan.total_frames - len;
    for ch in channels {
        for (i, x) in ch.iter_mut().enumerate().skip(from.saturating_sub(start)) {
            *x *= ((plan.total_frames as f64 - (start + i) as f64) / len as f64).max(0.0) as f32;
        }
    }
}

/// Metronome ticks in frames [from, to) before `end_beat`: (frame, beat index in the loop, sub-beat).
pub fn click_times(bpm: f64, loop_beats: u32, subdivision: u32, end_beat: f64, sr: f64, from: usize, to: usize) -> Vec<(f64, i64, u32)> {
    let fpb = 60.0 * sr / bpm;
    let sub = subdivision.max(1) as f64;
    let mut out = Vec::new();
    let mut k = ((from as f64 / fpb * sub - 1e-9).ceil()).max(0.0) as i64;
    loop {
        let beat = k as f64 / sub;
        let frame = beat * fpb;
        if beat >= end_beat - 1e-9 || frame >= to as f64 {
            break;
        }
        out.push((frame, ((beat + 1e-6).floor() as i64) % loop_beats as i64, (k % subdivision.max(1) as i64) as u32));
        k += 1;
    }
    out
}

pub fn wav_header(frames: usize, channels: u16, sr: u32) -> [u8; 44] {
    let data = (frames * channels as usize * 2) as u32;
    let mut h = [0u8; 44];
    h[0..4].copy_from_slice(b"RIFF");
    h[4..8].copy_from_slice(&(36 + data).to_le_bytes());
    h[8..12].copy_from_slice(b"WAVE");
    h[12..16].copy_from_slice(b"fmt ");
    h[16..20].copy_from_slice(&16u32.to_le_bytes());
    h[20..22].copy_from_slice(&1u16.to_le_bytes());
    h[22..24].copy_from_slice(&channels.to_le_bytes());
    h[24..28].copy_from_slice(&sr.to_le_bytes());
    h[28..32].copy_from_slice(&(sr * channels as u32 * 2).to_le_bytes());
    h[32..34].copy_from_slice(&(channels * 2).to_le_bytes());
    h[34..36].copy_from_slice(&16u16.to_le_bytes());
    h[36..40].copy_from_slice(b"data");
    h[40..44].copy_from_slice(&data.to_le_bytes());
    h
}

pub fn to_i16(x: f32) -> i16 {
    (x.clamp(-1.0, 1.0) * 32767.0).round() as i16
}

pub fn estimate_bytes(format: &str, frames: usize, channels: usize, sr: f64) -> f64 {
    if format == "wav" {
        44.0 + (frames * channels * 2) as f64
    } else {
        (frames as f64 / sr * MP3_KBPS * 125.0).round()
    }
}

/// 303.4 → "5:03"
pub fn format_duration(sec: f64) -> String {
    let s = sec.round() as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// 7340032 → "7.0 MB"
pub fn format_bytes(bytes: f64) -> String {
    if bytes >= 1048576.0 {
        format!("{:.1} MB", bytes / 1048576.0)
    } else {
        format!("{} KB", ((bytes / 1024.0).round() as u64).max(1))
    }
}

fn clean(s: &str) -> String {
    let s = s.replace('#', "sharp");
    let mut out = String::new();
    let mut dash = false;
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
            dash = false;
        } else if !dash {
            out.push('-');
            dash = true;
        }
    }
    out.trim_matches('-').to_string()
}

/// lehra-Charukeshi-Sarangi-Roopak-90bpm-Sa-D-5m03s.mp3
pub fn export_file_name(raag: &str, instrument: &str, taal: &str, bpm: u32, sa: &str, seconds: f64, ext: &str) -> String {
    let s = seconds.round() as u64;
    let length = format!("{}m{:02}s", s / 60, s % 60);
    let parts = ["lehra".to_string(), raag.into(), instrument.into(), taal.into(), format!("{bpm}bpm"), format!("Sa {sa}"), length];
    let parts: Vec<String> = parts.iter().map(|p| clean(p)).filter(|p| !p.is_empty()).collect();
    format!("{}.{ext}", parts.join("-"))
}

/// Everything an export needs, read when it starts.
#[derive(Clone)]
pub struct Job {
    pub raag: String,
    pub instrument: String,
    pub taal_name: String,
    pub file: String,
    pub tuning: f64,
    pub taal: &'static Taal,
    pub bpm: u32,
    pub pitch_hz: f64,
    pub sa: String,
    pub lehra_vol: f32,
    pub tanpura_vol: f32,
    pub metronome_vol: f32,
    pub bass: f32,
    pub treble: f32,
    pub reverb: f32,
    pub tanpura_key: Option<String>,
    pub click: Option<(ClickSound, u32, bool)>,
}

#[derive(Clone, Debug)]
pub struct Exported {
    pub path: PathBuf,
    pub file: String,
    pub secs: f64,
    pub bytes: u64,
}

enum Event {
    Progress(String, f32),
    Done(Result<Exported, String>),
}

#[derive(Clone, Debug)]
pub enum Msg {
    Amount(String),
    Unit(String),
    Format(String),
    EndSam(bool),
    Tanpura(bool),
    Metronome(bool),
    Toggle,
    Open(usize),
    Reveal(usize),
    Remove(usize),
}

pub struct Export {
    pub amount: String,
    pub unit: String,
    pub format: String,
    pub end_sam: bool,
    pub tanpura: bool,
    pub metronome: bool,
    running: Option<(Arc<AtomicBool>, Receiver<Event>)>,
    pub status: String,
    pub bar: f32,
    pub files: Vec<Exported>,
}

impl Export {
    pub fn new() -> Self {
        Export {
            amount: "5".into(),
            unit: "min".into(),
            format: "mp3".into(),
            end_sam: true,
            tanpura: true,
            metronome: false,
            running: None,
            status: "Uses the current raag, tempo, Sa, volumes, tanpura sound and Studio FX. It's rendered on this computer, much faster than real time."
                .into(),
            bar: 0.0,
            files: Vec::new(),
        }
    }

    pub fn is_running(&self) -> bool {
        self.running.is_some()
    }

    pub fn persist(&self, put: &mut impl FnMut(&str, Value)) {
        put("exAmount", json!(self.amount));
        put("exUnit", json!(self.unit));
        put("exFormat", json!(self.format));
        put("exEndSam", json!(self.end_sam));
        put("exTanpura", json!(self.tanpura));
        put("exMetronome", json!(self.metronome));
    }

    pub fn restore_control(&mut self, id: &str, v: &Value) {
        match (id, v) {
            ("exAmount", Value::String(s)) => self.amount = s.clone(),
            ("exUnit", Value::String(s)) if s == "min" || s == "cycles" => self.unit = s.clone(),
            ("exFormat", Value::String(s)) if s == "mp3" || s == "wav" => self.format = s.clone(),
            ("exEndSam", Value::Bool(b)) => self.end_sam = *b,
            ("exTanpura", Value::Bool(b)) => self.tanpura = *b,
            ("exMetronome", Value::Bool(b)) => self.metronome = *b,
            _ => {}
        }
    }

    pub fn end_on_sam(&self) -> bool {
        self.unit == "cycles" || self.end_sam
    }

    pub fn plan_for(&self, job: &Job) -> Plan {
        let amount = self.amount.trim().parse::<f64>().unwrap_or(f64::NAN);
        export_plan(job.bpm as f64, job.taal.beats as f64 / job.taal.cycles.max(1) as f64, &self.unit, amount, self.end_on_sam(), job.tanpura_vol > 0.0, job.reverb > 0.0, EXPORT_SR)
    }

    /// The export's summary: what, how long, how big.
    pub fn describe(&self, job: Option<&Job>) -> String {
        let Some(job) = job else { return "Choose an instrument, taal and raag first.".into() };
        let plan = self.plan_for(job);
        let channels = if job.reverb > 0.0 { 2 } else { 1 };
        let what = format!("{} · {} · {} · {} BPM · Sa {}", job.raag, job.instrument, job.taal_name, job.bpm, job.sa);
        let cycles = plan.cycles.map(|c| format!(" · {c} cycle{}", if c == 1 { "" } else { "s" })).unwrap_or_default();
        let size = format_bytes(estimate_bytes(&self.format, plan.total_frames, channels, EXPORT_SR));
        format!("{what} — {}{cycles}, about {size}", format_duration(plan.total_frames as f64 / EXPORT_SR))
    }

    pub fn update(&mut self, msg: Msg, ctx: &mut Ctx, job: Option<Job>) -> Task<Message> {
        match msg {
            Msg::Amount(s) => self.amount = s.chars().filter(|c| c.is_ascii_digit() || *c == '.').take(6).collect(),
            Msg::Unit(u) => self.unit = u,
            Msg::Format(f) => self.format = f,
            Msg::EndSam(b) => self.end_sam = b,
            Msg::Tanpura(b) => self.tanpura = b,
            Msg::Metronome(b) => self.metronome = b,
            Msg::Toggle => {
                if let Some((cancel, _)) = &self.running {
                    cancel.store(true, Ordering::Relaxed);
                } else if let Some(job) = job {
                    self.start(job);
                }
            }
            Msg::Open(i) => {
                if let Some(f) = self.files.get(i) {
                    if let Err(e) = open::that_detached(&f.path) {
                        ctx.toast(&format!("Couldn't open {}: {e}", f.file), crate::ctx::ToastKind::Error);
                    }
                }
            }
            Msg::Reveal(i) => {
                if let Some(dir) = self.files.get(i).and_then(|f| f.path.parent()) {
                    let _ = open::that_detached(dir);
                }
            }
            Msg::Remove(i) => {
                if i < self.files.len() {
                    self.files.remove(i);
                }
            }
        }
        Task::none()
    }

    fn start(&mut self, job: Job) {
        let plan = self.plan_for(&job);
        let format = self.format.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = channel();
        let c = cancel.clone();
        std::thread::Builder::new()
            .name("export".into())
            .spawn(move || {
                let r = render(&job, &plan, &format, &tx, &c);
                let _ = tx.send(Event::Done(r));
            })
            .expect("export thread");
        self.running = Some((cancel, rx));
        self.status = "Preparing the raag…".into();
        self.bar = 0.0;
    }

    pub fn tick(&mut self, ctx: &mut Ctx) -> Task<Message> {
        let Some((_, rx)) = &self.running else { return Task::none() };
        let mut done = None;
        while let Ok(ev) = rx.try_recv() {
            match ev {
                Event::Progress(s, f) => {
                    self.status = s;
                    self.bar = f;
                }
                Event::Done(r) => done = Some(r),
            }
        }
        if let Some(r) = done {
            self.running = None;
            match r {
                Ok(f) => {
                    self.status = format!("Saved {} ({}) in {}.", f.file, format_bytes(f.bytes as f64), f.path.parent().map(|p| p.display().to_string()).unwrap_or_default());
                    self.bar = 1.0;
                    ctx.toast(&format!("Saved {}", f.file), crate::ctx::ToastKind::Success);
                    self.files.insert(0, f);
                }
                Err(e) if e == CANCELLED => {
                    self.status = "Export cancelled.".into();
                    self.bar = 0.0;
                }
                Err(e) => {
                    self.status = format!("Export failed: {e}");
                    self.bar = 0.0;
                }
            }
        }
        Task::none()
    }
}

impl Default for Export {
    fn default() -> Self {
        Self::new()
    }
}

const CANCELLED: &str = "cancelled";

pub fn downloads_dir() -> PathBuf {
    directories::UserDirs::new()
        .and_then(|u| u.download_dir().map(Path::to_path_buf).or_else(|| Some(u.home_dir().to_path_buf())))
        .unwrap_or_else(std::env::temp_dir)
}

/// `dir/name`, or `dir/name (2)` … if that file exists.
pub fn unique_path(dir: &Path, name: &str) -> PathBuf {
    let p = dir.join(name);
    if !p.exists() {
        return p;
    }
    let (stem, ext) = match name.rfind('.') {
        Some(i) => (&name[..i], &name[i..]),
        None => (name, ""),
    };
    (2..1000).map(|n| dir.join(format!("{stem} ({n}){ext}"))).find(|p| !p.exists()).unwrap_or(p)
}

enum Encoder {
    Wav(BufWriter<std::fs::File>),
    Mp3(Box<mp3lame_encoder::Encoder>, BufWriter<std::fs::File>, Vec<u8>),
}

fn render(job: &Job, plan: &Plan, format: &str, tx: &Sender<Event>, cancel: &AtomicBool) -> Result<Exported, String> {
    let sr = EXPORT_SR;
    let check = || if cancel.load(Ordering::Relaxed) { Err(CANCELLED.to_string()) } else { Ok(()) };
    let progress = |s: String, f: f32| {
        let _ = tx.send(Event::Progress(s, f));
    };
    progress("Preparing the raag…".into(), 0.0);

    let bytes = crate::assets::read(&format!("{}.aac", job.file))?;
    let frames = count_adts_frames(&bytes);
    let d = crate::audio::decode::decode(bytes, "aac")?;
    let offset = priming_offset(d.pcm.len(), d.sample_rate as f64, frames) * sr / d.sample_rate as f64;
    let pcm = crate::dsp::sinc::convert_rate(&d.pcm, d.sample_rate, sr as u32);
    let tempos: Vec<f64> = job.taal.tempos.iter().map(|&t| t as f64).collect();
    let segs = build_segments(&pcm, sr, job.taal.beats, &tempos, offset, segment_pad_for(sr), DEC);
    drop(pcm);
    check()?;

    let mut dsp = LehraDsp::new(sr);
    let mut sink = |_| {};
    dsp.handle(Cmd::Raag(Arc::new(Raag { id: 1, beats: job.taal.beats, tuning: job.tuning, segs })), &mut sink);
    let tanpura = match &job.tanpura_key {
        Some(key) => {
            let d = build_drone(key, sr)?;
            dsp.handle(Cmd::Tanpura(Drone { lp: d.lp.clone(), scale: TANPURA_BASE_HZ / d.sa }), &mut sink);
            true
        }
        None => false,
    };
    let clicks = match job.click {
        Some((ClickSound::Classic, _, _)) if job.metronome_vol > 0.0 => Some(load_clicks(sr)?),
        _ => None,
    };
    check()?;
    dsp.handle(
        Cmd::Play {
            id: 1,
            session: 1,
            seq: 1,
            start_frame: 0,
            bpm: job.bpm as f64,
            pitch: job.pitch_hz / BASE_HZ,
            tanpura_ratio: job.pitch_hz / TANPURA_BASE_HZ,
            looping: true,
            start_phase: 0.0,
        },
        &mut sink,
    );

    let stereo = job.reverb > 0.0;
    let channels: usize = if stereo { 2 } else { 1 };
    let ext = if format == "wav" { "wav" } else { "mp3" };
    let total = plan.total_frames;
    let file = export_file_name(&job.raag, &job.instrument, &job.taal_name, job.bpm, &job.sa, total as f64 / sr, ext);
    let path = unique_path(&downloads_dir(), &file);
    let out = std::fs::File::create(&path).map_err(|e| format!("Couldn't create {}: {e}", path.display()))?;
    let mut out = BufWriter::new(out);
    let mut enc = if ext == "wav" {
        out.write_all(&wav_header(total, channels as u16, sr as u32)).map_err(|e| e.to_string())?;
        Encoder::Wav(out)
    } else {
        progress("Loading the MP3 encoder…".into(), 0.0);
        let mut b = mp3lame_encoder::Builder::new().ok_or("The MP3 encoder couldn't start.")?;
        b.set_num_channels(channels as u8).map_err(|e| format!("{e:?}"))?;
        b.set_sample_rate(sr as u32).map_err(|e| format!("{e:?}"))?;
        b.set_brate(mp3lame_encoder::Bitrate::Kbps192).map_err(|e| format!("{e:?}"))?;
        b.set_quality(mp3lame_encoder::Quality::Good).map_err(|e| format!("{e:?}"))?;
        let e = b.build().map_err(|e| format!("{e:?}"))?;
        Encoder::Mp3(Box::new(e), out, Vec::new())
    };

    // The playback chain (audio.js createFxChain), offline.
    let mut bass = Biquad::new(FilterType::Lowshelf, sr, 200.0, 1.0, job.bass as f64);
    let mut treble = Biquad::new(FilterType::Highshelf, sr, 3000.0, 1.0, job.treble as f64);
    let mut conv = stereo.then(|| Convolver::new(&reverb_impulse(sr), sr));
    let mut comp = Compressor::new(sr, -15.0, 20.0, 10.0, 0.005, 0.1);
    let (wet, dry) = (job.reverb, 1.0 - job.reverb * 0.5);
    let mut shots: Vec<OneShot> = Vec::new();
    let mut met = vec![0.0f32; MAX_BLOCK];
    let (mut l, mut t) = (vec![0.0f32; MAX_BLOCK], vec![0.0f32; MAX_BLOCK]);
    let mut mixed = vec![Vec::with_capacity(MAX_BLOCK); channels];
    let mut pcm16 = vec![Vec::with_capacity(MAX_BLOCK); channels];
    let report_every = (sr as usize) * 10;
    let mut next_report = 0;

    let mut start = 0usize;
    while start < total {
        let n = MAX_BLOCK.min(total - start);
        let (lb, tb) = (&mut l[..n], &mut t[..n]);
        dsp.render(lb, tb, start as i64, &mut sink);
        apply_end_fades(plan, sr, start, lb, tanpura.then_some(&mut tb[..]));

        // metronome ticks that start in this block
        if let Some((sound, subdivision, accents)) = job.click {
            if job.metronome_vol > 0.0 {
                for (frame, beat_index, sub_beat) in click_times(job.bpm as f64, job.taal.beats, subdivision, plan.end_beat, sr, start, start + n) {
                    if let Some(v) = click_voice(Bus::Metronome, frame / sr, Some(job.taal), beat_index, sub_beat, sound, accents, clicks.as_ref(), sr) {
                        shots.push(v);
                    }
                }
            }
        }
        met[..n].fill(0.0);
        shots.retain_mut(|s| s.render(&mut met[..n], start as f64 / sr, sr));

        for m in &mut mixed {
            m.clear();
        }
        for i in 0..n {
            let x = lb[i] * job.lehra_vol + tb[i] * job.tanpura_vol;
            let x = treble.process(bass.process(x));
            let (mut cl, mut cr) = (x * dry, x * dry);
            if let Some(c) = &mut conv {
                let (wl, wr) = c.process(x);
                cl += wl * wet;
                cr += wr * wet;
            }
            let (ol, or) = comp.process(cl, cr);
            let m = met[i] * job.metronome_vol;
            if stereo {
                mixed[0].push(ol + m);
                mixed[1].push(or + m);
            } else {
                mixed[0].push(ol + m);
            }
        }
        apply_output_fade(plan, sr, start, &mut mixed);

        for (c, m) in mixed.iter().enumerate() {
            pcm16[c].clear();
            pcm16[c].extend(m.iter().map(|&x| to_i16(x)));
        }
        match &mut enc {
            Encoder::Wav(w) => {
                let mut buf = Vec::with_capacity(n * channels * 2);
                for i in 0..n {
                    for p in &pcm16 {
                        buf.extend_from_slice(&p[i].to_le_bytes());
                    }
                }
                w.write_all(&buf).map_err(|e| e.to_string())?;
            }
            Encoder::Mp3(e, w, buf) => {
                buf.clear();
                buf.reserve(mp3lame_encoder::max_required_buffer_size(n));
                let r = if stereo {
                    e.encode_to_vec(mp3lame_encoder::DualPcm { left: &pcm16[0], right: &pcm16[1] }, buf)
                } else {
                    e.encode_to_vec(mp3lame_encoder::MonoPcm(&pcm16[0][..]), buf)
                };
                r.map_err(|e| format!("MP3 encoder: {e:?}"))?;
                w.write_all(buf).map_err(|e| e.to_string())?;
            }
        }
        start += n;
        if start >= next_report {
            next_report = start + report_every;
            check()?;
            progress(format!("Rendering… {} of {}", format_duration(start as f64 / sr), format_duration(total as f64 / sr)), start as f32 / total as f32);
        }
    }
    check()?;
    progress(if ext == "mp3" { "Finishing the MP3…".into() } else { "Finishing the WAV…".into() }, 1.0);
    match enc {
        Encoder::Wav(mut w) => w.flush().map_err(|e| e.to_string())?,
        Encoder::Mp3(mut e, mut w, mut buf) => {
            buf.clear();
            buf.reserve(7200);
            e.flush_to_vec::<mp3lame_encoder::FlushNoGap>(&mut buf).map_err(|e| format!("MP3 encoder: {e:?}"))?;
            w.write_all(&buf).map_err(|e| e.to_string())?;
            w.flush().map_err(|e| e.to_string())?;
        }
    }
    let bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    let file = path.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or(file);
    Ok(Exported { path, file, secs: total as f64 / sr, bytes })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plans() {
        // 16 beats at 120 BPM: 8 s a cycle
        let p = export_plan(120.0, 16.0, "cycles", 3.0, true, false, false, 1000.0);
        assert_eq!((p.cycles, p.end_frame, p.total_frames), (Some(3), 24000, 24300));
        let p = export_plan(120.0, 16.0, "min", 0.5, true, true, false, 1000.0);
        assert_eq!((p.cycles, p.end_frame, p.total_frames), (Some(4), 32000, 33500));
        let p = export_plan(120.0, 16.0, "min", 0.5, false, true, true, 1000.0);
        assert!(!p.on_sam);
        assert_eq!(p.total_frames, 30000);
        assert_eq!(p.end_beat, 60.0);
    }

    #[test]
    fn ticks_and_names() {
        let t = click_times(60.0, 4, 2, 3.0, 100.0, 0, 1000);
        assert_eq!(t.len(), 6);
        assert_eq!(t[1], (50.0, 0, 1));
        assert_eq!(t[2], (100.0, 1, 0));
        assert_eq!(
            export_file_name("Charukeshi", "Sarangi", "Roopak", 90, "C#", 303.4, "mp3"),
            "lehra-Charukeshi-Sarangi-Roopak-90bpm-Sa-Csharp-5m03s.mp3"
        );
        assert_eq!(format_bytes(7340032.0), "7.0 MB");
        assert_eq!(format_duration(303.4), "5:03");
    }

    #[test]
    fn header_is_44_bytes_of_pcm16() {
        let h = wav_header(100, 2, 44100);
        assert_eq!(&h[0..4], b"RIFF");
        assert_eq!(u32::from_le_bytes(h[40..44].try_into().unwrap()), 400);
    }
}
