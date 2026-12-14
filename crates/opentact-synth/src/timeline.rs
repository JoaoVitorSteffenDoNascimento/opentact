//! Zero-allocation streaming Timeline driver and player for video-synchronized `.tact` v0.3 scenes.

use opentact_core::{
    find_palette_material, validate_timeline, PaletteIter, TactError, TimelineEvent,
    TimelineEventKind, TimelineIter,
};

use crate::{
    engine::{SynthConfig, TactileSynth, TouchState},
    math::{clamp_f32, exp_neg_f32},
};

/// Conversion factor mapping Timeline `Impact.intensity` (`0.0 ..= 1.0`) to `normal_force_n`.
///
/// `normal_force_n = intensity * 3.0`:
/// - `intensity = 0.5` maps to `1.5 N` (nominal `force_scale = 1.0` in `TactileSynth`),
/// - `intensity = 1.0` maps to `3.0 N` (maximum `force_scale = 2.0` in `TactileSynth`).
pub const IMPACT_INTENSITY_TO_FORCE_N: f32 = 3.0;

/// Deterministic snapshot of a [`TimelineDriver`] cursor and dynamic targets.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TimelineDriverSnapshot {
    /// Number of events already dispatched from the Timeline stream.
    pub dispatched_events: u32,
    /// Current playback cursor in samples.
    pub current_sample: u64,
    /// Target lateral velocity (`m/s`).
    pub target_velocity: f32,
    /// Target normal contact force (`N`).
    pub target_force: f32,
    /// Smoothed lateral velocity (`m/s`).
    pub smooth_velocity: f32,
    /// Smoothed normal contact force (`N`).
    pub smooth_force: f32,
    /// Active palette material ID (`None` encoded as `0xFF` / `has_active = false`).
    pub active_material_id: Option<u8>,
}

/// Zero-allocation Timeline state machine driving an external [`TactileSynth`].
///
/// Used both by [`TimelinePlayer`] and the zero-`malloc` C99 FFI (`TactTimelinePlayer`).
#[derive(Debug, Clone)]
pub struct TimelineDriver<'a> {
    tact_bytes: &'a [u8],
    events: TimelineIter<'a>,
    next_event: Option<TimelineEvent>,
    dispatched_events: u32,
    sample_rate_hz: u32,
    duration_ms: u64,
    current_sample: u64,
    target_velocity: f32,
    target_force: f32,
    smooth_velocity: f32,
    smooth_force: f32,
    smooth_coeff: f32,
    active_material_id: Option<u8>,
}

impl<'a> TimelineDriver<'a> {
    /// Validates `tact_bytes` as a Timeline stream and initializes a streaming driver.
    pub fn new(tact_bytes: &'a [u8], sample_rate_hz: u32) -> Result<Self, TactError> {
        let duration_ms = validate_timeline(tact_bytes)?;
        let mut events = TimelineIter::from_payload(tact_bytes)?;
        let next_event = match events.next() {
            Some(res) => Some(res?),
            None => None,
        };

        let sr = sample_rate_hz.max(1_000);
        // ~4 ms one-pole smoothing time constant to avoid clicks between Slide events
        let smooth_coeff = exp_neg_f32(1.0 / (0.004 * (sr as f32)));

        Ok(Self {
            tact_bytes,
            events,
            next_event,
            dispatched_events: 0,
            sample_rate_hz: sr,
            duration_ms,
            current_sample: 0,
            target_velocity: 0.0,
            target_force: 0.0,
            smooth_velocity: 0.0,
            smooth_force: 0.0,
            smooth_coeff,
            active_material_id: None,
        })
    }

    /// Resets the playback cursor and event iterator back to sample `0`.
    pub fn reset(&mut self) -> Result<(), TactError> {
        let mut events = TimelineIter::from_payload(self.tact_bytes)?;
        let next_event = match events.next() {
            Some(res) => Some(res?),
            None => None,
        };
        self.events = events;
        self.next_event = next_event;
        self.dispatched_events = 0;
        self.current_sample = 0;
        self.target_velocity = 0.0;
        self.target_force = 0.0;
        self.smooth_velocity = 0.0;
        self.smooth_force = 0.0;
        self.active_material_id = None;
        Ok(())
    }

    /// Captures the Timeline playback cursor and smoothing state.
    pub const fn snapshot(&self) -> TimelineDriverSnapshot {
        TimelineDriverSnapshot {
            dispatched_events: self.dispatched_events,
            current_sample: self.current_sample,
            target_velocity: self.target_velocity,
            target_force: self.target_force,
            smooth_velocity: self.smooth_velocity,
            smooth_force: self.smooth_force,
            active_material_id: self.active_material_id,
        }
    }

