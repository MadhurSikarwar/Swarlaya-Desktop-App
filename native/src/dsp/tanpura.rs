//! Plucked tanpura loops built from single-string recordings: port of
//! tanpura.js (string sets, first-string ratios, pace, pluck pattern).

use super::sinc::resample;

pub struct StringSet {
    pub sa: f64,
    pub first_file: &'static str,
    pub first_hz: f64,
    pub jodi_file: &'static str,
    pub kharaj_file: &'static str,
}

pub const MALE: StringSet = StringSet { sa: 138.55, first_file: "tn1str10.wav", first_hz: 104.03, jodi_file: "tn1str20.wav", kharaj_file: "tn1str40.wav" };
pub const FEMALE: StringSet = StringSet { sa: 207.88, first_file: "tn2str10.wav", first_hz: 154.85, jodi_file: "tn2str20.wav", kharaj_file: "tn2str40.wav" };

pub fn set_by_name(name: &str) -> &'static StringSet {
    if name == "female" {
        &FEMALE
    } else {
        &MALE
    }
}

/// First string as a ratio of (middle) Sa.
pub fn first_string_ratio(first: &str) -> f64 {
    match first {
        "ma" => 2.0 / 3.0,
        "ni" => 15.0 / 16.0,
        _ => 3.0 / 4.0,
    }
}

/// Seconds between plucks.
pub fn pace_unit(pace: &str) -> f64 {
    match pace {
        "slow" => 1.25,
        "fast" => 0.75,
        _ => 1.0,
    }
}

const PATTERN: [(usize, f64, f64); 4] = [(0, 0.0, 0.9), (1, 1.0, 0.8), (1, 2.0, 0.75), (2, 3.0, 1.0)]; // (string: 0 first,1 jodi,2 kharaj; at; gain)
const UNITS_PER_CYCLE: f64 = 5.0;
const CYCLES_PER_LOOP: usize = 2;
const MAX_RING_SEC: f64 = 16.0;
const RING_FADE_SEC: f64 = 0.5;
const TARGET_RMS: f64 = 0.085;
const JITTER_SEC: f64 = 0.012;

/// mulberry32, as in the web app, so a given style always sounds the same.
pub struct Mulberry32(u32);
impl Mulberry32 {
    pub fn new(seed: u32) -> Self {
        Mulberry32(seed)
    }
    pub fn next_f64(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6d2b79f5);
        let mut t = self.0;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        ((t ^ (t >> 14)) as f64) / 4294967296.0
    }
}

/// The seamless two-cycle loop of a plucked tanpura (strings already in tune).
pub fn build_plucked_loop(strings: [&[f32]; 3], sr: f64, unit: f64, seed: u32) -> Vec<f32> {
    let cycle = (UNITS_PER_CYCLE * unit * sr).round() as usize;
    let len = cycle * CYCLES_PER_LOOP;
    let mut core = vec![0.0f32; len];
    let mut random = Mulberry32::new(seed);
    let max_ring = (MAX_RING_SEC * sr).round() as usize;
    let fade = (RING_FADE_SEC * sr).round() as usize;
    for c in 0..CYCLES_PER_LOOP {
        for &(string, at, gain) in &PATTERN {
            let pluck = strings[string];
            let n = pluck.len().min(max_ring);
            let gain = gain * (0.9 + 0.1 * random.next_f64());
            let jitter = if c == 0 && at == 0.0 { 0 } else { ((random.next_f64() * 2.0 - 1.0) * JITTER_SEC * sr).round() as i64 };
            let start = (c * cycle) as i64 + (at * unit * sr).round() as i64 + jitter;
            for i in 0..n {
                let tail = if n - i < fade { (n - i) as f64 / fade as f64 } else { 1.0 };
                let k = (start + i as i64).rem_euclid(len as i64) as usize;
                core[k] += (pluck[i] as f64 * gain * tail) as f32;
            }
        }
    }
    let (mut sum, mut peak) = (0.0f64, 0.0f64);
    for &v in &core {
        sum += (v as f64) * (v as f64);
        peak = peak.max((v as f64).abs());
    }
    let rms = (sum / len as f64).sqrt();
    let g = (TARGET_RMS / if rms > 0.0 { rms } else { 1.0 }).min(0.9 / if peak > 0.0 { peak } else { 1.0 });
    for v in &mut core {
        *v = (*v as f64 * g) as f32;
    }
    core
}

/// Build the loop for a set: `first`, `jodi`, `kharaj` plucks at `sr`.
pub fn plucked_tanpura(set: &StringSet, first: &str, pace: &str, f: &[f32], j: &[f32], k: &[f32], sr: f64) -> Vec<f32> {
    let first_tuned = resample(f, first_string_ratio(first) * set.sa / set.first_hz);
    build_plucked_loop([&first_tuned, j, k], sr, pace_unit(pace), 1)
}

/// Which plucked set suits Sa `hz` (least resampling).
pub fn auto_set(hz: f64) -> &'static str {
    if (hz / MALE.sa).ln().abs() <= (hz / FEMALE.sa).ln().abs() {
        "male"
    } else {
        "female"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mulberry_matches_js() {
        // mulberry32(1) first value in JS: 0.6270739405881613
        let mut r = Mulberry32::new(1);
        assert!((r.next_f64() - 0.6270739405881613).abs() < 1e-12);
    }

    #[test]
    fn auto_set_picks_nearest() {
        assert_eq!(auto_set(146.83), "male");
        assert_eq!(auto_set(196.0), "female");
    }
}
