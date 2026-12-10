//! Web Audio building blocks the web app relied on, implemented natively:
//! biquad filters (the Web Audio spec's formulas), AudioParam-style
//! automation, a Chrome-like dynamics compressor and a partitioned FFT
//! convolution reverb.

use std::f64::consts::PI;
use std::sync::Arc;

use realfft::num_complex::Complex32;
use realfft::{ComplexToReal, RealFftPlanner, RealToComplex};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum FilterType {
    Lowpass,
    Highpass,
    Bandpass,
    Lowshelf,
    Highshelf,
}

/// A biquad with the coefficients of the Web Audio API's BiquadFilterNode.
#[derive(Clone, Debug)]
pub struct Biquad {
    pub kind: FilterType,
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    x1: f32,
    x2: f32,
    y1: f32,
    y2: f32,
    freq: f64,
    q: f64,
    gain_db: f64,
    sr: f64,
}

impl Biquad {
    pub fn new(kind: FilterType, sr: f64, freq: f64, q: f64, gain_db: f64) -> Self {
        let mut b = Biquad { kind, b0: 1.0, b1: 0.0, b2: 0.0, a1: 0.0, a2: 0.0, x1: 0.0, x2: 0.0, y1: 0.0, y2: 0.0, freq, q, gain_db, sr };
        b.update();
        b
    }

    pub fn set(&mut self, freq: f64, q: f64, gain_db: f64) {
        if freq != self.freq || q != self.q || gain_db != self.gain_db {
            self.freq = freq;
            self.q = q;
            self.gain_db = gain_db;
            self.update();
        }
    }

    pub fn set_gain(&mut self, gain_db: f64) {
        self.set(self.freq, self.q, gain_db);
    }

    fn update(&mut self) {
        let nyq = self.sr / 2.0;
        let f = (self.freq / nyq).clamp(0.0, 1.0);
        let w0 = PI * f;
        let (sin, cos) = (w0.sin(), w0.cos());
        let a = 10f64.powf(self.gain_db / 40.0);
        let (b0, b1, b2, a0, a1, a2);
        match self.kind {
            FilterType::Lowpass | FilterType::Highpass => {
                // Q is in dB for these two (Web Audio spec).
                let alpha = sin / (2.0 * 10f64.powf(self.q / 20.0));
                let lp = self.kind == FilterType::Lowpass;
                if lp {
                    b0 = (1.0 - cos) / 2.0;
                    b1 = 1.0 - cos;
                    b2 = (1.0 - cos) / 2.0;
                } else {
                    b0 = (1.0 + cos) / 2.0;
                    b1 = -(1.0 + cos);
                    b2 = (1.0 + cos) / 2.0;
                }
                a0 = 1.0 + alpha;
                a1 = -2.0 * cos;
                a2 = 1.0 - alpha;
            }
            FilterType::Bandpass => {
                let alpha = sin / (2.0 * self.q.max(1e-4));
                b0 = alpha;
                b1 = 0.0;
                b2 = -alpha;
                a0 = 1.0 + alpha;
                a1 = -2.0 * cos;
                a2 = 1.0 - alpha;
            }
            FilterType::Lowshelf | FilterType::Highshelf => {
                let alpha = sin / 2.0 * 2f64.sqrt(); // S = 1
                let k = 2.0 * a.sqrt() * alpha;
                if self.kind == FilterType::Lowshelf {
                    b0 = a * ((a + 1.0) - (a - 1.0) * cos + k);
                    b1 = 2.0 * a * ((a - 1.0) - (a + 1.0) * cos);
                    b2 = a * ((a + 1.0) - (a - 1.0) * cos - k);
                    a0 = (a + 1.0) + (a - 1.0) * cos + k;
                    a1 = -2.0 * ((a - 1.0) + (a + 1.0) * cos);
                    a2 = (a + 1.0) + (a - 1.0) * cos - k;
                } else {
                    b0 = a * ((a + 1.0) + (a - 1.0) * cos + k);
                    b1 = -2.0 * a * ((a - 1.0) + (a + 1.0) * cos);
                    b2 = a * ((a + 1.0) + (a - 1.0) * cos - k);
                    a0 = (a + 1.0) - (a - 1.0) * cos + k;
                    a1 = 2.0 * ((a - 1.0) - (a + 1.0) * cos);
                    a2 = (a + 1.0) - (a - 1.0) * cos - k;
                }
            }
        }
        self.b0 = (b0 / a0) as f32;
        self.b1 = (b1 / a0) as f32;
        self.b2 = (b2 / a0) as f32;
        self.a1 = (a1 / a0) as f32;
        self.a2 = (a2 / a0) as f32;
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.b1 * self.x1 + self.b2 * self.x2 - self.a1 * self.y1 - self.a2 * self.y2;
        self.x2 = self.x1;
        self.x1 = x;
        self.y2 = self.y1;
        // flush denormals
        self.y1 = if y.abs() < 1e-25 { 0.0 } else { y };
        self.y1
    }
}

