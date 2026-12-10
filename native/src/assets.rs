//! Where the audio assets are: an `assets` folder next to the executable
//! (the installed app), native/assets while developing, or macOS Resources.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

fn locate() -> Option<PathBuf> {
    if let Ok(dir) = std::env::var("SWARALAYA_ASSETS") {
        return Some(PathBuf::from(dir));
    }
    let exe = std::env::current_exe().ok()?;
    let mut dir = exe.parent().map(Path::to_path_buf);
    while let Some(d) = dir {
        for candidate in [d.join("assets"), d.join("Resources").join("assets")] {
            if candidate.join("Metronome.aac").is_file() {
                return Some(candidate);
            }
        }
        dir = d.parent().map(Path::to_path_buf);
    }
    None
}

pub fn dir() -> Option<&'static Path> {
    static DIR: OnceLock<Option<PathBuf>> = OnceLock::new();
    DIR.get_or_init(locate).as_deref()
}

/// The bytes of an asset, e.g. `read("Metronome.aac")`.
pub fn read(name: &str) -> Result<Vec<u8>, String> {
    let dir = dir().ok_or("The app's audio files are missing (no assets folder next to the program).")?;
    let path = dir.join(name);
    std::fs::read(&path).map_err(|e| format!("Couldn't read {}: {e}", path.display()))
}

/// Decode an asset to mono PCM at `sr` (what decodeAudioData did for the web app).
pub fn decode_at(name: &str, sr: f64) -> Result<Vec<f32>, String> {
    let bytes = read(name)?;
    let ext = name.rsplit('.').next().unwrap_or("");
    let d = crate::audio::decode::decode(bytes, ext)?;
    Ok(crate::dsp::sinc::convert_rate(&d.pcm, d.sample_rate, sr.round() as u32))
}
