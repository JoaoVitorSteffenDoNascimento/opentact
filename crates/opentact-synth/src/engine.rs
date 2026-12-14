//! Core physical tactile synthesis engine (`TactileSynth`).

use opentact_core::Material;

use crate::{
    envelope::AdsrEnvelope,
    filter::Biquad,
    math::{clamp_f32, sin_f32, soft_clip_f32, TAU},
    prng::Xorshift32,
};

/// Dynamic contact state supplied by the host physics engine or UI pointer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TouchState {
    /// Lateral sliding speed across the surface in meters per second (`m/s`).
    pub slide_velocity_m_s: f32,
    /// Normal contact force pressing into the surface in Newtons (`N`).
    pub normal_force_n: f32,
    /// Rising edge (`false -> true`) triggers a contact transient impact.
    pub trigger_impact: bool,
}

impl Default for TouchState {
    fn default() -> Self {
        Self {
            slide_velocity_m_s: 0.0,
            normal_force_n: 1.0,
            trigger_impact: false,
        }
    }
}

/// Synthesis configuration for [`TactileSynth`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SynthConfig {
    /// Output sample rate in Hertz (e.g. `44_100` for audio/DualSense, `8_000` for LRA/MCU).
    pub sample_rate_hz: u32,
    /// Deterministic PRNG seed for grain noise generation.
    pub seed: u32,
}

impl SynthConfig {
    /// Creates a synthesis configuration with the given sample rate and default `"TACT"` seed.
    pub const fn new(sample_rate_hz: u32) -> Self {
        Self {
            sample_rate_hz: if sample_rate_hz < 1_000 {
                1_000
            } else {
                sample_rate_hz
            },
            seed: Xorshift32::DEFAULT_SEED,
        }
    }
}

impl Default for SynthConfig {
    fn default() -> Self {
        Self::new(44_100)
    }
}

/// Serializable deterministic snapshot of a [`TactileSynth`] instance.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SynthStateSnapshot {
    /// Active tactile material parameters.
    pub material: Material,
    /// PRNG state word.
    pub prng_state: u32,
    /// Texture bandpass delay states `(z1, z2)`.
    pub texture_bp_state: (f32, f32),
    /// Output low-pass delay states `(z1, z2)`.
    pub output_lp_state: (f32, f32),
    /// Impact ADSR `(stage_code, level)`.
    pub impact_env_state: (u8, f32),
    /// Modal oscillator phase in radians.
    pub modal_phase: f32,
    /// Stick-slip friction oscillator phase in radians.
    pub friction_phase: f32,
    /// Previous impact trigger edge flag.
    pub prev_trigger: bool,
    /// Active impact gain scalar.
    pub impact_gain: f32,
    /// Remaining broadband click samples.
    pub click_samples_left: u32,
}

/// Deterministic, zero-allocation physical tactile synthesizer.
#[derive(Debug, Clone)]
pub struct TactileSynth {
    material: Material,
    sample_rate_f32: f32,
    seed: u32,
    prng: Xorshift32,
    texture_bp: Biquad,
    output_lp: Biquad,
    impact_env: AdsrEnvelope,
    modal_phase: f32,
    friction_phase: f32,
    prev_trigger: bool,
    impact_gain: f32,
    click_samples_left: u32,
}

impl TactileSynth {
    /// Creates a new physical synthesizer for `material` and `config`.
    pub fn new(material: Material, config: SynthConfig) -> Self {
        let sr_u32 = if config.sample_rate_hz < 1_000 {
            1_000
        } else {
            config.sample_rate_hz
        };
        let sr = sr_u32 as f32;
        let q = Self::bandpass_q(&material);
        let decay_s = Self::impact_decay_s(&material);

        Self {
            material,
            sample_rate_f32: sr,
            seed: config.seed,
            prng: Xorshift32::new(config.seed),
            texture_bp: Biquad::bandpass(sr, material.resonant_freq_hz, q),
            output_lp: Biquad::lowpass(sr, 400.0, core::f32::consts::FRAC_1_SQRT_2),
            impact_env: AdsrEnvelope::new(sr, 0.0015, decay_s, 0.0, 0.01),
            modal_phase: 0.0,
            friction_phase: 0.0,
            prev_trigger: false,
            impact_gain: 0.0,
            click_samples_left: 0,
        }
    }

    #[inline]
    fn bandpass_q(material: &Material) -> f32 {
        let damping = clamp_f32(material.damping, 0.0, 1.0);
        0.8 + (1.0 - damping) * 3.2
    }

    #[inline]
    fn impact_decay_s(material: &Material) -> f32 {
        let damping = clamp_f32(material.damping, 0.0, 1.0);
        0.015 + (1.0 - damping) * 0.14
    }

