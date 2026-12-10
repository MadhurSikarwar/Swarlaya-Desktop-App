//! The output stream (cpal) and the UI thread's handle to it.

use std::sync::atomic::Ordering;
use std::sync::Arc;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SizedSample};

use super::graph::{AudioCmd, AudioReport, Graph, SharedClock};

pub struct AudioOut {
    pub sr: f64,
    tx: rtrb::Producer<AudioCmd>,
    rx: rtrb::Consumer<AudioReport>,
    pub shared: Arc<SharedClock>,
    _stream: cpal::Stream,
}

fn run<T>(device: &cpal::Device, config: cpal::StreamConfig, mut graph: Graph) -> Result<cpal::Stream, String>
where
    T: SizedSample + FromSample<f32>,
{
    let channels = config.channels as usize;
    let sr = config.sample_rate as f64;
    let mut scratch: Vec<f32> = Vec::new();
    let shared = graph.shared.clone();
    let stream = device
        .build_output_stream::<T, _, _>(
            config,
            move |data: &mut [T], info: &cpal::OutputCallbackInfo| {
                let started = std::time::Instant::now();
                if let Ok(mut st) = shared.stamp.try_lock() {
                    *st = Some((started, shared.frame.load(Ordering::Relaxed)));
                }
                let ts = info.timestamp();
                if let Some(lat) = ts.playback.checked_duration_since(ts.callback) {
                    shared.latency.store((lat.as_secs_f64() * sr) as u32, Ordering::Relaxed);
                }
                scratch.resize(data.len(), 0.0);
                graph.process(&mut scratch, channels);
                for (d, s) in data.iter_mut().zip(&scratch) {
                    *d = T::from_sample(s.clamp(-1.0, 1.0));
                }
            },
            |err| eprintln!("audio output error: {err}"),
            None,
        )
        .map_err(|e| e.to_string())?;
    Ok(stream)
}

impl AudioOut {
    pub fn open() -> Result<AudioOut, String> {
        let host = cpal::default_host();
        let device = host.default_output_device().ok_or("No audio output device was found.")?;
        let supported = device.default_output_config().map_err(|e| e.to_string())?;
        let format = supported.sample_format();
        let config: cpal::StreamConfig = supported.config();
        let sr = config.sample_rate as f64;
        let (tx, cmds) = rtrb::RingBuffer::<AudioCmd>::new(8192);
        let (reports, rx) = rtrb::RingBuffer::<AudioReport>::new(8192);
        let shared = Arc::new(SharedClock::new());
        let graph = Graph::new(sr, cmds, reports, shared.clone());
        let stream = match format {
            cpal::SampleFormat::F32 => run::<f32>(&device, config, graph),
            cpal::SampleFormat::I16 => run::<i16>(&device, config, graph),
            cpal::SampleFormat::U16 => run::<u16>(&device, config, graph),
            cpal::SampleFormat::I32 => run::<i32>(&device, config, graph),
            cpal::SampleFormat::F64 => run::<f64>(&device, config, graph),
            other => Err(format!("Unsupported output sample format {other:?}")),
        }?;
        stream.play().map_err(|e| e.to_string())?;
        Ok(AudioOut { sr, tx, rx, shared, _stream: stream })
    }

    pub fn send(&mut self, cmd: AudioCmd) {
        if let Err(rtrb::PushError::Full(_)) = self.tx.push(cmd) {
            eprintln!("audio command queue full");
        }
    }

    /// Web Audio's `currentTime`: the stream time of the next block.
    pub fn now(&self) -> f64 {
        self.shared.frame.load(Ordering::Acquire) as f64 / self.sr
    }

    /// The stream time being heard at `at` (Web Audio's getOutputTimestamp,
    /// extrapolated from the last callback), output latency included.
    pub fn heard_at(&self, at: std::time::Instant) -> f64 {
        let stamp = self.shared.stamp.lock().ok().and_then(|s| *s);
        let base = match stamp {
            Some((t, frame)) => {
                let since = if at >= t { (at - t).as_secs_f64() } else { -(t - at).as_secs_f64() };
                frame as f64 / self.sr + since
            }
            None => self.now(),
        };
        base - self.latency()
    }

    /// Output latency in seconds (what `outputLatency()` gave the web app).
    pub fn latency(&self) -> f64 {
        self.shared.latency.load(Ordering::Relaxed) as f64 / self.sr
    }

    /// Take the reports the audio thread produced; garbage is dropped here.
    pub fn poll(&mut self) -> Vec<crate::dsp::lehra::Report> {
        let mut out = Vec::new();
        while let Ok(r) = self.rx.pop() {
            match r {
                AudioReport::Lehra(r) => out.push(r),
                AudioReport::Garbage(g) => drop(g),
            }
        }
        out
    }

    pub fn scope(&self) -> [f32; super::graph::SCOPE_LEN] {
        *self.shared.scope.lock().unwrap()
    }
}
