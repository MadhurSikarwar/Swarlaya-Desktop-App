//! Scheduled sound voices: what the web app built from Web Audio oscillator,
//! buffer-source, biquad and gain nodes for clicks, tabla strokes, sung
//! swars, talam kriyas and drones.

use std::f64::consts::TAU;
use std::sync::Arc;

use super::fx::{Biquad, FilterType, Param, Smoothed};

/// Where a voice is mixed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(usize)]
pub enum Bus {
    Metronome = 0,
    Notation = 1,
    Game = 2,
    Shruti = 3,
    Talam = 4,
    Direct = 5,
}
pub const BUSES: usize = 6;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wave {
    Sine,
    Triangle,
    Sawtooth,
}

#[inline]
fn poly_blep(t: f64, dt: f64) -> f64 {
    if t < dt {
        let x = t / dt;
        x + x - x * x - 1.0
    } else if t > 1.0 - dt {
        let x = (t - 1.0) / dt;
        x * x + x + x + 1.0
    } else {
        0.0
    }
}

/// A band-limited oscillator (PolyBLEP), phase in cycles.
#[derive(Clone, Debug)]
pub struct Osc {
    pub wave: Wave,
    phase: f64,
    tri: f64,
}

impl Osc {
    pub fn new(wave: Wave) -> Self {
        Osc { wave, phase: 0.0, tri: 0.0 }
    }
    #[inline]
    pub fn next(&mut self, freq: f64, sr: f64) -> f32 {
        let dt = (freq / sr).clamp(0.0, 0.5);
        let t = self.phase;
        let v = match self.wave {
            Wave::Sine => (t * TAU).sin(),
            Wave::Sawtooth => (2.0 * t - 1.0) - poly_blep(t, dt),
            Wave::Triangle => {
                // Integrated band-limited square.
                let mut sq = if t < 0.5 { 1.0 } else { -1.0 };
                sq += poly_blep(t, dt);
                sq -= poly_blep((t + 0.5) % 1.0, dt);
                self.tri = dt * 4.0 * sq + (1.0 - dt * 0.05) * self.tri;
                self.tri
            }
        };
        self.phase += dt;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        v as f32
    }
}

pub enum Source {
    /// Oscillator with frequency automation and optional vibrato (Hz depth).
    Osc { osc: Osc, freq: Param, vibrato: Option<(f64, Param)>, lfo: f64 },
    /// A buffer played once from `pos` (noise bursts, sampled clicks).
    Buffer { buf: Arc<Vec<f32>>, pos: usize },
}

/// A one-shot voice: source → parallel filters (each with a level) → envelope.
pub struct OneShot {
    pub bus: Bus,
    pub start: f64,
    pub stop: f64,
    pub src: Source,
    pub filters: Vec<(Biquad, f32)>,
    pub env: Param,
}

impl OneShot {
    pub fn osc(bus: Bus, wave: Wave, freq: Param, start: f64, stop: f64, env: Param) -> Self {
        OneShot { bus, start, stop, src: Source::Osc { osc: Osc::new(wave), freq, vibrato: None, lfo: 0.0 }, filters: Vec::new(), env }
    }
    pub fn buffer(bus: Bus, buf: Arc<Vec<f32>>, offset: usize, start: f64, stop: f64, env: Param) -> Self {
        OneShot { bus, start, stop, src: Source::Buffer { buf, pos: offset }, filters: Vec::new(), env }
    }
    pub fn with_filter(mut self, f: Biquad, level: f32) -> Self {
        self.filters.push((f, level));
        self
    }
    pub fn with_vibrato(mut self, rate: f64, depth: Param) -> Self {
        if let Source::Osc { vibrato, .. } = &mut self.src {
            *vibrato = Some((rate, depth));
        }
        self
    }

    /// Add this voice into `out` (frames from stream time `t0`). Returns false when done.
    pub fn render(&mut self, out: &mut [f32], t0: f64, sr: f64) -> bool {
        let n = out.len();
        let dt = 1.0 / sr;
        let first = if self.start > t0 { ((self.start - t0) * sr).ceil() as usize } else { 0 };
        if first >= n {
            return true;
        }
        for (i, o) in out.iter_mut().enumerate().skip(first) {
            let t = t0 + i as f64 * dt;
            if t >= self.stop {
                return false;
            }
            let x = match &mut self.src {
                Source::Osc { osc, freq, vibrato, lfo } => {
                    let mut f = freq.at(t) as f64;
                    if let Some((rate, depth)) = vibrato {
                        f += depth.at(t) as f64 * (*lfo * TAU).sin();
                        *lfo = (*lfo + *rate / sr) % 1.0;
                    }
                    osc.next(f, sr)
                }
                Source::Buffer { buf, pos } => {
                    let v = buf.get(*pos).copied().unwrap_or(0.0);
                    *pos += 1;
                    v
                }
            };
            let y = if self.filters.is_empty() {
                x
            } else {
                self.filters.iter_mut().map(|(f, l)| f.process(x) * *l).sum()
            };
            *o += y * self.env.at(t);
        }
        true
    }
}

