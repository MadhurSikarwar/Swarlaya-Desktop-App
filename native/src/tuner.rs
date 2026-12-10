//! Swar tuner and offline pitch analysis: ports of tuner/pitch.worklet.js
//! (YIN), tuner/swar.js (nearest swar, needle smoothing) and
//! tuner/analysis.js (pitch track, intonation report).

use crate::dsp::fx::{Biquad, FilterType};

pub struct Yin {
    pub hz: f64,
    pub clarity: f64,
}

/// YIN pitch of `buf` at `sr`, searching min_hz…max_hz.
pub fn yin(buf: &[f32], sr: f64, min_hz: f64, max_hz: f64, threshold: f64, scratch: &mut Vec<f64>) -> Option<Yin> {
    let tau_min = ((sr / max_hz).floor() as usize).max(2);
    let tau_max = ((sr / min_hz).ceil() as usize).min(buf.len() / 2 - 1);
    if tau_max <= tau_min + 2 || buf.len() < tau_max + 17 {
        return None;
    }
    let w = buf.len() - tau_max - 1;
    let n = tau_max + 2;
    scratch.clear();
    scratch.resize(2 * n, 0.0);
    let (raw, d) = scratch.split_at_mut(n);
    d[0] = 1.0;
    let mut running = 0.0f64;
    for tau in 1..=tau_max + 1 {
        let mut s = 0.0f32;
        let (a, b) = (&buf[..w], &buf[tau..tau + w]);
        for (x, y) in a.iter().zip(b) {
            let v = x - y;
            s += v * v;
        }
        let s = s as f64;
        raw[tau] = s;
        running += s;
        d[tau] = if running > 0.0 { s * tau as f64 / running } else { 1.0 };
    }
    let mut tau: Option<usize> = None;
    let mut t = tau_min;
    while t <= tau_max {
        if d[t] < threshold {
            while t < tau_max && d[t + 1] < d[t] {
                t += 1;
            }
            tau = Some(t);
            break;
        }
        t += 1;
    }
    let tau = match tau {
        Some(t) => t,
        None => {
            let mut best = tau_min;
            for t in tau_min + 1..=tau_max {
                if d[t] < d[best] {
                    best = t;
                }
            }
            if d[best] > 0.35 {
                return None;
            }
            best
        }
    };
    let (a, b, c) = (raw[tau - 1], raw[tau], raw[tau + 1]);
    let den = a - 2.0 * b + c;
    let shift = if den > 0.0 { (0.5 * (a - c) / den).clamp(-0.5, 0.5) } else { 0.0 };
    Some(Yin { hz: sr / (tau as f64 + shift), clarity: (1.0 - d[tau]).clamp(0.0, 1.0) })
}

const JUST: [f64; 12] = [1.0, 16.0 / 15.0, 9.0 / 8.0, 6.0 / 5.0, 5.0 / 4.0, 4.0 / 3.0, 45.0 / 32.0, 3.0 / 2.0, 8.0 / 5.0, 5.0 / 3.0, 16.0 / 9.0, 15.0 / 8.0];

pub const HINDUSTANI_NAMES: [(&str, &str); 12] = [
    ("Sa", ""), ("Re", "komal"), ("Re", ""), ("Ga", "komal"), ("Ga", ""), ("Ma", ""),
    ("Ma", "tivra"), ("Pa", ""), ("Dha", "komal"), ("Dha", ""), ("Ni", "komal"), ("Ni", ""),
];
pub const CARNATIC_NAMES: [(&str, &str); 12] = [
    ("S", ""), ("R1", ""), ("R2", ""), ("G2", ""), ("G3", ""), ("M1", ""),
    ("M2", ""), ("P", ""), ("D1", ""), ("D2", ""), ("N2", ""), ("N3", ""),
];

#[derive(Clone, Copy, Debug)]
pub struct Swar {
    pub index: usize,
    pub name: &'static str,
    pub qualifier: &'static str,
    pub octave: i32,
    pub cents: f64,
}

