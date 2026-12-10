//! What every page shares: the audio output, the lehra engine, the store,
//! the decoded sounds and the toasts.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use iced::Task;

use crate::app::{Message, Once};
use crate::audio::graph::AudioCmd;
use crate::audio::output::AudioOut;
use crate::catalogue::Taal;
use crate::dsp::lehra::Raag;
use crate::lehra::engine::{load_raag, raag_key, Engine};
use crate::lehra::sounds::{build_drone, load_clicks, ClickSounds, TanpuraLoop};
use crate::store::Store;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Page {
    Home,
    Hindustani,
    Lehra,
    Carnatic,
    Notation,
    Games,
    Progress,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Success,
    Error,
}

#[derive(Clone, Debug)]
pub struct Toast {
    pub id: u64,
    pub text: String,
    pub kind: ToastKind,
    pub until: Instant,
}

/// Who is waiting for a raag to finish loading.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Waiter {
    LehraPlay(u64),
    LehraSwitch(u64),
    Preload,
    Sam(u64),
}

pub struct Ctx {
    pub audio: Option<AudioOut>,
    pub audio_error: Option<String>,
    pub engine: Engine,
    pub store: Store,
    pub clicks: Option<Arc<ClickSounds>>,
    clicks_loading: bool,
    pub drones: HashMap<String, Arc<TanpuraLoop>>,
    drones_loading: HashSet<String>,
    pub raag_waiters: HashMap<u64, Vec<Waiter>>,
    pub toasts: Vec<Toast>,
    toast_id: u64,
    pub page: Page,
}

/// Run `f` on tokio's blocking pool.
pub async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    tokio::task::spawn_blocking(f).await.expect("worker thread panicked")
}

impl Ctx {
    pub fn new(store: Store) -> Ctx {
        Ctx {
            audio: None,
            audio_error: None,
            engine: Engine::new(48000.0),
            store,
            clicks: None,
            clicks_loading: false,
            drones: HashMap::new(),
            drones_loading: HashSet::new(),
            raag_waiters: HashMap::new(),
            toasts: Vec::new(),
            toast_id: 0,
            page: Page::Home,
        }
    }

    /// Open the output on first use (the web app's ensureAudio).
    pub fn ensure_audio(&mut self) -> bool {
        if self.audio.is_some() {
            return true;
        }
        match AudioOut::open() {
            Ok(out) => {
                self.engine = Engine::new(out.sr);
                self.audio = Some(out);
                self.audio_error = None;
                true
            }
            Err(e) => {
                let msg = format!("Couldn't open the speakers: {e}");
                self.toast(&msg, ToastKind::Error);
                self.audio_error = Some(msg);
                false
            }
        }
    }

    pub fn sr(&self) -> f64 {
        self.audio.as_ref().map_or(48000.0, |a| a.sr)
    }

    /// The stream time of the next block (Web Audio's currentTime).
    pub fn now(&self) -> f64 {
        self.audio.as_ref().map_or(0.0, AudioOut::now)
    }

    /// The stream time being heard at `at`.
    pub fn heard_at(&self, at: Instant) -> f64 {
        self.audio.as_ref().map_or(0.0, |a| a.heard_at(at))
    }

    pub fn latency(&self) -> f64 {
        self.audio.as_ref().map_or(0.0, AudioOut::latency)
    }

    pub fn send(&mut self, cmd: AudioCmd) {
        if let Some(a) = &mut self.audio {
            a.send(cmd);
        }
    }

    pub fn toast(&mut self, text: &str, kind: ToastKind) {
        let dur = if kind == ToastKind::Error { 6000 } else { 3500 };
        self.toast_for(text, kind, Duration::from_millis(dur));
    }

    pub fn toast_for(&mut self, text: &str, kind: ToastKind, dur: Duration) {
        let until = Instant::now() + dur;
        if let Some(t) = self.toasts.iter_mut().find(|t| t.text == text) {
            t.until = until;
            return;
        }
        self.toast_id += 1;
        self.toasts.push(Toast { id: self.toast_id, text: text.to_string(), kind, until });
        while self.toasts.len() > 3 {
            self.toasts.remove(0);
        }
    }

    pub fn expire_toasts(&mut self) {
        let now = Instant::now();
        self.toasts.retain(|t| t.until > now);
    }

    pub fn dismiss_toast(&mut self, id: u64) {
        self.toasts.retain(|t| t.id != id);
    }

    // ── Loading ──────────────────────────────────────────────────────

    /// The engine id of a raag, loading it if needed; `waiter` hears about it
    /// through Message::RaagLoaded (at once if it's already loaded).
    pub fn request_raag(&mut self, waiter: Waiter, file: &str, taal: &Taal, tuning: f64) -> (u64, Task<Message>) {
        let key = raag_key(file, taal);
        let id = self.engine.id_for(&key);
        if self.engine.is_loaded(id) {
            return (id, Task::done(Message::RaagReady(id, waiter, Ok(()))));
        }
        let waiting = self.raag_waiters.entry(id).or_default();
        let first = waiting.is_empty();
        waiting.push(waiter);
        if !first {
            return (id, Task::none());
        }
        let (file, beats, tempos, sr) = (file.to_string(), taal.beats, taal.tempos.clone(), self.sr());
        let task = Task::perform(blocking(move || load_raag(id, &file, beats, &tempos, tuning, sr).map(Once::new)), move |r| {
            Message::RaagLoaded(id, r.map_err(Arc::from))
        });
        (id, task)
    }

    /// A raag finished decoding: give it to the engine and return its waiters.
    pub fn raag_loaded(&mut self, id: u64, result: Result<Once<Raag>, Arc<str>>) -> (Vec<Waiter>, Result<(), Arc<str>>) {
        let waiters = self.raag_waiters.remove(&id).unwrap_or_default();
        match result {
            Ok(raag) => {
                if let (Some(out), Some(raag)) = (&mut self.audio, raag.take()) {
                    self.engine.insert(out, raag);
                }
                (waiters, Ok(()))
            }
            Err(e) => (waiters, Err(e)),
        }
    }

    pub fn request_clicks(&mut self) -> Task<Message> {
        if self.clicks.is_some() || self.clicks_loading {
            return Task::none();
        }
        self.clicks_loading = true;
        let sr = self.sr();
        Task::perform(blocking(move || load_clicks(sr)), |r| Message::ClicksLoaded(r.map(Arc::new).map_err(Arc::from)))
    }

    pub fn clicks_loaded(&mut self, r: Result<Arc<ClickSounds>, Arc<str>>) {
        self.clicks_loading = false;
        match r {
            Ok(c) => self.clicks = Some(c),
            Err(e) => eprintln!("metronome sounds: {e}"),
        }
    }

    pub fn clicks_pending(&self) -> bool {
        self.clicks_loading
    }

    pub fn request_drone(&mut self, key: &str) -> Task<Message> {
        if self.drones.contains_key(key) || self.drones_loading.contains(key) {
            return Task::none();
        }
        self.drones_loading.insert(key.to_string());
        let (k, sr) = (key.to_string(), self.sr());
        let k2 = k.clone();
        Task::perform(blocking(move || build_drone(&k, sr)), move |r| Message::DroneLoaded(k2.clone(), r.map(Arc::new).map_err(Arc::from)))
    }

    pub fn drone_loaded(&mut self, key: &str, r: &Result<Arc<TanpuraLoop>, Arc<str>>) {
        self.drones_loading.remove(key);
        if let Ok(d) = r {
            self.drones.insert(key.to_string(), d.clone());
        }
    }

    pub fn drone_pending(&self, key: &str) -> bool {
        self.drones_loading.contains(key)
    }
}
