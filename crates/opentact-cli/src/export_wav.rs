//! Pure-Rust RIFF/WAVE (PCM 16-bit mono) tactile audio exporter with gain and `-1.0 dBFS` normalization.

use std::{fs, path::Path};

use opentact_core::Material;
use opentact_synth::{SynthConfig, TactileSynth, TimelinePlayer};

/// Target peak magnitude for `--normalize` (`-1.0 dBFS` = `10^(-1/20)`).
pub const NORMALIZE_TARGET_PEAK: f32 = 0.891_250_9;

/// Summary metrics for an exported `.wav` tactile waveform.
#[derive(Debug, Clone, Copy)]
pub struct WavStats {
    /// Output sample rate in Hertz.
    pub sample_rate_hz: u32,
    /// Actual rendered duration in seconds.
    pub duration_s: f32,
    /// Total number of mono PCM samples written.
    pub sample_count: usize,
    /// Total WAV file size in bytes (44-byte header + PCM payload).
    pub file_bytes: usize,
    /// Peak normalized sample magnitude in `[0.0, 1.0]` after gain/normalization.
    pub peak_amplitude: f32,
    /// Root-mean-square normalized signal energy across the rendered buffer.
    pub rms: f32,
}

fn validate_wav_params(
    duration_s: f32,
    velocity_m_s: f32,
    sample_rate_hz: u32,
    gain: f32,
) -> Result<(), String> {
    if !duration_s.is_finite() || duration_s <= 0.05 || duration_s > 60.0 {
        return Err(format!(
            "invalid `--duration` {duration_s}: expected a finite value in (0.05, 60.0] seconds"
        ));
    }
    if !velocity_m_s.is_finite() || velocity_m_s < 0.0 || velocity_m_s > 5.0 {
        return Err(format!(
            "invalid `--velocity` {velocity_m_s}: expected a finite value in [0.0, 5.0] m/s"
        ));
    }
    if !(1_000..=192_000).contains(&sample_rate_hz) {
        return Err(format!(
            "invalid `--sample-rate` {sample_rate_hz}: expected 1000..=192000 Hz"
        ));
    }
    if !gain.is_finite() || gain < 0.0 || gain > 100.0 {
        return Err(format!(
            "invalid `--gain` {gain}: expected a finite value in [0.0, 100.0]"
        ));
    }
    Ok(())
}

/// Synthesizes a canonical touch gesture for a single `Material` and writes a 16-bit mono WAV.
pub fn export_wav_material(
    material: &Material,
    output_path: &Path,
    duration_s: f32,
    velocity_m_s: f32,
    sample_rate_hz: u32,
    gain: f32,
    normalize: bool,
) -> Result<WavStats, String> {
    validate_wav_params(duration_s, velocity_m_s, sample_rate_hz, gain)?;

    let sample_count = ((duration_s * (sample_rate_hz as f32)).round() as usize).max(1);
    let mut samples = vec![0.0f32; sample_count];

    let mut synth = TactileSynth::new(*material, SynthConfig::new(sample_rate_hz));
    synth.render_gesture(velocity_m_s, 1.2, &mut samples);

    write_samples_to_wav(
        &mut samples,
        output_path,
        sample_rate_hz,
        duration_s,
        gain,
        normalize,
    )
}

/// Synthesizes a complete `.tact` Timeline payload into a 16-bit mono WAV file.
pub fn export_wav_timeline(
    tact_bytes: &[u8],
    output_path: &Path,
    duration_override_s: Option<f32>,
    sample_rate_hz: u32,
    gain: f32,
    normalize: bool,
) -> Result<WavStats, String> {
    let mut player = TimelinePlayer::new(tact_bytes, SynthConfig::new(sample_rate_hz))
        .map_err(|e| format!("invalid timeline payload: {e}"))?;

    let default_duration_s = ((player.duration_ms() as f32) + 300.0) / 1000.0;
    let duration_s = duration_override_s.unwrap_or(default_duration_s);
    validate_wav_params(duration_s, 0.0, sample_rate_hz, gain)?;

    let sample_count = ((duration_s * (sample_rate_hz as f32)).round() as usize).max(1);
    let mut samples = vec![0.0f32; sample_count];
    player
        .render(&mut samples)
        .map_err(|e| format!("timeline synthesis error: {e}"))?;

    write_samples_to_wav(
        &mut samples,
        output_path,
        sample_rate_hz,
        duration_s,
        gain,
        normalize,
    )
}

fn write_samples_to_wav(
    samples: &mut [f32],
    output_path: &Path,
    sample_rate_hz: u32,
    duration_s: f32,
    gain: f32,
    normalize: bool,
) -> Result<WavStats, String> {
    let sample_count = samples.len();

    for s in samples.iter_mut() {
        *s = if s.is_finite() { *s * gain } else { 0.0 };
    }

    if normalize {
        let peak = samples.iter().map(|s| s.abs()).fold(0.0f32, f32::max);
        if peak > 1e-6 {
            let scale = NORMALIZE_TARGET_PEAK / peak;
            for s in samples.iter_mut() {
                *s *= scale;
            }
        }
    }

    let data_bytes_u32 = u32::try_from(sample_count * 2)
        .map_err(|_| "WAV payload exceeds 4 GiB RIFF limit".to_string())?;
    let riff_size_u32 = data_bytes_u32
        .checked_add(36)
        .ok_or_else(|| "WAV RIFF chunk size overflow".to_string())?;

    let byte_rate = sample_rate_hz * 2;
    let block_align: u16 = 2;
    let bits_per_sample: u16 = 16;

    let mut out = Vec::with_capacity(44 + sample_count * 2);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_size_u32.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&sample_rate_hz.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&bits_per_sample.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes_u32.to_le_bytes());

    let mut peak_amplitude = 0.0f32;
    let mut sum_sq = 0.0f64;

    for &s in samples.iter() {
        let clamped = if s.is_finite() {
            s.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        peak_amplitude = peak_amplitude.max(clamped.abs());
        sum_sq += (clamped as f64) * (clamped as f64);

        let pcm = (clamped * 32_767.0).round() as i16;
        out.extend_from_slice(&pcm.to_le_bytes());
    }

    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| {
                format!(
                    "failed to create output directory `{}`: {e}",
                    parent.display()
                )
            })?;
        }
    }

    fs::write(output_path, &out)
        .map_err(|e| format!("failed to write `{}`: {e}", output_path.display()))?;

    let rms = (sum_sq / (sample_count as f64)).sqrt() as f32;
    Ok(WavStats {
        sample_rate_hz,
        duration_s,
        sample_count,
        file_bytes: out.len(),
        peak_amplitude,
        rms,
    })
}
