//! Zero-allocation, `#![no_std]`, `#![forbid(unsafe_code)]` WebAssembly tactile engine.
//!
//! Exports a clean C ABI for `wasm32-unknown-unknown` with zero `wasm-bindgen`, zero external
//! dependencies, and static atomic state storage (zero `static mut`, zero `unsafe`).

#![cfg_attr(target_arch = "wasm32", no_std)]
#![deny(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]

use core::sync::atomic::{AtomicBool, AtomicU16, AtomicU32, AtomicU64, AtomicU8, Ordering};

use opentact_core::{decode, Material, PaletteIter, ThermalProperties};
use opentact_synth::{
    SynthConfig, SynthStateSnapshot, TactileSynth, TimelineDriver, TimelineDriverSnapshot,
    TouchState,
};

#[cfg(target_arch = "wasm32")]
#[panic_handler]
fn wasm_panic(_info: &core::panic::PanicInfo<'_>) -> ! {
    loop {}
}

/// Capacity in bytes of the static `.tact` input staging buffer (`1024` bytes).
pub const WASM_INPUT_CAPACITY: usize = 1024;

/// Maximum PCM `f32` frames rendered per `opentact_wasm_render` call (`512` frames).
pub const WASM_OUTPUT_CAPACITY: usize = 512;

const MODE_UNINIT: u8 = 0;
const MODE_MATERIAL: u8 = 1;
const MODE_TIMELINE: u8 = 2;

const ERR_UNINIT: i32 = -10;
const ERR_INVALID_INPUT: i32 = -11;
const ERR_OUT_OF_RANGE: i32 = -9;

struct AtomicF32(AtomicU32);

impl AtomicF32 {
    const fn from_bits(bits: u32) -> Self {
        Self(AtomicU32::new(bits))
    }

    const fn zero() -> Self {
        Self::from_bits(0)
    }

    fn load(&self) -> f32 {
        f32::from_bits(self.0.load(Ordering::Relaxed))
    }

    fn store(&self, val: f32) {
        self.0.store(val.to_bits(), Ordering::Relaxed);
    }
}

struct AtomicMaterialState {
    roughness: AtomicF32,
    grain_density: AtomicF32,
    friction: AtomicF32,
    stiffness: AtomicF32,
    damping: AtomicF32,
    transient_impact: AtomicF32,
    resonant_freq_hz: AtomicF32,
    has_thermal: AtomicBool,
    temperature_c: AtomicF32,
    conductivity: AtomicF32,
}

impl AtomicMaterialState {
    const fn new() -> Self {
        Self {
            roughness: AtomicF32::zero(),
            grain_density: AtomicF32::zero(),
            friction: AtomicF32::zero(),
            stiffness: AtomicF32::zero(),
            damping: AtomicF32::zero(),
            transient_impact: AtomicF32::zero(),
            resonant_freq_hz: AtomicF32::from_bits(0x42C8_0000), // 100.0f32
            has_thermal: AtomicBool::new(false),
            temperature_c: AtomicF32::from_bits(0x41B0_0000), // 22.0f32
            conductivity: AtomicF32::zero(),
        }
    }

    fn store(&self, m: &Material) {
        self.roughness.store(m.roughness);
        self.grain_density.store(m.grain_density);
        self.friction.store(m.friction);
        self.stiffness.store(m.stiffness);
        self.damping.store(m.damping);
        self.transient_impact.store(m.transient_impact);
        self.resonant_freq_hz.store(m.resonant_freq_hz);
        match m.thermal {
            Some(t) => {
                self.has_thermal.store(true, Ordering::Relaxed);
                self.temperature_c.store(t.temperature_c);
                self.conductivity.store(t.conductivity);
            }
            None => {
                self.has_thermal.store(false, Ordering::Relaxed);
            }
        }
    }

    fn load(&self) -> Material {
        let thermal = if self.has_thermal.load(Ordering::Relaxed) {
            Some(ThermalProperties {
                temperature_c: self.temperature_c.load(),
                conductivity: self.conductivity.load(),
            })
        } else {
            None
        };
        Material {
            roughness: self.roughness.load(),
            grain_density: self.grain_density.load(),
            friction: self.friction.load(),
            stiffness: self.stiffness.load(),
            damping: self.damping.load(),
            transient_impact: self.transient_impact.load(),
            resonant_freq_hz: self.resonant_freq_hz.load(),
            thermal,
        }
    }
}

