//! Preparing decoded audio for the lehra engine: per-tempo loop segments and
//! drone loops. Port of the buffer helpers in engine.js.

/// The lehra .aac files carry 1640 samples (at 44.1 kHz) of AAC encoder
/// priming before the first recorded cycle.
pub const AAC_PRIMING_44K: f64 = 1640.0;
const AAC_FRAME: f64 = 1024.0;
const SEAM_XFADE_SEC: f64 = 0.025;
const TANPURA_LOOP_XFADE_SEC: f64 = 0.3;

/// Count ADTS frames, to know how many samples a priming-keeping decoder yields.
pub fn count_adts_frames(b: &[u8]) -> usize {
    let mut i = 0usize;
    let mut frames = 0usize;
    if b.len() > 10 && b[0] == 0x49 && b[1] == 0x44 && b[2] == 0x33 {
        i = 10
            + (((b[6] & 0x7f) as usize) << 21
                | ((b[7] & 0x7f) as usize) << 14
                | ((b[8] & 0x7f) as usize) << 7
                | (b[9] & 0x7f) as usize);
    }
    while i + 7 <= b.len() {
        if b[i] != 0xff || (b[i + 1] & 0xf6) != 0xf0 {
            return 0;
        }
        let len = (((b[i + 3] & 0x03) as usize) << 11) | ((b[i + 4] as usize) << 3) | ((b[i + 5] as usize) >> 5);
        if len < 7 {
            return 0;
        }
        frames += (b[i + 6] & 0x03) as usize + 1;
        i += len;
    }
    frames
}

/// Where the first recorded cycle starts in the decoded buffer, in samples at
/// `sample_rate`. Decoders that strip (some of) the priming shorten the
/// buffer by exactly that much.
pub fn priming_offset(decoded_len: usize, sample_rate: f64, adts_frames: usize) -> f64 {
    let mut trimmed = 0.0;
    if adts_frames > 0 {
        let decoded44 = decoded_len as f64 * 44100.0 / sample_rate;
        trimmed = adts_frames as f64 * AAC_FRAME - decoded44;
        if !(0.0..=3.0 * AAC_FRAME).contains(&trimmed) {
            trimmed = 0.0;
        }
    }
    (AAC_PRIMING_44K - trimmed) * sample_rate / 44100.0
}

/// One recorded tempo of a raag, as a padded circular buffer.
pub struct Segment {
    pub bpm: f64,
    pub len: usize,
    pub pre: usize,
    pub buf: Vec<f32>,
    pub dec: Vec<f32>,
}

fn bake_loop_seam(core: &mut [f32], pcm: &[f32], start: usize, len: usize, have: usize, x: usize, is_first: bool) {
    if x == 0 || have < 2 * x {
        return;
    }
    let s = start as isize - len as isize;
    if !is_first && s + have as isize - x as isize >= 0 {
        let x0 = have - x;
        for j in x0..have {
            let a = ((j - x0) as f64 + 0.5) / x as f64 * std::f64::consts::FRAC_PI_2;
            core[j] = (core[j] as f64 * a.cos() + pcm[(s + j as isize) as usize] as f64 * a.sin()) as f32;
        }
        for j in have..len {
            core[j] = pcm[(s + j as isize) as usize];
        }
    } else if have == len && start + len + x <= pcm.len() {
        for i in 0..x {
            let a = (i as f64 + 0.5) / x as f64 * std::f64::consts::FRAC_PI_2;
            core[i] = (pcm[start + len + i] as f64 * a.cos() + core[i] as f64 * a.sin()) as f32;
        }
    }
}

fn circular_pad(buf: &mut [f32], pad: usize, len: usize) {
    for i in 0..pad {
        let back = ((i as isize - pad as isize).rem_euclid(len as isize)) as usize;
        buf[i] = buf[pad + back];
        buf[pad + len + i] = buf[pad + (i % len)];
    }
}

fn decimate(buf: &[f32], dec: usize) -> Vec<f32> {
    let n = buf.len() / dec;
    (0..n)
        .map(|i| buf[i * dec..i * dec + dec].iter().sum::<f32>() / dec as f32)
        .collect()
}

/// Split decoded PCM into padded circular per-tempo loops (plus a decimated
/// copy for the coarse similarity search).
pub fn build_segments(pcm: &[f32], sr: f64, beats: u32, tempos: &[f64], offset: f64, pad: usize, dec: usize) -> Vec<Segment> {
    let mut segs = Vec::with_capacity(tempos.len());
    let mut t = offset;
    for &bpm in tempos {
        let exact = beats as f64 * 60.0 / bpm * sr;
        let start = t.round().max(0.0) as usize;
        let len = (exact.round() as usize).max(1);
        t += exact;

        let mut buf = vec![0.0f32; pad + len + pad];
        let to = pcm.len().min(start + len);
        if to > start {
            buf[pad..pad + (to - start)].copy_from_slice(&pcm[start..to]);
        }
        let have = to.saturating_sub(start);
        let x = (SEAM_XFADE_SEC * sr).round() as usize;
        bake_loop_seam(&mut buf[pad..pad + len], pcm, start, len, have, x, segs.is_empty());
        circular_pad(&mut buf, pad, len);
        let d = decimate(&buf, dec);
        segs.push(Segment { bpm, len, pre: pad, buf, dec: d });
    }
    segs
}

/// A seamless drone loop with circular padding each side.
pub struct DroneLoop {
    pub buf: Vec<f32>,
    pub loop_len: usize,
    pub pre: usize,
}

pub fn pad_loop(core: &[f32], pad: usize) -> DroneLoop {
    let len = core.len().max(1);
    let mut buf = vec![0.0f32; pad + len + pad];
    buf[pad..pad + core.len()].copy_from_slice(core);
    circular_pad(&mut buf, pad, len);
    DroneLoop { buf, loop_len: len, pre: pad }
}

/// Seamless drone loop: bake an equal-power crossfade of the tail into the head.
pub fn build_tanpura_loop(pcm: &[f32], sr: f64, pad: usize) -> DroneLoop {
    let x = ((TANPURA_LOOP_XFADE_SEC * sr).round() as usize).min(pcm.len() / 3);
    let loop_len = pcm.len() - x;
    let mut core = pcm[..loop_len].to_vec();
    for j in 0..x {
        let a = j as f64 / x as f64 * std::f64::consts::FRAC_PI_2;
        core[j] = (pcm[j] as f64 * a.sin() + pcm[loop_len + j] as f64 * a.cos()) as f32;
    }
    pad_loop(&core, pad)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn priming_offset_untouched_decoder() {
        // 100 frames, decoder kept everything: offset is the full priming.
        assert!((priming_offset(102400, 44100.0, 100) - 1640.0).abs() < 1e-9);
        // decoder stripped 1024 samples
        assert!((priming_offset(101376, 44100.0, 100) - 616.0).abs() < 1e-9);
    }

    #[test]
    fn segments_are_circular() {
        let pcm: Vec<f32> = (0..44100 * 4).map(|i| (i as f32 * 0.001).sin()).collect();
        let segs = build_segments(&pcm, 44100.0, 4, &[120.0], 0.0, 64, 4);
        let s = &segs[0];
        assert_eq!(s.len, 88200);
        assert_eq!(s.buf[0], s.buf[s.len]); // left pad mirrors the loop's end
        assert_eq!(s.buf[s.pre + s.len], s.buf[s.pre]);
    }
}
