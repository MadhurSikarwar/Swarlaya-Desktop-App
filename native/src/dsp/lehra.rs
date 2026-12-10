//! The real-time lehra/tanpura engine: a line-by-line port of `LehraDSP` in
//! engine.worklet.js (itself a port of the Android LehraAudioEngine).
//!
//!   pitch  – band-limited sinc resampling at ratio r.
//!   tempo  – WSOLA: grains are placed on a musical clock advancing at
//!            bpm / segmentBpm; each grain's source position is chosen within
//!            ±seek to best continue the previous grain.
//!   segment choice – the recorded tempo T minimising |log(r·T / bpm)|, with
//!            an equal-power crossfade when it changes.

use std::collections::VecDeque;
use std::sync::Arc;

use super::segments::{DroneLoop, Segment};
use super::sinc::{SincReader, ZERO_CROSSINGS};

pub const DEC: usize = 4;
const R_MAX: f64 = 2.0;
const SWITCH_HYSTERESIS: f64 = 0.03;
const XFADE_SEC: f64 = 0.08;
const START_FADE_SEC: f64 = 0.004;
const STOP_FADE_SEC: f64 = 0.04;
const TANPURA_FADE_SEC: f64 = 0.25;
const TANPURA_SWAP_SEC: f64 = 0.8;
const REPORT_EVERY_BLOCKS: u64 = 8;
pub const MAX_BLOCK: usize = 512;

pub fn grain_size_for(sr: f64) -> usize {
    2f64.powf((0.045 * sr).log2().round()) as usize
}

pub fn seek_for(sr: f64) -> usize {
    (0.010 * sr).round() as usize
}

/// Padding each side of a circular segment so reads stay in bounds.
pub fn segment_pad_for(sr: f64) -> usize {
    let n = grain_size_for(sr) as f64;
    let pad = (n * R_MAX).ceil() + 2.0 * n + seek_for(sr) as f64 + 4.0 * ZERO_CROSSINGS as f64 * R_MAX + 64.0;
    ((pad / DEC as f64).ceil() as usize) * DEC
}

fn clamp_ratio(r: f64) -> f64 {
    r.clamp(1.0 / R_MAX, R_MAX)
}

fn wrap_phase(p: f64) -> f64 {
    if p.is_finite() {
        p - p.floor()
    } else {
        0.0
    }
}

pub struct Raag {
    pub id: u64,
    pub beats: u32,
    pub tuning: f64,
    pub segs: Vec<Segment>,
}

struct RaagSlot {
    raag: Arc<Raag>,
    dropped: bool,
}

/// A drone loop and the ratio scale that maps the shared tanpura ratio to its own Sa.
pub struct Drone {
    pub lp: Arc<DroneLoop>,
    pub scale: f64,
}

struct Voice {
    raag: Arc<Raag>,
    seg_index: usize,
    phase: f64,
    ola: Vec<f32>,
    queue: VecDeque<f32>,
    has_prev: bool,
    prev_pos: f64,
    prev_r: f64,
    t: f64,
    dir: i8,
    delay: usize,
}

struct Shared {
    sr: f64,
    n: usize,
    hs: usize,
    seek: usize,
    search_guard: f64,
    win: Vec<f32>,
    reader: SincReader,
    bpm: f64,
}

impl Voice {
    fn new(sh: &Shared, raag: Arc<Raag>, seg_index: usize, phase: f64) -> Self {
        Voice {
            raag,
            seg_index,
            phase,
            ola: vec![0.0; sh.n],
            queue: VecDeque::with_capacity(sh.n * 4 + 2 * MAX_BLOCK),
            has_prev: false,
            prev_pos: 0.0,
            prev_r: 1.0,
            t: 1.0,
            dir: 0,
            delay: 0,
        }
    }

    fn seg(&self) -> &Segment {
        &self.raag.segs[self.seg_index]
    }

    fn d_phase(&self, sh: &Shared) -> f64 {
        sh.bpm / (self.raag.beats as f64 * 60.0 * sh.sr)
    }

    fn wrap(&self, q: f64) -> f64 {
        let len = self.seg().len as f64;
        q - len * (q / len).floor()
    }

