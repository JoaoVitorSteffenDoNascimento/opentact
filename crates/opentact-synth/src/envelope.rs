//! ADSR envelope generator for crisp contact transient impacts and damped modal ring-outs.

use crate::math::{clamp_f32, exp_neg_f32};

/// Current phase of an [`AdsrEnvelope`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdsrStage {
    /// Envelope is silent and waiting for a trigger.
    Idle,
    /// Linear ramp from current level to `1.0`.
    Attack,
    /// Exponential decay toward `sustain_level`.
    Decay,
    /// Holding at `sustain_level`.
    Sustain,
    /// Exponential release toward `0.0`.
    Release,
}

/// Deterministic ADSR envelope using exponential decay/release curves.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AdsrEnvelope {
    stage: AdsrStage,
    level: f32,
    attack_step: f32,
    decay_coeff: f32,
    sustain_level: f32,
    release_coeff: f32,
}

impl AdsrEnvelope {
    /// Creates an ADSR envelope configured for `sample_rate_hz`.
    pub fn new(
        sample_rate_hz: f32,
        attack_s: f32,
        decay_s: f32,
        sustain_level: f32,
        release_s: f32,
    ) -> Self {
        let sr = clamp_f32(sample_rate_hz, 1_000.0, 192_000.0);
        let attack_samples = clamp_f32(attack_s, 0.0002, 2.0) * sr;
        let decay_tau = clamp_f32(decay_s, 0.002, 5.0) * sr;
        let release_tau = clamp_f32(release_s, 0.002, 5.0) * sr;

        // Exponential decay factor reaching ~e^-3 (~5%) at `decay_s`.
        let decay_coeff = exp_neg_f32(3.0 / decay_tau);
        let release_coeff = exp_neg_f32(3.0 / release_tau);

        Self {
            stage: AdsrStage::Idle,
            level: 0.0,
            attack_step: 1.0 / attack_samples,
            decay_coeff,
            sustain_level: clamp_f32(sustain_level, 0.0, 1.0),
            release_coeff,
        }
    }

    /// Reconfigures decay time (used when material `damping` changes).
    pub fn set_decay_s(&mut self, sample_rate_hz: f32, decay_s: f32) {
        let sr = clamp_f32(sample_rate_hz, 1_000.0, 192_000.0);
        let decay_tau = clamp_f32(decay_s, 0.002, 5.0) * sr;
        self.decay_coeff = exp_neg_f32(3.0 / decay_tau);
    }

    /// Triggers the envelope from its current level into the attack stage.
    #[inline]
    pub fn trigger(&mut self) {
        self.stage = AdsrStage::Attack;
    }

    /// Transitions the envelope into its release stage.
    #[inline]
    pub fn release(&mut self) {
        if self.stage != AdsrStage::Idle {
            self.stage = AdsrStage::Release;
        }
    }

    /// Returns `(stage_code, level)` for deterministic state snapshots.
    #[inline]
    pub const fn snapshot(&self) -> (u8, f32) {
        let code = match self.stage {
            AdsrStage::Idle => 0,
            AdsrStage::Attack => 1,
            AdsrStage::Decay => 2,
            AdsrStage::Sustain => 3,
            AdsrStage::Release => 4,
        };
        (code, self.level)
    }

    /// Restores `(stage_code, level)` from a previous [`Self::snapshot`].
    #[inline]
    pub fn restore(&mut self, stage_code: u8, level: f32) {
        self.stage = match stage_code {
            1 => AdsrStage::Attack,
            2 => AdsrStage::Decay,
            3 => AdsrStage::Sustain,
            4 => AdsrStage::Release,
            _ => AdsrStage::Idle,
        };
        self.level = clamp_f32(level, 0.0, 1.0);
    }

    /// Resets the envelope back to `Idle` at level `0.0`.
    #[inline]
    pub fn reset(&mut self) {
        self.stage = AdsrStage::Idle;
        self.level = 0.0;
    }

    /// Returns `true` while the envelope is actively producing non-zero gain.
    #[inline]
    pub const fn is_active(&self) -> bool {
        !matches!(self.stage, AdsrStage::Idle)
    }

    /// Advances the envelope by one sample and returns its amplitude in `[0.0, 1.0]`.
    #[inline]
    pub fn next_sample(&mut self) -> f32 {
        match self.stage {
            AdsrStage::Idle => 0.0,
            AdsrStage::Attack => {
                self.level += self.attack_step;
                if self.level >= 1.0 {
                    self.level = 1.0;
                    self.stage = AdsrStage::Decay;
                }
                self.level
            }
            AdsrStage::Decay => {
                let delta = self.level - self.sustain_level;
                self.level = self.sustain_level + delta * self.decay_coeff;
                if self.sustain_level <= 0.0001 && self.level < 1e-4 {
                    self.level = 0.0;
                    self.stage = AdsrStage::Idle;
                } else if (self.level - self.sustain_level).abs() < 1e-4 {
                    self.level = self.sustain_level;
                    self.stage = AdsrStage::Sustain;
                }
                self.level
            }
            AdsrStage::Sustain => self.level,
            AdsrStage::Release => {
                self.level *= self.release_coeff;
                if self.level < 1e-4 {
                    self.level = 0.0;
                    self.stage = AdsrStage::Idle;
                }
                self.level
            }
        }
    }
}