    /// Restores the Timeline playback cursor by re-advancing `dispatched_events`.
    pub fn restore(&mut self, snap: TimelineDriverSnapshot) -> Result<(), TactError> {
        self.reset()?;
        for _ in 0..snap.dispatched_events {
            self.next_event = match self.events.next() {
                Some(res) => Some(res?),
                None => None,
            };
        }
        self.dispatched_events = snap.dispatched_events;
        self.current_sample = snap.current_sample;
        self.target_velocity = snap.target_velocity;
        self.target_force = snap.target_force;
        self.smooth_velocity = snap.smooth_velocity;
        self.smooth_force = snap.smooth_force;
        self.active_material_id = snap.active_material_id;
        Ok(())
    }

    /// Returns `true` once all events in the Timeline stream have been dispatched.
    #[inline]
    pub const fn is_finished(&self) -> bool {
        self.next_event.is_none()
    }

    /// Returns the timestamp (in milliseconds) of the final event in this Timeline.
    #[inline]
    pub const fn duration_ms(&self) -> u64 {
        self.duration_ms
    }

    /// Returns the current playback cursor in samples.
    #[inline]
    pub const fn current_sample(&self) -> u64 {
        self.current_sample
    }

    fn switch_material(&mut self, synth: &mut TactileSynth, material_id: u8) -> Result<(), TactError> {
        if self.active_material_id == Some(material_id) {
            return Ok(());
        }
        let Some(mat) = find_palette_material(self.tact_bytes, material_id)? else {
            return Err(TactError::UnknownMaterialId(material_id));
        };
        synth.set_material(mat);
        self.active_material_id = Some(material_id);
        Ok(())
    }

    fn apply_event(&mut self, synth: &mut TactileSynth, ev: TimelineEvent) -> Result<(), TactError> {
        match ev.kind {
            TimelineEventKind::TouchStart {
                material_id,
                normal_force_n,
            } => {
                self.switch_material(synth, material_id)?;
                self.target_force = clamp_f32(normal_force_n, 0.0, 10.0);
                self.target_velocity = 0.0;
                if synth.material().transient_impact > 0.0 && self.target_force > 0.0 {
                    synth.trigger_impact(self.target_force * 0.4);
                }
            }
            TimelineEventKind::Slide {
                velocity_m_s,
                normal_force_n,
            } => {
                self.target_velocity = clamp_f32(velocity_m_s, 0.0, 2.0);
                self.target_force = clamp_f32(normal_force_n, 0.0, 10.0);
            }
            TimelineEventKind::Impact {
                material_id,
                intensity,
            } => {
                // Switch material BEFORE triggering the transient so resonant frequency,
                // stiffness, and damping reflect the impacted material immediately.
                self.switch_material(synth, material_id)?;
                let clamped_int = clamp_f32(intensity, 0.0, 1.0);
                if clamped_int > 0.0 {
                    synth.trigger_impact(clamped_int * IMPACT_INTENSITY_TO_FORCE_N);
                }
            }
            TimelineEventKind::TouchEnd => {
                self.target_velocity = 0.0;
                self.target_force = 0.0;
            }
        }
        Ok(())
    }

    #[inline]
    fn event_due_sample(&self, timestamp_ms: u64) -> u64 {
        timestamp_ms.saturating_mul(u64::from(self.sample_rate_hz)) / 1_000
    }

    /// Renders `out.len()` consecutive samples using the caller-provided `synth`.
    pub fn render_with_synth(
        &mut self,
        synth: &mut TactileSynth,
        out: &mut [f32],
    ) -> Result<(), TactError> {
        let one_minus = 1.0 - self.smooth_coeff;

        for slot in out.iter_mut() {
            while let Some(ev) = self.next_event {
                if self.event_due_sample(ev.timestamp_ms) <= self.current_sample {
                    self.apply_event(synth, ev)?;
                    self.dispatched_events = self.dispatched_events.saturating_add(1);
                    self.next_event = match self.events.next() {
                        Some(res) => Some(res?),
                        None => None,
                    };
                } else {
                    break;
                }
            }

            self.smooth_velocity =
                self.smooth_velocity * self.smooth_coeff + self.target_velocity * one_minus;
            self.smooth_force =
                self.smooth_force * self.smooth_coeff + self.target_force * one_minus;

            *slot = synth.next_sample(&TouchState {
                slide_velocity_m_s: self.smooth_velocity,
                normal_force_n: self.smooth_force,
                trigger_impact: false,
            });
            self.current_sample = self.current_sample.saturating_add(1);
        }

        Ok(())
    }
}

