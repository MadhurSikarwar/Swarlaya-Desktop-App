//! Record your riyaz (recorder.js): the microphone together with the
//! lehra/tanpura mix (post-FX, without the metronome). The lehra is tapped
//! from the output stream and delayed by the output + input latency, so it
//! lines up with what was played over it. Takes stay in memory until saved
//! (as MP3 into the Downloads folder). The voice alone is kept at 11025 Hz
//! for the intonation report. The microphone is recorded, never played back.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Instant;

use iced::Task;

use crate::app::Message;
use crate::audio::graph::AudioCmd;
use crate::audio::mic::Mic;
use crate::ctx::{blocking, Ctx, ToastKind};
use crate::dsp::sinc::convert_rate;
use crate::lehra::export::{downloads_dir, to_i16, unique_path};
use crate::tuner::{intonation_report, pitch_track, IntonationReport, ANALYSIS_SR};

const MIX_LEVEL: f32 = 0.8;
const DEFAULT_INPUT_LATENCY: f64 = 0.01;
pub const TAKE_SR: u32 = 44100;
pub const TOLERANCE: f64 = 20.0;
const STEADY_CENTS: f64 = 20.0;

/// Seconds to delay the lehra so it lines up with what was played over it.
pub fn sync_delay(output: f64, input: Option<f64>) -> f64 {
    (output + input.unwrap_or(DEFAULT_INPUT_LATENCY)).clamp(0.0, 0.5)
}

/// e.g. riyaz-2026-09-26-1432-Kedar.mp3
pub fn take_file_name(date: &chrono::DateTime<chrono::Local>, raag: Option<&str>, ext: &str) -> String {
    let stamp = date.format("%Y-%m-%d-%H%M");
    let mut name = String::new();
    let mut dash = false;
    for c in raag.unwrap_or("").chars() {
        if c.is_alphanumeric() {
            name.push(c);
            dash = false;
        } else if !dash {
            name.push('-');
            dash = true;
        }
    }
    let name = name.trim_matches('-');
    if name.is_empty() {
        format!("riyaz-{stamp}.{ext}")
    } else {
        format!("riyaz-{stamp}-{name}.{ext}")
    }
}

pub fn fmt(secs: f64) -> String {
    let s = secs.max(0.0).round() as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// A finished take's audio, shared cheaply between messages.
pub struct TakeAudio {
    /// voice + lehra, mono at TAKE_SR
    pub mix: Vec<i16>,
    /// the voice alone at ANALYSIS_SR
    pub voice: Vec<f32>,
}

impl std::fmt::Debug for TakeAudio {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "TakeAudio({} samples)", self.mix.len())
    }
}

#[derive(Clone, Debug)]
pub enum Msg {
    Toggle,
    Processed(u64, Result<Arc<TakeAudio>, Arc<str>>),
    Play(u64),
    PlayReady(u64, Arc<Vec<f32>>, usize),
    Seek(u64, f32),
    Save(u64),
    Saved(u64, Result<PathBuf, Arc<str>>),
    Reveal(u64),
    Delete(u64),
    ConfirmDelete(Option<u64>),
    Intonation(u64),
    Analysed(u64, Result<Arc<IntonationReport>, Arc<str>>),
}

pub struct Take {
    pub id: u64,
    pub name: String,
    pub file: String,
    pub secs: f64,
    pub audio: Arc<TakeAudio>,
    pub sa: f64,
    pub saved: Option<PathBuf>,
    pub saving: bool,
    pub analysis: Option<Arc<IntonationReport>>,
    pub analysing: Option<Arc<AtomicU32>>,
    pub analysis_error: Option<String>,
    pub show_report: bool,
}

impl Take {
    pub fn analysis_progress(&self) -> Option<u32> {
        self.analysing.as_ref().map(|p| p.load(Ordering::Relaxed))
    }
}

struct Session {
    mic: Mic,
    tap: rtrb::Consumer<f32>,
    mic_buf: Vec<f32>,
    tap_buf: Vec<f32>,
    started: Instant,
    raag: Option<String>,
    sa: f64,
    date: chrono::DateTime<chrono::Local>,
    delay: f64,
    out_sr: f64,
}

