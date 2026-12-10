//! The audio-thread mix: the lehra engine through the Studio FX chain, plus
//! every bus of scheduled voices. Mirrors the Web Audio graph of audio.js:
//!
//!   lehra·gain + tanpura·gain → bass → treble → (dry | reverb·wet) → compressor → analyser → out
//!   metronome · notation(limiter) · game · shruti · talam · direct      → out

use std::any::Any;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use crate::dsp::fx::{reverb_impulse, Biquad, Compressor, Convolver, FilterType, Smoothed};
use crate::dsp::lehra::{Cmd, LehraDsp, Report, MAX_BLOCK};
use crate::dsp::voice::{Bus, Drone, OneShot, BUSES};

pub const SCOPE_LEN: usize = 256;

pub enum AudioCmd {
    Lehra(Cmd),
    Shot(Box<OneShot>),
    DroneStart(Box<Drone>),
    DroneSa { id: u32, hz: f64 },
    DroneStop { id: u32, fade: f64 },
    BusGain(Bus, f32),
    LehraGain(f32),
    TanpuraGain(f32),
    Fx { bass_db: f32, treble_db: f32, wet: f32, dry: f32 },
    /// Start (Some) or stop (None) copying the lehra mix out, for recording.
    Tap(Option<rtrb::Producer<f32>>),
    /// Play a recorded take from `from` (samples at the output rate), or stop.
    Take(Option<(Arc<Vec<f32>>, usize)>),
}

pub enum AudioReport {
    Lehra(Report),
    Garbage(Box<dyn Any + Send>),
}

/// State the UI reads without locking the audio thread.
pub struct SharedClock {
    /// Stream frame of the next block to render (Web Audio's currentTime × sr).
    pub frame: AtomicI64,
    /// Estimated output latency in frames.
    pub latency: AtomicU32,
    pub take_pos: AtomicI64,
    pub take_playing: AtomicBool,
    pub scope: Mutex<[f32; SCOPE_LEN]>,
    /// When the last callback started and the stream frame it began at
    /// (for getOutputTimestamp-style timing between blocks).
    pub stamp: Mutex<Option<(std::time::Instant, i64)>>,
}

impl SharedClock {
    pub fn new() -> Self {
        SharedClock {
            frame: AtomicI64::new(0),
            latency: AtomicU32::new(0),
            take_pos: AtomicI64::new(0),
            take_playing: AtomicBool::new(false),
            scope: Mutex::new([0.0; SCOPE_LEN]),
            stamp: Mutex::new(None),
        }
    }
}

pub struct Graph {
    sr: f64,
    lehra: LehraDsp,
    lehra_gain: Smoothed,
    tanpura_gain: Smoothed,
    bus_gain: [Smoothed; BUSES],
    bass: Biquad,
    treble: Biquad,
    bass_db: Smoothed,
    treble_db: Smoothed,
    conv: Convolver,
    conv_active: bool,
    wet: Smoothed,
    dry: Smoothed,
    comp: Compressor,
    limiter: Compressor,
    shots: Vec<OneShot>,
    drones: Vec<Drone>,
    take: Option<(Arc<Vec<f32>>, usize)>,
    tap: Option<rtrb::Producer<f32>>,
    buf_l: Vec<f32>,
    buf_t: Vec<f32>,
    bus: Vec<Vec<f32>>,
    scope: [f32; SCOPE_LEN],
    scope_pos: usize,
    frame: i64,
    pub cmds: rtrb::Consumer<AudioCmd>,
    pub reports: rtrb::Producer<AudioReport>,
    pub shared: Arc<SharedClock>,
}