pub fn nearest_swar(hz: f64, sa: f64, just: bool, carnatic: bool) -> Swar {
    let c = 1200.0 * (hz / sa).log2();
    let mut octave = (c / 1200.0).floor() as i32;
    let within = c - octave as f64 * 1200.0;
    let mut index = 0usize;
    let mut best = f64::INFINITY;
    for i in 0..=12 {
        let r = if i == 12 {
            1200.0
        } else if just {
            1200.0 * JUST[i].log2()
        } else {
            100.0 * i as f64
        };
        if (within - r).abs() < best.abs() {
            best = within - r;
            index = i;
        }
    }
    if index == 12 {
        index = 0;
        octave += 1;
    }
    let (name, qualifier) = if carnatic { CARNATIC_NAMES[index] } else { HINDUSTANI_NAMES[index] };
    Swar { index, name, qualifier, octave, cents: best }
}

/// A steady needle: median of recent estimates, eased, held through gaps.
pub struct NeedleSmoother {
    size: usize,
    tau: f64,
    hold: f64,
    recent: Vec<f64>,
    value: Option<f64>,
    target: Option<f64>,
    pending: Option<f64>,
    last_voiced: f64,
}

impl Default for NeedleSmoother {
    fn default() -> Self {
        NeedleSmoother { size: 5, tau: 0.12, hold: 0.4, recent: Vec::new(), value: None, target: None, pending: None, last_voiced: f64::NEG_INFINITY }
    }
}

impl NeedleSmoother {
    pub fn push(&mut self, cents: Option<f64>, t: f64) {
        let Some(cents) = cents else { return };
        if let Some(target) = self.target {
            if (cents - target).abs() > 60.0 {
                match self.pending {
                    Some(p) if (cents - p).abs() <= 60.0 => self.recent = vec![p],
                    _ => {
                        self.pending = Some(cents);
                        return;
                    }
                }
            }
        }
        self.pending = None;
        self.recent.push(cents);
        if self.recent.len() > self.size {
            self.recent.remove(0);
        }
        let mut sorted = self.recent.clone();
        sorted.sort_by(|a, b| a.total_cmp(b));
        self.target = Some(sorted[sorted.len() / 2]);
        self.last_voiced = t;
        if self.value.is_none() {
            self.value = self.target;
        }
    }

    pub fn step(&mut self, t: f64, dt: f64) -> Option<f64> {
        match (self.target, self.value) {
            (Some(target), Some(v)) if t - self.last_voiced <= self.hold => {
                let nv = v + (target - v) * (1.0 - (-dt / self.tau).exp());
                self.value = Some(nv);
                Some(nv)
            }
            _ => {
                self.value = None;
                self.target = None;
                self.pending = None;
                self.recent.clear();
                None
            }
        }
    }
}

/// The live detector (pitch.worklet.js): low-pass, decimate 2×, YIN every ~21 ms.
pub struct LiveDetector {
    sr: f64,
    lowpass: Biquad,
    ring: Vec<f32>,
    frame: Vec<f32>,
    write: usize,
    filled: usize,
    phase: usize,
    hop: usize,
    since_hop: usize,
    scratch: Vec<f64>,
}

pub struct Detection {
    pub hz: f64,
    pub clarity: f64,
}

impl LiveDetector {
    pub fn new(input_sr: f64) -> Self {
        let sr = input_sr / 2.0;
        let tau_max = (sr / 60.0).ceil() as usize;
        let size = (0.043 * sr).round() as usize + tau_max + 1;
        LiveDetector {
            sr,
            lowpass: Biquad::new(FilterType::Lowpass, input_sr, input_sr * 0.2, 1.0, 0.0),
            ring: vec![0.0; size],
            frame: vec![0.0; size],
            write: 0,
            filled: 0,
            phase: 0,
            hop: (0.021 * sr).round() as usize,
            since_hop: 0,
            scratch: Vec::new(),
        }
    }

