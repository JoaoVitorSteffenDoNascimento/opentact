//! Second-order IIR biquad filters (Direct Form II Transposed) for tactile frequency shaping.

use crate::math::{clamp_f32, cos_f32, sin_f32, TAU};

/// Direct Form II Transposed biquad filter with unconditional parameter clamping.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl Biquad {
    /// Creates an identity (pass-through) biquad filter.
    pub const fn identity() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    /// Creates a constant-0 dB-peak-gain bandpass biquad centered at `center_hz`.
    pub fn bandpass(sample_rate_hz: f32, center_hz: f32, q: f32) -> Self {
        let sr = clamp_f32(sample_rate_hz, 1_000.0, 192_000.0);
        let fc = clamp_f32(center_hz, 5.0, sr * 0.45);
        let q_clamped = clamp_f32(q, 0.5, 12.0);

        let w0 = TAU * fc / sr;
        let cos_w0 = cos_f32(w0);
        let alpha = sin_f32(w0) / (2.0 * q_clamped);
        let a0 = 1.0 + alpha;
        let inv_a0 = 1.0 / a0;

        Self {
            b0: alpha * inv_a0,
            b1: 0.0,
            b2: -alpha * inv_a0,
            a1: (-2.0 * cos_w0) * inv_a0,
            a2: (1.0 - alpha) * inv_a0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    /// Creates a low-pass biquad filter with cutoff `cutoff_hz` and quality factor `q`.
    pub fn lowpass(sample_rate_hz: f32, cutoff_hz: f32, q: f32) -> Self {
        let sr = clamp_f32(sample_rate_hz, 1_000.0, 192_000.0);
        let fc = clamp_f32(cutoff_hz, 5.0, sr * 0.45);
        let q_clamped = clamp_f32(q, 0.5, 12.0);

        let w0 = TAU * fc / sr;
        let cos_w0 = cos_f32(w0);
        let one_minus_cos = 1.0 - cos_w0;
        let alpha = sin_f32(w0) / (2.0 * q_clamped);
        let a0 = 1.0 + alpha;
        let inv_a0 = 1.0 / a0;

        Self {
            b0: (one_minus_cos * 0.5) * inv_a0,
            b1: one_minus_cos * inv_a0,
            b2: (one_minus_cos * 0.5) * inv_a0,
            a1: (-2.0 * cos_w0) * inv_a0,
            a2: (1.0 - alpha) * inv_a0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    /// Updates bandpass coefficients while preserving filter delay state when possible.
    pub fn set_bandpass(&mut self, sample_rate_hz: f32, center_hz: f32, q: f32) {
        let next = Self::bandpass(sample_rate_hz, center_hz, q);
        self.b0 = next.b0;
        self.b1 = next.b1;
        self.b2 = next.b2;
        self.a1 = next.a1;
        self.a2 = next.a2;
    }

    /// Returns the internal delay state `(z1, z2)`.
    #[inline]
    pub const fn state(&self) -> (f32, f32) {
        (self.z1, self.z2)
    }

    /// Restores the internal delay state `(z1, z2)`.
    #[inline]
    pub fn set_state(&mut self, z1: f32, z2: f32) {
        self.z1 = if z1.is_finite() { z1 } else { 0.0 };
        self.z2 = if z2.is_finite() { z2 } else { 0.0 };
    }

    /// Clears internal filter delay memory.
    #[inline]
    pub fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }

    /// Processes a single sample through Direct Form II Transposed state.
    #[inline]
    pub fn process(&mut self, input: f32) -> f32 {
        let x = if input.is_finite() { input } else { 0.0 };
        let y = self.b0 * x + self.z1;
        let next_z1 = self.b1 * x - self.a1 * y + self.z2;
        let next_z2 = self.b2 * x - self.a2 * y;

        if !y.is_finite() || !next_z1.is_finite() || !next_z2.is_finite() {
            self.reset();
            return 0.0;
        }

        self.z1 = next_z1;
        self.z2 = next_z2;
        y
    }
}