impl Graph {
    pub fn new(sr: f64, cmds: rtrb::Consumer<AudioCmd>, reports: rtrb::Producer<AudioReport>, shared: Arc<SharedClock>) -> Self {
        let sm = |v: f32| Smoothed::new(v, 0.02, sr);
        Graph {
            sr,
            lehra: LehraDsp::new(sr),
            lehra_gain: sm(0.8),
            tanpura_gain: sm(0.5),
            bus_gain: [sm(0.6), sm(0.8), sm(0.9), sm(0.7), sm(0.8), sm(1.0)],
            bass: Biquad::new(FilterType::Lowshelf, sr, 200.0, 1.0, 0.0),
            treble: Biquad::new(FilterType::Highshelf, sr, 3000.0, 1.0, 0.0),
            bass_db: sm(0.0),
            treble_db: sm(0.0),
            conv: Convolver::new(&reverb_impulse(sr), sr),
            conv_active: false,
            wet: sm(0.0),
            dry: sm(1.0),
            comp: Compressor::new(sr, -15.0, 20.0, 10.0, 0.005, 0.1),
            limiter: Compressor::new(sr, -8.0, 6.0, 12.0, 0.002, 0.12),
            shots: Vec::with_capacity(256),
            drones: Vec::with_capacity(8),
            take: None,
            tap: None,
            buf_l: vec![0.0; MAX_BLOCK],
            buf_t: vec![0.0; MAX_BLOCK],
            bus: vec![vec![0.0; MAX_BLOCK]; BUSES],
            scope: [0.0; SCOPE_LEN],
            scope_pos: 0,
            frame: 0,
            cmds,
            reports,
            shared,
        }
    }

    fn report(&mut self, r: AudioReport) {
        // A full queue means the UI is not reading: dropping a report is harmless.
        let _ = self.reports.push(r);
    }

    fn drain_commands(&mut self) {
        let now = self.frame as f64 / self.sr;
        while let Ok(cmd) = self.cmds.pop() {
            match cmd {
                AudioCmd::Lehra(c) => {
                    let mut out = Vec::new();
                    self.lehra.handle(c, &mut |r| out.push(r));
                    for r in out {
                        self.report(AudioReport::Lehra(r));
                    }
                }
                AudioCmd::Shot(s) => self.shots.push(*s),
                AudioCmd::DroneStart(d) => self.drones.push(*d),
                AudioCmd::DroneSa { id, hz } => {
                    for d in self.drones.iter_mut().filter(|d| d.id == id && d.end.is_none()) {
                        d.sa.target = hz as f32;
                    }
                }
                AudioCmd::DroneStop { id, fade } => {
                    for d in self.drones.iter_mut().filter(|d| d.id == id && d.end.is_none()) {
                        d.fade_out(now, fade);
                    }
                }
                AudioCmd::BusGain(b, g) => self.bus_gain[b as usize].target = g,
                AudioCmd::LehraGain(g) => self.lehra_gain.target = g,
                AudioCmd::TanpuraGain(g) => self.tanpura_gain.target = g,
                AudioCmd::Fx { bass_db, treble_db, wet, dry } => {
                    self.bass_db.target = bass_db;
                    self.treble_db.target = treble_db;
                    self.wet.target = wet;
                    self.dry.target = dry;
                    if wet > 0.0 && !self.conv_active {
                        self.conv.reset();
                        self.conv_active = true;
                    }
                }
                AudioCmd::Tap(p) => {
                    if let Some(old) = std::mem::replace(&mut self.tap, p) {
                        self.report(AudioReport::Garbage(Box::new(old)));
                    }
                }
                AudioCmd::Take(t) => {
                    if let Some(old) = std::mem::replace(&mut self.take, t) {
                        self.report(AudioReport::Garbage(Box::new(old.0)));
                    }
                    self.shared.take_playing.store(self.take.is_some(), Ordering::Relaxed);
                }
            }
        }
    }

    fn collect_garbage(&mut self) {
        while let Some(r) = self.lehra.garbage.pop() {
            self.report(AudioReport::Garbage(Box::new(r)));
        }
        while let Some(d) = self.lehra.garbage_drones.pop() {
            self.report(AudioReport::Garbage(Box::new(d)));
        }
    }

    /// Fill an interleaved output buffer with `channels` channels.
    pub fn process(&mut self, out: &mut [f32], channels: usize) {
        self.drain_commands();
        let frames = out.len() / channels.max(1);
        let mut done = 0;
        while done < frames {
            let n = (frames - done).min(MAX_BLOCK);
            let block = &mut out[done * channels..(done + n) * channels];
            self.render_block(block, n, channels);
            done += n;
        }
        self.collect_garbage();
        self.shared.frame.store(self.frame, Ordering::Release);
        if let Ok(mut s) = self.shared.scope.try_lock() {
            let p = self.scope_pos;
            for i in 0..SCOPE_LEN {
                s[i] = self.scope[(p + i) % SCOPE_LEN];
            }
        }
    }

