//! Gain-invariant coordinate-descent material refinement against `opentact-synth`.

use opentact_core::Material;
use opentact_synth::{SynthConfig, TactileSynth};

use crate::{
    analysis::{
        extract_features, normalize_peak, SignalFeatures, ANALYSIS_SR_HZ, GOERTZEL_BINS,
    },
    CaptureConfig,
};

/// Result of comparing candidate synthesis against target captured features.
#[derive(Debug, Clone, Copy)]
pub struct FitMetrics {
    pub spectral_error: f32,
    pub envelope_error: f32,
    pub total_loss: f32,
    pub fit_score: f32,
}

fn l1_spec_distance(a: &[f32; GOERTZEL_BINS], b: &[f32; GOERTZEL_BINS]) -> f32 {
    let mut sum = 0.0f32;
    for i in 0..GOERTZEL_BINS {
        sum += (a[i] - b[i]).abs();
    }
    // Spectra sum to ~1.0, so max L1 distance is 2.0; divide by 2 to normalize into [0, 1].
    (sum * 0.5).clamp(0.0, 1.0)
}

fn evaluate_candidate(
    candidate: Material,
    target: &SignalFeatures,
    sim_len: usize,
    config: CaptureConfig,
    prior: &Material,
) -> FitMetrics {
    let mut synth = TactileSynth::new(candidate, SynthConfig::new(ANALYSIS_SR_HZ));
    let mut sim_buf = vec![0.0f32; sim_len];
    synth.render_gesture(config.slide_velocity_m_s, config.normal_force_n, &mut sim_buf);

    let Some(norm_sim) = normalize_peak(&sim_buf) else {
        return FitMetrics {
            spectral_error: 1.0,
            envelope_error: 1.0,
            total_loss: 1.0,
            fit_score: 0.0,
        };
    };

    let sim_feat = extract_features(&norm_sim);

    let imp_spec_err = l1_spec_distance(&target.impact_spec, &sim_feat.impact_spec);
    let sld_spec_err = l1_spec_distance(&target.slide_spec, &sim_feat.slide_spec);
    let freq_err =
        ((target.dominant_freq_hz - sim_feat.dominant_freq_hz).abs() / 390.0).clamp(0.0, 1.0);
    let spectral_error = (0.45 * imp_spec_err + 0.45 * sld_spec_err + 0.10 * freq_err).clamp(0.0, 1.0);

    let ratio_err = ((target.slide_to_impact_ratio - sim_feat.slide_to_impact_ratio).abs() / 0.8)
        .clamp(0.0, 1.0);
    let sld_rms_err = ((target.slide_rms_norm - sim_feat.slide_rms_norm).abs() / 0.5).clamp(0.0, 1.0);
    let imp_rms_err = ((target.impact_rms_norm - sim_feat.impact_rms_norm).abs() / 0.5).clamp(0.0, 1.0);
    let decay_err = (target.impact_decay_norm - sim_feat.impact_decay_norm).abs();
    let grain_err = (target.grain_rate - sim_feat.grain_rate).abs();
    let fric_err = (target.low_band_ratio - sim_feat.low_band_ratio).abs();
    let attack_err = (target.attack_sharpness - sim_feat.attack_sharpness).abs();

    let envelope_error = (0.30 * ratio_err
        + 0.20 * sld_rms_err
        + 0.15 * imp_rms_err
        + 0.15 * decay_err
        + 0.10 * grain_err
        + 0.05 * fric_err
        + 0.05 * attack_err)
        .clamp(0.0, 1.0);

    // Mild regularization toward analytical physics estimate to keep weakly observable axes well-behaved.
    let reg = 0.04
        * ((candidate.stiffness - prior.stiffness).abs()
            + (candidate.transient_impact - prior.transient_impact).abs());

    let total_loss = (0.42 * spectral_error + 0.58 * envelope_error + reg).clamp(0.0, 1.5);
    let fit_score = (1.0 / (1.0 + total_loss * 2.5)).clamp(0.0, 1.0);

    FitMetrics {
        spectral_error,
        envelope_error,
        total_loss,
        fit_score,
    }
}

/// Refines an initial [`Material`] estimate using bounded coordinate descent against `opentact-synth`.
pub fn refine_material(
    initial: Material,
    target: &SignalFeatures,
    norm_len: usize,
    config: CaptureConfig,
) -> (Material, FitMetrics) {
    let sim_len = norm_len.clamp(400, 6_000);
    let mut best = clamp_material(initial);
    let mut best_metrics = evaluate_candidate(best, target, sim_len, config, &initial);

    let unit_steps = [0.16f32, 0.07, 0.03];
    let freq_steps = [20.0f32, 8.0, 3.0];
    let passes = config.refine_iterations.min(4);

    for pass in 0..passes {
        let u_step = unit_steps[pass.min(unit_steps.len() - 1)];
        let f_step = freq_steps[pass.min(freq_steps.len() - 1)];

        for field_idx in 0..7 {
            let step = if field_idx == 6 { f_step } else { u_step };
            for dir in [-1.0f32, 1.0f32] {
                let mut trial = best;
                match field_idx {
                    0 => trial.roughness += dir * step,
                    1 => trial.grain_density += dir * step,
                    2 => trial.friction += dir * step,
                    3 => trial.stiffness += dir * step,
                    4 => trial.damping += dir * step,
                    5 => trial.transient_impact += dir * step,
                    6 => trial.resonant_freq_hz += dir * step,
                    _ => {}
                }
                trial = clamp_material(trial);
                if trial == best {
                    continue;
                }
                let metrics = evaluate_candidate(trial, target, sim_len, config, &initial);
                if metrics.total_loss + 1e-4 < best_metrics.total_loss {
                    best = trial;
                    best_metrics = metrics;
                }
            }
        }
    }

    (best, best_metrics)
}

fn clamp_material(mut m: Material) -> Material {
    m.roughness = m.roughness.clamp(0.0, 1.0);
    m.grain_density = m.grain_density.clamp(0.0, 1.0);
    m.friction = m.friction.clamp(0.0, 1.0);
    m.stiffness = m.stiffness.clamp(0.0, 1.0);
    m.damping = m.damping.clamp(0.0, 1.0);
    m.transient_impact = m.transient_impact.clamp(0.0, 1.0);
    m.resonant_freq_hz = m.resonant_freq_hz.clamp(10.0, 400.0);
    m.thermal = None;
    m
}
