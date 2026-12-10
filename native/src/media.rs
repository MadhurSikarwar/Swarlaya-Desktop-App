//! Windows system transport controls. Callbacks only enqueue commands; the UI
//! thread owns playback and the controls, and dropping this object detaches them.
use std::sync::mpsc::{self, Receiver};
use souvlaki::{MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, PlatformConfig};

pub struct Media {
    controls: MediaControls,
    events: Receiver<MediaControlEvent>,
    last: Option<(String, bool, bool)>,
}

impl Media {
    pub fn new(hwnd: usize) -> Result<Self, String> {
        let mut controls = MediaControls::new(PlatformConfig {
            dbus_name: "swaralaya", display_name: "Swaralaya",
            hwnd: Some(hwnd as *mut std::ffi::c_void),
        }).map_err(|e| e.to_string())?;
        let (tx, events) = mpsc::channel();
        controls.attach(move |event| { let _ = tx.send(event); }).map_err(|e| e.to_string())?;
        Ok(Self { controls, events, last: None })
    }

    pub fn commands(&self) -> Vec<crate::lehra::Msg> {
        self.events.try_iter().filter_map(|event| match event {
            MediaControlEvent::Play => Some(crate::lehra::Msg::MediaPlay),
            MediaControlEvent::Pause => Some(crate::lehra::Msg::MediaPause),
            MediaControlEvent::Toggle => Some(crate::lehra::Msg::TogglePlay),
            MediaControlEvent::Stop => Some(crate::lehra::Msg::Stop),
            _ => None,
        }).collect()
    }

    pub fn sync(&mut self, title: &str, playing: bool, stopped: bool) -> Result<(), String> {
        let state = (title.to_owned(), playing, stopped);
        if self.last.as_ref() == Some(&state) { return Ok(()); }
        self.controls.set_metadata(MediaMetadata { title: Some(title), artist: Some("Swaralaya"), ..Default::default() }).map_err(|e| e.to_string())?;
        self.controls.set_playback(if playing { MediaPlayback::Playing { progress: None } }
            else if stopped { MediaPlayback::Stopped } else { MediaPlayback::Paused { progress: None } }).map_err(|e| e.to_string())?;
        self.last = Some(state);
        Ok(())
    }
}
