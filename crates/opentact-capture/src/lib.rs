//! Pure-Rust tactile material inference from WAV/PCM contact recordings (`opentact-capture`).
//!
//! Converts piezo disc, contact microphone, or accelerometer `.wav` recordings into compact
//! OpenTact [`Material`] parameters (`<= 20 B` binary `.tact`) using anti-aliased decimation,
//! transient/steady-state segmentation, a 10-400 Hz Goertzel spectral bank, and gain-invariant
//! iterative coordinate-descent refinement against [`opentact_synth::TactileSynth`].

#![forbid(unsafe_code)]

pub mod analysis;
pub mod refine;
pub mod wav;

use std::{fmt, fs, path::Path};

use opentact_core::Material;

use crate::{
    analysis::{
        condition_and_decimate, extract_features, initial_material_estimate, normalize_peak,
    },
    refine::refine_material,
    wav::parse_wav_bytes,
};

/// Typed errors emitted by [`capture_from_pcm`], [`capture_from_wav_bytes`], and [`capture_from_wav_file`].
#[derive(Debug)]
pub enum CaptureError {
    /// I/O error reading an input recording file.
    Io(std::io::Error),
    /// Malformed RIFF/WAVE container or missing chunks.
    InvalidWav(String),
    /// Unsupported audio encoding or sample geometry.
    UnsupportedWavFormat(String),
    /// Invalid capture configuration values.
    InvalidConfig(String),
}

impl fmt::Display for CaptureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "I/O error: {e}"),
            Self::InvalidWav(msg) => write!(f, "invalid WAV: {msg}"),
            Self::UnsupportedWavFormat(msg) => write!(f, "unsupported WAV format: {msg}"),
            Self::InvalidConfig(msg) => write!(f, "invalid capture configuration: {msg}"),
        }
    }
}

impl std::error::Error for CaptureError {}

impl From<std::io::Error> for CaptureError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}

/// Configuration controlling physical capture assumptions and iterative refinement.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CaptureConfig {
    /// Estimated lateral sliding velocity during recording in meters per second (`m/s`).
    pub slide_velocity_m_s: f32,
    /// Estimated normal contact force during recording in Newtons (`N`).
    pub normal_force_n: f32,
    /// Number of coordinate-descent refinement passes against `opentact-synth`.
    pub refine_iterations: usize,
}

impl Default for CaptureConfig {
    fn default() -> Self {
        Self {
            slide_velocity_m_s: 0.15,
            normal_force_n: 1.2,
            refine_iterations: 3,
        }
    }
}

/// Output report returned by material inference routines.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CaptureReport {
    /// Inferred physical tactile material ready for `opentact_core::encode`.
    pub material: Material,
    /// Peak raw normalized sample magnitude of the input recording (`[0.0, 1.0]`).
    pub peak_amplitude: f32,
    /// Root-mean-square energy of the raw input recording.
    pub rms: f32,
    /// Dominant tactile resonant frequency estimated in `10..=400 Hz`.
    pub dominant_freq_hz: f32,
    /// Spectral mismatch error in `[0.0, 1.0]` (`0.0` = exact spectral match).
    pub spectral_error: f32,
    /// Temporal envelope / gesture energy mismatch error in `[0.0, 1.0]`.
    pub envelope_error: f32,
    /// Normalized reconstruction confidence score in `[0.0, 1.0]` (`1.0` = best fit).
    pub fit_score: f32,
    /// Sample rate of the original recording in Hertz.
    pub sample_rate_hz: u32,
    /// Duration of the original recording in seconds.
    pub duration_s: f32,
}