    /// Replaces the active tactile material and updates filter/envelope tuning smoothly.
    pub fn set_material(&mut self, material: Material) {
        self.material = material;
        let q = Self::bandpass_q(&material);
        let decay_s = Self::impact_decay_s(&material);
        self.texture_bp
            .set_bandpass(self.sample_rate_f32, material.resonant_freq_hz, q);
        self.impact_env.set_decay_s(self.sample_rate_f32, decay_s);
    }

    /// Returns a reference to the currently loaded material.
    #[inline]
    pub const fn material(&self) -> &Material {
        &self.material
    }

    /// Captures the full internal DSP state without heap allocation.
    pub fn snapshot(&self) -> SynthStateSnapshot {
        SynthStateSnapshot {
            material: self.material,
            prng_state: self.prng.state(),
            texture_bp_state: self.texture_bp.state(),
            output_lp_state: self.output_lp.state(),
            impact_env_state: self.impact_env.snapshot(),
            modal_phase: self.modal_phase,
            friction_phase: self.friction_phase,
            prev_trigger: self.prev_trigger,
            impact_gain: self.impact_gain,
            click_samples_left: self.click_samples_left,
        }
    }

    /// Restores full internal DSP state from a [`SynthStateSnapshot`].
    pub fn restore(&mut self, snap: SynthStateSnapshot) {
        self.set_material(snap.material);
        self.prng = Xorshift32::new(snap.prng_state);
        self.texture_bp
            .set_state(snap.texture_bp_state.0, snap.texture_bp_state.1);
        self.output_lp
            .set_state(snap.output_lp_state.0, snap.output_lp_state.1);
        self.impact_env
            .restore(snap.impact_env_state.0, snap.impact_env_state.1);
        self.modal_phase = snap.modal_phase;
        self.friction_phase = snap.friction_phase;
        self.prev_trigger = snap.prev_trigger;
        self.impact_gain = snap.impact_gain;
        self.click_samples_left = snap.click_samples_left;
    }

    /// Resets oscillator phases, filter memories, PRNG state, and transient envelope.
    pub fn reset(&mut self) {
        self.prng = Xorshift32::new(self.seed);
        self.texture_bp.reset();
        self.output_lp.reset();
        self.impact_env.reset();
        self.modal_phase = 0.0;
        self.friction_phase = 0.0;
        self.prev_trigger = false;
        self.impact_gain = 0.0;
        self.click_samples_left = 0;
    }

    /// Explicitly triggers a contact transient impact scaled by `normal_force_n`.
    pub fn trigger_impact(&mut self, normal_force_n: f32) {
        let force_scale = clamp_f32(normal_force_n / 1.5, 0.15, 2.0);
        let transient = clamp_f32(self.material.transient_impact, 0.0, 1.0);
        let stiffness = clamp_f32(self.material.stiffness, 0.0, 1.0);

        self.impact_gain = transient * (0.35 + 0.65 * stiffness) * force_scale;
        self.modal_phase = 0.0;
        self.click_samples_left = ((self.sample_rate_f32 * 0.003) as u32).max(1);
        if self.impact_gain > 0.0 {
            self.impact_env.trigger();
        }
    }