    fn render_block(&mut self, out: &mut [f32], n: usize, channels: usize) {
        let sr = self.sr;
        let t0 = self.frame as f64 / sr;
        let (l, t) = (&mut self.buf_l[..n], &mut self.buf_t[..n]);
        let mut reps: Vec<Report> = Vec::new();
        self.lehra.render(l, t, self.frame, &mut |r| reps.push(r));
        for r in reps {
            let _ = self.reports.push(AudioReport::Lehra(r));
        }

        // Shelf gains follow their sliders smoothly (re-designed per block).
        for _ in 0..n {
            self.bass_db.next();
            self.treble_db.next();
        }
        self.bass.set_gain(self.bass_db.current as f64);
        self.treble.set_gain(self.treble_db.current as f64);

        for b in &mut self.bus {
            b[..n].fill(0.0);
        }
        let mut i = 0;
        while i < self.shots.len() {
            let s = &mut self.shots[i];
            let alive = s.render(&mut self.bus[s.bus as usize][..n], t0, sr);
            if alive {
                i += 1;
            } else {
                self.shots.swap_remove(i);
            }
        }
        let mut i = 0;
        while i < self.drones.len() {
            let d = &mut self.drones[i];
            let alive = d.render(&mut self.bus[d.bus as usize][..n], t0, sr);
            if alive {
                i += 1;
            } else {
                let d = self.drones.swap_remove(i);
                let _ = self.reports.push(AudioReport::Garbage(Box::new(d)));
            }
        }
        if let Some((buf, pos)) = &mut self.take {
            let direct = &mut self.bus[Bus::Direct as usize];
            for x in direct[..n].iter_mut() {
                if *pos < buf.len() {
                    *x += buf[*pos];
                    *pos += 1;
                }
            }
            self.shared.take_pos.store(*pos as i64, Ordering::Relaxed);
            if *pos >= buf.len() {
                self.shared.take_playing.store(false, Ordering::Relaxed);
            }
        }

        let reverb_on = self.conv_active;
        for i in 0..n {
            // Lehra chain
            let x = self.buf_l[i] * self.lehra_gain.next() + self.buf_t[i] * self.tanpura_gain.next();
            let x = self.treble.process(self.bass.process(x));
            let dry = self.dry.next();
            let wet = self.wet.next();
            let (mut cl, mut cr) = (x * dry, x * dry);
            if reverb_on {
                let (wl, wr) = self.conv.process(x);
                cl += wl * wet;
                cr += wr * wet;
            }
            let (ll, lr) = self.comp.process(cl, cr);
            let mono = 0.5 * (ll + lr);
            self.scope[self.scope_pos] = mono;
            self.scope_pos = (self.scope_pos + 1) % SCOPE_LEN;
            if let Some(tap) = &mut self.tap {
                let _ = tap.push(mono);
            }

            // Buses
            let mut sum = 0.0f32;
            for b in 0..BUSES {
                let g = self.bus_gain[b].next();
                if b == Bus::Notation as usize {
                    continue;
                }
                sum += self.bus[b][i] * g;
            }
            let ng = self.bus_gain[Bus::Notation as usize].current;
            let (nl, _) = self.limiter.process(self.bus[Bus::Notation as usize][i] * ng, 0.0);
            let (outl, outr) = (ll + sum + nl, lr + sum + nl);

            let frame = &mut out[i * channels..(i + 1) * channels];
            match channels {
                1 => frame[0] = 0.5 * (outl + outr),
                _ => {
                    frame[0] = outl;
                    frame[1] = outr;
                    for c in frame.iter_mut().skip(2) {
                        *c = 0.0;
                    }
                }
            }
        }
        if reverb_on && self.wet.target == 0.0 && self.wet.current < 1e-4 {
            self.conv_active = false;
        }
        self.frame += n as i64;
    }
}