struct AtomicRuntime {
    mode: AtomicU8,
    input_len: AtomicU16,
    sample_rate_hz: AtomicU32,
    seed: AtomicU32,
    mat: AtomicMaterialState,
    // Synth snapshot fields
    prng_state: AtomicU32,
    bp_z1: AtomicF32,
    bp_z2: AtomicF32,
    lp_z1: AtomicF32,
    lp_z2: AtomicF32,
    env_stage: AtomicU8,
    env_level: AtomicF32,
    modal_phase: AtomicF32,
    friction_phase: AtomicF32,
    prev_trigger: AtomicBool,
    impact_gain: AtomicF32,
    click_samples_left: AtomicU32,
    // Touch state
    touch_velocity: AtomicF32,
    touch_force: AtomicF32,
    touch_trigger: AtomicBool,
    // Timeline snapshot fields
    tl_dispatched_events: AtomicU32,
    tl_current_sample: AtomicU64,
    tl_target_velocity: AtomicF32,
    tl_target_force: AtomicF32,
    tl_smooth_velocity: AtomicF32,
    tl_smooth_force: AtomicF32,
    tl_has_active_mat: AtomicBool,
    tl_active_mat_id: AtomicU8,
    tl_finished: AtomicBool,
}

impl AtomicRuntime {
    const fn new() -> Self {
        Self {
            mode: AtomicU8::new(MODE_UNINIT),
            input_len: AtomicU16::new(0),
            sample_rate_hz: AtomicU32::new(44_100),
            seed: AtomicU32::new(0),
            mat: AtomicMaterialState::new(),
            prng_state: AtomicU32::new(0x5441_4354),
            bp_z1: AtomicF32::zero(),
            bp_z2: AtomicF32::zero(),
            lp_z1: AtomicF32::zero(),
            lp_z2: AtomicF32::zero(),
            env_stage: AtomicU8::new(0),
            env_level: AtomicF32::zero(),
            modal_phase: AtomicF32::zero(),
            friction_phase: AtomicF32::zero(),
            prev_trigger: AtomicBool::new(false),
            impact_gain: AtomicF32::zero(),
            click_samples_left: AtomicU32::new(0),
            touch_velocity: AtomicF32::zero(),
            touch_force: AtomicF32::from_bits(0x3F80_0000), // 1.0f32
            touch_trigger: AtomicBool::new(false),
            tl_dispatched_events: AtomicU32::new(0),
            tl_current_sample: AtomicU64::new(0),
            tl_target_velocity: AtomicF32::zero(),
            tl_target_force: AtomicF32::zero(),
            tl_smooth_velocity: AtomicF32::zero(),
            tl_smooth_force: AtomicF32::zero(),
            tl_has_active_mat: AtomicBool::new(false),
            tl_active_mat_id: AtomicU8::new(0),
            tl_finished: AtomicBool::new(false),
        }
    }

    fn save_synth(&self, synth: &TactileSynth) {
        let s = synth.snapshot();
        self.mat.store(&s.material);
        self.prng_state.store(s.prng_state, Ordering::Relaxed);
        self.bp_z1.store(s.texture_bp_state.0);
        self.bp_z2.store(s.texture_bp_state.1);
        self.lp_z1.store(s.output_lp_state.0);
        self.lp_z2.store(s.output_lp_state.1);
        self.env_stage.store(s.impact_env_state.0, Ordering::Relaxed);
        self.env_level.store(s.impact_env_state.1);
        self.modal_phase.store(s.modal_phase);
        self.friction_phase.store(s.friction_phase);
        self.prev_trigger.store(s.prev_trigger, Ordering::Relaxed);
        self.impact_gain.store(s.impact_gain);
        self.click_samples_left
            .store(s.click_samples_left, Ordering::Relaxed);
    }