    fn generate(&mut self, sh: &mut Shared, r: f64, discard: bool) {
        let len = self.seg().len as f64;
        let (n, hs) = (sh.n, sh.hs);
        let m = self.phase * len;
        let mut p = m;
        if self.has_prev {
            let nat = self.prev_pos + hs as f64 * self.prev_r;
            let mut d = m - nat;
            d -= len * (d / len).round();
            if d.abs() <= sh.search_guard {
                p = self.search(sh, nat, nat + d, r);
            }
        }
        p = self.wrap(p);

        sh.reader.set_ratio(r);
        let raag = self.raag.clone();
        let seg = &raag.segs[self.seg_index];
        let base = seg.pre as f64 + p;
        for j in 0..n {
            self.ola[j] += sh.reader.read(&seg.buf, base + j as f64 * r) * sh.win[j];
        }
        if !discard {
            self.queue.extend(self.ola[..hs].iter().copied());
        }
        self.ola.copy_within(hs.., 0);
        self.ola[n - hs..].fill(0.0);
        self.prev_pos = p;
        self.prev_r = r;
    }

    fn advance_phase(&mut self, sh: &Shared) {
        self.phase += sh.hs as f64 * self.d_phase(sh);
        self.phase -= self.phase.floor();
        self.has_prev = true;
    }

    /// WSOLA similarity search (coarse on the decimated signal, then fine).
    fn search(&self, sh: &Shared, nat: f64, center: f64, r: f64) -> f64 {
        let seg = self.seg();
        let pre = seg.pre as f64;
        let (buf, dec) = (&seg.buf, &seg.dec);
        let shift = self.wrap(center) - center;
        let nat_s = nat + shift;
        let cen_s = center + shift;
        let l = ((sh.hs as f64 * r).round() as usize).max(16);
        let seek = sh.seek as f64;

        let ld = ((l as f64 / DEC as f64).round() as usize).max(4);
        let nat_d = ((pre + nat_s) / DEC as f64).round() as usize;
        let c0 = ((pre + cen_s - seek) / DEC as f64).round() as usize;
        let c1 = ((pre + cen_s + seek) / DEC as f64).round() as usize;
        let mut energy: f64 = dec[c0..c0 + ld].iter().map(|&v| (v * v) as f64).sum();
        let nat_slice = &dec[nat_d..nat_d + ld];
        let (mut best_d, mut best_score) = (c0, f64::NEG_INFINITY);
        for c in c0..=c1 {
            if c > c0 {
                let (o, nw) = (dec[c - 1] as f64, dec[c + ld - 1] as f64);
                energy += nw * nw - o * o;
            }
            let corr: f32 = nat_slice.iter().zip(&dec[c..c + ld]).map(|(a, b)| a * b).sum();
            let score = corr as f64 / energy.max(1e-12).sqrt();
            if score > best_score {
                best_score = score;
                best_d = c;
            }
        }

        let nat_i = (pre + nat_s).round();
        let frac_n = (pre + nat_s) - nat_i;
        let nat_i = nat_i as usize;
        let lo = ((best_d * DEC) as f64 - DEC as f64).max((pre + cen_s - seek).round()) as usize;
        let hi = ((best_d * DEC + DEC) as f64).min((pre + cen_s + seek).round()) as usize;
        let nat_full = &buf[nat_i..nat_i + l];
        let (mut best_i, mut best_f) = (lo, f64::NEG_INFINITY);
        for c in lo..=hi {
            let cand = &buf[c..c + l];
            let (mut corr, mut e) = (0.0f32, 0.0f32);
            for (a, b) in nat_full.iter().zip(cand) {
                corr += a * b;
                e += b * b;
            }
            let score = corr as f64 / (e as f64).max(1e-12).sqrt();
            if score > best_f {
                best_f = score;
                best_i = c;
            }
        }
        (best_i as f64 + frac_n) - pre - shift
    }

    fn gain(&self) -> f32 {
        (self.t * std::f64::consts::FRAC_PI_2).sin() as f32
    }

    fn advance_fade(&mut self, step: f64) {
        if self.dir == 0 {
            return;
        }
        if self.delay > 0 {
            self.delay -= 1;
            return;
        }
        self.t += self.dir as f64 * step;
        if self.t >= 1.0 {
            self.t = 1.0;
            self.dir = 0;
        } else if self.t <= 0.0 {
            self.t = 0.0;
        }
    }

    fn finished(&self) -> bool {
        self.dir < 0 && self.t <= 0.0
    }
}

struct TanpuraVoice {
    drone: Drone,
    pos: f64,
    reader: SincReader,
}