/// Infers OpenTact [`Material`] parameters directly from mono `f32` PCM samples.
pub fn capture_from_pcm(
    samples: &[f32],
    sample_rate_hz: u32,
    config: CaptureConfig,
) -> Result<CaptureReport, CaptureError> {
    if sample_rate_hz < 200 {
        return Err(CaptureError::InvalidConfig(format!(
            "sample rate {sample_rate_hz} Hz is below minimum 200 Hz"
        )));
    }
    if !config.slide_velocity_m_s.is_finite()
        || config.slide_velocity_m_s < 0.0
        || config.slide_velocity_m_s > 5.0
    {
        return Err(CaptureError::InvalidConfig(format!(
            "slide_velocity_m_s ({}) must be finite and within [0.0, 5.0]",
            config.slide_velocity_m_s
        )));
    }
    if !config.normal_force_n.is_finite()
        || config.normal_force_n <= 0.0
        || config.normal_force_n > 20.0
    {
        return Err(CaptureError::InvalidConfig(format!(
            "normal_force_n ({}) must be finite and within (0.0, 20.0]",
            config.normal_force_n
        )));
    }

    let duration_s = (samples.len() as f32) / (sample_rate_hz as f32);
    let (decimated, raw_peak, raw_rms) = condition_and_decimate(samples, sample_rate_hz);

    let Some(norm) = normalize_peak(&decimated) else {
        // Near-silent or empty input: return deterministic safe fallback with zero NaNs.
        return Ok(CaptureReport {
            material: Material {
                roughness: 0.0,
                grain_density: 0.0,
                friction: 0.0,
                stiffness: 0.2,
                damping: 0.5,
                transient_impact: 0.0,
                resonant_freq_hz: 100.0,
                thermal: None,
            },
            peak_amplitude: raw_peak,
            rms: raw_rms,
            dominant_freq_hz: 100.0,
            spectral_error: 1.0,
            envelope_error: 1.0,
            fit_score: 0.0,
            sample_rate_hz,
            duration_s,
        });
    };

    let features = extract_features(&norm);
    let initial = initial_material_estimate(&features);
    let (refined, metrics) = refine_material(initial, &features, norm.len(), config);

    Ok(CaptureReport {
        material: refined,
        peak_amplitude: raw_peak,
        rms: raw_rms,
        dominant_freq_hz: refined.resonant_freq_hz,
        spectral_error: metrics.spectral_error,
        envelope_error: metrics.envelope_error,
        fit_score: metrics.fit_score,
        sample_rate_hz,
        duration_s,
    })
}

/// Decodes RIFF/WAVE bytes and infers OpenTact [`Material`] parameters.
pub fn capture_from_wav_bytes(
    bytes: &[u8],
    config: CaptureConfig,
) -> Result<CaptureReport, CaptureError> {
    let wav = parse_wav_bytes(bytes)?;
    capture_from_pcm(&wav.samples_mono, wav.sample_rate_hz, config)
}

/// Reads a `.wav` file from disk and infers OpenTact [`Material`] parameters.
pub fn capture_from_wav_file(
    path: &Path,
    config: CaptureConfig,
) -> Result<CaptureReport, CaptureError> {
    let bytes = fs::read(path)?;
    capture_from_wav_bytes(&bytes, config)
}

#[cfg(test)]
mod tests {
    use core::f32::consts::TAU;

    use opentact_core::{encode, MAX_MATERIAL_BYTES};
    use opentact_synth::{SynthConfig, TactileSynth};

    use super::*;

    fn coarse_sandpaper() -> Material {
        Material {
            roughness: 0.88,
            grain_density: 0.82,
            friction: 0.78,
            stiffness: 0.60,
            damping: 0.70,
            transient_impact: 0.35,
            resonant_freq_hz: 135.0,
            thermal: None,
        }
    }

    fn polished_aluminum() -> Material {
        Material {
            roughness: 0.04,
            grain_density: 0.08,
            friction: 0.18,
            stiffness: 0.98,
            damping: 0.12,
            transient_impact: 0.72,
            resonant_freq_hz: 340.0,
            thermal: None,
        }
    }

    fn mechanical_switch() -> Material {
        Material {
            roughness: 0.10,
            grain_density: 0.15,
            friction: 0.25,
            stiffness: 0.92,
            damping: 0.35,
            transient_impact: 0.95,
            resonant_freq_hz: 260.0,
            thermal: None,
        }
    }

    fn render_gesture_pcm(mat: Material, sr: u32, duration_s: f32) -> Vec<f32> {
        let len = (sr as f32 * duration_s).round() as usize;
        let mut buf = vec![0.0f32; len];
        let mut synth = TactileSynth::new(mat, SynthConfig::new(sr));
        synth.render_gesture(0.15, 1.2, &mut buf);
        buf
    }

