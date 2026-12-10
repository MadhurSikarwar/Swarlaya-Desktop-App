//! Notation and game voices (notation/synth.js): a sung swar (sawtooth
//! through three "aa" formants with delayed vibrato) and synthesised tabla
//! bols (dayan tuned to Sa with near-harmonic partials, bayan boom or slap).

use std::sync::{Arc, OnceLock};

use crate::dsp::fx::{Biquad, FilterType, Param};
use crate::dsp::voice::{lcg_noise, Bus, OneShot, Wave};

const FORMANTS: [(f64, f32, f64); 3] = [(730.0, 1.0, 8.0), (1090.0, 0.55, 10.0), (2440.0, 0.25, 12.0)];

/// Sing `hz` from `time` for `dur` seconds (gliding in from `from` Hz, if given).
pub fn play_swar(bus: Bus, hz: f64, time: f64, dur: f64, from: Option<f64>, sr: f64) -> OneShot {
    let end = time + dur;
    let freq = match from {
        Some(f) if (f / hz - 1.0).abs() > 0.001 => Param::constant(f as f32).set_at(time, f as f32).exp_to(time + (dur / 3.0).min(0.07), hz as f32),
        _ => Param::constant(hz as f32),
    };
    let depth = Param::constant(0.0).set_at(time, 0.0).linear_to(time + dur.min(0.45), if dur > 0.4 { (hz * 0.007) as f32 } else { 0.0 });
    let attack = (dur / 4.0).min(0.04);
    let release = (dur / 3.0).min(0.08);
    let env = Param::constant(0.0).set_at(time, 0.0).linear_to(time + attack, 0.6).set_at(end - release, 0.6).linear_to(end, 0.0);
    let mut v = OneShot::osc(bus, Wave::Sawtooth, freq, time, end + 0.02, env).with_vibrato(5.3, depth);
    for (f, level, q) in FORMANTS {
        v = v.with_filter(Biquad::new(FilterType::Bandpass, sr, f, q, 0.0), level);
    }
    v.with_filter(Biquad::new(FilterType::Lowpass, sr, 900.0, 1.0, 0.0), 0.18)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Drum {
    Dayan,
    Bayan,
}

struct Stroke {
    drum: Drum,
    /// (ratio to the drum's pitch, level, ring seconds)
    partials: &'static [(f64, f32, f64)],
    click: f32,
    click_hz: f64,
    glide: Option<f64>,
    lowpass: bool,
}

fn stroke_def(name: &str) -> &'static Stroke {
    const NA: Stroke = Stroke { drum: Drum::Dayan, partials: &[(1.0, 0.6, 0.5), (2.0, 1.0, 0.45), (3.0, 0.5, 0.3), (4.0, 0.3, 0.2), (5.0, 0.15, 0.12)], click: 0.35, click_hz: 3200.0, glide: None, lowpass: false };
    const TA: Stroke = Stroke { drum: Drum::Dayan, partials: &[(1.0, 0.5, 0.35), (2.0, 1.0, 0.35), (3.0, 0.7, 0.25), (4.0, 0.45, 0.18), (5.0, 0.3, 0.1)], click: 0.5, click_hz: 3600.0, glide: None, lowpass: false };
    const TIN: Stroke = Stroke { drum: Drum::Dayan, partials: &[(1.0, 0.3, 0.7), (2.0, 0.5, 0.6), (3.0, 1.0, 0.55), (4.0, 0.4, 0.3)], click: 0.15, click_hz: 2800.0, glide: None, lowpass: false };
    const TUN: Stroke = Stroke { drum: Drum::Dayan, partials: &[(1.0, 1.0, 1.0), (2.0, 0.35, 0.5), (3.0, 0.15, 0.3)], click: 0.1, click_hz: 2000.0, glide: None, lowpass: false };
    const TI: Stroke = Stroke { drum: Drum::Dayan, partials: &[(1.0, 0.4, 0.04), (2.0, 0.5, 0.035), (3.0, 0.3, 0.03)], click: 0.7, click_hz: 2500.0, glide: None, lowpass: false };
    const GE: Stroke = Stroke { drum: Drum::Bayan, partials: &[(1.0, 1.0, 0.6), (2.0, 0.25, 0.3)], click: 0.15, click_hz: 600.0, glide: Some(1.12), lowpass: false };
    const KE: Stroke = Stroke { drum: Drum::Bayan, partials: &[(1.0, 0.3, 0.03)], click: 0.9, click_hz: 900.0, glide: None, lowpass: true };
    match name {
        "na" => &NA,
        "ta" => &TA,
        "tin" => &TIN,
        "tun" => &TUN,
        "ge" => &GE,
        "ke" => &KE,
        _ => &TI,
    }
}