/// AudioParam-like automation in seconds of stream time.
#[derive(Clone, Copy, Debug)]
pub enum Ramp {
    Set(f64, f32),
    Linear(f64, f32),
    Exp(f64, f32),
}

#[derive(Clone, Debug, Default)]
pub struct Param {
    events: Vec<Ramp>,
    value: f32,
}

impl Param {
    pub fn constant(v: f32) -> Self {
        Param { events: Vec::new(), value: v }
    }
    pub fn set_at(mut self, t: f64, v: f32) -> Self {
        self.events.push(Ramp::Set(t, v));
        self
    }
    pub fn linear_to(mut self, t: f64, v: f32) -> Self {
        self.events.push(Ramp::Linear(t, v));
        self
    }
    pub fn exp_to(mut self, t: f64, v: f32) -> Self {
        self.events.push(Ramp::Exp(t, v));
        self
    }

    /// Value at time `t` (seconds). Follows the Web Audio rules: a ramp runs
    /// from the previous event's time and value to its own.
    pub fn at(&self, t: f64) -> f32 {
        let mut prev_t = f64::NEG_INFINITY;
        let mut prev_v = self.value;
        for ev in &self.events {
            match *ev {
                Ramp::Set(et, v) => {
                    if t < et {
                        return prev_v;
                    }
                    prev_t = et;
                    prev_v = v;
                }
                Ramp::Linear(et, v) | Ramp::Exp(et, v) => {
                    if t < et {
                        if !prev_t.is_finite() || et <= prev_t {
                            return prev_v;
                        }
                        let f = ((t - prev_t) / (et - prev_t)) as f32;
                        return match ev {
                            Ramp::Exp(..) if prev_v > 0.0 && v > 0.0 => prev_v * (v / prev_v).powf(f),
                            Ramp::Exp(..) => prev_v,
                            _ => prev_v + (v - prev_v) * f,
                        };
                    }
                    prev_t = et;
                    prev_v = v;
                }
            }
        }
        prev_v
    }

    pub fn end_time(&self) -> f64 {
        self.events.iter().map(|e| match *e {
            Ramp::Set(t, _) | Ramp::Linear(t, _) | Ramp::Exp(t, _) => t,
        }).fold(0.0, f64::max)
    }
}

/// One-pole smoothing like `setTargetAtTime(v, now, tau)`.
#[derive(Clone, Copy, Debug)]
pub struct Smoothed {
    pub current: f32,
    pub target: f32,
    coef: f32,
}

impl Smoothed {
    pub fn new(v: f32, tau: f64, sr: f64) -> Self {
        Smoothed { current: v, target: v, coef: (1.0 - (-1.0 / (tau * sr)).exp()) as f32 }
    }
    #[inline]
    pub fn next(&mut self) -> f32 {
        self.current += (self.target - self.current) * self.coef;
        self.current
    }
    pub fn settled(&self) -> bool {
        (self.target - self.current).abs() < 1e-5
    }
}

/// A dynamics compressor modelled on Chromium's DynamicsCompressorNode:
/// soft knee, attack/release, ~6 ms look-ahead and automatic makeup gain.
pub struct Compressor {
    threshold: f64,
    knee: f64,
    ratio: f64,
    attack_coef: f32,
    release_coef: f32,
    makeup: f32,
    env_db: f32,
    delay: Vec<[f32; 2]>,
    pos: usize,
}