    fn load_synth(&self) -> TactileSynth {
        let cfg = SynthConfig {
            sample_rate_hz: self.sample_rate_hz.load(Ordering::Relaxed),
            seed: self.seed.load(Ordering::Relaxed),
        };
        let mat = self.mat.load();
        let mut synth = TactileSynth::new(mat, cfg);
        synth.restore(SynthStateSnapshot {
            material: mat,
            prng_state: self.prng_state.load(Ordering::Relaxed),
            texture_bp_state: (self.bp_z1.load(), self.bp_z2.load()),
            output_lp_state: (self.lp_z1.load(), self.lp_z2.load()),
            impact_env_state: (
                self.env_stage.load(Ordering::Relaxed),
                self.env_level.load(),
            ),
            modal_phase: self.modal_phase.load(),
            friction_phase: self.friction_phase.load(),
            prev_trigger: self.prev_trigger.load(Ordering::Relaxed),
            impact_gain: self.impact_gain.load(),
            click_samples_left: self.click_samples_left.load(Ordering::Relaxed),
        });
        synth
    }

    fn save_timeline(&self, driver: &TimelineDriver<'_>) {
        let s = driver.snapshot();
        self.tl_dispatched_events
            .store(s.dispatched_events, Ordering::Relaxed);
        self.tl_current_sample
            .store(s.current_sample, Ordering::Relaxed);
        self.tl_target_velocity.store(s.target_velocity);
        self.tl_target_force.store(s.target_force);
        self.tl_smooth_velocity.store(s.smooth_velocity);
        self.tl_smooth_force.store(s.smooth_force);
        match s.active_material_id {
            Some(id) => {
                self.tl_has_active_mat.store(true, Ordering::Relaxed);
                self.tl_active_mat_id.store(id, Ordering::Relaxed);
            }
            None => {
                self.tl_has_active_mat.store(false, Ordering::Relaxed);
            }
        }
        self.tl_finished
            .store(driver.is_finished(), Ordering::Relaxed);
    }

    fn load_timeline<'a>(&self, bytes: &'a [u8]) -> Result<TimelineDriver<'a>, ()> {
        let sr = self.sample_rate_hz.load(Ordering::Relaxed);
        let mut driver = TimelineDriver::new(bytes, sr).map_err(|_| ())?;
        let active_material_id = if self.tl_has_active_mat.load(Ordering::Relaxed) {
            Some(self.tl_active_mat_id.load(Ordering::Relaxed))
        } else {
            None
        };
        driver
            .restore(TimelineDriverSnapshot {
                dispatched_events: self.tl_dispatched_events.load(Ordering::Relaxed),
                current_sample: self.tl_current_sample.load(Ordering::Relaxed),
                target_velocity: self.tl_target_velocity.load(),
                target_force: self.tl_target_force.load(),
                smooth_velocity: self.tl_smooth_velocity.load(),
                smooth_force: self.tl_smooth_force.load(),
                active_material_id,
            })
            .map_err(|_| ())?;
        Ok(driver)
    }
}

static INPUT_BUF: [AtomicU8; WASM_INPUT_CAPACITY] =
    [const { AtomicU8::new(0) }; WASM_INPUT_CAPACITY];
static OUTPUT_PCM: [AtomicU32; WASM_OUTPUT_CAPACITY] =
    [const { AtomicU32::new(0) }; WASM_OUTPUT_CAPACITY];
static RUNTIME: AtomicRuntime = AtomicRuntime::new();

fn copy_input_to_stack(len: usize, dst: &mut [u8; WASM_INPUT_CAPACITY]) -> Option<&[u8]> {
    if len > WASM_INPUT_CAPACITY {
        return None;
    }
    for i in 0..len {
        if let (Some(src), Some(out)) = (INPUT_BUF.get(i), dst.get_mut(i)) {
            *out = src.load(Ordering::Relaxed);
        }
    }
    dst.get(..len)
}

/// Returns the input `.tact` staging buffer capacity (`1024` bytes).
#[allow(unsafe_code)]
#[no_mangle]
pub extern "C" fn opentact_wasm_input_capacity() -> u32 {
    WASM_INPUT_CAPACITY as u32
}

/// Returns the maximum PCM output block size (`512` frames).
#[allow(unsafe_code)]
#[no_mangle]
pub extern "C" fn opentact_wasm_output_capacity() -> u32 {
    WASM_OUTPUT_CAPACITY as u32
}

