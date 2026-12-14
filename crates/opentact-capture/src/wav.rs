//! Pure-Rust RIFF/WAVE reader supporting 8/16/24-bit PCM and 32-bit IEEE float.

use crate::CaptureError;

/// Decoded mono audio recording extracted from a RIFF/WAVE stream.
#[derive(Debug, Clone)]
pub struct WavData {
    /// Sample rate in Hertz.
    pub sample_rate_hz: u32,
    /// Original channel count before mono downmix.
    pub channels: u16,
    /// Mono samples normalized into `[-1.0, 1.0]`.
    pub samples_mono: Vec<f32>,
}

fn read_u16_le(slice: &[u8]) -> Result<u16, CaptureError> {
    let bytes: [u8; 2] = slice
        .try_into()
        .map_err(|_| CaptureError::InvalidWav("unexpected EOF reading u16".to_string()))?;
    Ok(u16::from_le_bytes(bytes))
}

fn read_u32_le(slice: &[u8]) -> Result<u32, CaptureError> {
    let bytes: [u8; 4] = slice
        .try_into()
        .map_err(|_| CaptureError::InvalidWav("unexpected EOF reading u32".to_string()))?;
    Ok(u32::from_le_bytes(bytes))
}

/// Parses a RIFF/WAVE file from bytes and returns normalized mono `f32` samples.
pub fn parse_wav_bytes(bytes: &[u8]) -> Result<WavData, CaptureError> {
    if bytes.len() < 12 {
        return Err(CaptureError::InvalidWav(
            "WAV stream shorter than 12-byte RIFF header".to_string(),
        ));
    }
    if &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(CaptureError::InvalidWav(
            "missing RIFF/WAVE magic signature".to_string(),
        ));
    }

    let mut cursor = 12usize;
    let mut audio_format: Option<u16> = None;
    let mut channels: Option<u16> = None;
    let mut sample_rate_hz: Option<u32> = None;
    let mut bits_per_sample: Option<u16> = None;
    let mut data_chunk: Option<&[u8]> = None;

    while cursor + 8 <= bytes.len() {
        let chunk_id = &bytes[cursor..cursor + 4];
        let chunk_size = read_u32_le(&bytes[cursor + 4..cursor + 8])? as usize;
        let payload_start = cursor + 8;
        let payload_end = payload_start.saturating_add(chunk_size).min(bytes.len());
        let payload = &bytes[payload_start..payload_end];

        if chunk_id == b"fmt " {
            if payload.len() < 16 {
                return Err(CaptureError::InvalidWav(
                    "`fmt ` chunk shorter than 16 bytes".to_string(),
                ));
            }
            let fmt_tag = read_u16_le(&payload[0..2])?;
            let ch = read_u16_le(&payload[2..4])?;
            let sr = read_u32_le(&payload[4..8])?;
            let bps = read_u16_le(&payload[14..16])?;

            // Handle WAVE_FORMAT_EXTENSIBLE (0xFFFE) if SubFormat starts with PCM (1) or IEEE float (3).
            let resolved_fmt = if fmt_tag == 0xFFFE && payload.len() >= 26 {
                read_u16_le(&payload[24..26])?
            } else {
                fmt_tag
            };

            audio_format = Some(resolved_fmt);
            channels = Some(ch);
            sample_rate_hz = Some(sr);
            bits_per_sample = Some(bps);
        } else if chunk_id == b"data" {
            data_chunk = Some(payload);
        }

        // RIFF chunks are padded to even byte boundaries.
        let padded = chunk_size.saturating_add(chunk_size & 1);
        match payload_start.checked_add(padded) {
            Some(next) if next > cursor => cursor = next,
            _ => break,
        }
    }

    let fmt = audio_format.ok_or_else(|| CaptureError::InvalidWav("missing `fmt ` chunk".to_string()))?;
    let ch = channels.ok_or_else(|| CaptureError::InvalidWav("missing channel count".to_string()))?;
    let sr = sample_rate_hz.ok_or_else(|| CaptureError::InvalidWav("missing sample rate".to_string()))?;
    let bps = bits_per_sample.ok_or_else(|| CaptureError::InvalidWav("missing bit depth".to_string()))?;
    let raw_data = data_chunk.ok_or_else(|| CaptureError::InvalidWav("missing `data` chunk".to_string()))?;

    if ch == 0 || sr < 200 {
        return Err(CaptureError::UnsupportedWavFormat(format!(
            "unsupported WAV geometry: channels={ch}, sample_rate={sr}"
        )));
    }

    let bytes_per_sample = match (fmt, bps) {
        (1, 8) => 1usize,
        (1, 16) => 2usize,
        (1, 24) => 3usize,
        (3, 32) => 4usize,
        _ => {
            return Err(CaptureError::UnsupportedWavFormat(format!(
                "unsupported WAV format tag {fmt} with {bps}-bit samples (expected PCM 8/16/24 or float32)"
            )));
        }
    };

    let frame_bytes = bytes_per_sample * (ch as usize);
    let frame_count = raw_data.len() / frame_bytes;
    let mut samples_mono = Vec::with_capacity(frame_count);
    let inv_ch = 1.0f32 / (ch as f32);

    for frame_idx in 0..frame_count {
        let base = frame_idx * frame_bytes;
        let mut acc = 0.0f32;
        for c in 0..(ch as usize) {
            let off = base + c * bytes_per_sample;
            let val = match (fmt, bps) {
                (1, 8) => ((raw_data[off] as f32) - 128.0) / 128.0,
                (1, 16) => {
                    let s = i16::from_le_bytes([raw_data[off], raw_data[off + 1]]);
                    (s as f32) / 32_768.0
                }
                (1, 24) => {
                    let b0 = raw_data[off] as i32;
                    let b1 = (raw_data[off + 1] as i32) << 8;
                    let b2 = ((raw_data[off + 2] as i8) as i32) << 16;
                    ((b0 | b1 | b2) as f32) / 8_388_608.0
                }
                (3, 32) => {
                    let v = f32::from_le_bytes([
                        raw_data[off],
                        raw_data[off + 1],
                        raw_data[off + 2],
                        raw_data[off + 3],
                    ]);
                    if v.is_finite() {
                        v.clamp(-1.0, 1.0)
                    } else {
                        0.0
                    }
                }
                _ => 0.0,
            };
            acc += val;
        }
        samples_mono.push((acc * inv_ch).clamp(-1.0, 1.0));
    }

    Ok(WavData {
        sample_rate_hz: sr,
        channels: ch,
        samples_mono,
    })
}