/// Self-contained zero-allocation streaming Timeline player owning its [`TactileSynth`].
#[derive(Debug, Clone)]
pub struct TimelinePlayer<'a> {
    driver: TimelineDriver<'a>,
    synth: TactileSynth,
}

impl<'a> TimelinePlayer<'a> {
    /// Validates `tact_bytes` as a Timeline payload and prepares a zero-alloc streaming player.
    pub fn new(tact_bytes: &'a [u8], config: SynthConfig) -> Result<Self, TactError> {
        let driver = TimelineDriver::new(tact_bytes, config.sample_rate_hz)?;
        let mut palette_iter = PaletteIter::from_payload(tact_bytes)?;
        let first_entry = match palette_iter.next() {
            Some(res) => res?,
            None => return Err(TactError::MissingTimelineData),
        };

        Ok(Self {
            driver,
            synth: TactileSynth::new(first_entry.material, config),
        })
    }

    /// Resets both the Timeline cursor and the underlying synthesizer state.
    pub fn reset(&mut self) -> Result<(), TactError> {
        self.synth.reset();
        self.driver.reset()
    }

    /// Returns `true` once all events in the Timeline stream have been dispatched.
    #[inline]
    pub const fn is_finished(&self) -> bool {
        self.driver.is_finished()
    }

    /// Returns the timestamp (in milliseconds) of the final event in this Timeline.
    #[inline]
    pub const fn duration_ms(&self) -> u64 {
        self.driver.duration_ms()
    }

    /// Returns the current playback cursor in samples.
    #[inline]
    pub const fn current_sample(&self) -> u64 {
        self.driver.current_sample()
    }

    /// Renders `out.len()` consecutive samples from the current playback cursor.
    pub fn render(&mut self, out: &mut [f32]) -> Result<(), TactError> {
        self.driver.render_with_synth(&mut self.synth, out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opentact_core::{encode_timeline, Material, PaletteEntry};

    #[test]
    fn timeline_player_switches_material_before_impact_and_resets_cleanly() {
        let soft_mat = Material {
            roughness: 0.12,
            grain_density: 0.15,
            friction: 0.90,
            stiffness: 0.20,
            damping: 0.88,
            transient_impact: 0.0,
            resonant_freq_hz: 55.0,
            thermal: None,
        };
        let click_mat = Material {
            roughness: 0.10,
            grain_density: 0.05,
            friction: 0.20,
            stiffness: 0.92,
            damping: 0.25,
            transient_impact: 0.96,
            resonant_freq_hz: 285.0,
            thermal: None,
        };

        let palette = [
            PaletteEntry {
                material_id: 0,
                material: soft_mat,
            },
            PaletteEntry {
                material_id: 1,
                material: click_mat,
            },
        ];
        let events = [
            TimelineEvent {
                delta_ms: 0,
                timestamp_ms: 0,
                kind: TimelineEventKind::TouchStart {
                    material_id: 0,
                    normal_force_n: 1.0,
                },
            },
            TimelineEvent {
                delta_ms: 200,
                timestamp_ms: 200,
                kind: TimelineEventKind::Impact {
                    material_id: 1,
                    intensity: 0.95,
                },
            },
            TimelineEvent {
                delta_ms: 300,
                timestamp_ms: 500,
                kind: TimelineEventKind::TouchEnd,
            },
        ];

        let mut bin = [0u8; 128];
        let len = encode_timeline(&palette, &events, &mut bin).unwrap();

        let mut player = TimelinePlayer::new(&bin[..len], SynthConfig::new(8_000)).unwrap();
        assert!(!player.is_finished());

        let mut out_a = [0.0f32; 4_800]; // 600 ms at 8 kHz
        player.render(&mut out_a).unwrap();
        assert!(player.is_finished());

        for &s in &out_a {
            assert!(s.is_finite());
            assert!((-1.0..=1.0).contains(&s));
        }

        let pre_peak = out_a[..1_440].iter().map(|s| s.abs()).fold(0.0f32, f32::max);
        let post_peak = out_a[1_600..2_200]
            .iter()
            .map(|s| s.abs())
            .fold(0.0f32, f32::max);
        assert!(
            post_peak > 0.30 && post_peak > pre_peak * 10.0,
            "expected material switch + impact peak > 0.30 (got post={post_peak}, pre={pre_peak})"
        );

        // Reset and verify bit-exact replay
        player.reset().unwrap();
        assert!(!player.is_finished());
        let mut out_b = [0.0f32; 4_800];
        player.render(&mut out_b).unwrap();
        assert!(player.is_finished());
        assert_eq!(out_a, out_b);
    }
}