    /// Synthesizes the next normalized sample in `[-1.0, 1.0]`.
    pub fn next_sample(&mut self, touch: &TouchState) -> f32 {
        if touch.trigger_impact && !self.prev_trigger {
            self.trigger_impact(touch.normal_force_n);
        }
        self.prev_trigger = touch.trigger_impact;

        let roughness = clamp_f32(self.material.roughness, 0.0, 1.0);
        let grain_density = clamp_f32(self.material.grain_density, 0.0, 1.0);
        let friction = clamp_f32(self.material.friction, 0.0, 1.0);
        let stiffness = clamp_f32(self.material.stiffness, 0.0, 1.0);
        let damping = clamp_f32(self.material.damping, 0.0, 1.0);
        let freq_hz = clamp_f32(self.material.resonant_freq_hz, 10.0, 400.0);

        // 1. Impact Transient Bus (modal damped sinusoid + short contact click)
        let env = self.impact_env.next_sample();
        let impact_bus = if env > 0.0 && self.impact_gain > 0.0 {
            let modal_inc = TAU * freq_hz / self.sample_rate_f32;
            self.modal_phase += modal_inc;
            if self.modal_phase >= TAU {
                self.modal_phase -= TAU;
            }
            let fundamental = sin_f32(self.modal_phase);
            let harmonic = if freq_hz * 2.0 <= 400.0 {
                0.22 * stiffness * sin_f32(self.modal_phase * 2.0)
            } else {
                0.0
            };
            let click = if self.click_samples_left > 0 {
                self.click_samples_left -= 1;
                0.35 * stiffness * self.prng.next_bipolar_f32()
            } else {
                0.0
            };
            (fundamental + harmonic + click) * env * self.impact_gain
        } else {
            self.click_samples_left = 0;
            0.0
        };

        // 2. Continuous Texture & Stick-Slip Friction Bus
        let vel = clamp_f32(touch.slide_velocity_m_s, 0.0, 5.0);
        let force = clamp_f32(touch.normal_force_n, 0.0, 20.0);
        let texture_bus = if vel > 0.001 && force > 0.001 {
            let vel_norm = clamp_f32(vel / 0.20, 0.0, 2.0);
            let force_norm = clamp_f32(force, 0.0, 2.0);

            // Micro-grain impulse rate scaled by spatial grain density & sliding velocity
            let grain_prob = clamp_f32(
                (0.02 + 0.98 * grain_density)
                    * (0.15 + 0.85 * vel_norm)
                    * (400.0 / self.sample_rate_f32)
                    * 3.0,
                0.0,
                1.0,
            );
            let noise = self.prng.next_bipolar_f32();
            let grain_hit = if self.prng.next_unit_f32() < grain_prob {
                self.prng.next_bipolar_f32() * 1.8
            } else {
                0.0
            };

            let grit_exc =
                (0.35 * noise + 0.65 * grain_hit) * roughness * (0.30 + 0.70 * grain_density);
            let shaped_grit = self.texture_bp.process(grit_exc);

            // Low-frequency stick-slip friction modulation (12..120 Hz)
            let slip_hz = clamp_f32(12.0 + 45.0 * friction * vel_norm, 12.0, 120.0);
            self.friction_phase += TAU * slip_hz / self.sample_rate_f32;
            if self.friction_phase >= TAU {
                self.friction_phase -= TAU;
            }
            let stick_slip = sin_f32(self.friction_phase)
                * friction
                * (0.15 + 0.45 * roughness)
                * (0.35 + 0.65 * damping);

            (shaped_grit * 1.15 + stick_slip * 0.45) * vel_norm * (0.35 + 0.65 * force_norm)
        } else {
            // Drain biquad smoothly without advancing grain noise during stillness
            self.texture_bp.process(0.0) * 0.0
        };

        // 3. Tactile-band 400 Hz low-pass conditioner + smooth saturation into (-1.0, 1.0)
        let conditioned = self.output_lp.process(texture_bus + impact_bus);
        soft_clip_f32(conditioned * 1.15)
    }

    /// Renders a block of samples under a steady `touch` state (triggering impact once if set).
    pub fn render(&mut self, touch: &TouchState, out: &mut [f32]) {
        if let Some((first, rest)) = out.split_first_mut() {
            *first = self.next_sample(touch);
            let steady = TouchState {
                trigger_impact: false,
                ..*touch
            };
            for sample in rest.iter_mut() {
                *sample = self.next_sample(&steady);
            }
        }
    }

    /// Renders a canonical touch gesture: initial contact impact + velocity slide ramp + release.
    pub fn render_gesture(&mut self, peak_velocity_m_s: f32, normal_force_n: f32, out: &mut [f32]) {
        let total = out.len();
        if total == 0 {
            return;
        }
        let peak_v = clamp_f32(peak_velocity_m_s, 0.0, 5.0);
        let force = clamp_f32(normal_force_n, 0.0, 20.0);

        let impact_idx = (total / 40).max(1); // 2.5%
        let slide_start = (total * 15) / 100; // 15%
        let plateau_start = (total * 30) / 100; // 30%
        let plateau_end = (total * 80) / 100; // 80%
        let slide_end = (total * 95) / 100; // 95%

        for (i, slot) in out.iter_mut().enumerate() {
            let touch = if i < impact_idx {
                TouchState {
                    slide_velocity_m_s: 0.0,
                    normal_force_n: 0.0,
                    trigger_impact: false,
                }
            } else if i == impact_idx {
                TouchState {
                    slide_velocity_m_s: 0.0,
                    normal_force_n: force,
                    trigger_impact: true,
                }
            } else if i < slide_start {
                TouchState {
                    slide_velocity_m_s: 0.0,
                    normal_force_n: force,
                    trigger_impact: false,
                }
            } else if i < plateau_start {
                let span = (plateau_start - slide_start).max(1) as f32;
                let alpha = (i - slide_start) as f32 / span;
                TouchState {
                    slide_velocity_m_s: peak_v * alpha,
                    normal_force_n: force,
                    trigger_impact: false,
                }
            } else if i < plateau_end {
                TouchState {
                    slide_velocity_m_s: peak_v,
                    normal_force_n: force,
                    trigger_impact: false,
                }
            } else if i < slide_end {
                let span = (slide_end - plateau_end).max(1) as f32;
                let alpha = 1.0 - ((i - plateau_end) as f32 / span);
                TouchState {
                    slide_velocity_m_s: peak_v * alpha,
                    normal_force_n: force,
                    trigger_impact: false,
                }
            } else {
                TouchState {
                    slide_velocity_m_s: 0.0,
                    normal_force_n: 0.0,
                    trigger_impact: false,
                }
            };

            *slot = self.next_sample(&touch);
        }
    }
}