/// Which take is playing, from where.
pub struct Playing {
    pub id: u64,
    buf: Arc<Vec<f32>>,
    sr: f64,
}

pub struct Recorder {
    session: Option<Session>,
    pub status: String,
    pub meter: f32,
    pub elapsed: f64,
    pub takes: Vec<Take>,
    count: u32,
    next_id: u64,
    pending: Option<(u64, String, f64, f64, Option<String>, chrono::DateTime<chrono::Local>)>,
    pub playing: Option<Playing>,
    /// where each take was paused (id, seconds)
    paused_at: Option<(u64, f64)>,
    pub confirm_delete: Option<u64>,
}

impl Recorder {
    pub fn new() -> Self {
        Recorder {
            session: None,
            status: String::new(),
            meter: 0.0,
            elapsed: 0.0,
            takes: Vec::new(),
            count: 0,
            next_id: 1,
            pending: None,
            playing: None,
            paused_at: None,
            confirm_delete: None,
        }
    }

    pub fn is_recording(&self) -> bool {
        self.session.is_some()
    }

    pub fn is_processing(&self) -> bool {
        self.pending.is_some()
    }

    /// Takes that would be lost on quitting.
    pub fn unsaved(&self) -> usize {
        self.takes.iter().filter(|t| t.saved.is_none()).count() + usize::from(self.session.is_some() || self.pending.is_some())
    }

    fn start(&mut self, ctx: &mut Ctx, raag: Option<String>, sa: f64, playing: bool) {
        if !ctx.ensure_audio() {
            self.status = format!("Couldn't start recording: {}", ctx.audio_error.clone().unwrap_or_default());
            return;
        }
        let mic = match Mic::open() {
            Ok(m) => m,
            Err(e) => {
                self.status = format!("Couldn't start recording: {e}");
                return;
            }
        };
        let out_sr = ctx.sr();
        let (tx, rx) = rtrb::RingBuffer::<f32>::new((out_sr * 20.0) as usize);
        ctx.send(AudioCmd::Tap(Some(tx)));
        self.session = Some(Session {
            mic,
            tap: rx,
            mic_buf: Vec::new(),
            tap_buf: Vec::new(),
            started: Instant::now(),
            raag,
            sa,
            date: chrono::Local::now(),
            delay: sync_delay(ctx.latency(), None),
            out_sr,
        });
        self.status = if playing { "Recording you with the lehra…".into() } else { "Recording… start the lehra whenever you like.".into() };
    }

    /// Stop (and keep) the recording in progress, if any.
    pub fn stop(&mut self, ctx: &mut Ctx) -> Task<Message> {
        let Some(mut s) = self.session.take() else { return Task::none() };
        ctx.send(AudioCmd::Tap(None));
        drain(&mut s);
        self.meter = 0.0;
        let secs = s.started.elapsed().as_secs_f64();
        if s.mic_buf.is_empty() {
            self.status = "Nothing was recorded.".into();
            return Task::none();
        }
        let id = self.next_id;
        self.next_id += 1;
        self.pending = Some((id, String::new(), secs, s.sa, s.raag.clone(), s.date));
        self.status = "Finishing the take…".into();
        let Session { mic, mic_buf, tap_buf, delay, out_sr, .. } = s;
        let mic_sr = mic.sr;
        drop(mic);
        Task::perform(blocking(move || mix_take(mic_buf, mic_sr, tap_buf, out_sr, delay)), move |r| {
            Message::Lehra(super::Msg::Rec(Msg::Processed(id, r.map(Arc::new).map_err(Arc::from))))
        })
    }