    pub fn feed(&mut self, x: &[f32], mut out: impl FnMut(Detection)) {
        let size = self.ring.len();
        for &v in x {
            let y = self.lowpass.process(v);
            self.phase ^= 1;
            if self.phase == 0 {
                continue;
            }
            self.ring[self.write] = y;
            self.write = (self.write + 1) % size;
            if self.filled < size {
                self.filled += 1;
            }
            self.since_hop += 1;
            if self.since_hop >= self.hop && self.filled == size {
                self.since_hop = 0;
                let mut sum = 0.0f32;
                for i in 0..size {
                    let v = self.ring[(self.write + i) % size];
                    self.frame[i] = v;
                    sum += v * v;
                }
                let rms = (sum / size as f32).sqrt();
                let r = if rms < 0.004 { None } else { yin(&self.frame, self.sr, 60.0, 1100.0, 0.15, &mut self.scratch) };
                out(Detection { hz: r.as_ref().map_or(0.0, |r| r.hz), clarity: r.map_or(0.0, |r| r.clarity) });
            }
        }
    }
}

// ── Offline analysis (tuner/analysis.js) ─────────────────────────────

pub const ANALYSIS_SR: f64 = 11025.0;
const A_HOP_SEC: f64 = 0.02;
const A_WINDOW_SEC: f64 = 0.045;
const A_MIN_HZ: f64 = 70.0;
const A_MAX_HZ: f64 = 900.0;
const A_SILENCE_RMS: f32 = 0.01;
const A_MIN_CLARITY: f64 = 0.8;

#[derive(Clone, Copy)]
pub struct TrackPoint {
    pub t: f64,
    pub hz: f64,
    pub clarity: f64,
}

pub fn pitch_track(x: &[f32], sr: f64, mut progress: impl FnMut(f64)) -> Vec<TrackPoint> {
    let size = (A_WINDOW_SEC * sr).round() as usize + (sr / A_MIN_HZ).ceil() as usize + 1;
    let step = (A_HOP_SEC * sr).round() as usize;
    let mut out = Vec::new();
    let mut scratch = Vec::new();
    let mut s = 0usize;
    let total = x.len().saturating_sub(size) / step.max(1) + 1;
    while s + size <= x.len() {
        let f = &x[s..s + size];
        let rms = (f.iter().map(|v| v * v).sum::<f32>() / size as f32).sqrt();
        let r = if rms < A_SILENCE_RMS { None } else { yin(f, sr, A_MIN_HZ, A_MAX_HZ, 0.15, &mut scratch) };
        out.push(TrackPoint { t: (s as f64 + size as f64 / 2.0) / sr, hz: r.as_ref().map_or(0.0, |r| r.hz), clarity: r.map_or(0.0, |r| r.clarity) });
        if out.len() % 400 == 0 {
            progress(out.len() as f64 / total as f64);
        }
        s += step;
    }
    out
}

fn cents(hz: f64, r: f64) -> f64 {
    1200.0 * (hz / r).log2()
}