impl TanpuraVoice {
    fn render(&mut self, out: &mut [f32], from: usize, to: usize, ratio: f64, gains: &[f32]) {
        let lp = &self.drone.lp;
        let len = lp.loop_len as f64;
        let pre = lp.pre as f64;
        self.reader.set_ratio(ratio);
        for i in from..to {
            let g = gains[i];
            if g > 0.0 {
                out[i] += self.reader.read(&lp.buf, pre + self.pos) * g;
            }
            self.pos += ratio;
            if self.pos >= len {
                self.pos -= len;
            }
        }
    }
}

/// Messages from the UI thread (the worklet port's messages).
pub enum Cmd {
    Raag(Arc<Raag>),
    Drop(u64),
    Tanpura(Drone),
    Params { bpm: Option<f64>, pitch: Option<f64>, tanpura_ratio: Option<f64>, looping: Option<bool>, seq: Option<u64> },
    Play { id: u64, session: u64, seq: u64, start_frame: i64, bpm: f64, pitch: f64, tanpura_ratio: f64, looping: bool, start_phase: f64 },
    Switch { id: u64, reset_phase: bool, seq: u64 },
    Seek { phase: f64, seq: u64 },
    Stop,
}

/// Reports to the UI thread.
#[derive(Clone, Copy, Debug)]
pub enum Report {
    Pos { session: u64, seq: u64, frame: f64, beat: f64, bpf: f64 },
    Ended { session: u64 },
    NotLoaded,
}

#[derive(Clone, Copy)]
struct Anchor {
    frame: f64,
    beat: f64,
    bpf: f64,
}

pub struct LehraDsp {
    sh: Shared,
    master: Vec<f32>,
    tan_gain: Vec<f32>,
    swap_in: Vec<f32>,
    swap_out: Vec<f32>,
    raags: Vec<RaagSlot>,
    current: Option<Arc<Raag>>,
    voices: Vec<Voice>,
    tanpura: Option<TanpuraVoice>,
    tanpura_old: Option<TanpuraVoice>,
    swap_t: f64,
    pitch: f64,
    tanpura_ratio: f64,
    looping: bool,
    playing: bool,
    started: bool,
    start_frame: i64,
    stop_fade: i64,
    start_fade: usize,
    start_fade_len: usize,
    tanpura_level: f64,
    phase: f64,
    beat_base: f64,
    gen_frame: i64,
    anchor: Option<Anchor>,
    blocks: u64,
    pending_report: bool,
    session: u64,
    seq: u64,
    /// Things to free off the audio thread.
    pub garbage: Vec<Arc<Raag>>,
    pub garbage_drones: Vec<Drone>,
}

impl LehraDsp {
    pub fn new(sample_rate: f64) -> Self {
        let n = grain_size_for(sample_rate);
        let win = (0..n)
            .map(|j| (0.5 - 0.5 * (2.0 * std::f64::consts::PI * j as f64 / n as f64).cos()) as f32)
            .collect();
        LehraDsp {
            sh: Shared {
                sr: sample_rate,
                n,
                hs: n / 2,
                seek: seek_for(sample_rate),
                search_guard: 2.0 * n as f64,
                win,
                reader: SincReader::new(),
                bpm: 90.0,
            },
            master: vec![0.0; MAX_BLOCK],
            tan_gain: vec![0.0; MAX_BLOCK],
            swap_in: vec![0.0; MAX_BLOCK],
            swap_out: vec![0.0; MAX_BLOCK],
            raags: Vec::new(),
            current: None,
            voices: Vec::new(),
            tanpura: None,
            tanpura_old: None,
            swap_t: 1.0,
            pitch: 1.0,
            tanpura_ratio: 1.0,
            looping: true,
            playing: false,
            started: false,
            start_frame: -1,
            stop_fade: -1,
            start_fade: 0,
            start_fade_len: 1,
            tanpura_level: 0.0,
            phase: 0.0,
            beat_base: 0.0,
            gen_frame: 0,
            anchor: None,
            blocks: 0,
            pending_report: false,
            session: 0,
            seq: 0,
            garbage: Vec::new(),
            garbage_drones: Vec::new(),
        }
    }

    pub fn is_playing(&self) -> bool {
        self.playing
    }

    fn find(&self, id: u64) -> Option<Arc<Raag>> {
        self.raags.iter().find(|s| s.raag.id == id).map(|s| s.raag.clone())
    }