/// Returns the byte offset of the output PCM `f32` buffer in linear WASM memory.
#[allow(unsafe_code)]
#[no_mangle]
pub extern "C" fn opentact_wasm_output_ptr() -> u32 {
    (&OUTPUT_PCM as *const [AtomicU32; WASM_OUTPUT_CAPACITY] as usize) as u32
}

/// Writes one byte of a `.tact` asset into the static staging buffer at `index`.
#[allow(unsafe_code)]
#[no_mangle]
pub extern "C" fn opentact_wasm_input_write(index: u32, byte: u8) -> i32 {
    let Some(slot) = INPUT_BUF.get(index as usize) else {
        return ERR_OUT_OF_RANGE;
    };
    slot.store(byte, Ordering::Relaxed);
    0
}

/// Decodes a single-material `.tact` asset of `len` bytes from the staging buffer and initializes synthesis.
#[allow(unsafe_code)]
#[no_mangle]
pub extern "C" fn opentact_wasm_init_material(len: u32, sample_rate_hz: u32, seed: u32) -> i32 {
    let mut stack_buf = [0u8; WASM_INPUT_CAPACITY];
    let Some(slice) = copy_input_to_stack(len as usize, &mut stack_buf) else {
        return ERR_OUT_OF_RANGE;
    };
    let Ok(mat) = decode(slice) else {
        return ERR_INVALID_INPUT;
    };

    let sr = sample_rate_hz.max(1_000);
    RUNTIME.sample_rate_hz.store(sr, Ordering::Relaxed);
    RUNTIME.seed.store(seed, Ordering::Relaxed);
    RUNTIME.input_len.store(len as u16, Ordering::Relaxed);
    RUNTIME.touch_velocity.store(0.0);
    RUNTIME.touch_force.store(1.0);
    RUNTIME.touch_trigger.store(false, Ordering::Relaxed);

    let synth = TactileSynth::new(mat, SynthConfig { sample_rate_hz: sr, seed });
    RUNTIME.save_synth(&synth);
    RUNTIME.mode.store(MODE_MATERIAL, Ordering::Relaxed);
    0
}

/// Validates and initializes a `.tact` v0.3 Timeline payload of `len` bytes from the staging buffer.
#[allow(unsafe_code)]
#[no_mangle]
pub extern "C" fn opentact_wasm_init_timeline(len: u32, sample_rate_hz: u32, seed: u32) -> i32 {
    let mut stack_buf = [0u8; WASM_INPUT_CAPACITY];
    let Some(slice) = copy_input_to_stack(len as usize, &mut stack_buf) else {
        return ERR_OUT_OF_RANGE;
    };

    let sr = sample_rate_hz.max(1_000);
    let Ok(driver) = TimelineDriver::new(slice, sr) else {
        return ERR_INVALID_INPUT;
    };
    let mut p_iter = match PaletteIter::from_payload(slice) {
        Ok(it) => it,
        Err(_) => return ERR_INVALID_INPUT,
    };
    let first_mat = match p_iter.next() {
        Some(Ok(entry)) => entry.material,
        _ => return ERR_INVALID_INPUT,
    };

    RUNTIME.sample_rate_hz.store(sr, Ordering::Relaxed);
    RUNTIME.seed.store(seed, Ordering::Relaxed);
    RUNTIME.input_len.store(len as u16, Ordering::Relaxed);

    let synth = TactileSynth::new(
        first_mat,
        SynthConfig {
            sample_rate_hz: sr,
            seed,
        },
    );
    RUNTIME.save_synth(&synth);
    RUNTIME.save_timeline(&driver);
    RUNTIME.mode.store(MODE_TIMELINE, Ordering::Relaxed);
    0
}

/// Updates dynamic touch state (`slide_velocity_m_s`, `normal_force_n`, `trigger_impact`).
#[allow(unsafe_code)]
#[no_mangle]
pub extern "C" fn opentact_wasm_set_touch(
    slide_velocity_m_s: f32,
    normal_force_n: f32,
    trigger_impact: u32,
) -> i32 {
    if RUNTIME.mode.load(Ordering::Relaxed) == MODE_UNINIT {
        return ERR_UNINIT;
    }
    if !slide_velocity_m_s.is_finite() || !normal_force_n.is_finite() {
        return ERR_OUT_OF_RANGE;
    }
    RUNTIME.touch_velocity.store(slide_velocity_m_s);
    RUNTIME.touch_force.store(normal_force_n);
    if trigger_impact != 0 {
        RUNTIME.touch_trigger.store(true, Ordering::Relaxed);
    }
    0
}

