//! The application: messages, state, update, subscriptions.

use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use iced::keyboard::{self, key::Named, Key};
use iced::{window, Element, Subscription, Task};

use crate::ctx::{Ctx, Page, Waiter};
use crate::dsp::lehra::Raag;
use crate::lehra::sounds::{ClickSounds, TanpuraLoop};
use crate::lehra::{self, Lehra};
use crate::store::Store;
use crate::{carnatic, games, notation, riyaz, tuner_ui, ui};

/// A value handed over once through a cloneable message.
pub struct Once<T>(Arc<Mutex<Option<T>>>);

impl<T> Once<T> {
    pub fn new(v: T) -> Self {
        Once(Arc::new(Mutex::new(Some(v))))
    }
    pub fn take(&self) -> Option<T> {
        self.0.lock().ok().and_then(|mut v| v.take())
    }
}

impl<T> Clone for Once<T> {
    fn clone(&self) -> Self {
        Once(self.0.clone())
    }
}

impl<T> std::fmt::Debug for Once<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Once(..)")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Modal {
    Shortcuts,
    Presets,
    Fx,
    Tuner,
    Stats,
    NotationHelp,
    NotationLibrary,
    About,
    QuitConfirm,
}

#[derive(Clone, Debug)]
pub enum Message {
    Tick(Instant),
    #[cfg(windows)]
    MediaWindow(usize),
    Key(keyboard::Event),
    Nav(Page),
    OpenModal(Modal),
    CloseModal,
    DismissToast(u64),
    Lehra(lehra::Msg),
    Carnatic(carnatic::Msg),
    Games(games::Msg),
    Notation(notation::Msg),
    Tuner(tuner_ui::Msg),
    GoalInput(String),
    GoalSubmit,
    RaagLoaded(u64, Result<Once<Raag>, Arc<str>>),
    RaagReady(u64, Waiter, Result<(), Arc<str>>),
    ClicksLoaded(Result<Arc<ClickSounds>, Arc<str>>),
    DroneLoaded(String, Result<Arc<TanpuraLoop>, Arc<str>>),
    ToggleFullscreen,
    CloseRequested(window::Id),
    Quit(bool),
    OpenUrl(&'static str),
    /// Open or close a collapsible section (laya trainer, practice timer, recorder, export).
    ToggleBox(&'static str),
    /// The mini player's title: back to the top of the Lehra page.
    LehraTop,
    Noop,
}

pub struct App {
    #[cfg(windows)]
    media: Option<crate::media::Media>,
    #[cfg(windows)]
    media_hwnd: usize,
    #[cfg(windows)]
    media_failed: bool,
    pub ctx: Ctx,
    pub lehra: Lehra,
    pub carnatic: carnatic::Carnatic,
    pub games: games::Games,
    pub notation: notation::Notation,
    pub tuner: tuner_ui::TunerUi,
    pub modal: Option<Modal>,
    pub goal_text: String,
    pub fullscreen: bool,
    /// the collapsible sections that are open
    pub open: HashSet<&'static str>,
    window: Option<window::Id>,
    pub started: Instant,
    pub last_frame: Instant,
}

impl App {
    pub fn boot() -> (App, Task<Message>) {
        Self::with_store(Store::open())
    }

    pub fn with_store(store: Store) -> (App, Task<Message>) {
        let mut ctx = Ctx::new(store);
        let mut lehra = Lehra::new();
        let restore = lehra.restore(&mut ctx);
        let carnatic = carnatic::Carnatic::new(&ctx);
        let games = games::Games::new(&ctx);
        let notation = notation::Notation::new(&ctx);
        let goal_text = riyaz::goal_minutes(&ctx.store).to_string();
        let app = App {
            #[cfg(windows)]
            media: None,
            #[cfg(windows)]
            media_hwnd: 0,
            #[cfg(windows)]
            media_failed: false,
            ctx,
            lehra,
            carnatic,
            games,
            notation,
            tuner: tuner_ui::TunerUi::new(),
            modal: None,
            goal_text,
            fullscreen: false,
            open: HashSet::new(),
            window: None,
            started: Instant::now(),
            last_frame: Instant::now(),
        };
        #[cfg(windows)]
        let media = window::latest().then(|id| match id {
            Some(id) => window::run(id, |window| {
                use iced::window::raw_window_handle::RawWindowHandle;
                match window.window_handle().map(|h| h.as_raw()) {
                    Ok(RawWindowHandle::Win32(h)) => h.hwnd.get() as usize,
                    _ => 0,
                }
            }).map(Message::MediaWindow),
            None => Task::none(),
        });
        #[cfg(not(windows))]
        let media = Task::none();
        (app, Task::batch([restore, media]))
    }

    /// Anything moving on screen (needs ~60 fps).
    fn animating(&self) -> bool {
        self.lehra.is_playing
            || self.lehra.is_adjusting_tempo()
            || self.lehra.loading
            || self.lehra.rec.is_recording()
            || self.lehra.rec.playing.is_some()
            || self.lehra.export.is_running()
            || self.carnatic.animating()
            || self.games.animating()
            || self.notation.animating()
            || (self.modal == Some(Modal::Tuner) && self.tuner.is_listening())
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let tick = if self.animating() { Duration::from_millis(16) } else { Duration::from_millis(250) };
        Subscription::batch([
            iced::time::every(tick).map(Message::Tick),
            keyboard::listen().map(Message::Key),
            window::close_requests().map(Message::CloseRequested),
        ])
    }

    pub fn title(&self) -> String {
        match self.ctx.page {
            Page::Home => "Swaralaya".into(),
            Page::Lehra | Page::Hindustani => match &self.lehra.raag {
                Some(r) if self.lehra.is_playing => format!("{r} · Lehra Player · Swaralaya"),
                _ => "Lehra Player · Swaralaya".into(),
            },
            Page::Carnatic => "Carnatic Practice · Swaralaya".into(),
            Page::Notation => "Notation · Swaralaya".into(),
            Page::Games => "Games · Swaralaya".into(),
            Page::Progress => "Progress · Swaralaya".into(),
        }
    }

    fn leave(&mut self, from: Page) -> Task<Message> {
        match from {
            Page::Lehra | Page::Hindustani => return self.lehra.leave(&mut self.ctx),
            Page::Carnatic => self.carnatic.leave(&mut self.ctx),
            Page::Games => self.games.leave(&mut self.ctx),
            Page::Notation => self.notation.leave(&mut self.ctx),
            _ => {}
        }
        Task::none()
    }

    pub fn update(&mut self, msg: Message) -> Task<Message> {
        self.games.sa = self.lehra.pitch_hz;
        self.notation.sa = self.lehra.pitch_hz;
        self.notation.bpm = self.lehra.bpm;
        match msg {
            #[cfg(windows)]
            Message::MediaWindow(hwnd) => { self.media_hwnd = hwnd; Task::none() }
            Message::Tick(now) => {
                self.last_frame = now;
                self.ctx.expire_toasts();
                let mut tasks = vec![self.lehra.tick(&mut self.ctx)];
                #[cfg(windows)]
                {
                    if !self.lehra.media_output || !matches!(self.ctx.page, Page::Lehra | Page::Hindustani) {
                        self.media = None;
                        self.media_failed = false;
                    } else if self.media.is_none() && self.media_hwnd != 0 && !self.media_failed {
                        match crate::media::Media::new(self.media_hwnd) {
                            Ok(media) => self.media = Some(media),
                            Err(e) => {
                                self.media_failed = true;
                                self.ctx.toast(&format!("System media controls unavailable: {e}"), crate::ctx::ToastKind::Error);
                            }
                        }
                    }
                    if let Some(media) = self.media.as_mut() {
                        for command in media.commands() {
                            tasks.push(self.lehra.update(command, &mut self.ctx));
                        }
                        if let Err(e) = media.sync(self.lehra.raag.as_deref().unwrap_or("Lehra Player"), self.lehra.is_playing, self.lehra.status != "Paused") {
                            self.ctx.toast(&format!("System media controls unavailable: {e}"), crate::ctx::ToastKind::Error);
                            self.media = None;
                            self.media_failed = true;
                        }
                    }
                }
                tasks.push(self.carnatic.tick(&mut self.ctx));
                tasks.push(self.games.tick(&mut self.ctx));
                tasks.push(self.notation.tick(&mut self.ctx));
                if self.modal == Some(Modal::Tuner) {
                    self.tuner.tick();
                }
                self.ctx.store.flush_if_due();
                Task::batch(tasks)
            }
            Message::Key(ev) => self.on_key(ev),
            Message::Nav(page) => {
                let mut left = Task::none();
                if page != self.ctx.page {
                    let from = self.ctx.page;
                    // the Hindustani hub and the Lehra page share the player
                    let same = matches!((from, page), (Page::Hindustani, Page::Lehra) | (Page::Lehra, Page::Hindustani));
                    if !same {
                        left = self.leave(from);
                    }
                    self.ctx.page = page;
                    if page == Page::Progress || page == Page::Home {
                        self.goal_text = riyaz::goal_minutes(&self.ctx.store).to_string();
                    }
                }
                self.modal = None;
                Task::batch([left, iced::widget::operation::snap_to(ui::PAGE_SCROLL, iced::widget::operation::RelativeOffset::START)])
            }
            Message::OpenModal(m) => {
                if m == Modal::Stats {
                    self.goal_text = riyaz::goal_minutes(&self.ctx.store).to_string();
                }
                if m == Modal::Tuner {
                    let sa = match self.ctx.page {
                        Page::Carnatic => self.carnatic.sa_hz(),
                        _ => self.lehra.pitch_hz,
                    };
                    self.tuner.open(sa, &self.ctx);
                }
                self.modal = Some(m);
                Task::none()
            }
            Message::CloseModal => {
                if self.modal == Some(Modal::Tuner) {
                    self.tuner.close();
                }
                self.modal = None;
                Task::none()
            }
            Message::DismissToast(id) => {
                self.ctx.dismiss_toast(id);
                Task::none()
            }
            Message::Lehra(m) => self.lehra.update(m, &mut self.ctx),
            Message::Carnatic(m) => self.carnatic.update(m, &mut self.ctx),
            Message::Games(m) => self.games.update(m, &mut self.ctx),
            Message::Notation(m) => self.notation.update(m, &mut self.ctx),
            Message::Tuner(m) => self.tuner.update(m, &mut self.ctx),
            Message::GoalInput(s) => {
                self.goal_text = s.chars().filter(char::is_ascii_digit).take(3).collect();
                Task::none()
            }
            Message::GoalSubmit => {
                if let Ok(v) = self.goal_text.parse::<u32>() {
                    riyaz::set_goal(&mut self.ctx.store, v);
                }
                self.goal_text = riyaz::goal_minutes(&self.ctx.store).to_string();
                Task::none()
            }
            Message::RaagLoaded(id, r) => {
                let (waiters, result) = self.ctx.raag_loaded(id, r);
                Task::batch(waiters.into_iter().map(|w| Task::done(Message::RaagReady(id, w, result.clone()))))
            }
            Message::RaagReady(id, waiter, result) => match waiter {
                Waiter::LehraPlay(_) | Waiter::LehraSwitch(_) => self.lehra.on_raag_ready(&mut self.ctx, id, waiter, result),
                Waiter::Sam(_) => self.games.on_raag_ready(&mut self.ctx, id, waiter, result),
                Waiter::Preload => Task::none(),
            },
            Message::ClicksLoaded(r) => {
                self.ctx.clicks_loaded(r);
                self.lehra.on_clicks_loaded(&mut self.ctx)
            }
            Message::DroneLoaded(key, r) => {
                self.ctx.drone_loaded(&key, &r);
                let ok = r.is_ok();
                if let Err(e) = &r {
                    self.ctx.toast(&format!("Couldn't build the tanpura: {e}"), crate::ctx::ToastKind::Error);
                }
                let a = self.lehra.on_drone_loaded(&mut self.ctx, &key, ok);
                let b = self.carnatic.on_drone_loaded(&mut self.ctx, &key, ok);
                Task::batch([a, b])
            }
            Message::ToggleFullscreen => {
                self.fullscreen = !self.fullscreen;
                let mode = if self.fullscreen { window::Mode::Fullscreen } else { window::Mode::Windowed };
                match self.window {
                    Some(id) => window::set_mode(id, mode),
                    None => window::latest().then(move |id| id.map_or(Task::none(), |id| window::set_mode(id, mode))),
                }
            }
            Message::CloseRequested(id) => {
                self.window = Some(id);
                if self.lehra.rec.unsaved() > 0 {
                    self.modal = Some(Modal::QuitConfirm);
                    return Task::none();
                }
                self.shutdown();
                iced::exit()
            }
            Message::Quit(really) => {
                if really {
                    self.shutdown();
                    iced::exit()
                } else {
                    self.modal = None;
                    Task::none()
                }
            }
            Message::OpenUrl(url) => {
                let _ = open::that_detached(url);
                Task::none()
            }
            Message::ToggleBox(id) => {
                if !self.open.remove(id) {
                    self.open.insert(id);
                }
                Task::none()
            }
            Message::LehraTop => {
                let nav = self.update(Message::Nav(Page::Lehra));
                Task::batch([nav, iced::widget::operation::snap_to(ui::PAGE_SCROLL, iced::widget::operation::RelativeOffset::START)])
            }
            Message::Noop => Task::none(),
        }
    }

    /// Save everything before the window closes.
    fn shutdown(&mut self) {
        self.lehra.checkpoint_riyaz(&mut self.ctx);
        self.lehra.save_settings(&mut self.ctx);
        self.carnatic.save(&mut self.ctx);
        self.notation.save(&mut self.ctx);
        self.ctx.store.flush();
    }

    fn on_key(&mut self, ev: keyboard::Event) -> Task<Message> {
        let keyboard::Event::KeyPressed { key, modifiers, repeat, .. } = ev else {
            if let keyboard::Event::KeyReleased { .. } = ev {
                return self.games.key_released(&mut self.ctx);
            }
            return Task::none();
        };
        // Text fields take their own keys; the shortcuts use no modifier but Shift.
        if modifiers.control() || modifiers.alt() || modifiers.logo() {
            if modifiers.control() && matches!(key.as_ref(), Key::Character("s")) && self.ctx.page == Page::Notation && self.modal.is_none() {
                return self.notation.update(notation::Msg::SaveQuick, &mut self.ctx);
            }
            if modifiers.control() && matches!(key.as_ref(), Key::Character("z") | Key::Character("y")) && self.ctx.page == Page::Notation {
                let redo = matches!(key.as_ref(), Key::Character("y")) || modifiers.shift();
                return self.notation.update(if redo { notation::Msg::Redo } else { notation::Msg::Undo }, &mut self.ctx);
            }
            return Task::none();
        }
        let name: String = match key.as_ref() {
            Key::Named(Named::Space) => "space".into(),
            Key::Named(Named::ArrowUp) => "up".into(),
            Key::Named(Named::ArrowDown) => "down".into(),
            Key::Named(Named::ArrowLeft) => "left".into(),
            Key::Named(Named::ArrowRight) => "right".into(),
            Key::Named(Named::Escape) => "escape".into(),
            Key::Named(Named::Enter) => "enter".into(),
            Key::Named(Named::F11) => "f11".into(),
            Key::Character(c) => c.to_lowercase(),
            _ => return Task::none(),
        };
        if name == "escape" {
            if self.modal.is_some() {
                return self.update(Message::CloseModal);
            }
            if self.fullscreen {
                return self.update(Message::ToggleFullscreen);
            }
            return Task::none();
        }
        if name == "f11" {
            return self.update(Message::ToggleFullscreen);
        }
        if self.modal.is_some() {
            return Task::none();
        }
        let shift = modifiers.shift();
        match name.as_str() {
            "?" | "/" if shift || name == "?" => return self.update(Message::OpenModal(Modal::Shortcuts)),
            _ => {}
        }
        match self.ctx.page {
            Page::Lehra | Page::Hindustani => {
                if !repeat && name == "f" {
                    return self.update(Message::ToggleFullscreen);
                }
                if !repeat && name == "/" && !shift {
                    return iced::widget::operation::focus(ui::LEHRA_SEARCH);
                }
                if !repeat && name == "r" {
                    return self.lehra.update(lehra::Msg::Rec(lehra::recorder::Msg::Toggle), &mut self.ctx);
                }
                self.lehra.shortcut(&mut self.ctx, &name, shift, repeat).unwrap_or_else(Task::none)
            }
            Page::Carnatic => self.carnatic.shortcut(&mut self.ctx, &name, shift, repeat),
            Page::Games => self.games.shortcut(&mut self.ctx, &name, shift, repeat),
            Page::Notation => self.notation.shortcut(&mut self.ctx, &name, shift, repeat),
            _ => Task::none(),
        }
    }

    pub fn view(&self) -> Element<'_, Message> {
        ui::view(self)
    }
}