    pub fn handle(&mut self, cmd: Cmd, reports: &mut impl FnMut(Report)) {
        match cmd {
            Cmd::Raag(r) => {
                if let Some(old) = self.raags.iter().position(|s| s.raag.id == r.id) {
                    let slot = self.raags.remove(old);
                    self.garbage.push(slot.raag);
                }
                self.raags.push(RaagSlot { raag: r, dropped: false });
            }
            Cmd::Drop(id) => {
                if let Some(s) = self.raags.iter_mut().find(|s| s.raag.id == id) {
                    s.dropped = true;
                }
                self.collect_raags();
            }
            Cmd::Tanpura(drone) => {
                let next = TanpuraVoice { drone, pos: 0.0, reader: SincReader::new() };
                if self.tanpura.is_some() && self.playing && self.started {
                    if let Some(old) = self.tanpura_old.take() {
                        self.garbage_drones.push(old.drone);
                    }
                    self.tanpura_old = self.tanpura.take();
                    self.swap_t = 0.0;
                } else if let Some(old) = self.tanpura.take() {
                    self.garbage_drones.push(old.drone);
                }
                self.tanpura = Some(next);
            }
            Cmd::Params { bpm, pitch, tanpura_ratio, looping, seq } => {
                let bpm_changed = bpm.is_some_and(|b| b != self.sh.bpm);
                self.apply_params(bpm, pitch, tanpura_ratio, looping);
                if let Some(s) = seq {
                    self.seq = s;
                }
                if bpm_changed {
                    self.reanchor();
                }
                self.pending_report = true;
            }
            Cmd::Play { id, session, seq, start_frame, bpm, pitch, tanpura_ratio, looping, start_phase } => {
                let Some(raag) = self.find(id) else {
                    reports(Report::NotLoaded);
                    return;
                };
                self.apply_params(Some(bpm), Some(pitch), Some(tanpura_ratio), Some(looping));
                self.session = session;
                self.seq = seq;
                self.current = Some(raag);
                self.voices.clear();
                self.playing = true;
                self.started = false;
                self.stop_fade = -1;
                self.start_frame = start_frame;
                self.phase = wrap_phase(start_phase);
                self.beat_base = 0.0;
                self.anchor = None;
                self.tanpura_level = 0.0;
                if let Some(t) = &mut self.tanpura {
                    t.pos = 0.0;
                }
                if let Some(old) = self.tanpura_old.take() {
                    self.garbage_drones.push(old.drone);
                }
                self.collect_raags();
            }
            Cmd::Switch { id, reset_phase, seq } => {
                self.seq = seq;
                self.switch_raag(id, reset_phase);
            }
            Cmd::Seek { phase, seq } => {
                self.seq = seq;
                self.seek_to(phase);
            }
            Cmd::Stop => {
                if self.playing && !self.started {
                    self.playing = false;
                } else if self.playing && self.stop_fade < 0 {
                    self.stop_fade = (STOP_FADE_SEC * self.sh.sr).round() as i64;
                }
            }
        }
    }

    fn apply_params(&mut self, bpm: Option<f64>, pitch: Option<f64>, tr: Option<f64>, looping: Option<bool>) {
        if let Some(b) = bpm {
            self.sh.bpm = b;
        }
        if let Some(p) = pitch {
            self.pitch = p;
        }
        if let Some(t) = tr {
            self.tanpura_ratio = t;
        }
        if let Some(l) = looping {
            self.looping = l;
        }
    }

    fn collect_raags(&mut self) {
        let mut i = 0;
        while i < self.raags.len() {
            let s = &self.raags[i];
            let in_use = self.current.as_ref().is_some_and(|c| Arc::ptr_eq(c, &s.raag))
                || self.voices.iter().any(|v| Arc::ptr_eq(&v.raag, &s.raag));
            if s.dropped && !in_use {
                let slot = self.raags.remove(i);
                self.garbage.push(slot.raag);
            } else {
                i += 1;
            }
        }
    }

    fn ratio_for(&self, raag: &Raag) -> f64 {
        clamp_ratio(self.pitch / raag.tuning)
    }