    #[test]
    fn closed_loop_capture_preserves_physical_signatures_and_ble_budget() {
        let sr = 44_100;
        let sp_pcm = render_gesture_pcm(coarse_sandpaper(), sr, 2.0);
        let al_pcm = render_gesture_pcm(polished_aluminum(), sr, 2.0);
        let sw_pcm = render_gesture_pcm(mechanical_switch(), sr, 2.0);

        let sp = capture_from_pcm(&sp_pcm, sr, CaptureConfig::default()).unwrap();
        let al = capture_from_pcm(&al_pcm, sr, CaptureConfig::default()).unwrap();
        let sw = capture_from_pcm(&sw_pcm, sr, CaptureConfig::default()).unwrap();

        assert!(
            sp.material.roughness > al.material.roughness + 0.35,
            "expected sandpaper roughness ({:.3}) >> aluminum ({:.3})",
            sp.material.roughness,
            al.material.roughness
        );
        assert!(
            sw.material.transient_impact > 0.65,
            "expected high transient_impact for mechanical_switch, got {:.3}",
            sw.material.transient_impact
        );
        assert!(
            (sp.dominant_freq_hz - 135.0).abs() <= 45.0,
            "expected sandpaper dominant freq near 135 Hz, got {:.1}",
            sp.dominant_freq_hz
        );
        assert!(
            (al.dominant_freq_hz - 340.0).abs() <= 45.0,
            "expected aluminum dominant freq near 340 Hz, got {:.1}",
            al.dominant_freq_hz
        );

        let mut out = [0u8; MAX_MATERIAL_BYTES];
        for r in [sp, al, sw] {
            let len = encode(&r.material, &mut out).unwrap();
            assert!(len <= MAX_MATERIAL_BYTES);
            assert!(r.fit_score > 0.40, "fit_score too low: {}", r.fit_score);
        }
    }

    #[test]
    fn capture_is_invariant_to_recording_gain() {
        let sr = 44_100;
        let base = render_gesture_pcm(coarse_sandpaper(), sr, 2.0);
        let quiet: Vec<f32> = base.iter().map(|&s| s * 0.25).collect();
        let peak = base.iter().map(|s| s.abs()).fold(0.0f32, f32::max).max(1e-6);
        let normalized: Vec<f32> = base.iter().map(|&s| s * (0.8913 / peak)).collect();

        let r_quiet = capture_from_pcm(&quiet, sr, CaptureConfig::default()).unwrap();
        let r_norm = capture_from_pcm(&normalized, sr, CaptureConfig::default()).unwrap();

        assert!(
            (r_quiet.material.roughness - r_norm.material.roughness).abs() < 0.05,
            "gain affected roughness: quiet={:.3} norm={:.3}",
            r_quiet.material.roughness,
            r_norm.material.roughness
        );
        assert!(
            (r_quiet.dominant_freq_hz - r_norm.dominant_freq_hz).abs() < 15.0,
            "gain affected freq: quiet={:.1} norm={:.1}",
            r_quiet.dominant_freq_hz,
            r_norm.dominant_freq_hz
        );
    }

    #[test]
    fn anti_aliasing_blocks_high_frequency_noise_from_folding_into_tactile_band() {
        // A 44.1 kHz signal containing 150 Hz tactile tone + strong 2500 Hz tone.
        // Without anti-aliasing LP before 4 kHz decimation, 2500 Hz aliases to 1500 Hz (or at 2.65 kHz -> 1350 Hz / 3850 Hz -> 150 Hz!).
        // Inject 3850 Hz specifically: without anti-aliasing, decimation to 4 kHz aliases 3850 Hz straight to |4000 - 3850| = 150 Hz!
        let sr = 44_100u32;
        let len = sr as usize;
        let mut pcm = Vec::with_capacity(len);
        for i in 0..len {
            let t = (i as f32) / (sr as f32);
            let tactile = 0.25 * (TAU * 220.0 * t).sin();
            let ultrasonic_alias_trap = 0.90 * (TAU * 3850.0 * t).sin();
            pcm.push((tactile + ultrasonic_alias_trap).clamp(-1.0, 1.0));
        }
        let report = capture_from_pcm(&pcm, sr, CaptureConfig::default()).unwrap();
        assert!(
            (report.dominant_freq_hz - 220.0).abs() <= 20.0,
            "3850 Hz aliased into tactile band instead of preserving 220 Hz (got {:.1} Hz)",
            report.dominant_freq_hz
        );
    }

    #[test]
    fn handles_short_clips_and_near_silent_inputs_without_nan() {
        let sr = 44_100u32;
        let short_pcm = render_gesture_pcm(mechanical_switch(), sr, 0.10);
        let short_rep = capture_from_pcm(&short_pcm, sr, CaptureConfig::default()).unwrap();
        assert!(short_rep.material.roughness.is_finite());
        assert!(short_rep.material.resonant_freq_hz.is_finite());
        assert!(short_rep.fit_score.is_finite());

        let silent = vec![0.0f32; 4_410];
        let silent_rep = capture_from_pcm(&silent, sr, CaptureConfig::default()).unwrap();
        assert!(silent_rep.material.roughness.is_finite());
        assert!(silent_rep.fit_score == 0.0);

        let mut buf = [0u8; MAX_MATERIAL_BYTES];
        assert!(encode(&short_rep.material, &mut buf).unwrap() <= MAX_MATERIAL_BYTES);
        assert!(encode(&silent_rep.material, &mut buf).unwrap() <= MAX_MATERIAL_BYTES);
    }
}