impl Compressor {
    pub fn new(sr: f64, threshold: f64, knee: f64, ratio: f64, attack: f64, release: f64) -> Self {
        let mut c = Compressor {
            threshold,
            knee,
            ratio,
            attack_coef: (1.0 - (-1.0 / (attack.max(1e-4) * sr)).exp()) as f32,
            release_coef: (1.0 - (-1.0 / (release.max(1e-3) * sr)).exp()) as f32,
            makeup: 1.0,
            env_db: 0.0,
            delay: vec![[0.0; 2]; (0.006 * sr).round().max(1.0) as usize],
            pos: 0,
        };
        // Chromium: makeup = (1 / gain at 0 dBFS) ^ 0.6
        let full = c.curve_db(0.0);
        c.makeup = 10f64.powf(-full / 20.0 * 0.6) as f32;
        c
    }

    /// Gain change in dB for an input level in dB (soft knee).
    fn curve_db(&self, x: f64) -> f64 {
        let (t, k, r) = (self.threshold, self.knee, self.ratio);
        let y = if x < t - k / 2.0 {
            x
        } else if x <= t + k / 2.0 && k > 0.0 {
            x + (1.0 / r - 1.0) * (x - t + k / 2.0).powi(2) / (2.0 * k)
        } else {
            t + (x - t) / r
        };
        y - x
    }

    #[inline]
    pub fn process(&mut self, l: f32, r: f32) -> (f32, f32) {
        let peak = l.abs().max(r.abs());
        let lvl = if peak > 1e-6 { 20.0 * peak.log10() } else { -120.0 };
        let target = self.curve_db(lvl as f64) as f32; // ≤ 0
        let coef = if target < self.env_db { self.attack_coef } else { self.release_coef };
        self.env_db += (target - self.env_db) * coef;
        let g = 10f32.powf(self.env_db / 20.0) * self.makeup;
        let out = self.delay[self.pos];
        self.delay[self.pos] = [l, r];
        self.pos = (self.pos + 1) % self.delay.len();
        (out[0] * g, out[1] * g)
    }
}

/// The reverb impulse of audio.js: 2.5 s of stereo noise × (1 − i/len)^3.
pub fn reverb_impulse(sr: f64) -> [Vec<f32>; 2] {
    let len = (sr * 2.5).round() as usize;
    let mut seed: u32 = 0x1234_5678;
    let mut rnd = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as f32 / u32::MAX as f32 * 2.0 - 1.0
    };
    let mut l = vec![0.0; len];
    let mut r = vec![0.0; len];
    for i in 0..len {
        let n = (1.0 - i as f32 / len as f32).powi(3);
        l[i] = rnd() * n;
        r[i] = rnd() * n;
    }
    [l, r]
}

/// Uniformly partitioned overlap-save convolution, mono in → stereo out.
/// Adds `BLOCK` samples of latency to the wet signal only.
pub struct Convolver {
    fft: Arc<dyn RealToComplex<f32>>,
    ifft: Arc<dyn ComplexToReal<f32>>,
    parts: [Vec<Vec<Complex32>>; 2],
    fdl: Vec<Vec<Complex32>>,
    fdl_pos: usize,
    input: Vec<f32>,
    in_fill: usize,
    prev: Vec<f32>,
    out: [Vec<f32>; 2],
    out_pos: usize,
    scratch_t: Vec<f32>,
    scratch_f: Vec<Complex32>,
    acc: Vec<Complex32>,
    /// Web Audio's ConvolverNode normalises the impulse ("normalize = true").
    scale: f32,
}

pub const CONV_BLOCK: usize = 512;

impl Convolver {
    pub fn new(ir: &[Vec<f32>; 2], sr: f64) -> Self {
        let b = CONV_BLOCK;
        let mut planner = RealFftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(2 * b);
        let ifft = planner.plan_fft_inverse(2 * b);
        let len = ir[0].len();
        let nparts = len.div_ceil(b);
        let mut parts: [Vec<Vec<Complex32>>; 2] = [Vec::new(), Vec::new()];
        for ch in 0..2 {
            for p in 0..nparts {
                let mut t = vec![0.0f32; 2 * b];
                let from = p * b;
                let to = (from + b).min(len);
                t[..to - from].copy_from_slice(&ir[ch][from..to]);
                let mut f = fft.make_output_vec();
                fft.process(&mut t, &mut f).ok();
                parts[ch].push(f);
            }
        }
        // Normalisation as in the Web Audio spec (calculateNormalizationScale).
        let mut power = 0.0f64;
        for ch in ir {
            for &v in ch {
                power += (v as f64) * (v as f64);
            }
        }
        let power = (power / (2.0 * len as f64)).sqrt();
        let gain_calibration = 0.00125f64;
        let min_power = 0.000125f64;
        let mut scale = 1.0 / power.max(min_power);
        scale *= gain_calibration;
        scale *= 44100.0 / sr;
        let bins = b + 1;
        Convolver {
            fft,
            ifft,
            parts,
            fdl: vec![vec![Complex32::new(0.0, 0.0); bins]; nparts],
            fdl_pos: 0,
            input: vec![0.0; b],
            in_fill: 0,
            prev: vec![0.0; b],
            out: [vec![0.0; b], vec![0.0; b]],
            out_pos: 0,
            scratch_t: vec![0.0; 2 * b],
            scratch_f: vec![Complex32::new(0.0, 0.0); bins],
            acc: vec![Complex32::new(0.0, 0.0); bins],
            scale: scale as f32,
        }
    }

