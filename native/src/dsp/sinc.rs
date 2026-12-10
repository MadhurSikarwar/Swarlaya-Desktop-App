//! Band-limited (Kaiser-windowed sinc) fractional reader: a port of
//! `SincReader` in engine.worklet.js. Its cut-off follows the read ratio, so
//! reading faster than 1:1 does not alias.

use std::sync::OnceLock;

pub const ZERO_CROSSINGS: usize = 8;
pub const RESOLUTION: usize = 512;
const BETA: f64 = 8.6;

fn bessel_i0(x: f64) -> f64 {
    let (mut sum, mut term) = (1.0f64, 1.0f64);
    for k in 1..50 {
        let h = x / (2.0 * k as f64);
        term *= h * h;
        sum += term;
        if term < 1e-12 * sum {
            break;
        }
    }
    sum
}

fn table() -> &'static [f32] {
    static TABLE: OnceLock<Vec<f32>> = OnceLock::new();
    TABLE.get_or_init(|| {
        let n = ZERO_CROSSINGS * RESOLUTION + 2;
        let i0b = bessel_i0(BETA);
        (0..n)
            .map(|i| {
                let x = i as f64 / RESOLUTION as f64;
                let s = if i == 0 { 1.0 } else { (std::f64::consts::PI * x).sin() / (std::f64::consts::PI * x) };
                let u = x / ZERO_CROSSINGS as f64;
                if u < 1.0 {
                    (s * bessel_i0(BETA * (1.0 - u * u).sqrt()) / i0b) as f32
                } else {
                    0.0
                }
            })
            .collect()
    })
}

#[derive(Clone)]
pub struct SincReader {
    table: &'static [f32],
    limit: f32,
    ratio: f64,
    fc: f32,
    pub half_taps: usize,
    step: f32,
}

impl Default for SincReader {
    fn default() -> Self {
        Self::new()
    }
}

impl SincReader {
    pub fn new() -> Self {
        let mut r = SincReader {
            table: table(),
            limit: (ZERO_CROSSINGS * RESOLUTION) as f32,
            ratio: 0.0,
            fc: 1.0,
            half_taps: ZERO_CROSSINGS,
            step: RESOLUTION as f32,
        };
        r.set_ratio(1.0);
        r
    }

    pub fn set_ratio(&mut self, r: f64) {
        if r == self.ratio {
            return;
        }
        self.ratio = r;
        let fc = if r > 1.0 { 0.97 / r } else { 1.0 };
        self.fc = fc as f32;
        self.half_taps = (ZERO_CROSSINGS as f64 / fc).ceil() as usize;
        self.step = (fc * RESOLUTION as f64) as f32;
    }

    /// `buf` must hold `half_taps` valid samples on either side of `pos`.
    #[inline]
    pub fn read(&self, buf: &[f32], pos: f64) -> f32 {
        let ip = pos.floor();
        let frac = (pos - ip) as f32;
        let ip = ip as isize;
        let tab = self.table;
        let (limit, step, ht) = (self.limit, self.step, self.half_taps as isize);
        let mut acc = 0.0f32;
        // Table coordinate is |k - frac| · fc · RESOLUTION.
        let mut x = (ht as f32 - 1.0 + frac) * step;
        let mut k = -ht + 1;
        while k <= 0 {
            if x < limit {
                let xi = x as usize;
                let w = tab[xi] + (tab[xi + 1] - tab[xi]) * (x - xi as f32);
                acc += buf[(ip + k) as usize] * w;
            }
            k += 1;
            x -= step;
        }
        x = (1.0 - frac) * step;
        k = 1;
        while k <= ht {
            if x >= limit {
                break;
            }
            let xi = x as usize;
            let w = tab[xi] + (tab[xi + 1] - tab[xi]) * (x - xi as f32);
            acc += buf[(ip + k) as usize] * w;
            k += 1;
            x += step;
        }
        acc * self.fc
    }
}

/// Resample `pcm` by `ratio` (> 1 reads faster: raises the pitch / lowers the
/// rate) with the band-limited reader. Port of tanpura.js `resample`.
pub fn resample(pcm: &[f32], ratio: f64) -> Vec<f32> {
    if (ratio - 1.0).abs() < 1e-6 || pcm.len() < 2 {
        return pcm.to_vec();
    }
    let mut reader = SincReader::new();
    reader.set_ratio(ratio);
    let pad = reader.half_taps + 2;
    let mut src = vec![0.0f32; pcm.len() + 2 * pad];
    src[pad..pad + pcm.len()].copy_from_slice(pcm);
    let n = ((pcm.len() - 1) as f64 / ratio).floor() as usize;
    (0..n).map(|i| reader.read(&src, pad as f64 + i as f64 * ratio)).collect()
}

/// Convert `pcm` recorded at `from` Hz to `to` Hz (what decodeAudioData does
/// for a context at another rate).
pub fn convert_rate(pcm: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to {
        return pcm.to_vec();
    }
    resample(pcm, from as f64 / to as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unity_ratio_reproduces_input() {
        let r = SincReader::new();
        let buf: Vec<f32> = (0..64).map(|i| ((i as f32) * 0.3).sin()).collect();
        for i in 16..48 {
            assert!((r.read(&buf, i as f64) - buf[i]).abs() < 1e-4);
        }
    }

    #[test]
    fn resample_halves_length_at_ratio_two() {
        let pcm: Vec<f32> = (0..1000).map(|i| ((i as f32) * 0.01).sin()).collect();
        let out = resample(&pcm, 2.0);
        assert_eq!(out.len(), 499);
    }
}