    fn best_segment(&self, raag: &Raag) -> (usize, f64) {
        let r = self.ratio_for(raag);
        let mut best = (0, f64::INFINITY);
        for (i, s) in raag.segs.iter().enumerate() {
            let score = (r * s.bpm / self.sh.bpm).ln().abs();
            if score < best.1 {
                best = (i, score);
            }
        }
        best
    }

    fn primary(&self) -> Option<usize> {
        (0..self.voices.len()).rev().find(|&i| self.voices[i].dir >= 0)
    }

    fn spawn_voice(&mut self, raag: Arc<Raag>, seg_index: usize, phase: f64, fade_in: bool) {
        let r = self.ratio_for(&raag);
        let mut v = Voice::new(&self.sh, raag, seg_index, phase);
        let back = phase - self.sh.hs as f64 * v.d_phase(&self.sh);
        v.phase = back - back.floor();
        v.generate(&mut self.sh, r, true);
        v.phase = phase;
        v.has_prev = true;
        let reference = self.voices.first().map_or(0, |v0| v0.queue.len());
        v.queue.extend(std::iter::repeat_n(0.0, reference));
        if fade_in {
            v.t = 0.0;
            v.dir = 1;
            v.delay = reference;
            for o in &mut self.voices {
                if o.t > 0.0 {
                    o.dir = -1;
                }
            }
        }
        self.voices.push(v);
    }

    fn switch_raag(&mut self, id: u64, reset_phase: bool) {
        let Some(raag) = self.find(id) else { return };
        if !self.playing || !self.started {
            self.current = Some(raag);
            return;
        }
        let cur_beats = self.current.as_ref().map_or(raag.beats, |c| c.beats) as f64;
        if reset_phase || raag.beats as f64 != cur_beats {
            let beats = raag.beats as f64;
            let cum = self.beat_base + self.phase * cur_beats;
            let lead = (XFADE_SEC * self.sh.bpm / 60.0).min(beats / 2.0);
            let sam = ((cum + lead) / beats).ceil() * beats;
            self.beat_base = sam - beats;
            self.phase = 1.0 - lead / beats;
        }
        self.current = Some(raag.clone());
        let (best, _) = self.best_segment(&raag);
        self.spawn_voice(raag, best, self.phase, true);
        self.reanchor();
        self.pending_report = true;
    }

    fn seek_to(&mut self, phase: f64) {
        let p = wrap_phase(phase);
        self.phase = p;
        if !self.playing || !self.started {
            return;
        }
        let Some(cur) = self.current.clone() else { return };
        let (best, _) = self.best_segment(&cur);
        self.spawn_voice(cur, best, p, true);
        self.reanchor();
        self.pending_report = true;
    }

    fn reanchor(&mut self) {
        if !self.started {
            return;
        }
        let Some(cur) = &self.current else { return };
        self.anchor = Some(Anchor {
            frame: self.gen_frame as f64,
            beat: self.beat_base + self.phase * cur.beats as f64,
            bpf: self.sh.bpm / 60.0 / self.sh.sr,
        });
    }