/// Immediately triggers a transient impact scaled by `normal_force_n`.
#[allow(unsafe_code)]
#[no_mangle]
pub extern "C" fn opentact_wasm_trigger_impact(normal_force_n: f32) -> i32 {
    if RUNTIME.mode.load(Ordering::Relaxed) == MODE_UNINIT {
        return ERR_UNINIT;
    }
    if !normal_force_n.is_finite() || normal_force_n < 0.0 {
        return ERR_OUT_OF_RANGE;
    }
    let mut synth = RUNTIME.load_synth();
    synth.trigger_impact(normal_force_n);
    RUNTIME.save_synth(&synth);
    0
}

/// Renders `frames` (`0..=512`) normalized `f32` PCM samples into the static output buffer.
///
/// Returns the rendered frame count on success or a negative error code.
#[allow(unsafe_code)]
#[no_mangle]
pub extern "C" fn opentact_wasm_render(frames: u32) -> i32 {
    let n = (frames as usize).min(WASM_OUTPUT_CAPACITY);
    let mode = RUNTIME.mode.load(Ordering::Relaxed);
    if mode == MODE_UNINIT {
        return ERR_UNINIT;
    }

    let mut pcm = [0.0f32; WASM_OUTPUT_CAPACITY];
    let Some(out_slice) = pcm.get_mut(..n) else {
        return ERR_OUT_OF_RANGE;
    };
    let mut synth = RUNTIME.load_synth();

    if mode == MODE_MATERIAL {
        let touch = TouchState {
            slide_velocity_m_s: RUNTIME.touch_velocity.load(),
            normal_force_n: RUNTIME.touch_force.load(),
            trigger_impact: RUNTIME.touch_trigger.swap(false, Ordering::Relaxed),
        };
        synth.render(&touch, out_slice);
        RUNTIME.save_synth(&synth);
    } else if mode == MODE_TIMELINE {
        let len = usize::from(RUNTIME.input_len.load(Ordering::Relaxed));
        let mut stack_buf = [0u8; WASM_INPUT_CAPACITY];
        let Some(tl_bytes) = copy_input_to_stack(len, &mut stack_buf) else {
            return ERR_INVALID_INPUT;
        };
        let Ok(mut driver) = RUNTIME.load_timeline(tl_bytes) else {
            return ERR_INVALID_INPUT;
        };
        if driver.render_with_synth(&mut synth, out_slice).is_err() {
            return ERR_INVALID_INPUT;
        }
        RUNTIME.save_synth(&synth);
        RUNTIME.save_timeline(&driver);
    } else {
        return ERR_UNINIT;
    }

    for (i, &sample) in out_slice.iter().enumerate() {
        if let Some(slot) = OUTPUT_PCM.get(i) {
            slot.store(sample.to_bits(), Ordering::Relaxed);
        }
    }

    n as i32
}

/// Reads one rendered `f32` sample from the static PCM output buffer at `index`.
#[allow(unsafe_code)]
#[no_mangle]
pub extern "C" fn opentact_wasm_read_pcm(index: u32) -> f32 {
    let Some(slot) = OUTPUT_PCM.get(index as usize) else {
        return 0.0;
    };
    f32::from_bits(slot.load(Ordering::Relaxed))
}

/// Resets the active synthesizer or Timeline playback cursor back to sample `0`.
#[allow(unsafe_code)]
#[no_mangle]
pub extern "C" fn opentact_wasm_reset() -> i32 {
    let mode = RUNTIME.mode.load(Ordering::Relaxed);
    if mode == MODE_UNINIT {
        return ERR_UNINIT;
    }
    let mut synth = RUNTIME.load_synth();
    synth.reset();
    RUNTIME.save_synth(&synth);
    RUNTIME.touch_trigger.store(false, Ordering::Relaxed);

    if mode == MODE_TIMELINE {
        let len = usize::from(RUNTIME.input_len.load(Ordering::Relaxed));
        let mut stack_buf = [0u8; WASM_INPUT_CAPACITY];
        let Some(tl_bytes) = copy_input_to_stack(len, &mut stack_buf) else {
            return ERR_INVALID_INPUT;
        };
        let Ok(driver) = TimelineDriver::new(
            tl_bytes,
            RUNTIME.sample_rate_hz.load(Ordering::Relaxed),
        ) else {
            return ERR_INVALID_INPUT;
        };
        RUNTIME.save_timeline(&driver);
    }
    0
}

