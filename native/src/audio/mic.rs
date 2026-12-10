//! Microphone input (cpal): mono f32 samples into a lock-free ring.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::SizedSample;

pub struct Mic {
    pub sr: f64,
    pub rx: rtrb::Consumer<f32>,
    _stream: cpal::Stream,
}

fn run<T>(device: &cpal::Device, config: cpal::StreamConfig, mut tx: rtrb::Producer<f32>) -> Result<cpal::Stream, String>
where
    T: SizedSample,
    f32: cpal::FromSample<T>,
{
    let ch = config.channels.max(1) as usize;
    device
        .build_input_stream::<T, _, _>(
            config,
            move |data: &[T], _: &cpal::InputCallbackInfo| {
                for frame in data.chunks(ch) {
                    let s: f32 = frame.iter().map(|v| v.to_sample::<f32>()).sum::<f32>() / ch as f32;
                    let _ = tx.push(s);
                }
            },
            |err| eprintln!("microphone error: {err}"),
            None,
        )
        .map_err(|e| e.to_string())
}

impl Mic {
    pub fn open() -> Result<Mic, String> {
        let host = cpal::default_host();
        let device = host.default_input_device().ok_or("No microphone was found.")?;
        let supported = device.default_input_config().map_err(|e| format!("The microphone can't be opened ({e})."))?;
        let format = supported.sample_format();
        let config: cpal::StreamConfig = supported.config();
        let sr = config.sample_rate as f64;
        let (tx, rx) = rtrb::RingBuffer::<f32>::new((sr * 20.0) as usize);
        let stream = match format {
            cpal::SampleFormat::F32 => run::<f32>(&device, config, tx),
            cpal::SampleFormat::I16 => run::<i16>(&device, config, tx),
            cpal::SampleFormat::U16 => run::<u16>(&device, config, tx),
            cpal::SampleFormat::I32 => run::<i32>(&device, config, tx),
            other => Err(format!("Unsupported microphone sample format {other:?}")),
        }?;
        stream.play().map_err(|e| format!("The microphone can't be started ({e})."))?;
        Ok(Mic { sr, rx, _stream: stream })
    }

    /// Everything captured since the last call.
    pub fn drain(&mut self, out: &mut Vec<f32>) {
        let n = self.rx.slots();
        if n == 0 {
            return;
        }
        if let Ok(chunk) = self.rx.read_chunk(n) {
            let (a, b) = chunk.as_slices();
            out.extend_from_slice(a);
            out.extend_from_slice(b);
            chunk.commit_all();
        }
    }
}