    /// Pull captured audio (called from the UI tick).
    pub fn tick(&mut self, ctx: &mut Ctx, _lehra_playing: bool) {
        if let Some(s) = &mut self.session {
            let before = s.mic_buf.len();
            drain(s);
            let fresh = &s.mic_buf[before..];
            if !fresh.is_empty() {
                let peak = fresh.iter().fold(0.0f32, |m, x| m.max(x.abs()));
                let db = 20.0 * (peak.max(1e-6)).log10();
                self.meter = ((db + 60.0) / 60.0).clamp(0.0, 1.0);
            }
            self.elapsed = s.started.elapsed().as_secs_f64();
        }
        if let (Some(p), Some(out)) = (&self.playing, &ctx.audio) {
            if !out.shared.take_playing.load(Ordering::Relaxed) {
                let id = p.id;
                self.playing = None;
                self.paused_at = Some((id, 0.0));
            }
        }
    }

    /// Seconds into the playing (or paused) take.
    pub fn position(&self, ctx: &Ctx, id: u64) -> f64 {
        match (&self.playing, &ctx.audio) {
            (Some(p), Some(out)) if p.id == id => out.shared.take_pos.load(Ordering::Relaxed) as f64 / p.sr,
            _ => match self.paused_at {
                Some((pid, t)) if pid == id => t,
                _ => 0.0,
            },
        }
    }

    fn stop_playback(&mut self, ctx: &mut Ctx) {
        if let Some(p) = self.playing.take() {
            let at = self.position_of(ctx, &p);
            self.paused_at = Some((p.id, at));
            ctx.send(AudioCmd::Take(None));
        }
    }

    fn position_of(&self, ctx: &Ctx, p: &Playing) -> f64 {
        ctx.audio.as_ref().map_or(0.0, |o| o.shared.take_pos.load(Ordering::Relaxed) as f64 / p.sr)
    }