    fn step(&mut self) {
        let raag = self.current.clone().expect("current raag");
        if let Some(pi) = self.primary() {
            let prim = &self.voices[pi];
            if Arc::ptr_eq(&prim.raag, &raag) && !self.voices.iter().any(|v| v.dir != 0) {
                let cur = (self.ratio_for(&raag) * raag.segs[prim.seg_index].bpm / self.sh.bpm).ln().abs();
                let (best, score) = self.best_segment(&raag);
                if best != prim.seg_index && score < cur - SWITCH_HYSTERESIS {
                    self.spawn_voice(raag.clone(), best, self.phase, true);
                }
            }
        }

        let mut voices = std::mem::take(&mut self.voices);
        for v in &mut voices {
            let r = self.ratio_for(&v.raag);
            v.generate(&mut self.sh, r, false);
            v.advance_phase(&self.sh);
        }
        self.voices = voices;

        let beats = raag.beats as f64;
        let dp = self.sh.bpm / (beats * 60.0 * self.sh.sr);
        self.anchor = Some(Anchor { frame: self.gen_frame as f64, beat: self.beat_base + self.phase * beats, bpf: dp * beats });
        self.phase += self.sh.hs as f64 * dp;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
            self.beat_base += beats;
        }
        self.gen_frame += self.sh.hs as i64;
    }

    fn render_tanpura(&mut self, out_t: &mut [f32], from: usize, n: usize) {
        let tr = self.tanpura_ratio;
        let ratio = |d: &Drone| clamp_ratio(tr * d.scale);
        let Some(tan) = &mut self.tanpura else { return };
        match &mut self.tanpura_old {
            None => {
                let r = ratio(&tan.drone);
                tan.render(out_t, from, n, r, &self.tan_gain);
            }
            Some(old) => {
                let step = 1.0 / (TANPURA_SWAP_SEC * self.sh.sr);
                for i in from..n {
                    let a = self.swap_t.min(1.0) * std::f64::consts::FRAC_PI_2;
                    self.swap_in[i] = self.tan_gain[i] * a.sin() as f32;
                    self.swap_out[i] = self.tan_gain[i] * a.cos() as f32;
                    self.swap_t += step;
                }
                let ro = ratio(&old.drone);
                old.render(out_t, from, n, ro, &self.swap_out);
                let rn = ratio(&tan.drone);
                tan.render(out_t, from, n, rn, &self.swap_in);
                if self.swap_t >= 1.0 {
                    if let Some(o) = self.tanpura_old.take() {
                        self.garbage_drones.push(o.drone);
                    }
                }
            }
        }
    }

    /// Render one block (n ≤ MAX_BLOCK) of lehra and tanpura, starting at
    /// stream frame `block_frame`.
    pub fn render(&mut self, out_l: &mut [f32], out_t: &mut [f32], block_frame: i64, reports: &mut impl FnMut(Report)) {
        let n = out_l.len();
        out_l.fill(0.0);
        out_t.fill(0.0);
        if !self.playing || self.current.is_none() {
            return;
        }

        let mut offset = 0usize;
        if !self.started {
            if block_frame + n as i64 <= self.start_frame {
                return;
            }
            offset = (self.start_frame - block_frame).max(0) as usize;
            self.started = true;
            self.start_frame = block_frame + offset as i64;
            self.gen_frame = self.start_frame;
            self.voices.clear();
            let cur = self.current.clone().unwrap();
            let (best, _) = self.best_segment(&cur);
            self.spawn_voice(cur, best, self.phase, false);
            self.start_fade = ((START_FADE_SEC * self.sh.sr).round() as usize).max(1);
            self.start_fade_len = self.start_fade;
            self.pending_report = true;
        }

        let need = n - offset;
        while !self.voices.is_empty() && self.voices[0].queue.len() < need {
            self.step();
        }

        let x_step = 1.0 / (XFADE_SEC * self.sh.sr);
        let t_step = 1.0 / (TANPURA_FADE_SEC * self.sh.sr);
        let stop_len = (STOP_FADE_SEC * self.sh.sr).round() as i64;
        let mut ended = false;

        let mut loop_fade_at: Option<usize> = None;
        if !self.looping && self.stop_fade < 0 {
            if let (Some(a), Some(cur)) = (self.anchor, &self.current) {
                let beats = cur.beats as f64;
                let beat_now = a.beat + ((block_frame + offset as i64) as f64 - a.frame) * a.bpf;
                let cycle_end = ((beat_now / beats + 1e-9).floor() + 1.0) * beats;
                let frames_left = (cycle_end - beat_now) / a.bpf;
                if frames_left - (stop_len as f64) < need as f64 {
                    loop_fade_at = Some(offset + (frames_left - stop_len as f64).floor().max(0.0) as usize);
                }
            }
        }

        for i in 0..n {
            if i < offset {
                self.master[i] = 0.0;
                self.tan_gain[i] = 0.0;
                continue;
            }
            if loop_fade_at == Some(i) {
                self.stop_fade = stop_len;
            }
            let mut g = 1.0f64;
            if self.start_fade > 0 {
                g *= 1.0 - self.start_fade as f64 / self.start_fade_len as f64;
                self.start_fade -= 1;
            }
            if self.stop_fade >= 0 {
                g *= self.stop_fade as f64 / stop_len as f64;
                if self.stop_fade == 0 {
                    ended = true;
                } else {
                    self.stop_fade -= 1;
                }
            }
            if ended {
                g = 0.0;
            }
            self.master[i] = g as f32;
            if self.tanpura_level < 1.0 {
                self.tanpura_level = (self.tanpura_level + t_step).min(1.0);
            }
            self.tan_gain[i] = (g * (self.tanpura_level * std::f64::consts::FRAC_PI_2).sin()) as f32;

            let mut s = 0.0f32;
            for v in &mut self.voices {
                let x = v.queue.pop_front().unwrap_or(0.0);
                s += x * v.gain();
                v.advance_fade(x_step);
            }
            out_l[i] = s * g as f32;
        }

        if self.tanpura.is_some() {
            self.render_tanpura(out_t, offset, n);
        }

        if self.voices.iter().any(|v| v.finished()) {
            self.voices.retain(|v| !v.finished());
            self.collect_raags();
        }

        self.blocks += 1;
        if self.blocks % REPORT_EVERY_BLOCKS == 0 || self.pending_report {
            self.pending_report = false;
            if let Some(a) = self.anchor {
                reports(Report::Pos { session: self.session, seq: self.seq, frame: a.frame, beat: a.beat, bpf: a.bpf });
            }
        }

        if ended {
            self.playing = false;
            self.started = false;
            self.voices.clear();
            self.collect_raags();
            reports(Report::Ended { session: self.session });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::segments::build_segments;
    use super::*;

    fn tone_raag(sr: f64) -> Arc<Raag> {
        // A 4-beat "raag" recorded at 60 and 120 BPM: a 220 Hz tone.
        let total = (4.0 * 60.0 / 60.0 * sr + 4.0 * 60.0 / 120.0 * sr) as usize + 4000;
        let pcm: Vec<f32> = (0..total).map(|i| (i as f64 * 220.0 * 2.0 * std::f64::consts::PI / sr).sin() as f32 * 0.5).collect();
        let pad = segment_pad_for(sr);
        let segs = build_segments(&pcm, sr, 4, &[60.0, 120.0], 0.0, pad, DEC);
        Arc::new(Raag { id: 1, beats: 4, tuning: 1.0, segs })
    }

    #[test]
    fn plays_loudly_and_reports_clock() {
        let sr = 48000.0;
        let mut dsp = LehraDsp::new(sr);
        let mut reps = Vec::new();
        dsp.handle(Cmd::Raag(tone_raag(sr)), &mut |r| reps.push(r));
        dsp.handle(
            Cmd::Play { id: 1, session: 1, seq: 1, start_frame: 0, bpm: 90.0, pitch: 1.0, tanpura_ratio: 1.0, looping: true, start_phase: 0.0 },
            &mut |r| reps.push(r),
        );
        let (mut l, mut t) = (vec![0.0; 256], vec![0.0; 256]);
        let mut energy = 0.0f64;
        for b in 0..400 {
            dsp.render(&mut l, &mut t, b * 256, &mut |r| reps.push(r));
            energy += l.iter().map(|x| (*x as f64).powi(2)).sum::<f64>();
        }
        let rms = (energy / (400.0 * 256.0)).sqrt();
        assert!(rms > 0.3, "rms {rms}");
        let last = reps.iter().rev().find_map(|r| match r {
            Report::Pos { frame, beat, bpf, .. } => Some((*frame, *beat, *bpf)),
            _ => None,
        });
        let (frame, beat, bpf) = last.unwrap();
        assert!((bpf - 90.0 / 60.0 / sr).abs() < 1e-12);
        // beat at frame ≈ frame / sr · 1.5
        assert!((beat - frame / sr * 1.5).abs() < 1e-6, "{beat} vs {}", frame / sr * 1.5);
    }

    #[test]
    fn loop_off_ends_on_sam() {
        let sr = 48000.0;
        let mut dsp = LehraDsp::new(sr);
        let mut ended_at = None;
        dsp.handle(Cmd::Raag(tone_raag(sr)), &mut |_| {});
        dsp.handle(
            Cmd::Play { id: 1, session: 1, seq: 1, start_frame: 0, bpm: 120.0, pitch: 1.0, tanpura_ratio: 1.0, looping: false, start_phase: 0.0 },
            &mut |_| {},
        );
        let (mut l, mut t) = (vec![0.0; 128], vec![0.0; 128]);
        for b in 0..2000i64 {
            let mut e = false;
            dsp.render(&mut l, &mut t, b * 128, &mut |r| {
                if matches!(r, Report::Ended { .. }) {
                    e = true
                }
            });
            if e {
                ended_at = Some(b * 128);
                break;
            }
        }
        // One 4-beat cycle at 120 BPM = 2 s = 96000 frames.
        let f = ended_at.unwrap();
        assert!((f - 96000).abs() <= 256, "ended at {f}");
    }
}