/// A sustained drone (shruti box reeds, the swar game's drone, or a looped
/// tanpura buffer) that fades in, follows Sa and fades out on request.
pub struct Drone {
    pub id: u32,
    pub bus: Bus,
    /// (ratio to Sa, detune factor, level, oscillator)
    pub reeds: Vec<(f64, f64, f32, Osc)>,
    pub lowpass: Option<Biquad>,
    /// Bellows: (rate Hz, depth, base gain)
    pub breath: Option<(f64, f32, f32)>,
    breath_phase: f64,
    /// Looped buffer: (samples, loop Sa in Hz, level)
    pub looped: Option<(Arc<Vec<f32>>, f64, f32)>,
    loop_pos: f64,
    pub sa: Smoothed,
    pub env: Param,
    pub end: Option<f64>,
}

impl Drone {
    pub fn new(id: u32, bus: Bus, sa: f64, sr: f64, start: f64, fade_in: f64) -> Self {
        Drone {
            id,
            bus,
            reeds: Vec::new(),
            lowpass: None,
            breath: None,
            breath_phase: 0.0,
            looped: None,
            loop_pos: 0.0,
            // setTargetAtTime(…, 0.05) glides between Sa values
            sa: Smoothed::new(sa as f32, 0.05, sr),
            env: Param::constant(0.0).set_at(start, 0.0).linear_to(start + fade_in, 1.0),
            end: None,
        }
    }

    pub fn reed(mut self, ratio: f64, cents: f64, level: f32) -> Self {
        self.reeds.push((ratio, 2f64.powf(cents / 1200.0), level, Osc::new(Wave::Sawtooth)));
        self
    }

    pub fn with_lowpass(mut self, sr: f64, freq: f64, q: f64) -> Self {
        self.lowpass = Some(Biquad::new(FilterType::Lowpass, sr, freq, q, 0.0));
        self
    }

    pub fn fade_out(&mut self, now: f64, dur: f64) {
        let v = self.env.at(now);
        self.env = Param::constant(v).set_at(now, v).linear_to(now + dur, 0.0);
        self.end = Some(now + dur + 0.05);
    }

    pub fn render(&mut self, out: &mut [f32], t0: f64, sr: f64) -> bool {
        let dt = 1.0 / sr;
        for (i, o) in out.iter_mut().enumerate() {
            let t = t0 + i as f64 * dt;
            if let Some(end) = self.end {
                if t >= end {
                    return false;
                }
            }
            let sa = self.sa.next() as f64;
            let mut x = 0.0f32;
            for (ratio, det, level, osc) in &mut self.reeds {
                x += osc.next(sa * *ratio * *det, sr) * *level;
            }
            if let Some(lp) = &mut self.lowpass {
                x = lp.process(x);
            }
            if let Some((rate, depth, base)) = self.breath {
                x *= base + depth * (self.breath_phase * TAU).sin() as f32;
                self.breath_phase = (self.breath_phase + rate / sr) % 1.0;
            }
            if let Some((buf, loop_sa, level)) = &self.looped {
                let len = buf.len();
                if len > 1 {
                    let i0 = self.loop_pos.floor() as usize % len;
                    let f = (self.loop_pos - self.loop_pos.floor()) as f32;
                    let a = buf[i0];
                    let b = buf[(i0 + 1) % len];
                    x += (a + (b - a) * f) * *level;
                    self.loop_pos += sa / *loop_sa;
                    if self.loop_pos >= len as f64 {
                        self.loop_pos -= len as f64;
                    }
                }
            }
            *o += x * self.env.at(t);
        }
        true
    }

    pub fn set_looped(&mut self, buf: Arc<Vec<f32>>, loop_sa: f64, level: f32) {
        self.looped = Some((buf, loop_sa, level));
    }

    pub fn set_breath(&mut self, rate: f64, depth: f32, base: f32) {
        self.breath = Some((rate, depth, base));
    }
}

/// The deterministic noise buffer of synth.js / talam.js (an LCG).
pub fn lcg_noise(seed: u32, len: usize) -> Vec<f32> {
    let mut s = seed;
    (0..len)
        .map(|_| {
            s = s.wrapping_mul(1103515245).wrapping_add(12345);
            (s as f64 / 2147483648.0 - 1.0) as f32
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oneshot_respects_start_and_stop() {
        let env = Param::constant(1.0);
        let mut v = OneShot::osc(Bus::Direct, Wave::Sine, Param::constant(440.0), 0.01, 0.02, env);
        let mut out = vec![0.0; 1000];
        let alive = v.render(&mut out, 0.0, 48000.0);
        assert!(!alive);
        assert!(out[..480].iter().all(|&x| x == 0.0));
        assert!(out[480..960].iter().any(|&x| x.abs() > 0.1));
        assert!(out[961..].iter().all(|&x| x == 0.0));
    }

    #[test]
    fn saw_is_bounded() {
        let mut o = Osc::new(Wave::Sawtooth);
        for _ in 0..48000 {
            assert!(o.next(1000.0, 48000.0).abs() <= 1.3);
        }
    }
}