    /// Clear the tail (e.g. after the wet level returns to 0).
    pub fn reset(&mut self) {
        for f in &mut self.fdl {
            f.fill(Complex32::new(0.0, 0.0));
        }
        self.prev.fill(0.0);
        self.input.fill(0.0);
        self.out[0].fill(0.0);
        self.out[1].fill(0.0);
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> (f32, f32) {
        let o = (self.out[0][self.out_pos], self.out[1][self.out_pos]);
        self.out_pos += 1;
        self.input[self.in_fill] = x;
        self.in_fill += 1;
        if self.in_fill == CONV_BLOCK {
            self.in_fill = 0;
            self.out_pos = 0;
            self.block();
        }
        o
    }

    fn block(&mut self) {
        let b = CONV_BLOCK;
        self.scratch_t[..b].copy_from_slice(&self.prev);
        self.scratch_t[b..].copy_from_slice(&self.input);
        self.prev.copy_from_slice(&self.input);
        self.fdl_pos = (self.fdl_pos + self.fdl.len() - 1) % self.fdl.len();
        let slot = self.fdl_pos;
        self.fft.process(&mut self.scratch_t, &mut self.fdl[slot]).ok();
        let n = self.fdl.len();
        let norm = self.scale / (2 * b) as f32;
        for ch in 0..2 {
            self.acc.fill(Complex32::new(0.0, 0.0));
            for p in 0..n {
                let x = &self.fdl[(slot + p) % n];
                let h = &self.parts[ch][p];
                for ((a, xv), hv) in self.acc.iter_mut().zip(x).zip(h) {
                    *a += xv * hv;
                }
            }
            self.scratch_f.copy_from_slice(&self.acc);
            // Real-input FFT conventions: DC and Nyquist bins must be real.
            self.scratch_f[0].im = 0.0;
            self.scratch_f[b].im = 0.0;
            self.ifft.process(&mut self.scratch_f, &mut self.scratch_t).ok();
            for i in 0..b {
                self.out[ch][i] = self.scratch_t[b + i] * norm;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn param_linear_and_exp() {
        let p = Param::constant(0.0).set_at(1.0, 0.0).linear_to(1.01, 1.0).exp_to(1.1, 0.001);
        assert_eq!(p.at(0.5), 0.0);
        assert!((p.at(1.005) - 0.5).abs() < 1e-4);
        assert!((p.at(1.01) - 1.0).abs() < 1e-4);
        assert!(p.at(1.2) <= 0.0011);
    }

    #[test]
    fn convolver_impulse_response() {
        let ir = [vec![1.0, 0.5, 0.25], vec![0.0, 1.0, 0.0]];
        let mut c = Convolver::new(&ir, 44100.0);
        let s = c.scale;
        let mut out = Vec::new();
        for i in 0..2048 {
            out.push(c.process(if i == 0 { 1.0 } else { 0.0 }));
        }
        // Output lags by one block.
        assert!((out[CONV_BLOCK].0 - s).abs() < 1e-4);
        assert!((out[CONV_BLOCK + 1].0 - 0.5 * s).abs() < 1e-4);
        assert!((out[CONV_BLOCK + 1].1 - s).abs() < 1e-4);
    }

    #[test]
    fn shelf_unity_at_zero_gain() {
        let mut b = Biquad::new(FilterType::Lowshelf, 48000.0, 200.0, 1.0, 0.0);
        let mut y = 0.0;
        for _ in 0..1000 {
            y = b.process(1.0);
        }
        assert!((y - 1.0).abs() < 1e-3);
    }
}
