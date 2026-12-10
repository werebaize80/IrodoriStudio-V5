use std::fs;
use std::path::Path;

pub const DEFAULT_WAVE_BARS: usize = 96;

struct WavFormat {
    audio_format: u16,
    channels: u16,
    sample_rate: u32,
    bits_per_sample: u16,
    data_start: usize,
    data_size: usize,
}

fn parse_wav(bytes: &[u8]) -> Option<WavFormat> {
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }
    let mut offset = 12_usize;
    let mut audio_format = None;
    let mut channels = 0_u16;
    let mut sample_rate = 0_u32;
    let mut bits_per_sample = 0_u16;
    while offset + 8 <= bytes.len() {
        let id = &bytes[offset..offset + 4];
        let size = u32::from_le_bytes(bytes[offset + 4..offset + 8].try_into().ok()?) as usize;
        let body = offset + 8;
        if id == b"fmt " && body + 16 <= bytes.len() {
            audio_format = Some(u16::from_le_bytes([bytes[body], bytes[body + 1]]));
            channels = u16::from_le_bytes([bytes[body + 2], bytes[body + 3]]);
            sample_rate = u32::from_le_bytes([
                bytes[body + 4],
                bytes[body + 5],
                bytes[body + 6],
                bytes[body + 7],
            ]);
            bits_per_sample = u16::from_le_bytes([bytes[body + 14], bytes[body + 15]]);
        } else if id == b"data" {
            let fmt = audio_format?;
            if channels == 0 || sample_rate == 0 || bits_per_sample == 0 {
                return None;
            }
            let available = bytes.len().saturating_sub(body);
            return Some(WavFormat {
                audio_format: fmt,
                channels,
                sample_rate,
                bits_per_sample,
                data_start: body,
                data_size: size.min(available),
            });
        }
        offset = body.saturating_add(size).saturating_add(size % 2);
    }
    None
}

pub fn wav_duration(bytes: &[u8]) -> Option<f64> {
    let wav = parse_wav(bytes)?;
    let bytes_per_second =
        wav.sample_rate as f64 * wav.channels as f64 * (wav.bits_per_sample as f64 / 8.0);
    if bytes_per_second <= 0.0 {
        return None;
    }
    Some(wav.data_size as f64 / bytes_per_second)
}

pub fn wav_peaks(bytes: &[u8], bars: usize) -> Vec<f32> {
    if bars == 0 {
        return Vec::new();
    }
    let Some(wav) = parse_wav(bytes) else {
        return Vec::new();
    };
    let bytes_per_sample = (wav.bits_per_sample / 8) as usize;
    let frame_size = bytes_per_sample * wav.channels as usize;
    if frame_size == 0 {
        return Vec::new();
    }
    let frames = wav.data_size / frame_size;
    if frames == 0 {
        return Vec::new();
    }
    let read_sample: fn(&[u8]) -> f32 = match (wav.audio_format, wav.bits_per_sample) {
        (1, 16) => |slice| {
            let value = i16::from_le_bytes([slice[0], slice[1]]);
            (value as f32 / 32768.0).abs()
        },
        (3, 32) => |slice| {
            let value = f32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]);
            if value.is_finite() {
                value.abs()
            } else {
                0.0
            }
        },
        _ => return Vec::new(),
    };
    let per_bar = (frames / bars).max(1);
    let step = (per_bar / 256).max(1);
    let mut peaks = Vec::with_capacity(bars);
    for bar in 0..bars {
        let start = (bar * frames) / bars;
        let end = (((bar + 1) * frames) / bars).max(start + 1).min(frames);
        let mut peak = 0.0_f32;
        let mut frame = start;
        while frame < end {
            let at = wav.data_start + frame * frame_size;
            if at + bytes_per_sample <= bytes.len() {
                peak = peak.max(read_sample(&bytes[at..at + bytes_per_sample]));
            }
            frame += step;
        }
        peaks.push(peak.min(1.0));
    }
    peaks
}

pub fn wav_peaks_from_path(path: &Path, bars: usize) -> Vec<f32> {
    fs::read(path)
        .map(|bytes| wav_peaks(&bytes, bars))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synthetic_pcm16_wav(sample_rate: u32, samples: &[i16]) -> Vec<u8> {
        let data_size = (samples.len() * 2) as u32;
        let mut buf = Vec::with_capacity(44 + data_size as usize);
        buf.extend_from_slice(b"RIFF");
        buf.extend_from_slice(&(36 + data_size).to_le_bytes());
        buf.extend_from_slice(b"WAVE");
        buf.extend_from_slice(b"fmt ");
        buf.extend_from_slice(&16_u32.to_le_bytes());
        buf.extend_from_slice(&1_u16.to_le_bytes());
        buf.extend_from_slice(&1_u16.to_le_bytes());
        buf.extend_from_slice(&sample_rate.to_le_bytes());
        buf.extend_from_slice(&(sample_rate * 2).to_le_bytes());
        buf.extend_from_slice(&2_u16.to_le_bytes());
        buf.extend_from_slice(&16_u16.to_le_bytes());
        buf.extend_from_slice(b"data");
        buf.extend_from_slice(&data_size.to_le_bytes());
        for sample in samples {
            buf.extend_from_slice(&sample.to_le_bytes());
        }
        buf
    }

    #[test]
    fn computes_duration_and_peaks_for_pcm16() {
        let mut samples = vec![0_i16; 2400];
        for sample in &mut samples[1200..2400] {
            *sample = 16384;
        }
        let wav = synthetic_pcm16_wav(2400, &samples);
        let duration = wav_duration(&wav).expect("duration");
        assert!((duration - 1.0).abs() < 1e-6);

        let peaks = wav_peaks(&wav, 8);
        assert_eq!(peaks.len(), 8);
        assert!(peaks[0] < 0.01);
        assert!((peaks[7] - 0.5).abs() < 0.01);
    }

    #[test]
    fn invalid_bytes_return_none_and_empty_peaks() {
        assert_eq!(wav_duration(b"not a wav"), None);
        assert!(wav_peaks(b"not a wav", DEFAULT_WAVE_BARS).is_empty());
    }
}
