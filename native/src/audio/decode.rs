//! Decoding the bundled assets (ADTS AAC and WAV) to mono f32 with symphonia.

use std::io::Cursor;

use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

pub struct Decoded {
    /// The first channel, as the web app's `getChannelData(0)`.
    pub pcm: Vec<f32>,
    pub sample_rate: u32,
}

pub fn decode(bytes: Vec<u8>, ext: &str) -> Result<Decoded, String> {
    let mss = MediaSourceStream::new(Box::new(Cursor::new(bytes)), Default::default());
    let mut hint = Hint::new();
    hint.with_extension(ext);
    let mut format = symphonia::default::get_probe()
        .probe(&hint, mss, FormatOptions::default(), MetadataOptions::default())
        .map_err(|e| format!("unsupported audio ({e})"))?;
    let track = format.default_track(TrackType::Audio).ok_or("no audio track")?;
    let params = track.codec_params.as_ref().and_then(|p| p.audio()).ok_or("no audio parameters")?.clone();
    let track_id = track.id;
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(&params, &AudioDecoderOptions::default())
        .map_err(|e| format!("unsupported codec ({e})"))?;

    let mut pcm = Vec::new();
    let mut rate = params.sample_rate.unwrap_or(44100);
    let mut inter: Vec<f32> = Vec::new();
    loop {
        let packet = match format.next_packet() {
            Ok(Some(p)) => p,
            Ok(None) => break,
            Err(Error::IoError(_)) => break,
            Err(e) => return Err(format!("read error ({e})")),
        };
        if packet.track_id != track_id {
            continue;
        }
        match decoder.decode(&packet) {
            Ok(buf) => {
                let spec = buf.spec();
                rate = spec.rate();
                let ch = spec.channels().count().max(1);
                inter.resize(buf.samples_interleaved(), 0.0);
                buf.copy_to_slice_interleaved(&mut inter);
                pcm.extend(inter.iter().step_by(ch).copied());
            }
            Err(Error::DecodeError(_)) | Err(Error::IoError(_)) => continue,
            Err(e) => return Err(format!("decode error ({e})")),
        }
    }
    if pcm.is_empty() {
        return Err("no audio decoded".into());
    }
    Ok(Decoded { pcm, sample_rate: rate })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::segments::{count_adts_frames, priming_offset};

    fn asset(name: &str) -> Vec<u8> {
        std::fs::read(format!("{}/../web/assets/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
    }

    #[test]
    fn decodes_lehra_aac_with_expected_length() {
        let bytes = asset("Sarangi_Teentaal_Bhupali.aac");
        let frames = count_adts_frames(&bytes);
        assert!(frames > 0);
        let d = decode(bytes, "aac").unwrap();
        assert_eq!(d.sample_rate, 44100);
        let trimmed = frames as f64 * 1024.0 - d.pcm.len() as f64;
        println!("frames {frames} decoded {} trimmed {trimmed} offset {}", d.pcm.len(), priming_offset(d.pcm.len(), 44100.0, frames));
        assert!((0.0..=3072.0).contains(&trimmed));
        // Teentaal tempos: 40..320 → total length of the recorded cycles
        let total: f64 = [40.0, 50.0, 60.0, 75.0, 90.0, 120.0, 150.0, 180.0, 240.0, 320.0].iter().map(|b| 16.0 * 60.0 / b * 44100.0).sum();
        assert!((d.pcm.len() as f64 - total).abs() < 44100.0, "len {} vs {total}", d.pcm.len());
    }

    #[test]
    fn decodes_wav() {
        let d = decode(asset("tn1str20.wav"), "wav").unwrap();
        assert_eq!(d.sample_rate, 44100);
        assert!(d.pcm.len() > 44100 * 5);
    }
}
