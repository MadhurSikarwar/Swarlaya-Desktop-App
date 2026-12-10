//! The metronome's sounds (metronome.js playClick) and the tanpura drones
//! (tanpura.js): the classic recording or a plucked tanpura built from
//! single-string samples.

use std::sync::Arc;

use crate::catalogue::Taal;
use crate::dsp::fx::Param;
use crate::dsp::segments::{build_tanpura_loop, pad_loop, DroneLoop};
use crate::dsp::tanpura::{auto_set, plucked_tanpura, set_by_name};
use crate::dsp::voice::{Bus, OneShot, Wave};

pub const BASE_HZ: f64 = 146.83; // D: the lehra recordings' Sa
pub const TANPURA_BASE_HZ: f64 = 174.61;
pub const TANPURA_FILE: &str = "tanpura_06_01.wav";
pub const FINE_TUNE_MIN_HZ: f64 = 87.31;
pub const FINE_TUNE_MAX_HZ: f64 = 207.65;

pub struct ClickSounds {
    pub click: Arc<Vec<f32>>,
    pub accent: Arc<Vec<f32>>,
    pub click_offset: usize,
    pub accent_offset: usize,
}

/// Where the attack starts, in seconds (keeping its first 0.7 ms).
pub fn attack_offset(samples: &[f32], sr: f64) -> f64 {
    let peak = samples.iter().fold(0.0f32, |m, &x| m.max(x.abs()));
    let threshold = 0.02 * peak;
    let i = samples.iter().position(|x| x.abs() > threshold).unwrap_or(samples.len());
    (i as f64 - (0.0007 * sr).round()).max(0.0) / sr
}

pub fn load_clicks(sr: f64) -> Result<ClickSounds, String> {
    let click = crate::assets::decode_at("Metronome.aac", sr)?;
    let accent = crate::assets::decode_at("MetronomeUp.aac", sr)?;
    let click_offset = (attack_offset(&click, sr) * sr).round() as usize;
    let accent_offset = (attack_offset(&accent, sr) * sr).round() as usize;
    Ok(ClickSounds { click: Arc::new(click), accent: Arc::new(accent), click_offset, accent_offset })
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ClickSound {
    Classic,
    Beep,
    Woodblock,
}

impl ClickSound {
    pub const ALL: [ClickSound; 3] = [ClickSound::Classic, ClickSound::Beep, ClickSound::Woodblock];
    pub fn key(self) -> &'static str {
        match self {
            ClickSound::Classic => "classic",
            ClickSound::Beep => "beep",
            ClickSound::Woodblock => "woodblock",
        }
    }
    pub fn from_key(k: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.key() == k)
    }
}

impl std::fmt::Display for ClickSound {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            ClickSound::Classic => "Classic",
            ClickSound::Beep => "Digital Beep",
            ClickSound::Woodblock => "Woodblock",
        })
    }
}

