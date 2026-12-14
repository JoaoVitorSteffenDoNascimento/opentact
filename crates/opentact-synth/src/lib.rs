//! OpenTact (`*.tact`) deterministic physical tactile synthesis engine.
//!
//! Strictly `#![no_std]`, zero external dependencies, zero heap allocations, and `#![forbid(unsafe_code)]`.
//! Transforms decoded [`opentact_core::Material`] physics into real-time tactile sample streams
//! (10 Hz–400 Hz) suitable for LRA drivers, DualSense voice-coils, audio output, and embedded MCUs.

#![no_std]
#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]

pub mod engine;
pub mod envelope;
pub mod filter;
pub mod math;
pub mod prng;
pub mod timeline;

pub use engine::{SynthConfig, SynthStateSnapshot, TactileSynth, TouchState};
pub use envelope::{AdsrEnvelope, AdsrStage};
pub use filter::Biquad;
pub use prng::Xorshift32;
pub use timeline::{
    TimelineDriver, TimelineDriverSnapshot, TimelinePlayer, IMPACT_INTENSITY_TO_FORCE_N,
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::{cos_f32, exp_neg_f32, sin_f32, soft_clip_f32};
    use opentact_core::Material;

    fn coarse_sandpaper() -> Material {
        Material {
            roughness: 0.92,
            grain_density: 0.80,
            friction: 0.85,
            stiffness: 0.88,
            damping: 0.55,
            transient_impact: 0.25,
            resonant_freq_hz: 218.0,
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
            grain_density: 0.05,
            friction: 0.20,
            stiffness: 0.90,
            damping: 0.25,
            transient_impact: 0.96,
            resonant_freq_hz: 285.0,
            thermal: None,
        }
    }

    fn soft_rubber() -> Material {
        Material {
            roughness: 0.12,
            grain_density: 0.15,
            friction: 0.92,
            stiffness: 0.22,
            damping: 0.88,
            transient_impact: 0.0,
            resonant_freq_hz: 55.0,
            thermal: None,
        }
    }

    fn rms(samples: &[f32]) -> f32 {
        let mut sum = 0.0f64;
        for &s in samples {
            let v = s as f64;
            sum += v * v;
        }
        let mean = sum / (samples.len().max(1) as f64);
        // Simple Newton square root in f64 without std
        let mut guess = if mean > 0.0 { mean } else { return 0.0 };
        for _ in 0..24 {
            guess = 0.5 * (guess + mean / guess);
        }
        guess as f32
    }

    fn peak_abs(samples: &[f32]) -> f32 {
        let mut max_v = 0.0f32;
        for &s in samples {
            let a = s.abs();
            if a > max_v {
                max_v = a;
            }
        }
        max_v
    }

    fn estimate_zcr_hz(samples: &[f32], sample_rate_hz: f32) -> f32 {
        let mut crossings = 0usize;
        for pair in samples.windows(2) {
            if (pair[0] <= 0.0 && pair[1] > 0.0) || (pair[0] >= 0.0 && pair[1] < 0.0) {
                crossings += 1;
            }
        }
        let duration_s = samples.len() as f32 / sample_rate_hz;
        (crossings as f32) / (2.0 * duration_s)
    }

    #[test]
    fn math_approximations_are_accurate_and_bounded() {
        for deg in -720..=720 {
            let rad = (deg as f32) * core::f32::consts::PI / 180.0;
            let s = sin_f32(rad);
            let c = cos_f32(rad);
            assert!(s.abs() <= 1.0001);
            assert!(c.abs() <= 1.0001);
            let pythag = s * s + c * c;
            assert!((pythag - 1.0).abs() < 1e-4, "pythag={pythag} at deg={deg}");
        }
        assert!((exp_neg_f32(0.0) - 1.0).abs() < 1e-6);
        assert!((exp_neg_f32(1.0) - 0.367_879_45).abs() < 1e-5);
        assert_eq!(exp_neg_f32(50.0), 0.0);
        assert_eq!(soft_clip_f32(f32::NAN), 0.0);
        assert!(soft_clip_f32(1000.0) < 1.0);
        assert!(soft_clip_f32(-1000.0) > -1.0);
    }

    #[test]
    fn synthesis_is_deterministic_finite_and_bounded_across_sample_rates() {
        for sr in [8_000u32, 44_100u32] {
            let mut buf_a = [0.0f32; 4_000];
            let mut buf_b = [0.0f32; 4_000];
            let mut s1 = TactileSynth::new(coarse_sandpaper(), SynthConfig::new(sr));
            let mut s2 = TactileSynth::new(coarse_sandpaper(), SynthConfig::new(sr));

            s1.render_gesture(0.15, 1.2, &mut buf_a);
            s2.render_gesture(0.15, 1.2, &mut buf_b);

            assert_eq!(buf_a, buf_b, "synthesis must be bit-identical for same seed");
            for &sample in &buf_a {
                assert!(sample.is_finite(), "non-finite sample produced");
                assert!(
                    (-1.0..=1.0).contains(&sample),
                    "sample {sample} outside [-1.0, 1.0]"
                );
            }
        }
    }

    #[test]
    fn measurable_energy_separation_sandpaper_vs_aluminum() {
        // 1 second at 8 kHz (8_000 samples)
        let mut sand_buf = [0.0f32; 8_000];
        let mut alum_buf = [0.0f32; 8_000];

        let mut sand_synth = TactileSynth::new(coarse_sandpaper(), SynthConfig::new(8_000));
        let mut alum_synth = TactileSynth::new(polished_aluminum(), SynthConfig::new(8_000));

        sand_synth.render_gesture(0.18, 1.2, &mut sand_buf);
        alum_synth.render_gesture(0.18, 1.2, &mut alum_buf);

        // Steady sliding plateau: 35%..75%
        let sand_slide_rms = rms(&sand_buf[2_800..6_000]);
        let alum_slide_rms = rms(&alum_buf[2_800..6_000]);
        assert!(
            sand_slide_rms > alum_slide_rms * 4.0,
            "expected coarse_sandpaper slide RMS ({sand_slide_rms}) > 4x polished_aluminum ({alum_slide_rms})"
        );

        // Initial impact transient: 2.5%..15%
        let alum_impact_peak = peak_abs(&alum_buf[200..1_200]);
        assert!(
            alum_impact_peak > 0.20,
            "expected polished_aluminum crisp impact peak > 0.20, got {alum_impact_peak}"
        );
    }

    #[test]
    fn measurable_transient_and_spectral_separation_switch_vs_rubber() {
        let mut sw_buf = [0.0f32; 4_000];
        let mut rb_buf = [0.0f32; 4_000];

        let mut sw_synth = TactileSynth::new(mechanical_switch(), SynthConfig::new(8_000));
        let mut rb_synth = TactileSynth::new(soft_rubber(), SynthConfig::new(8_000));

        sw_synth.render(
            &TouchState {
                slide_velocity_m_s: 0.0,
                normal_force_n: 1.5,
                trigger_impact: true,
            },
            &mut sw_buf,
        );
        rb_synth.render(
            &TouchState {
                slide_velocity_m_s: 0.15,
                normal_force_n: 1.5,
                trigger_impact: true,
            },
            &mut rb_buf,
        );

        let sw_peak = peak_abs(&sw_buf[..400]);
        let rb_impact_peak = peak_abs(&rb_buf[..400]);
        assert!(
            sw_peak > rb_impact_peak * 4.0,
            "expected mechanical_switch impact peak ({sw_peak}) > 4x soft_rubber ({rb_impact_peak})"
        );

        let sw_freq = estimate_zcr_hz(&sw_buf[16..600], 8_000.0);
        let rb_freq = estimate_zcr_hz(&rb_buf[1_000..4_000], 8_000.0);
        assert!(
            sw_freq > rb_freq * 2.0,
            "expected mechanical_switch spectral ZCR ({sw_freq} Hz) > 2x soft_rubber ({rb_freq} Hz)"
        );
    }
}