/// Returns `1` when Timeline playback finished, `0` while active, or negative error code.
#[allow(unsafe_code)]
#[no_mangle]
pub extern "C" fn opentact_wasm_is_finished() -> i32 {
    let mode = RUNTIME.mode.load(Ordering::Relaxed);
    match mode {
        MODE_UNINIT => ERR_UNINIT,
        MODE_MATERIAL => 0,
        MODE_TIMELINE => i32::from(RUNTIME.tl_finished.load(Ordering::Relaxed)),
        _ => ERR_UNINIT,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opentact_core::{
        encode, encode_timeline, PaletteEntry, TimelineEvent, TimelineEventKind,
    };

    #[test]
    fn wasm_abi_material_and_timeline_round_trip() {
        assert_eq!(opentact_wasm_input_capacity(), 1024);
        assert_eq!(opentact_wasm_output_capacity(), 512);
        assert!(opentact_wasm_output_ptr() != 0);

        let mat = Material {
            roughness: 0.85,
            grain_density: 0.75,
            friction: 0.70,
            stiffness: 0.90,
            damping: 0.30,
            transient_impact: 0.85,
            resonant_freq_hz: 240.0,
            thermal: None,
        };
        let mut encoded = [0u8; 20];
        let len = encode(&mat, &mut encoded).unwrap();

        for (i, &b) in encoded[..len].iter().enumerate() {
            assert_eq!(opentact_wasm_input_write(i as u32, b), 0);
        }
        assert_eq!(opentact_wasm_init_material(len as u32, 8_000, 0), 0);
        assert_eq!(opentact_wasm_set_touch(0.20, 1.5, 1), 0);
        assert_eq!(opentact_wasm_render(256), 256);

        let mut peak = 0.0f32;
        for i in 0..256u32 {
            let s = opentact_wasm_read_pcm(i);
            assert!(s.is_finite());
            assert!((-1.0..=1.0).contains(&s));
            peak = peak.max(s.abs());
        }
        assert!(peak > 0.10);

        // Timeline mode
        let palette = [PaletteEntry {
            material_id: 0,
            material: mat,
        }];
        let events = [
            TimelineEvent {
                delta_ms: 0,
                timestamp_ms: 0,
                kind: TimelineEventKind::TouchStart {
                    material_id: 0,
                    normal_force_n: 1.5,
                },
            },
            TimelineEvent {
                delta_ms: 40,
                timestamp_ms: 40,
                kind: TimelineEventKind::Impact {
                    material_id: 0,
                    intensity: 0.95,
                },
            },
            TimelineEvent {
                delta_ms: 40,
                timestamp_ms: 80,
                kind: TimelineEventKind::TouchEnd,
            },
        ];
        let mut tl = [0u8; 64];
        let tl_len = encode_timeline(&palette, &events, &mut tl).unwrap();
        for (i, &b) in tl[..tl_len].iter().enumerate() {
            assert_eq!(opentact_wasm_input_write(i as u32, b), 0);
        }
        assert_eq!(opentact_wasm_init_timeline(tl_len as u32, 8_000, 0), 0);
        assert_eq!(opentact_wasm_is_finished(), 0);

        // Render 100 ms = 800 frames (2 blocks of 400)
        assert_eq!(opentact_wasm_render(400), 400);
        assert_eq!(opentact_wasm_render(400), 400);
        assert_eq!(opentact_wasm_is_finished(), 1);
        assert_eq!(opentact_wasm_reset(), 0);
        assert_eq!(opentact_wasm_is_finished(), 0);

        // Reject invalid payload
        assert_eq!(opentact_wasm_input_write(0, b'X'), 0);
        assert!(opentact_wasm_init_material(len as u32, 8_000, 0) < 0);
    }
}