/// One metronome tick at stream time `time`, as a voice (None: the classic
/// samples aren't loaded yet). Bus decides which output it goes to.
#[allow(clippy::too_many_arguments)]
pub fn click_voice(
    bus: Bus,
    time: f64,
    taal: Option<&Taal>,
    beat_index: i64,
    sub_beat: u32,
    sound: ClickSound,
    accents: bool,
    sounds: Option<&ClickSounds>,
    sr: f64,
) -> Option<OneShot> {
    let matra = match taal {
        Some(t) => t.matra_in_cycle(beat_index + 1),
        None => (beat_index + 1) as u32,
    };
    let is_sam = matra == 1;
    let taali = accents && taal.is_some_and(|t| t.taali.contains(&matra));
    let khali = accents && taal.is_some_and(|t| t.khali.contains(&matra));
    match sound {
        ClickSound::Classic => {
            let s = sounds?;
            let accent = sub_beat == 0 && (is_sam || taali);
            let gain = if sub_beat > 0 {
                0.3
            } else if khali {
                0.4
            } else {
                1.0
            };
            let (buf, offset) = if accent { (s.accent.clone(), s.accent_offset) } else { (s.click.clone(), s.click_offset) };
            let stop = time + (buf.len().saturating_sub(offset)) as f64 / sr;
            Some(OneShot::buffer(bus, buf, offset, time, stop, Param::constant(gain)))
        }
        ClickSound::Beep | ClickSound::Woodblock => {
            let beep = sound == ClickSound::Beep;
            let freq = if sub_beat > 0 {
                600.0
            } else if is_sam {
                if beep { 880.0 } else { 1000.0 }
            } else if taali {
                if beep { 660.0 } else { 900.0 }
            } else if khali {
                if beep { 330.0 } else { 700.0 }
            } else if beep {
                440.0
            } else {
                800.0
            };
            let vol = if sub_beat > 0 {
                if beep { 0.3 } else { 0.4 }
            } else if khali {
                if beep { 0.5 } else { 0.6 }
            } else {
                1.0
            };
            let (attack, len) = if beep { (0.01, 0.1) } else { (0.005, 0.05) };
            let env = Param::constant(0.0).set_at(time, 0.0).linear_to(time + attack, vol).exp_to(time + len, 0.001);
            let wave = if beep { Wave::Sine } else { Wave::Triangle };
            Some(OneShot::osc(bus, wave, Param::constant(freq), time, time + len, env))
        }
    }
}

// ── Tanpura ─────────────────────────────────────────────────────────

pub struct TanpuraLoop {
    /// Padded loop for the lehra engine.
    pub lp: Arc<DroneLoop>,
    /// The bare loop (for the Carnatic shruti's looped drone).
    pub core: Arc<Vec<f32>>,
    /// The Sa it was recorded or built at.
    pub sa: f64,
}

/// "classic", or "set|first|pace" for a plucked tanpura.
pub fn style_key(style: &str, first: &str, pace: &str, pitch_hz: f64) -> String {
    if style == "classic" {
        return "classic".into();
    }
    let set = if style == "auto" { auto_set(pitch_hz) } else { style };
    format!("{set}|{first}|{pace}")
}

pub fn build_drone(key: &str, sr: f64) -> Result<TanpuraLoop, String> {
    if key == "classic" {
        let pcm = crate::assets::decode_at(TANPURA_FILE, sr)?;
        let lp = build_tanpura_loop(&pcm, sr, 64);
        let core = lp.buf[lp.pre..lp.pre + lp.loop_len].to_vec();
        return Ok(TanpuraLoop { lp: Arc::new(lp), core: Arc::new(core), sa: TANPURA_BASE_HZ });
    }
    let mut parts = key.split('|');
    let (set_name, first, pace) = (parts.next().unwrap_or("male"), parts.next().unwrap_or("pa"), parts.next().unwrap_or("medium"));
    let set = set_by_name(set_name);
    let f = crate::assets::decode_at(set.first_file, sr)?;
    let j = crate::assets::decode_at(set.jodi_file, sr)?;
    let k = crate::assets::decode_at(set.kharaj_file, sr)?;
    let core = plucked_tanpura(set, first, pace, &f, &j, &k, sr);
    let lp = pad_loop(&core, 64);
    Ok(TanpuraLoop { lp: Arc::new(lp), core: Arc::new(core), sa: set.sa })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn style_keys() {
        assert_eq!(style_key("classic", "pa", "medium", 146.83), "classic");
        assert_eq!(style_key("auto", "ma", "slow", 140.0), "male|ma|slow");
        assert_eq!(style_key("auto", "pa", "fast", 200.0), "female|pa|fast");
    }

    #[test]
    fn attack_skips_silence() {
        let sr = 48000.0;
        let mut x = vec![0.0f32; 4800];
        x[1000] = 1.0;
        let off = attack_offset(&x, sr);
        assert!((off * sr - (1000.0 - 34.0)).abs() < 1.0);
    }
}

impl std::fmt::Debug for ClickSounds {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ClickSounds")
    }
}

impl std::fmt::Debug for TanpuraLoop {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "TanpuraLoop(sa {:.2})", self.sa)
    }
}