#[derive(Clone, Debug)]
pub struct ReportSwar {
    pub name: &'static str,
    pub qualifier: &'static str,
    pub sec: f64,
    pub mean_cents: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct ReportPoint {
    pub t: f64,
    pub cents: f64,
    pub held: bool,
    pub in_tune: bool,
}

#[derive(Clone, Debug)]
pub struct IntonationReport {
    pub voiced_sec: f64,
    pub held_sec: f64,
    pub in_tune: f64,
    pub mean_abs_cents: f64,
    pub swaras: Vec<ReportSwar>,
    pub points: Vec<ReportPoint>,
    pub seconds: f64,
}

pub fn intonation_report(track: &[TrackPoint], sa: f64, tolerance: f64, steady: f64, seconds: f64) -> IntonationReport {
    let hop = if track.len() > 1 { track[1].t - track[0].t } else { A_HOP_SEC };
    let ok = |p: Option<&TrackPoint>| p.is_some_and(|p| p.hz > 0.0 && p.clarity >= A_MIN_CLARITY);
    let held: Vec<bool> = (0..track.len())
        .map(|i| {
            let p = &track[i];
            ok(Some(p))
                && i > 0
                && ok(track.get(i - 1))
                && ok(track.get(i + 1))
                && cents(p.hz, track[i - 1].hz).abs() <= steady
                && cents(p.hz, track[i + 1].hz).abs() <= steady
        })
        .collect();
    let mut by: Vec<(usize, &'static str, &'static str, usize, f64)> = Vec::new();
    let mut points = Vec::new();
    let (mut voiced, mut held_n, mut in_tune, mut abs_sum) = (0usize, 0usize, 0usize, 0.0f64);
    for (i, p) in track.iter().enumerate() {
        if !(p.hz > 0.0 && p.clarity >= A_MIN_CLARITY) {
            continue;
        }
        voiced += 1;
        let mut point = ReportPoint { t: p.t, cents: cents(p.hz, sa), held: held[i], in_tune: false };
        if held[i] {
            let s = nearest_swar(p.hz, sa, true, false);
            held_n += 1;
            abs_sum += s.cents.abs();
            point.in_tune = s.cents.abs() <= tolerance;
            if point.in_tune {
                in_tune += 1;
            }
            match by.iter_mut().find(|e| e.0 == s.index) {
                Some(e) => {
                    e.3 += 1;
                    e.4 += s.cents;
                }
                None => by.push((s.index, s.name, s.qualifier, 1, s.cents)),
            }
        }
        points.push(point);
    }
    by.sort_by(|a, b| b.3.cmp(&a.3));
    IntonationReport {
        voiced_sec: voiced as f64 * hop,
        held_sec: held_n as f64 * hop,
        in_tune: if held_n > 0 { in_tune as f64 / held_n as f64 } else { 0.0 },
        mean_abs_cents: if held_n > 0 { abs_sum / held_n as f64 } else { 0.0 },
        swaras: by.into_iter().map(|e| ReportSwar { name: e.1, qualifier: e.2, sec: e.3 as f64 * hop, mean_cents: e.4 / e.3 as f64 }).collect(),
        points,
        seconds,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hz: f64, sr: f64, n: usize) -> Vec<f32> {
        (0..n).map(|i| ((i as f64 * hz * std::f64::consts::TAU / sr).sin() * 0.5) as f32).collect()
    }

    #[test]
    fn yin_finds_a_tone() {
        let sr = 22050.0;
        let x = tone(220.0, sr, 2048);
        let r = yin(&x, sr, 60.0, 1100.0, 0.15, &mut Vec::new()).unwrap();
        assert!((r.hz - 220.0).abs() < 0.5, "{}", r.hz);
        assert!(r.clarity > 0.9);
    }

    #[test]
    fn nearest_swar_names() {
        let s = nearest_swar(146.83 * 1.5, 146.83, true, false);
        assert_eq!(s.name, "Pa");
        assert_eq!(s.octave, 0);
        assert!(s.cents.abs() < 1e-6);
        let s = nearest_swar(146.83 * 2.0 * 0.999, 146.83, true, false);
        assert_eq!((s.name, s.octave), ("Sa", 1));
        let s = nearest_swar(146.83 / 2.0, 146.83, false, true);
        assert_eq!((s.name, s.octave), ("S", -1));
    }

    #[test]
    fn live_detector_tracks_tone() {
        let sr = 48000.0;
        let mut det = LiveDetector::new(sr);
        let x = tone(300.0, sr, 48000);
        let mut last = 0.0;
        det.feed(&x, |d| last = d.hz);
        assert!((last - 300.0).abs() < 1.0, "{last}");
    }

    #[test]
    fn report_on_steady_sa() {
        let sr = ANALYSIS_SR;
        let x = tone(146.83, sr, (sr * 3.0) as usize);
        let tr = pitch_track(&x, sr, |_| {});
        let r = intonation_report(&tr, 146.83, 20.0, 20.0, 3.0);
        assert!(r.held_sec > 2.0);
        assert!(r.in_tune > 0.99);
        assert_eq!(r.swaras[0].name, "Sa");
    }
}