/// Strokes for a bol token: each inner list sounds together, the outer list splits the time.
pub fn bol_strokes(token: &str) -> Vec<Vec<&'static str>> {
    let t = token.trim().to_lowercase();
    if t.is_empty() || matches!(t.as_str(), "-" | "–" | "ऽ" | "s" | "x") {
        return Vec::new();
    }
    let key: String = t.chars().filter(|c| c.is_ascii_lowercase()).collect();
    let one = |s: &'static str| vec![vec![s]];
    match key.as_str() {
        "dha" | "dhaa" => vec![vec!["na", "ge"]],
        "dhin" | "dhi" | "din" => vec![vec!["tin", "ge"]],
        "dhun" => vec![vec!["tun", "ge"]],
        "dhe" => vec![vec!["ti", "ge"]],
        "na" | "naa" => one("na"),
        "ta" | "taa" => one("ta"),
        "tin" => one("tin"),
        "tun" | "thun" | "tu" => one("tun"),
        "ti" | "te" | "tit" | "ra" | "re" | "ri" | "tak" => one("ti"),
        "ge" | "ga" | "ghe" | "gi" | "ghi" => one("ge"),
        "ke" | "ka" | "ki" | "kat" | "kath" | "kattu" => one("ke"),
        "tete" => vec![vec!["ti"], vec!["ti"]],
        "tita" => vec![vec!["ti"], vec!["ta"]],
        "kita" | "kata" => vec![vec!["ke"], vec!["ta"]],
        "tirakita" | "tirkit" | "trkt" => vec![vec!["ti"], vec!["ti"], vec!["ke"], vec!["ta"]],
        "dhage" => vec![vec!["na", "ge"], vec!["ge"]],
        "dhere" => vec![vec!["ti", "ge"], vec!["ti"]],
        "gadi" => vec![vec!["ge"], vec!["tin"]],
        "gana" => vec![vec!["ge"], vec!["na"]],
        _ => one("ti"),
    }
}

/// The dayan rings at Sa moved into 220–440 Hz; the bayan at the Pa below, in 70–140 Hz.
pub fn drum_pitches(sa: f64) -> (f64, f64) {
    let into = |mut f: f64, lo: f64| {
        while f < lo {
            f *= 2.0;
        }
        while f >= 2.0 * lo {
            f /= 2.0;
        }
        f
    };
    (into(sa, 220.0), into(sa * 2.0 / 3.0, 70.0))
}

fn noise(sr: f64) -> Arc<Vec<f32>> {
    static CACHE: OnceLock<std::sync::Mutex<Option<(f64, Arc<Vec<f32>>)>>> = OnceLock::new();
    let m = CACHE.get_or_init(Default::default);
    let mut g = m.lock().unwrap();
    match &*g {
        Some((r, n)) if *r == sr => n.clone(),
        _ => {
            let n = Arc::new(lcg_noise(12345, (sr * 0.1).round() as usize));
            *g = Some((sr, n.clone()));
            n
        }
    }
}

fn stroke(bus: Bus, name: &str, time: f64, pitches: (f64, f64), velocity: f32, sr: f64, out: &mut Vec<OneShot>) {
    let s = stroke_def(name);
    let f0 = if s.drum == Drum::Dayan { pitches.0 } else { pitches.1 };
    for &(ratio, level, ring) in s.partials {
        let f = f0 * ratio;
        let freq = match s.glide {
            Some(g) => Param::constant((f * g) as f32).set_at(time, (f * g) as f32).exp_to(time + 0.08, f as f32),
            None => Param::constant(f as f32),
        };
        let env = Param::constant(0.0).set_at(time, 0.0).linear_to(time + 0.002, level * velocity * 0.25).exp_to(time + ring, 0.0001);
        out.push(OneShot::osc(bus, Wave::Sine, freq, time, time + ring + 0.02, env));
    }
    if s.click > 0.0 {
        let len = if s.lowpass { 0.035 } else { 0.025 };
        let filter = if s.lowpass {
            Biquad::new(FilterType::Lowpass, sr, s.click_hz, 0.7, 0.0)
        } else {
            Biquad::new(FilterType::Bandpass, sr, s.click_hz, 1.2, 0.0)
        };
        let env = Param::constant(0.0).set_at(time, 0.0).linear_to(time + 0.001, s.click * velocity * 0.5).exp_to(time + len, 0.0001);
        out.push(OneShot::buffer(bus, noise(sr), 0, time, time + len + 0.01, env).with_filter(filter, 1.0));
    }
}

/// Play a bol starting at `time`, spread over `dur` seconds.
pub fn play_bol(bus: Bus, token: &str, time: f64, dur: f64, sa: f64, velocity: f32, sr: f64) -> Vec<OneShot> {
    let parts = bol_strokes(token);
    let mut out = Vec::new();
    if parts.is_empty() {
        return out;
    }
    let pitches = drum_pitches(sa);
    let step = dur / parts.len() as f64;
    for (i, names) in parts.iter().enumerate() {
        for n in names {
            stroke(bus, n, time + i as f64 * step, pitches, velocity, sr, &mut out);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bols() {
        assert_eq!(bol_strokes("Dha"), vec![vec!["na", "ge"]]);
        assert_eq!(bol_strokes("TiRaKiTa").len(), 4);
        assert!(bol_strokes("-").is_empty());
        assert_eq!(bol_strokes("xyz"), vec![vec!["ti"]]);
        let (d, b) = drum_pitches(146.83);
        assert!((d - 293.66).abs() < 0.01);
        assert!((b - 97.89).abs() < 0.01);
    }
}