    pub fn update(&mut self, msg: Msg, ctx: &mut Ctx, sa: f64, raag: Option<String>, playing: bool) -> Task<Message> {
        match msg {
            Msg::Toggle => {
                if self.session.is_some() {
                    return self.stop(ctx);
                }
                if self.pending.is_none() {
                    self.start(ctx, raag, sa, playing);
                }
            }
            Msg::Processed(id, r) => {
                let Some((pid, _, secs, sa, raag, date)) = self.pending.take() else { return Task::none() };
                if pid != id {
                    return Task::none();
                }
                match r {
                    Ok(audio) => {
                        self.count += 1;
                        self.takes.insert(
                            0,
                            Take {
                                id,
                                name: match &raag {
                                    Some(r) => format!("Take {} · {r}", self.count),
                                    None => format!("Take {}", self.count),
                                },
                                file: take_file_name(&date, raag.as_deref(), "mp3"),
                                secs,
                                audio,
                                sa,
                                saved: None,
                                saving: false,
                                analysis: None,
                                analysing: None,
                                analysis_error: None,
                                show_report: false,
                            },
                        );
                        self.status = "Kept in memory — save the takes you want to keep.".into();
                    }
                    Err(e) => self.status = format!("Couldn't finish the take: {e}"),
                }
            }
            Msg::Play(id) => {
                if self.playing.as_ref().is_some_and(|p| p.id == id) {
                    self.stop_playback(ctx);
                    return Task::none();
                }
                self.stop_playback(ctx);
                let Some(t) = self.takes.iter().find(|t| t.id == id) else { return Task::none() };
                if !ctx.ensure_audio() {
                    return Task::none();
                }
                let sr = ctx.sr();
                let audio = t.audio.clone();
                let from = match self.paused_at {
                    Some((pid, at)) if pid == id && at < t.secs - 0.1 => at,
                    _ => 0.0,
                };
                return Task::perform(
                    blocking(move || {
                        let f: Vec<f32> = audio.mix.iter().map(|&s| s as f32 / 32768.0).collect();
                        Arc::new(convert_rate(&f, TAKE_SR, sr as u32))
                    }),
                    move |buf| Message::Lehra(super::Msg::Rec(Msg::PlayReady(id, buf, (from * sr) as usize))),
                );
            }
            Msg::PlayReady(id, buf, pos) => {
                let sr = ctx.sr();
                ctx.send(AudioCmd::Take(Some((buf.clone(), pos.min(buf.len())))));
                if let Some(out) = &ctx.audio {
                    out.shared.take_pos.store(pos as i64, Ordering::Relaxed);
                    out.shared.take_playing.store(true, Ordering::Relaxed);
                }
                self.playing = Some(Playing { id, buf, sr });
            }
            Msg::Seek(id, frac) => {
                let Some(t) = self.takes.iter().find(|t| t.id == id) else { return Task::none() };
                let at = frac.clamp(0.0, 1.0) as f64 * t.secs;
                match &self.playing {
                    Some(p) if p.id == id => {
                        let pos = ((at * p.sr) as usize).min(p.buf.len());
                        ctx.send(AudioCmd::Take(Some((p.buf.clone(), pos))));
                        if let Some(out) = &ctx.audio {
                            out.shared.take_pos.store(pos as i64, Ordering::Relaxed);
                        }
                    }
                    _ => self.paused_at = Some((id, at)),
                }
            }
            Msg::Save(id) => {
                let Some(t) = self.takes.iter_mut().find(|t| t.id == id) else { return Task::none() };
                t.saving = true;
                let audio = t.audio.clone();
                let file = t.file.clone();
                return Task::perform(blocking(move || save_mp3(&audio.mix, &file)), move |r| {
                    Message::Lehra(super::Msg::Rec(Msg::Saved(id, r.map_err(Arc::from))))
                });
            }
            Msg::Saved(id, r) => {
                let Some(t) = self.takes.iter_mut().find(|t| t.id == id) else { return Task::none() };
                t.saving = false;
                match r {
                    Ok(p) => {
                        ctx.toast(&format!("Saved {}", p.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default()), ToastKind::Success);
                        t.saved = Some(p);
                    }
                    Err(e) => ctx.toast(&format!("Couldn't save {}: {e}", t.name), ToastKind::Error),
                }
            }
            Msg::Reveal(id) => {
                if let Some(dir) = self.takes.iter().find(|t| t.id == id).and_then(|t| t.saved.as_ref()).and_then(|p| p.parent()) {
                    let _ = open::that_detached(dir);
                }
            }
            Msg::Delete(id) => {
                let Some(i) = self.takes.iter().position(|t| t.id == id) else { return Task::none() };
                if self.takes[i].saved.is_none() && self.confirm_delete != Some(id) {
                    self.confirm_delete = Some(id);
                    return Task::none();
                }
                if self.playing.as_ref().is_some_and(|p| p.id == id) {
                    self.stop_playback(ctx);
                }
                self.takes.remove(i);
                self.confirm_delete = None;
            }
            Msg::ConfirmDelete(id) => self.confirm_delete = id,
            Msg::Intonation(id) => {
                let Some(t) = self.takes.iter_mut().find(|t| t.id == id) else { return Task::none() };
                if t.analysis.is_some() || t.analysis_error.is_some() {
                    t.show_report = !t.show_report;
                    return Task::none();
                }
                if t.analysing.is_some() {
                    return Task::none();
                }
                t.show_report = true;
                let progress = Arc::new(AtomicU32::new(0));
                t.analysing = Some(progress.clone());
                let voice = t.audio.clone();
                let sa = t.sa;
                return Task::perform(
                    blocking(move || {
                        let track = pitch_track(&voice.voice, ANALYSIS_SR, |f| progress.store((f * 100.0).round() as u32, Ordering::Relaxed));
                        let seconds = voice.voice.len() as f64 / ANALYSIS_SR;
                        Arc::new(intonation_report(&track, sa, TOLERANCE, STEADY_CENTS, seconds))
                    }),
                    move |r| Message::Lehra(super::Msg::Rec(Msg::Analysed(id, Ok(r)))),
                );
            }
            Msg::Analysed(id, r) => {
                let Some(t) = self.takes.iter_mut().find(|t| t.id == id) else { return Task::none() };
                t.analysing = None;
                match r {
                    Ok(a) => t.analysis = Some(a),
                    Err(e) => t.analysis_error = Some(format!("Couldn't analyse this take: {e}")),
                }
            }
        }
        Task::none()
    }
}

impl Default for Recorder {
    fn default() -> Self {
        Self::new()
    }
}

