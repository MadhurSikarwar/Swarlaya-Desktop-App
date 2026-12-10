//! The UI thread's side of the lehra engine (engine.js LehraEngine): which
//! raags the audio thread holds, the musical clock it reports, and the
//! commands that start, change and stop playback.

use std::collections::HashMap;
use std::sync::Arc;

use crate::audio::graph::AudioCmd;
use crate::audio::output::AudioOut;
use crate::catalogue::Taal;
use crate::dsp::lehra::{segment_pad_for, Cmd, Drone, Raag, Report, DEC};
use crate::dsp::segments::{build_segments, count_adts_frames, priming_offset, DroneLoop};

const MAX_LOADED_RAAGS: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Anchor {
    pub frame: f64,
    pub beat: f64,
    pub bpf: f64,
}

pub enum EngineEvent {
    Ended,
    ClockResumed,
}

#[derive(Default)]
pub struct Params {
    pub bpm: Option<f64>,
    pub pitch: Option<f64>,
    pub tanpura_ratio: Option<f64>,
    pub looping: Option<bool>,
}

pub struct Engine {
    sr: f64,
    pub anchor: Option<Anchor>,
    pub playing: bool,
    session: u64,
    seq: u64,
    ids: HashMap<String, u64>,
    loaded: Vec<u64>,
    beats_of: HashMap<u64, u32>,
}

/// `file|beats|tempos`, the key a raag is loaded under.
pub fn raag_key(file: &str, taal: &Taal) -> String {
    let tempos: Vec<String> = taal.tempos.iter().map(u32::to_string).collect();
    format!("{file}|{}|{}", taal.beats, tempos.join(","))
}

impl Engine {
    pub fn new(sr: f64) -> Self {
        Engine { sr, anchor: None, playing: false, session: 0, seq: 0, ids: HashMap::new(), loaded: Vec::new(), beats_of: HashMap::new() }
    }

    pub fn sr(&self) -> f64 {
        self.sr
    }

    pub fn id_for(&mut self, key: &str) -> u64 {
        let next = self.ids.len() as u64 + 1;
        *self.ids.entry(key.to_string()).or_insert(next)
    }

    pub fn is_loaded(&self, id: u64) -> bool {
        self.loaded.contains(&id)
    }

    /// Hand a decoded raag to the audio thread (evicting the least recent).
    pub fn insert(&mut self, out: &mut AudioOut, raag: Raag) {
        let id = raag.id;
        if self.loaded.contains(&id) {
            self.touch(id);
            return;
        }
        self.beats_of.insert(id, raag.beats);
        out.send(AudioCmd::Lehra(Cmd::Raag(Arc::new(raag))));
        self.loaded.push(id);
        while self.loaded.len() > MAX_LOADED_RAAGS {
            let old = self.loaded.remove(0);
            self.beats_of.remove(&old);
            out.send(AudioCmd::Lehra(Cmd::Drop(old)));
        }
    }

    fn touch(&mut self, id: u64) {
        if let Some(i) = self.loaded.iter().position(|&x| x == id) {
            let x = self.loaded.remove(i);
            self.loaded.push(x);
        }
    }

    pub fn set_tanpura(&mut self, out: &mut AudioOut, lp: Arc<DroneLoop>, scale: f64) {
        out.send(AudioCmd::Lehra(Cmd::Tanpura(Drone { lp, scale })));
    }

    /// Start `id` `delay` s after the usual 40 ms; returns the context time of its first sam.
    #[allow(clippy::too_many_arguments)]
    pub fn play(&mut self, out: &mut AudioOut, id: u64, bpm: f64, pitch: f64, tanpura_ratio: f64, looping: bool, delay: f64, start_phase: f64) -> f64 {
        let when = out.now() + 0.04 + delay.max(0.0);
        let start_frame = (when * self.sr).round() as i64;
        self.session += 1;
        self.seq += 1;
        self.playing = true;
        let beats = *self.beats_of.get(&id).unwrap_or(&1) as f64;
        self.anchor = Some(Anchor { frame: start_frame as f64, beat: start_phase * beats, bpf: bpm / 60.0 / self.sr });
        self.touch(id);
        out.send(AudioCmd::Lehra(Cmd::Play {
            id,
            session: self.session,
            seq: self.seq,
            start_frame,
            bpm,
            pitch,
            tanpura_ratio,
            looping,
            start_phase,
        }));
        when
    }

