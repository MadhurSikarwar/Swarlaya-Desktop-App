//! The swar tuner modal (tuner/tuner.js): the microphone feeds the YIN
//! detector, a steadied needle shows the nearest swar against the current
//! page's Sa. The microphone is never played back and nothing is recorded.

use std::time::Instant;

use iced::Task;

use crate::app::Message;
use crate::audio::mic::Mic;
use crate::ctx::{Ctx, Page};
use crate::tuner::{nearest_swar, LiveDetector, NeedleSmoother};

const MIN_CLARITY: f64 = 0.6;
pub const INTONATION_KEY: &str = "tuner_intonation";

#[derive(Clone, Debug)]
pub enum Msg {
    ToggleMic,
    Intonation(String),
}

struct Session {
    mic: Mic,
    detector: LiveDetector,
    smoother: NeedleSmoother,
    buf: Vec<f32>,
    last: f64,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Closeness {
    Good,
    Near,
    Far,
}

/// What the tuner shows.
#[derive(Clone, Debug, Default)]
pub struct Reading {
    pub swar: String,
    pub qualifier: String,
    pub octave: String,
    pub cents_text: String,
    pub hz_text: String,
    /// −50 … 50
    pub needle: f32,
    pub closeness: Option<Closeness>,
}

pub struct TunerUi {
    session: Option<Session>,
    epoch: Instant,
    pub sa: f64,
    pub carnatic: bool,
    pub just: bool,
    pub status: String,
    pub reading: Option<Reading>,
}

impl TunerUi {
    pub fn new() -> Self {
        TunerUi { session: None, epoch: Instant::now(), sa: 146.83, carnatic: false, just: true, status: String::new(), reading: None }
    }

    pub fn is_listening(&self) -> bool {
        self.session.is_some()
    }

    pub fn open(&mut self, sa: f64, ctx: &Ctx) {
        self.sa = sa;
        self.carnatic = ctx.page == Page::Carnatic;
        self.just = ctx.store.get_str(INTONATION_KEY).is_none_or(|v| v != "equal");
        self.reading = None;
    }

    pub fn close(&mut self) {
        self.session = None;
        self.reading = None;
        self.status.clear();
    }

    fn t(&self) -> f64 {
        self.epoch.elapsed().as_secs_f64()
    }

    pub fn update(&mut self, msg: Msg, ctx: &mut Ctx) -> Task<Message> {
        match msg {
            Msg::ToggleMic => {
                if self.session.is_some() {
                    self.close();
                } else {
                    match Mic::open() {
                        Ok(mic) => {
                            let detector = LiveDetector::new(mic.sr);
                            self.session = Some(Session { mic, detector, smoother: NeedleSmoother::default(), buf: Vec::new(), last: self.t() });
                            self.status = "Listening… sing or play a steady note.".into();
                        }
                        Err(e) => self.status = format!("Couldn't start the microphone: {e}"),
                    }
                }
            }
            Msg::Intonation(v) => {
                self.just = v != "equal";
                ctx.store.set(INTONATION_KEY, serde_json::Value::String(if self.just { "just".into() } else { "equal".into() }));
            }
        }
        Task::none()
    }

    pub fn tick(&mut self) {
        let t = self.t();
        let Some(s) = &mut self.session else { return };
        s.buf.clear();
        s.mic.drain(&mut s.buf);
        let smoother = &mut s.smoother;
        s.detector.feed(&s.buf, |d| {
            smoother.push((d.hz > 0.0 && d.clarity >= MIN_CLARITY).then(|| 1200.0 * d.hz.log2()), t);
        });
        let v = s.smoother.step(t, t - s.last);
        s.last = t;
        self.reading = v.map(|abs| self.read(abs));
    }

    fn read(&self, abs: f64) -> Reading {
        let hz = 2f64.powf(abs / 1200.0);
        let s = nearest_swar(hz, self.sa, self.just, self.carnatic);
        let octave = match s.octave {
            o if o < -1 => format!("mandra ×{}", -o),
            -1 => "mandra".into(),
            0 => "madhya".into(),
            1 => "taar".into(),
            o => format!("taar ×{o}"),
        };
        let off = s.cents.abs();
        Reading {
            swar: s.name.to_string(),
            qualifier: s.qualifier.to_string(),
            octave,
            cents_text: format!("{}{:.0}¢", if s.cents >= 0.0 { '+' } else { '−' }, off),
            hz_text: format!("{hz:.1} Hz"),
            needle: s.cents.clamp(-50.0, 50.0) as f32,
            closeness: Some(if off <= 10.0 {
                Closeness::Good
            } else if off <= 25.0 {
                Closeness::Near
            } else {
                Closeness::Far
            }),
        }
    }
}

impl Default for TunerUi {
    fn default() -> Self {
        Self::new()
    }
}