fn drain(s: &mut Session) {
    s.mic.drain(&mut s.mic_buf);
    let n = s.tap.slots();
    if n > 0 {
        if let Ok(chunk) = s.tap.read_chunk(n) {
            let (a, b) = chunk.as_slices();
            s.tap_buf.extend_from_slice(a);
            s.tap_buf.extend_from_slice(b);
            chunk.commit_all();
        }
    }
}

/// voice + 0.8 × lehra (delayed by `delay`), at TAKE_SR; and the voice at ANALYSIS_SR.
fn mix_take(mic: Vec<f32>, mic_sr: f64, tap: Vec<f32>, out_sr: f64, delay: f64) -> Result<TakeAudio, String> {
    let voice = convert_rate(&mic, mic_sr as u32, ANALYSIS_SR as u32);
    let mic = convert_rate(&mic, mic_sr as u32, TAKE_SR);
    let tap = convert_rate(&tap, out_sr as u32, TAKE_SR);
    let shift = (delay * TAKE_SR as f64).round() as usize;
    let mix = mic
        .iter()
        .enumerate()
        .map(|(i, &v)| {
            let l = if i >= shift { tap.get(i - shift).copied().unwrap_or(0.0) } else { 0.0 };
            to_i16(v + l * MIX_LEVEL)
        })
        .collect();
    Ok(TakeAudio { mix, voice })
}

fn save_mp3(pcm: &[i16], file: &str) -> Result<PathBuf, String> {
    use std::io::Write;
    let mut b = mp3lame_encoder::Builder::new().ok_or("The MP3 encoder couldn't start.")?;
    b.set_num_channels(1).map_err(|e| format!("{e:?}"))?;
    b.set_sample_rate(TAKE_SR).map_err(|e| format!("{e:?}"))?;
    b.set_brate(mp3lame_encoder::Bitrate::Kbps128).map_err(|e| format!("{e:?}"))?;
    b.set_quality(mp3lame_encoder::Quality::Good).map_err(|e| format!("{e:?}"))?;
    let mut enc = b.build().map_err(|e| format!("{e:?}"))?;
    let mut out = Vec::with_capacity(pcm.len() / 5);
    for chunk in pcm.chunks(TAKE_SR as usize) {
        out.reserve(mp3lame_encoder::max_required_buffer_size(chunk.len()));
        enc.encode_to_vec(mp3lame_encoder::MonoPcm(chunk), &mut out).map_err(|e| format!("{e:?}"))?;
    }
    out.reserve(7200);
    enc.flush_to_vec::<mp3lame_encoder::FlushNoGap>(&mut out).map_err(|e| format!("{e:?}"))?;
    let path = unique_path(&downloads_dir(), file);
    let mut f = std::fs::File::create(&path).map_err(|e| e.to_string())?;
    f.write_all(&out).map_err(|e| e.to_string())?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn names_and_delay() {
        let d = chrono::Local.with_ymd_and_hms(2026, 9, 26, 14, 32, 0).unwrap();
        assert_eq!(take_file_name(&d, Some("Kedar"), "mp3"), "riyaz-2026-09-26-1432-Kedar.mp3");
        assert_eq!(take_file_name(&d, Some("Ahir Bhairav!"), "mp3"), "riyaz-2026-09-26-1432-Ahir-Bhairav.mp3");
        assert_eq!(take_file_name(&d, None, "mp3"), "riyaz-2026-09-26-1432.mp3");
        assert!((sync_delay(0.02, None) - 0.03).abs() < 1e-9);
        assert_eq!(sync_delay(0.9, None), 0.5);
    }

    #[test]
    fn mix_delays_the_lehra() {
        let mic = vec![0.0f32; 4410];
        let mut tap = vec![0.0f32; 4410];
        tap[0] = 1.0;
        let t = mix_take(mic, 44100.0, tap, 44100.0, 0.01).unwrap();
        let peak = t.mix.iter().enumerate().max_by_key(|(_, v)| v.abs()).unwrap().0;
        assert_eq!(peak, 441);
    }
}