    pub fn set_params(&mut self, out: &mut AudioOut, p: Params) {
        let mut seq = None;
        if let Some(bpm) = p.bpm {
            self.seq += 1;
            seq = Some(self.seq);
            if let Some(a) = self.anchor {
                let frame = out.now() * self.sr;
                let bpf = bpm / 60.0 / self.sr;
                self.anchor = Some(if frame < a.frame {
                    Anchor { bpf, ..a }
                } else {
                    Anchor { frame, beat: a.beat + (frame - a.frame) * a.bpf, bpf }
                });
            }
        }
        out.send(AudioCmd::Lehra(Cmd::Params { bpm: p.bpm, pitch: p.pitch, tanpura_ratio: p.tanpura_ratio, looping: p.looping, seq }));
    }

    pub fn switch_raag(&mut self, out: &mut AudioOut, id: u64, reset_phase: bool) {
        self.touch(id);
        self.seq += 1;
        if reset_phase {
            self.anchor = None;
        }
        out.send(AudioCmd::Lehra(Cmd::Switch { id, reset_phase, seq: self.seq }));
    }

    pub fn stop(&mut self, out: &mut AudioOut) {
        self.playing = false;
        self.anchor = None;
        out.send(AudioCmd::Lehra(Cmd::Stop));
    }

    pub fn on_report(&mut self, r: Report) -> Option<EngineEvent> {
        match r {
            Report::Pos { session, seq, frame, beat, bpf } => {
                if self.playing && session == self.session && seq == self.seq {
                    let resumed = self.anchor.is_none();
                    self.anchor = Some(Anchor { frame, beat, bpf });
                    if resumed {
                        return Some(EngineEvent::ClockResumed);
                    }
                }
                None
            }
            Report::Ended { session } => {
                if session == self.session && self.playing {
                    self.playing = false;
                    self.anchor = None;
                    return Some(EngineEvent::Ended);
                }
                None
            }
            Report::NotLoaded => None,
        }
    }

    /// Cumulative beat (sam of the first cycle = 0) sounding at stream time t.
    pub fn beat_at(&self, t: f64) -> Option<f64> {
        let a = self.anchor?;
        Some(a.beat + (t * self.sr - a.frame) * a.bpf)
    }

    /// Stream time at which cumulative beat b sounds.
    pub fn time_of_beat(&self, b: f64) -> Option<f64> {
        let a = self.anchor?;
        if !(a.bpf > 0.0) {
            return None;
        }
        Some((a.frame + (b - a.beat) / a.bpf) / self.sr)
    }
}

/// Decode a raag's recording and cut it into its per-tempo segments, at the
/// output's sample rate. Runs off the UI thread.
pub fn load_raag(id: u64, file: &str, beats: u32, tempos: &[u32], tuning: f64, sr: f64) -> Result<Raag, String> {
    let name = format!("{file}.aac");
    let bytes = crate::assets::read(&name)?;
    let frames = count_adts_frames(&bytes);
    let d = crate::audio::decode::decode(bytes, "aac")?;
    let asset_sr = d.sample_rate as f64;
    let offset = priming_offset(d.pcm.len(), asset_sr, frames) * sr / asset_sr;
    let pcm = crate::dsp::sinc::convert_rate(&d.pcm, d.sample_rate, sr.round() as u32);
    let tempos: Vec<f64> = tempos.iter().map(|&t| t as f64).collect();
    let segs = build_segments(&pcm, sr, beats, &tempos, offset, segment_pad_for(sr), DEC);
    Ok(Raag { id, beats, tuning, segs })
}
