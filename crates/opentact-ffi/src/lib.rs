//! C ABI bindings for the OpenTact (`*.tact`) binary tactile protocol and real-time synthesizer.

use opentact_core::{
    ble::{is_seq_newer, ActuatorType, BleDeviceCaps, BleTouchPacket},
    decode, encode, encode_frame, FrameDecoder, Material, TactError, ThermalProperties,
    VERSION_BYTE,
};
use opentact_synth::{SynthConfig, TactileSynth, TimelineDriver, TouchState};

const SYNTH_MAGIC: u32 = 0x5441_5359; // "TASY"
const TIMELINE_MAGIC: u32 = 0x5441_5450; // "TATP"
const FRAME_DECODER_MAGIC: u32 = 0x5441_4644; // "TAFD"

/// Status codes returned by OpenTact C ABI functions.
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TactStatus {
    /// Operation completed successfully.
    Ok = 0,
    /// A required pointer argument was `NULL`.
    NullPointer = -1,
    /// Payload did not begin with the `"TACT"` magic signature.
    InvalidMagic = -2,
    /// Payload version is unsupported by this decoder.
    UnsupportedVersion = -3,
    /// Caller output buffer is smaller than the required encoded payload size.
    BufferTooSmall = -4,
    /// Payload ended unexpectedly before completing the header or a TLV chunk.
    UnexpectedEof = -5,
    /// A required TLV chunk (e.g., `0x01` `SURFACE_MECHANICS`) is missing.
    MissingRequiredChunk = -6,
    /// A known TLV chunk appeared more than once.
    DuplicateChunk = -7,
    /// A known TLV chunk had an unexpected byte length.
    InvalidChunkLength = -8,
    /// One or more physical parameters are `NaN`, infinite, or out of range.
    OutOfRange = -9,
    /// Synthesizer handle was not initialized via `opentact_synth_init`.
    Uninitialized = -10,
    /// Timeline palette or VLQ event stream is malformed or inconsistent.
    InvalidTimeline = -11,
    /// Embedded wire frame CRC-16/CCITT-FALSE check failed.
    CrcMismatch = -12,
    /// Embedded wire frame payload exceeded `FRAME_MAX_PAYLOAD` (1024 bytes).
    FramePayloadTooLarge = -13,
}

impl From<TactError> for TactStatus {
    fn from(err: TactError) -> Self {
        match err {
            TactError::InvalidMagic(_) => Self::InvalidMagic,
            TactError::UnsupportedVersion { .. } => Self::UnsupportedVersion,
            TactError::BufferTooSmall { .. } => Self::BufferTooSmall,
            TactError::UnexpectedEof => Self::UnexpectedEof,
            TactError::MissingRequiredChunk(_) => Self::MissingRequiredChunk,
            TactError::DuplicateChunk(_) => Self::DuplicateChunk,
            TactError::InvalidChunkLength { .. } => Self::InvalidChunkLength,
            TactError::OutOfRange { .. } => Self::OutOfRange,
            TactError::InvalidVlq
            | TactError::InvalidEventOpcode(_)
            | TactError::DuplicateMaterialId(_)
            | TactError::UnknownMaterialId(_)
            | TactError::MissingTimelineData => Self::InvalidTimeline,
            TactError::CrcMismatch { .. } => Self::CrcMismatch,
            TactError::FramePayloadTooLarge { .. } => Self::FramePayloadTooLarge,
        }
    }
}

/// C-compatible representation of an OpenTact tactile material.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TactMaterial {
    /// Normalized surface roughness (`0.0 ..= 1.0`).
    pub roughness: f32,
    /// Normalized spatial grain density (`0.0 ..= 1.0`).
    pub grain_density: f32,
    /// Normalized lateral friction coefficient (`0.0 ..= 1.0`).
    pub friction: f32,
    /// Normalized normal stiffness (`0.0 ..= 1.0`).
    pub stiffness: f32,
    /// Normalized vibration damping (`0.0 ..= 1.0`).
    pub damping: f32,
    /// Normalized initial contact transient amplitude (`0.0 ..= 1.0`).
    pub transient_impact: f32,
    /// Primary vibrotactile resonant mode in Hertz (`10.0 ..= 400.0`).
    pub resonant_freq_hz: f32,
    /// Non-zero when thermal properties are present; `0` to omit the `THERMAL` chunk.
    pub has_thermal: u8,
    /// Resting surface temperature in degrees Celsius (`0.0 ..= 63.75`).
    pub temperature_c: f32,
    /// Normalized thermal conductivity / effusivity (`0.0 ..= 1.0`).
    pub thermal_conductivity: f32,
}

impl From<&TactMaterial> for Material {
    fn from(c: &TactMaterial) -> Self {
        let thermal = if c.has_thermal != 0 {
            Some(ThermalProperties {
                temperature_c: c.temperature_c,
                conductivity: c.thermal_conductivity,
            })
        } else {
            None
        };
        Self {
            roughness: c.roughness,
            grain_density: c.grain_density,
            friction: c.friction,
            stiffness: c.stiffness,
            damping: c.damping,
            transient_impact: c.transient_impact,
            resonant_freq_hz: c.resonant_freq_hz,
            thermal,
        }
    }
}

impl From<Material> for TactMaterial {
    fn from(m: Material) -> Self {
        let (has_thermal, temperature_c, thermal_conductivity) = match m.thermal {
            Some(t) => (1, t.temperature_c, t.conductivity),
            None => (0, 0.0, 0.0),
        };
        Self {
            roughness: m.roughness,
            grain_density: m.grain_density,
            friction: m.friction,
            stiffness: m.stiffness,
            damping: m.damping,
            transient_impact: m.transient_impact,
            resonant_freq_hz: m.resonant_freq_hz,
            has_thermal,
            temperature_c,
            thermal_conductivity,
        }
    }
}

/// Returns the packed protocol version byte implemented by this library (`0x01` for v0.1).
#[no_mangle]
pub extern "C" fn opentact_version_byte() -> u8 {
    VERSION_BYTE
}

/// Returns the required encoded size in bytes (`16` or `20`), or `0` if `material` is `NULL`.
///
/// # Safety
///
/// `material` must either be `NULL` or point to a valid, aligned [`TactMaterial`].
#[no_mangle]
pub unsafe extern "C" fn opentact_encoded_size(material: *const TactMaterial) -> usize {
    if material.is_null() {
        return 0;
    }
    // SAFETY: Caller guarantees `material` is non-null and points to a valid `TactMaterial`.
    let mat = unsafe { &*material };
    Material::from(mat).encoded_size()
}

/// Encodes a [`TactMaterial`] into big-endian `.tact` wire format.
///
/// On success, writes the encoded byte count into `*out_len` and returns [`TactStatus::Ok`].
///
/// # Safety
///
/// - `material` must point to a valid [`TactMaterial`].
/// - `out_buf` must be valid for writes of `out_cap` bytes.
/// - `out_len` must point to a valid `usize`.
#[no_mangle]
pub unsafe extern "C" fn opentact_encode(
    material: *const TactMaterial,
    out_buf: *mut u8,
    out_cap: usize,
    out_len: *mut usize,
) -> TactStatus {
    if material.is_null() || out_buf.is_null() || out_len.is_null() {
        return TactStatus::NullPointer;
    }

    // SAFETY: All pointers were checked non-null; caller guarantees valid aligned memory for `out_cap` bytes.
    let mat = Material::from(unsafe { &*material });
    let out_slice = unsafe { core::slice::from_raw_parts_mut(out_buf, out_cap) };

    match encode(&mat, out_slice) {
        Ok(written) => {
            // SAFETY: `out_len` was checked non-null and points to caller-owned `usize`.
            unsafe { *out_len = written };
            TactStatus::Ok
        }
        Err(err) => err.into(),
    }
}

/// Decodes a big-endian `.tact` binary payload into `out_material`.
///
/// # Safety
///
/// - `data` must be valid for reads of `data_len` bytes.
/// - `out_material` must point to a valid, writable [`TactMaterial`].
#[no_mangle]
pub unsafe extern "C" fn opentact_decode(
    data: *const u8,
    data_len: usize,
    out_material: *mut TactMaterial,
) -> TactStatus {
    if data.is_null() || out_material.is_null() {
        return TactStatus::NullPointer;
    }

    // SAFETY: `data` is non-null and caller guarantees `data_len` readable bytes.
    let slice = unsafe { core::slice::from_raw_parts(data, data_len) };
    match decode(slice) {
        Ok(mat) => {
            // SAFETY: `out_material` is non-null and caller guarantees writable memory.
            unsafe { *out_material = TactMaterial::from(mat) };
            TactStatus::Ok
        }
        Err(err) => err.into(),
    }
}

/// C-compatible dynamic touch interaction state for real-time synthesis.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TactTouchState {
    /// Lateral sliding speed in meters per second (`m/s`).
    pub slide_velocity_m_s: f32,
    /// Normal contact force in Newtons (`N`).
    pub normal_force_n: f32,
    /// Non-zero triggers a one-shot contact transient on the next render call.
    pub trigger_impact: u8,
}

#[repr(C)]
struct TactSynthInner {
    magic: u32,
    engine: TactileSynth,
    touch: TouchState,
}

/// Fixed-size, stack-allocatable tactile synthesizer state (zero `malloc`/`free`).
#[repr(C)]
pub struct TactSynth {
    /// Opaque aligned backing storage for internal synthesizer state.
    pub _opaque: [u64; 32],
}

const _: () = assert!(
    core::mem::size_of::<TactSynthInner>() <= core::mem::size_of::<TactSynth>()
);
const _: () = assert!(
    core::mem::align_of::<TactSynthInner>() <= core::mem::align_of::<TactSynth>()
);

unsafe fn synth_inner_mut<'a>(synth: *mut TactSynth) -> Result<&'a mut TactSynthInner, TactStatus> {
    if synth.is_null() {
        return Err(TactStatus::NullPointer);
    }
    // SAFETY: Caller guarantees `synth` points to aligned `TactSynth` storage (`align >= 8`).
    let inner_ptr = synth.cast::<TactSynthInner>();
    let magic = unsafe { core::ptr::read(&raw const (*inner_ptr).magic) };
    if magic != SYNTH_MAGIC {
        return Err(TactStatus::Uninitialized);
    }
    // SAFETY: `magic` matches `SYNTH_MAGIC`, confirming prior `opentact_synth_init`.
    Ok(unsafe { &mut *inner_ptr })
}

/// Initializes a caller-allocated [`TactSynth`] instance for real-time synthesis.
///
/// # Safety
///
/// - `synth` must point to valid writable [`TactSynth`] storage (zeroing not required).
/// - `material` must point to a valid [`TactMaterial`].
#[no_mangle]
pub unsafe extern "C" fn opentact_synth_init(
    synth: *mut TactSynth,
    material: *const TactMaterial,
    sample_rate_hz: u32,
    seed: u32,
) -> TactStatus {
    if synth.is_null() || material.is_null() {
        return TactStatus::NullPointer;
    }

    // SAFETY: `material` was checked non-null.
    let mat = Material::from(unsafe { &*material });
    if let Err(err) = mat.validate() {
        return err.into();
    }

    let cfg = SynthConfig {
        sample_rate_hz: sample_rate_hz.max(1_000),
        seed,
    };

    let inner = TactSynthInner {
        magic: SYNTH_MAGIC,
        engine: TactileSynth::new(mat, cfg),
        touch: TouchState::default(),
    };

    // SAFETY: `synth` is non-null, aligned (>= 8), and sized >= `TactSynthInner` (checked by const assert).
    unsafe { core::ptr::write(synth.cast::<TactSynthInner>(), inner) };
    TactStatus::Ok
}

/// Updates the active touch interaction state on an initialized [`TactSynth`].
///
/// # Safety
///
/// - `synth` must have been initialized by [`opentact_synth_init`].
/// - `touch` must point to a valid [`TactTouchState`].
#[no_mangle]
pub unsafe extern "C" fn opentact_synth_set_touch(
    synth: *mut TactSynth,
    touch: *const TactTouchState,
) -> TactStatus {
    if touch.is_null() {
        return TactStatus::NullPointer;
    }
    // SAFETY: `synth_inner_mut` verifies non-null and `SYNTH_MAGIC`.
    let inner = match unsafe { synth_inner_mut(synth) } {
        Ok(v) => v,
        Err(status) => return status,
    };

    // SAFETY: `touch` was checked non-null.
    let c_touch = unsafe { &*touch };
    if !c_touch.slide_velocity_m_s.is_finite() || !c_touch.normal_force_n.is_finite() {
        return TactStatus::OutOfRange;
    }

    inner.touch = TouchState {
        slide_velocity_m_s: c_touch.slide_velocity_m_s,
        normal_force_n: c_touch.normal_force_n,
        trigger_impact: c_touch.trigger_impact != 0,
    };
    TactStatus::Ok
}

/// Immediately triggers a transient impact scaled by `normal_force_n`.
///
/// Note on Timeline mapping: Timeline `Impact` events specify normalized `intensity` in
/// `[0.0, 1.0]`, which maps to `normal_force_n = intensity * 3.0` (`1.5 N` nominal at
/// `intensity = 0.5`, `3.0 N` peak at `intensity = 1.0`).
///
/// # Safety
///
/// - `synth` must have been initialized by [`opentact_synth_init`].
#[no_mangle]
pub unsafe extern "C" fn opentact_synth_trigger_impact(
    synth: *mut TactSynth,
    normal_force_n: f32,
) -> TactStatus {
    if !normal_force_n.is_finite() || normal_force_n < 0.0 {
        return TactStatus::OutOfRange;
    }
    // SAFETY: `synth_inner_mut` verifies non-null and `SYNTH_MAGIC`.
    let inner = match unsafe { synth_inner_mut(synth) } {
        Ok(v) => v,
        Err(status) => return status,
    };
    inner.engine.trigger_impact(normal_force_n);
    TactStatus::Ok
}

/// Renders `num_samples` normalized `f32` samples in `[-1.0, 1.0]` into `out_samples`.
///
/// # Safety
///
/// - `synth` must have been initialized by [`opentact_synth_init`].
/// - `out_samples` must be valid for writes of `num_samples` `f32` elements.
#[no_mangle]
pub unsafe extern "C" fn opentact_synth_render(
    synth: *mut TactSynth,
    out_samples: *mut f32,
    num_samples: usize,
) -> TactStatus {
    if out_samples.is_null() {
        return TactStatus::NullPointer;
    }
    // SAFETY: `synth_inner_mut` verifies non-null and `SYNTH_MAGIC`.
    let inner = match unsafe { synth_inner_mut(synth) } {
        Ok(v) => v,
        Err(status) => return status,
    };

    // SAFETY: `out_samples` is non-null and caller guarantees `num_samples` writable floats.
    let out_slice = unsafe { core::slice::from_raw_parts_mut(out_samples, num_samples) };
    inner.engine.render(&inner.touch, out_slice);
    inner.touch.trigger_impact = false;
    TactStatus::Ok
}

#[repr(C)]
struct TactTimelinePlayerInner {
    magic: u32,
    driver: TimelineDriver<'static>,
}

/// Fixed-size, stack-allocatable Timeline player state (zero `malloc`/`free`).
#[repr(C)]
pub struct TactTimelinePlayer {
    /// Opaque 8-byte aligned backing storage; do not access directly.
    pub _opaque: [u64; 48],
}

const _: () = assert!(
    core::mem::size_of::<TactTimelinePlayerInner>() <= core::mem::size_of::<TactTimelinePlayer>()
);
const _: () = assert!(
    core::mem::align_of::<TactTimelinePlayerInner>() <= core::mem::align_of::<TactTimelinePlayer>()
);

unsafe fn timeline_inner_mut<'a>(
    player: *mut TactTimelinePlayer,
) -> Result<&'a mut TactTimelinePlayerInner, TactStatus> {
    if player.is_null() {
        return Err(TactStatus::NullPointer);
    }
    // SAFETY: Caller guarantees `player` points to aligned `TactTimelinePlayer` storage (`align >= 8`).
    let inner_ptr = player.cast::<TactTimelinePlayerInner>();
    let magic = unsafe { core::ptr::read(&raw const (*inner_ptr).magic) };
    if magic != TIMELINE_MAGIC {
        return Err(TactStatus::Uninitialized);
    }
    // SAFETY: `magic` matches `TIMELINE_MAGIC`, confirming prior `opentact_timeline_init`.
    Ok(unsafe { &mut *inner_ptr })
}

unsafe fn timeline_inner_ref<'a>(
    player: *const TactTimelinePlayer,
) -> Result<&'a TactTimelinePlayerInner, TactStatus> {
    if player.is_null() {
        return Err(TactStatus::NullPointer);
    }
    // SAFETY: Caller guarantees `player` points to aligned `TactTimelinePlayer` storage (`align >= 8`).
    let inner_ptr = player.cast::<TactTimelinePlayerInner>();
    let magic = unsafe { core::ptr::read(&raw const (*inner_ptr).magic) };
    if magic != TIMELINE_MAGIC {
        return Err(TactStatus::Uninitialized);
    }
    // SAFETY: `magic` matches `TIMELINE_MAGIC`, confirming prior `opentact_timeline_init`.
    Ok(unsafe { &*inner_ptr })
}

/// Initializes a caller-allocated [`TactTimelinePlayer`] from a `.tact` v0.3 Timeline buffer.
///
/// Validation is performed via `opentact_core::validate_timeline`; corrupted, truncated, or
/// single-material (non-Timeline) payloads return [`TactStatus::InvalidTimeline`].
///
/// # Safety
///
/// - `player` must point to valid writable [`TactTimelinePlayer`] storage (zeroing not required).
/// - `tact_bytes` must remain valid and immutable for the entire playback lifetime of `player`.
#[no_mangle]
pub unsafe extern "C" fn opentact_timeline_init(
    player: *mut TactTimelinePlayer,
    tact_bytes: *const u8,
    tact_len: usize,
    sample_rate_hz: f32,
) -> TactStatus {
    if player.is_null() || tact_bytes.is_null() {
        return TactStatus::NullPointer;
    }
    if !sample_rate_hz.is_finite() || !(1_000.0..=192_000.0).contains(&sample_rate_hz) {
        return TactStatus::OutOfRange;
    }

    // SAFETY: `tact_bytes` is non-null; caller guarantees `tact_len` readable bytes for `player` lifetime.
    let slice: &'static [u8] = unsafe { core::slice::from_raw_parts(tact_bytes, tact_len) };
    let driver = match TimelineDriver::new(slice, sample_rate_hz as u32) {
        Ok(d) => d,
        Err(_) => return TactStatus::InvalidTimeline,
    };

    let inner = TactTimelinePlayerInner {
        magic: TIMELINE_MAGIC,
        driver,
    };
    // SAFETY: `player` is non-null, aligned (>= 8), and sized >= `TactTimelinePlayerInner` (const assert).
    unsafe { core::ptr::write(player.cast::<TactTimelinePlayerInner>(), inner) };
    TactStatus::Ok
}

/// Renders `frames` mono tactile PCM samples (`[-1.0, 1.0]`) from `player` using `synth`.
///
/// # Safety
///
/// - `player` must have been initialized by [`opentact_timeline_init`].
/// - `synth` must have been initialized by [`opentact_synth_init`].
/// - `out_pcm` must be valid for writes of `frames` `f32` elements.
#[no_mangle]
pub unsafe extern "C" fn opentact_timeline_render(
    player: *mut TactTimelinePlayer,
    synth: *mut TactSynth,
    out_pcm: *mut f32,
    frames: usize,
) -> TactStatus {
    if player.is_null() || synth.is_null() || out_pcm.is_null() {
        return TactStatus::NullPointer;
    }
    // SAFETY: `timeline_inner_mut` and `synth_inner_mut` verify initialization magic values.
    let p_inner = match unsafe { timeline_inner_mut(player) } {
        Ok(v) => v,
        Err(status) => return status,
    };
    let s_inner = match unsafe { synth_inner_mut(synth) } {
        Ok(v) => v,
        Err(status) => return status,
    };

    // SAFETY: `out_pcm` is non-null and caller guarantees `frames` writable floats.
    let out_slice = unsafe { core::slice::from_raw_parts_mut(out_pcm, frames) };
    match p_inner.driver.render_with_synth(&mut s_inner.engine, out_slice) {
        Ok(()) => TactStatus::Ok,
        Err(_) => TactStatus::InvalidTimeline,
    }
}

/// Resets `player` back to the start of the Timeline stream (sample `0`).
///
/// # Safety
///
/// - `player` must have been initialized by [`opentact_timeline_init`].
#[no_mangle]
pub unsafe extern "C" fn opentact_timeline_reset(player: *mut TactTimelinePlayer) -> TactStatus {
    // SAFETY: `timeline_inner_mut` verifies non-null and `TIMELINE_MAGIC`.
    let p_inner = match unsafe { timeline_inner_mut(player) } {
        Ok(v) => v,
        Err(status) => return status,
    };
    match p_inner.driver.reset() {
        Ok(()) => TactStatus::Ok,
        Err(_) => TactStatus::InvalidTimeline,
    }
}

/// Returns `1` if all Timeline events have been dispatched, `0` while active, or negative `TactStatus` on error.
///
/// # Safety
///
/// - `player` must either be `NULL` or point to valid [`TactTimelinePlayer`] storage.
#[no_mangle]
pub unsafe extern "C" fn opentact_timeline_is_finished(player: *const TactTimelinePlayer) -> i32 {
    // SAFETY: `timeline_inner_ref` verifies non-null and `TIMELINE_MAGIC`.
    match unsafe { timeline_inner_ref(player) } {
        Ok(p_inner) => i32::from(p_inner.driver.is_finished()),
        Err(status) => status as i32,
    }
}

#[repr(C)]
struct TactFrameDecoderInner {
    magic: u32,
    decoder: FrameDecoder,
}

/// Fixed-size, stack-allocatable UART/SPI/BLE wire frame decoder (zero `malloc`/`free`).
#[repr(C)]
pub struct TactFrameDecoder {
    /// Opaque 8-byte aligned backing storage (`1088` bytes); do not access directly.
    pub _opaque: [u64; 136],
}

const _: () = assert!(
    core::mem::size_of::<TactFrameDecoderInner>() <= core::mem::size_of::<TactFrameDecoder>()
);
const _: () = assert!(
    core::mem::align_of::<TactFrameDecoderInner>() <= core::mem::align_of::<TactFrameDecoder>()
);

unsafe fn frame_decoder_inner_mut<'a>(
    decoder: *mut TactFrameDecoder,
) -> Result<&'a mut TactFrameDecoderInner, TactStatus> {
    if decoder.is_null() {
        return Err(TactStatus::NullPointer);
    }
    // SAFETY: Caller guarantees `decoder` points to aligned `TactFrameDecoder` storage (`align >= 8`).
    let inner_ptr = decoder.cast::<TactFrameDecoderInner>();
    let magic = unsafe { core::ptr::read(&raw const (*inner_ptr).magic) };
    if magic != FRAME_DECODER_MAGIC {
        return Err(TactStatus::Uninitialized);
    }
    // SAFETY: `magic` matches `FRAME_DECODER_MAGIC`, confirming prior `opentact_frame_decoder_init`.
    Ok(unsafe { &mut *inner_ptr })
}

/// Encodes `flags` and `payload` (`<= 1024` bytes) into a CRC-16/CCITT-FALSE wire frame.
///
/// `payload` may be `NULL` only when `payload_len == 0` (e.g., `TACT_MSG_ACK`).
///
/// # Safety
///
/// - If `payload_len > 0`, `payload` must be valid for reads of `payload_len` bytes.
/// - `out_buf` must be valid for writes of `out_cap` bytes.
/// - `out_written` must point to a valid `usize`.
#[no_mangle]
pub unsafe extern "C" fn opentact_frame_encode(
    flags: u8,
    payload: *const u8,
    payload_len: usize,
    out_buf: *mut u8,
    out_cap: usize,
    out_written: *mut usize,
) -> TactStatus {
    if out_buf.is_null() || out_written.is_null() || (payload_len > 0 && payload.is_null()) {
        return TactStatus::NullPointer;
    }

    let payload_slice = if payload_len == 0 {
        &[]
    } else {
        // SAFETY: `payload` is non-null and caller guarantees `payload_len` readable bytes.
        unsafe { core::slice::from_raw_parts(payload, payload_len) }
    };
    // SAFETY: `out_buf` is non-null and caller guarantees `out_cap` writable bytes.
    let out_slice = unsafe { core::slice::from_raw_parts_mut(out_buf, out_cap) };

    match encode_frame(flags, payload_slice, out_slice) {
        Ok(written) => {
            // SAFETY: `out_written` is non-null and writable.
            unsafe { *out_written = written };
            TactStatus::Ok
        }
        Err(err) => err.into(),
    }
}

/// Initializes a caller-allocated [`TactFrameDecoder`] (stack or static RAM; zeroing not required).
///
/// # Safety
///
/// - `decoder` must point to valid writable [`TactFrameDecoder`] storage.
#[no_mangle]
pub unsafe extern "C" fn opentact_frame_decoder_init(decoder: *mut TactFrameDecoder) -> TactStatus {
    if decoder.is_null() {
        return TactStatus::NullPointer;
    }
    let inner = TactFrameDecoderInner {
        magic: FRAME_DECODER_MAGIC,
        decoder: FrameDecoder::new(),
    };
    // SAFETY: `decoder` is non-null, aligned (>= 8), and sized >= `TactFrameDecoderInner`.
    unsafe { core::ptr::write(decoder.cast::<TactFrameDecoderInner>(), inner) };
    TactStatus::Ok
}

/// Resets an initialized [`TactFrameDecoder`] back to `WaitSync0`.
///
/// # Safety
///
/// - `decoder` must have been initialized by [`opentact_frame_decoder_init`].
#[no_mangle]
pub unsafe extern "C" fn opentact_frame_decoder_reset(decoder: *mut TactFrameDecoder) -> TactStatus {
    // SAFETY: `frame_decoder_inner_mut` verifies non-null and `FRAME_DECODER_MAGIC`.
    let inner = match unsafe { frame_decoder_inner_mut(decoder) } {
        Ok(v) => v,
        Err(status) => return status,
    };
    inner.decoder.reset();
    TactStatus::Ok
}

/// Feeds one byte into `decoder`, returning `1` when a CRC-verified frame is complete,
/// `0` while more bytes are needed, or a negative `TactStatus` error code.
///
/// When returning `1`, `*out_payload_ptr` points into `decoder`'s internal static buffer and
/// remains valid only until the next `opentact_frame_decoder_push_byte` or `reset` call.
///
/// # Safety
///
/// - `decoder` must have been initialized by [`opentact_frame_decoder_init`].
/// - `out_flags`, `out_payload_ptr`, and `out_payload_len` must be valid writable pointers.
#[no_mangle]
pub unsafe extern "C" fn opentact_frame_decoder_push_byte(
    decoder: *mut TactFrameDecoder,
    byte: u8,
    out_flags: *mut u8,
    out_payload_ptr: *mut *const u8,
    out_payload_len: *mut usize,
) -> i32 {
    if out_flags.is_null() || out_payload_ptr.is_null() || out_payload_len.is_null() {
        return TactStatus::NullPointer as i32;
    }
    // SAFETY: `frame_decoder_inner_mut` verifies non-null and `FRAME_DECODER_MAGIC`.
    let inner = match unsafe { frame_decoder_inner_mut(decoder) } {
        Ok(v) => v,
        Err(status) => return status as i32,
    };

    match inner.decoder.push_byte(byte) {
        None => 0,
        Some(Ok(view)) => {
            // SAFETY: All output pointers were checked non-null.
            unsafe {
                *out_flags = view.flags;
                *out_payload_ptr = view.payload.as_ptr();
                *out_payload_len = view.payload.len();
            }
            1
        }
        Some(Err(err)) => TactStatus::from(err) as i32,
    }
}

/// C-compatible representation of a BLE GATT `Touch Control` packet (`8 bytes`).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TactBleTouchPacket {
    /// Material slot index (`0..=255`).
    pub material_id: u8,
    /// Control flags (`TACT_BLE_TOUCH_FLAG_*`).
    pub flags: u8,
    /// Monotonic 16-bit sequence counter evaluated per RFC 1982.
    pub seq: u16,
    /// Lateral contact sliding velocity in `0.0 ..= 2.0 m/s`.
    pub slide_velocity_m_s: f32,
    /// Normal contact force in `0.0 ..= 10.0 N`.
    pub normal_force_n: f32,
}

/// C-compatible representation of a BLE GATT `Device Capabilities` record (`8 bytes`).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TactBleDeviceCaps {
    /// Supported OpenTact capability bitmask (`CAP_*`).
    pub capability_bitmask: u16,
    /// Native DSP / actuator sample rate in Hertz (e.g., `8000`).
    pub sample_rate_hz: u16,
    /// Physical actuator class (`TACT_ACTUATOR_*`).
    pub actuator_type: u8,
    /// Maximum material slots retained in RAM.
    pub max_material_slots: u8,
    /// Firmware major version.
    pub fw_major: u8,
    /// Firmware minor version.
    pub fw_minor: u8,
}

/// Encodes `pkt` into an `8-byte` big-endian BLE GATT `Touch Control` payload.
///
/// # Safety
///
/// - `pkt` must point to a valid initialized `TactBleTouchPacket`.
/// - `out_buf` must be valid for writes of `out_cap` bytes.
/// - `out_written` must point to a valid `usize`.
#[no_mangle]
pub unsafe extern "C" fn opentact_ble_encode_touch(
    pkt: *const TactBleTouchPacket,
    out_buf: *mut u8,
    out_cap: usize,
    out_written: *mut usize,
) -> i32 {
    if pkt.is_null() || out_buf.is_null() || out_written.is_null() {
        return TactStatus::NullPointer as i32;
    }
    // SAFETY: Non-null pointers validated above.
    let c_pkt = unsafe { &*pkt };
    let out_slice = unsafe { core::slice::from_raw_parts_mut(out_buf, out_cap) };
    let rust_pkt = BleTouchPacket {
        material_id: c_pkt.material_id,
        slide_velocity_m_s: c_pkt.slide_velocity_m_s,
        normal_force_n: c_pkt.normal_force_n,
        flags: c_pkt.flags,
        seq: c_pkt.seq,
    };
    match rust_pkt.encode(out_slice) {
        Ok(n) => {
            // SAFETY: `out_written` checked non-null.
            unsafe {
                *out_written = n;
            }
            TactStatus::Ok as i32
        }
        Err(e) => TactStatus::from(e) as i32,
    }
}

/// Decodes an `8-byte` big-endian BLE GATT `Touch Control` payload into `out_pkt`.
///
/// # Safety
///
/// - `data` must be valid for reads of `data_len` bytes.
/// - `out_pkt` must point to writable storage for `TactBleTouchPacket`.
#[no_mangle]
pub unsafe extern "C" fn opentact_ble_decode_touch(
    data: *const u8,
    data_len: usize,
    out_pkt: *mut TactBleTouchPacket,
) -> i32 {
    if data.is_null() || out_pkt.is_null() {
        return TactStatus::NullPointer as i32;
    }
    // SAFETY: Caller guarantees `data` is readable for `data_len` bytes.
    let slice = unsafe { core::slice::from_raw_parts(data, data_len) };
    match BleTouchPacket::decode(slice) {
        Ok(p) => {
            // SAFETY: `out_pkt` checked non-null.
            unsafe {
                *out_pkt = TactBleTouchPacket {
                    material_id: p.material_id,
                    flags: p.flags,
                    seq: p.seq,
                    slide_velocity_m_s: p.slide_velocity_m_s,
                    normal_force_n: p.normal_force_n,
                };
            }
            TactStatus::Ok as i32
        }
        Err(e) => TactStatus::from(e) as i32,
    }
}

/// Encodes `caps` into an `8-byte` big-endian BLE GATT `Device Capabilities` payload.
///
/// # Safety
///
/// - `caps` must point to a valid initialized `TactBleDeviceCaps`.
/// - `out_buf` must be valid for writes of `out_cap` bytes.
/// - `out_written` must point to a valid `usize`.
#[no_mangle]
pub unsafe extern "C" fn opentact_ble_encode_device_caps(
    caps: *const TactBleDeviceCaps,
    out_buf: *mut u8,
    out_cap: usize,
    out_written: *mut usize,
) -> i32 {
    if caps.is_null() || out_buf.is_null() || out_written.is_null() {
        return TactStatus::NullPointer as i32;
    }
    // SAFETY: Non-null pointers checked above.
    let c_caps = unsafe { &*caps };
    let Some(actuator) = ActuatorType::from_u8(c_caps.actuator_type) else {
        return TactStatus::OutOfRange as i32;
    };
    let out_slice = unsafe { core::slice::from_raw_parts_mut(out_buf, out_cap) };
    let rust_caps = BleDeviceCaps {
        capability_bitmask: c_caps.capability_bitmask,
        sample_rate_hz: c_caps.sample_rate_hz,
        actuator_type: actuator,
        max_material_slots: c_caps.max_material_slots,
        fw_major: c_caps.fw_major,
        fw_minor: c_caps.fw_minor,
    };
    match rust_caps.encode(out_slice) {
        Ok(n) => {
            // SAFETY: `out_written` checked non-null.
            unsafe {
                *out_written = n;
            }
            TactStatus::Ok as i32
        }
        Err(e) => TactStatus::from(e) as i32,
    }
}

/// Decodes an `8-byte` big-endian BLE GATT `Device Capabilities` payload into `out_caps`.
///
/// # Safety
///
/// - `data` must be valid for reads of `data_len` bytes.
/// - `out_caps` must point to writable storage for `TactBleDeviceCaps`.
#[no_mangle]
pub unsafe extern "C" fn opentact_ble_decode_device_caps(
    data: *const u8,
    data_len: usize,
    out_caps: *mut TactBleDeviceCaps,
) -> i32 {
    if data.is_null() || out_caps.is_null() {
        return TactStatus::NullPointer as i32;
    }
    // SAFETY: Caller guarantees `data` is readable for `data_len` bytes.
    let slice = unsafe { core::slice::from_raw_parts(data, data_len) };
    match BleDeviceCaps::decode(slice) {
        Ok(c) => {
            // SAFETY: `out_caps` checked non-null.
            unsafe {
                *out_caps = TactBleDeviceCaps {
                    capability_bitmask: c.capability_bitmask,
                    sample_rate_hz: c.sample_rate_hz,
                    actuator_type: c.actuator_type as u8,
                    max_material_slots: c.max_material_slots,
                    fw_major: c.fw_major,
                    fw_minor: c.fw_minor,
                };
            }
            TactStatus::Ok as i32
        }
        Err(e) => TactStatus::from(e) as i32,
    }
}

/// Returns `1` when `new_seq` is strictly newer than `last_seq` per RFC 1982 circular math, else `0`.
#[no_mangle]
pub extern "C" fn opentact_ble_seq_is_newer(new_seq: u16, last_seq: u16) -> i32 {
    i32::from(is_seq_newer(new_seq, last_seq))
}

#[cfg(test)]
mod tests {
    use super::*;
    use opentact_core::{
        ble::{BLE_DEVICE_CAPS_SIZE, BLE_TOUCH_PACKET_SIZE},
        quantize::{FREQ_MAX_ERROR_HZ, NORM_MAX_ERROR, TEMP_MAX_ERROR_C},
        MAX_MATERIAL_BYTES, MECHANICAL_ONLY_BYTES,
    };

    fn assert_close(actual: f32, expected: f32, tol: f32) {
        assert!((actual - expected).abs() <= tol + 1e-6);
    }

    #[test]
    fn ffi_round_trip_with_and_without_thermal() {
        assert_eq!(opentact_version_byte(), 0x01);

        let full = TactMaterial {
            roughness: 0.72,
            grain_density: 0.45,
            friction: 0.61,
            stiffness: 0.80,
            damping: 0.33,
            transient_impact: 0.50,
            resonant_freq_hz: 185.0,
            has_thermal: 1,
            temperature_c: 24.5,
            thermal_conductivity: 0.90,
        };
        let mut buf = [0u8; MAX_MATERIAL_BYTES];
        let mut out_len = 0usize;

        unsafe {
            assert_eq!(opentact_encoded_size(&full), 20);
            assert_eq!(
                opentact_encode(&full, buf.as_mut_ptr(), buf.len(), &mut out_len),
                TactStatus::Ok
            );
            assert_eq!(out_len, 20);

            let mut decoded = TactMaterial {
                roughness: 0.0,
                grain_density: 0.0,
                friction: 0.0,
                stiffness: 0.0,
                damping: 0.0,
                transient_impact: 0.0,
                resonant_freq_hz: 0.0,
                has_thermal: 0,
                temperature_c: 0.0,
                thermal_conductivity: 0.0,
            };
            assert_eq!(
                opentact_decode(buf.as_ptr(), out_len, &mut decoded),
                TactStatus::Ok
            );
            assert_eq!(decoded.has_thermal, 1);
            assert_close(decoded.roughness, full.roughness, NORM_MAX_ERROR);
            assert_close(
                decoded.resonant_freq_hz,
                full.resonant_freq_hz,
                FREQ_MAX_ERROR_HZ,
            );
            assert_close(decoded.temperature_c, full.temperature_c, TEMP_MAX_ERROR_C);
            assert_close(
                decoded.thermal_conductivity,
                full.thermal_conductivity,
                NORM_MAX_ERROR,
            );
        }

        let mech_only = TactMaterial {
            has_thermal: 0,
            ..full
        };
        unsafe {
            assert_eq!(opentact_encoded_size(&mech_only), MECHANICAL_ONLY_BYTES);
            assert_eq!(
                opentact_encode(&mech_only, buf.as_mut_ptr(), buf.len(), &mut out_len),
                TactStatus::Ok
            );
            assert_eq!(out_len, 16);

            let mut decoded = mech_only;
            assert_eq!(
                opentact_decode(buf.as_ptr(), out_len, &mut decoded),
                TactStatus::Ok
            );
            assert_eq!(decoded.has_thermal, 0);
        }
    }

    #[test]
    fn ffi_handles_null_and_error_conditions() {
        let valid = TactMaterial {
            roughness: 0.5,
            grain_density: 0.5,
            friction: 0.5,
            stiffness: 0.5,
            damping: 0.5,
            transient_impact: 0.0,
            resonant_freq_hz: 120.0,
            has_thermal: 0,
            temperature_c: 0.0,
            thermal_conductivity: 0.0,
        };
        let mut buf = [0u8; 20];
        let mut out_len = 0usize;
        let mut decoded = valid;

        unsafe {
            assert_eq!(opentact_encoded_size(core::ptr::null()), 0);
            assert_eq!(
                opentact_encode(
                    core::ptr::null(),
                    buf.as_mut_ptr(),
                    buf.len(),
                    &mut out_len
                ),
                TactStatus::NullPointer
            );
            assert_eq!(
                opentact_encode(&valid, core::ptr::null_mut(), buf.len(), &mut out_len),
                TactStatus::NullPointer
            );
            assert_eq!(
                opentact_encode(&valid, buf.as_mut_ptr(), buf.len(), core::ptr::null_mut()),
                TactStatus::NullPointer
            );
            assert_eq!(
                opentact_decode(core::ptr::null(), 16, &mut decoded),
                TactStatus::NullPointer
            );
            assert_eq!(
                opentact_decode(buf.as_ptr(), 16, core::ptr::null_mut()),
                TactStatus::NullPointer
            );

            // Buffer too small
            assert_eq!(
                opentact_encode(&valid, buf.as_mut_ptr(), 8, &mut out_len),
                TactStatus::BufferTooSmall
            );

            // Invalid magic
            let bad_magic = [b'N', b'O', b'P', b'E', 0x01, 0x00, 0x01];
            assert_eq!(
                opentact_decode(bad_magic.as_ptr(), bad_magic.len(), &mut decoded),
                TactStatus::InvalidMagic
            );

            // Out of range field
            let bad_range = TactMaterial {
                stiffness: 2.0,
                ..valid
            };
            assert_eq!(
                opentact_encode(&bad_range, buf.as_mut_ptr(), buf.len(), &mut out_len),
                TactStatus::OutOfRange
            );
        }
    }

    #[test]
    fn ffi_realtime_synth_decode_init_render_and_uninitialized_guard() {
        // 1. Uninitialized guard works even on non-zero stack garbage!
        let mut garbage_synth = TactSynth {
            _opaque: [0xDEAD_BEEF_CAFE_BABEu64; 32],
        };
        let mut out = [0.0f32; 512];
        let touch = TactTouchState {
            slide_velocity_m_s: 0.18,
            normal_force_n: 1.5,
            trigger_impact: 0,
        };
        unsafe {
            assert_eq!(
                opentact_synth_set_touch(&mut garbage_synth, &touch),
                TactStatus::Uninitialized
            );
            assert_eq!(
                opentact_synth_trigger_impact(&mut garbage_synth, 1.5),
                TactStatus::Uninitialized
            );
            assert_eq!(
                opentact_synth_render(&mut garbage_synth, out.as_mut_ptr(), out.len()),
                TactStatus::Uninitialized
            );
        }

        // 2. Full flow: encode -> decode -> synth_init -> set_touch -> trigger_impact -> render
        let src = TactMaterial {
            roughness: 0.85,
            grain_density: 0.70,
            friction: 0.75,
            stiffness: 0.85,
            damping: 0.40,
            transient_impact: 0.80,
            resonant_freq_hz: 240.0,
            has_thermal: 0,
            temperature_c: 0.0,
            thermal_conductivity: 0.0,
        };
        let mut packet = [0u8; MAX_MATERIAL_BYTES];
        let mut pkt_len = 0usize;
        let mut decoded = TactMaterial {
            roughness: 0.0,
            grain_density: 0.0,
            friction: 0.0,
            stiffness: 0.0,
            damping: 0.0,
            transient_impact: 0.0,
            resonant_freq_hz: 10.0,
            has_thermal: 0,
            temperature_c: 0.0,
            thermal_conductivity: 0.0,
        };

        unsafe {
            assert_eq!(
                opentact_encode(&src, packet.as_mut_ptr(), packet.len(), &mut pkt_len),
                TactStatus::Ok
            );
            assert_eq!(
                opentact_decode(packet.as_ptr(), pkt_len, &mut decoded),
                TactStatus::Ok
            );

            assert_eq!(
                opentact_synth_init(&mut garbage_synth, &decoded, 8_000, 0),
                TactStatus::Ok
            );
            assert_eq!(
                opentact_synth_set_touch(&mut garbage_synth, &touch),
                TactStatus::Ok
            );
            assert_eq!(
                opentact_synth_trigger_impact(&mut garbage_synth, 1.5),
                TactStatus::Ok
            );
            assert_eq!(
                opentact_synth_render(&mut garbage_synth, out.as_mut_ptr(), out.len()),
                TactStatus::Ok
            );
        }

        let mut peak = 0.0f32;
        for &s in &out {
            assert!(s.is_finite());
            assert!((-1.0..=1.0).contains(&s));
            peak = peak.max(s.abs());
        }
        assert!(peak > 0.10, "expected audible synthesized signal, peak={peak}");
    }

    #[test]
    fn ffi_timeline_player_lifecycle_validation_and_reset() {
        use opentact_core::{
            encode_timeline, PaletteEntry, TimelineEvent, TimelineEventKind,
        };

        // 1. Guard uninitialized TactTimelinePlayer even with garbage stack bytes
        let mut garbage_player = TactTimelinePlayer {
            _opaque: [0xCAFE_BABE_1234_5678u64; 48],
        };
        let mut synth = TactSynth {
            _opaque: [0u64; 32],
        };
        let base_mat = TactMaterial {
            roughness: 0.3,
            grain_density: 0.4,
            friction: 0.4,
            stiffness: 0.8,
            damping: 0.3,
            transient_impact: 0.7,
            resonant_freq_hz: 240.0,
            has_thermal: 0,
            temperature_c: 0.0,
            thermal_conductivity: 0.0,
        };
        let mut pcm = [0.0f32; 256];

        unsafe {
            assert_eq!(
                opentact_synth_init(&mut synth, &base_mat, 8_000, 0),
                TactStatus::Ok
            );
            assert_eq!(
                opentact_timeline_is_finished(&garbage_player),
                TactStatus::Uninitialized as i32
            );
            assert_eq!(
                opentact_timeline_reset(&mut garbage_player),
                TactStatus::Uninitialized
            );
            assert_eq!(
                opentact_timeline_render(&mut garbage_player, &mut synth, pcm.as_mut_ptr(), 256),
                TactStatus::Uninitialized
            );
        }

        // 2. Reject invalid, truncated, and single-material (non-Timeline) payloads
        let mut single_buf = [0u8; MAX_MATERIAL_BYTES];
        let mut single_len = 0usize;
        unsafe {
            assert_eq!(
                opentact_encode(&base_mat, single_buf.as_mut_ptr(), single_buf.len(), &mut single_len),
                TactStatus::Ok
            );
            assert_eq!(
                opentact_timeline_init(
                    &mut garbage_player,
                    single_buf.as_ptr(),
                    single_len,
                    8_000.0
                ),
                TactStatus::InvalidTimeline
            );
            let bad_magic = [b'B', b'A', b'D', b'!', 0x03, 0x00, 0x08];
            assert_eq!(
                opentact_timeline_init(&mut garbage_player, bad_magic.as_ptr(), bad_magic.len(), 8_000.0),
                TactStatus::InvalidTimeline
            );
            assert_eq!(
                opentact_timeline_init(&mut garbage_player, core::ptr::null(), 10, 8_000.0),
                TactStatus::NullPointer
            );
            assert_eq!(
                opentact_timeline_init(&mut garbage_player, single_buf.as_ptr(), single_len, 100.0),
                TactStatus::OutOfRange
            );
        }

        // 3. Valid Timeline: init -> render loop -> finished -> reset -> replay bit-identical
        let palette = [
            PaletteEntry {
                material_id: 0,
                material: Material::from(&base_mat),
            },
            PaletteEntry {
                material_id: 1,
                material: Material {
                    roughness: 0.90,
                    grain_density: 0.80,
                    friction: 0.85,
                    stiffness: 0.92,
                    damping: 0.25,
                    transient_impact: 0.95,
                    resonant_freq_hz: 310.0,
                    thermal: None,
                },
            },
        ];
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
                delta_ms: 100,
                timestamp_ms: 100,
                kind: TimelineEventKind::Slide {
                    velocity_m_s: 0.25,
                    normal_force_n: 1.5,
                },
            },
            TimelineEvent {
                delta_ms: 150,
                timestamp_ms: 250,
                kind: TimelineEventKind::Impact {
                    material_id: 1,
                    intensity: 0.95,
                },
            },
            TimelineEvent {
                delta_ms: 150,
                timestamp_ms: 400,
                kind: TimelineEventKind::TouchEnd,
            },
        ];

        let mut tl_bytes = [0u8; 128];
        let tl_len = encode_timeline(&palette, &events, &mut tl_bytes).unwrap();
        // Also test rejection of truncated Timeline payload
        unsafe {
            assert_eq!(
                opentact_timeline_init(&mut garbage_player, tl_bytes.as_ptr(), tl_len - 3, 8_000.0),
                TactStatus::InvalidTimeline
            );
            assert_eq!(
                opentact_timeline_init(&mut garbage_player, tl_bytes.as_ptr(), tl_len, 8_000.0),
                TactStatus::Ok
            );
            assert_eq!(opentact_timeline_is_finished(&garbage_player), 0);
        }

        // Render 500 ms (4000 frames at 8000 Hz) in 250-frame chunks
        let mut full_pass_1 = [0.0f32; 4_000];
        unsafe {
            for chunk in full_pass_1.chunks_mut(250) {
                assert_eq!(
                    opentact_timeline_render(
                        &mut garbage_player,
                        &mut synth,
                        chunk.as_mut_ptr(),
                        chunk.len()
                    ),
                    TactStatus::Ok
                );
            }
            assert_eq!(opentact_timeline_is_finished(&garbage_player), 1);
        }

        let mut peak = 0.0f32;
        for &s in &full_pass_1 {
            assert!(s.is_finite());
            assert!((-1.0..=1.0).contains(&s));
            peak = peak.max(s.abs());
        }
        assert!(peak > 0.15, "expected non-zero timeline PCM, peak={peak}");

        // Reset both player & synth and confirm bit-exact replay
        let mut full_pass_2 = [0.0f32; 4_000];
        unsafe {
            assert_eq!(opentact_timeline_reset(&mut garbage_player), TactStatus::Ok);
            assert_eq!(opentact_timeline_is_finished(&garbage_player), 0);
            assert_eq!(
                opentact_synth_init(&mut synth, &base_mat, 8_000, 0),
                TactStatus::Ok
            );
            for chunk in full_pass_2.chunks_mut(250) {
                assert_eq!(
                    opentact_timeline_render(
                        &mut garbage_player,
                        &mut synth,
                        chunk.as_mut_ptr(),
                        chunk.len()
                    ),
                    TactStatus::Ok
                );
            }
            assert_eq!(opentact_timeline_is_finished(&garbage_player), 1);
        }
        assert_eq!(full_pass_1, full_pass_2);
    }

    #[test]
    fn ffi_wire_framing_round_trip_crc_error_and_null_guards() {
        use opentact_core::{
            FRAME_MAX_BYTES, FRAME_MAX_PAYLOAD, FRAME_OVERHEAD, MSG_ACK, MSG_TACT_ASSET,
        };

        let mut garbage_decoder = TactFrameDecoder {
            _opaque: [0xDEAD_BEEF_1234_5678u64; 136],
        };
        let mut flags_out = 0u8;
        let mut ptr_out: *const u8 = core::ptr::null();
        let mut len_out = 0usize;
        let mut wire = [0u8; FRAME_MAX_BYTES];
        let mut written = 0usize;

        // 1. Uninitialized & NULL pointer guards
        unsafe {
            assert_eq!(
                opentact_frame_decoder_reset(&mut garbage_decoder),
                TactStatus::Uninitialized
            );
            assert_eq!(
                opentact_frame_decoder_push_byte(
                    &mut garbage_decoder,
                    0xAA,
                    &mut flags_out,
                    &mut ptr_out,
                    &mut len_out
                ),
                TactStatus::Uninitialized as i32
            );
            assert_eq!(
                opentact_frame_decoder_init(core::ptr::null_mut()),
                TactStatus::NullPointer
            );
            assert_eq!(
                opentact_frame_encode(
                    MSG_TACT_ASSET,
                    core::ptr::null(),
                    4,
                    wire.as_mut_ptr(),
                    wire.len(),
                    &mut written
                ),
                TactStatus::NullPointer
            );
            assert_eq!(
                opentact_frame_decoder_init(&mut garbage_decoder),
                TactStatus::Ok
            );
            assert_eq!(
                opentact_frame_decoder_push_byte(
                    &mut garbage_decoder,
                    0xAA,
                    core::ptr::null_mut(),
                    &mut ptr_out,
                    &mut len_out
                ),
                TactStatus::NullPointer as i32
            );
            assert_eq!(
                opentact_frame_decoder_reset(&mut garbage_decoder),
                TactStatus::Ok
            );
        }

        // 2. Round-trip .tact payload byte-by-byte after UART line noise
        let payload = [b'T', b'A', b'C', b'T', 0x01, 0x00, 0x01, 0x01, 0x07, 1, 2, 3, 4, 5, 6, 7];
        unsafe {
            assert_eq!(
                opentact_frame_encode(
                    MSG_TACT_ASSET,
                    payload.as_ptr(),
                    payload.len(),
                    wire.as_mut_ptr(),
                    wire.len(),
                    &mut written
                ),
                TactStatus::Ok
            );
            assert_eq!(written, payload.len() + FRAME_OVERHEAD);

            // Feed leading noise + repeated 0xAA sync preamble
            for &noise in &[0x00u8, 0xFE, 0xAA, 0x10, 0xAA] {
                assert_eq!(
                    opentact_frame_decoder_push_byte(
                        &mut garbage_decoder,
                        noise,
                        &mut flags_out,
                        &mut ptr_out,
                        &mut len_out
                    ),
                    0
                );
            }

            let mut ready = 0i32;
            for &b in &wire[..written] {
                ready = opentact_frame_decoder_push_byte(
                    &mut garbage_decoder,
                    b,
                    &mut flags_out,
                    &mut ptr_out,
                    &mut len_out,
                );
            }
            assert_eq!(ready, 1);
            assert_eq!(flags_out, MSG_TACT_ASSET);
            assert_eq!(len_out, payload.len());
            assert!(!ptr_out.is_null());
            let decoded_slice = core::slice::from_raw_parts(ptr_out, len_out);
            assert_eq!(decoded_slice, &payload);
        }

        // 3. Zero-length ACK with NULL payload pointer
        unsafe {
            assert_eq!(
                opentact_frame_encode(
                    MSG_ACK,
                    core::ptr::null(),
                    0,
                    wire.as_mut_ptr(),
                    wire.len(),
                    &mut written
                ),
                TactStatus::Ok
            );
            assert_eq!(written, FRAME_OVERHEAD);
            let mut ready = 0i32;
            for &b in &wire[..written] {
                ready = opentact_frame_decoder_push_byte(
                    &mut garbage_decoder,
                    b,
                    &mut flags_out,
                    &mut ptr_out,
                    &mut len_out,
                );
            }
            assert_eq!(ready, 1);
            assert_eq!(flags_out, MSG_ACK);
            assert_eq!(len_out, 0);
        }

        // 4. Bit-flip detection -> TACT_ERR_CRC_MISMATCH (-12)
        unsafe {
            assert_eq!(
                opentact_frame_encode(
                    MSG_TACT_ASSET,
                    payload.as_ptr(),
                    payload.len(),
                    wire.as_mut_ptr(),
                    wire.len(),
                    &mut written
                ),
                TactStatus::Ok
            );
            wire[6] ^= 0x08;
            let mut last_rc = 0i32;
            for &b in &wire[..written] {
                last_rc = opentact_frame_decoder_push_byte(
                    &mut garbage_decoder,
                    b,
                    &mut flags_out,
                    &mut ptr_out,
                    &mut len_out,
                );
            }
            assert_eq!(last_rc, TactStatus::CrcMismatch as i32);

            // 5. Oversized payload -> TACT_ERR_FRAME_PAYLOAD_TOO_LARGE (-13)
            let too_big = [0u8; FRAME_MAX_PAYLOAD + 1];
            assert_eq!(
                opentact_frame_encode(
                    MSG_TACT_ASSET,
                    too_big.as_ptr(),
                    too_big.len(),
                    wire.as_mut_ptr(),
                    wire.len(),
                    &mut written
                ),
                TactStatus::FramePayloadTooLarge
            );
        }
    }

    #[test]
    fn ffi_ble_touch_and_device_caps_round_trip() {
        let touch_in = TactBleTouchPacket {
            material_id: 1,
            flags: 0x07, // ACTIVE | TRIGGER_IMPACT | SELECT_LOAD_SLOT
            seq: 65535,
            slide_velocity_m_s: 0.30,
            normal_force_n: 1.80,
        };
        let mut touch_wire = [0u8; BLE_TOUCH_PACKET_SIZE];
        let mut written = 0usize;
        let mut touch_out = TactBleTouchPacket {
            material_id: 0,
            flags: 0,
            seq: 0,
            slide_velocity_m_s: 0.0,
            normal_force_n: 0.0,
        };

        unsafe {
            assert_eq!(
                opentact_ble_encode_touch(
                    &touch_in,
                    touch_wire.as_mut_ptr(),
                    touch_wire.len(),
                    &mut written
                ),
                TactStatus::Ok as i32
            );
            assert_eq!(written, BLE_TOUCH_PACKET_SIZE);
            assert_eq!(
                opentact_ble_decode_touch(touch_wire.as_ptr(), written, &mut touch_out),
                TactStatus::Ok as i32
            );
        }
        assert_eq!(touch_out.material_id, 1);
        assert_eq!(touch_out.flags, 0x07);
        assert_eq!(touch_out.seq, 65535);
        assert_eq!(opentact_ble_seq_is_newer(0, 65535), 1);
        assert_eq!(opentact_ble_seq_is_newer(65535, 0), 0);

        let caps_in = TactBleDeviceCaps {
            capability_bitmask: 0x0007,
            sample_rate_hz: 8000,
            actuator_type: ActuatorType::Lra as u8,
            max_material_slots: 4,
            fw_major: 0,
            fw_minor: 7,
        };
        let mut caps_wire = [0u8; BLE_DEVICE_CAPS_SIZE];
        let mut caps_out = TactBleDeviceCaps {
            capability_bitmask: 0,
            sample_rate_hz: 0,
            actuator_type: 0,
            max_material_slots: 0,
            fw_major: 0,
            fw_minor: 0,
        };
        unsafe {
            assert_eq!(
                opentact_ble_encode_device_caps(
                    &caps_in,
                    caps_wire.as_mut_ptr(),
                    caps_wire.len(),
                    &mut written
                ),
                TactStatus::Ok as i32
            );
            assert_eq!(written, BLE_DEVICE_CAPS_SIZE);
            assert_eq!(
                opentact_ble_decode_device_caps(caps_wire.as_ptr(), written, &mut caps_out),
                TactStatus::Ok as i32
            );
        }
        assert_eq!(caps_out, caps_in);
    }

    #[test]
    fn deterministic_ffi_mutation_fuzz_5000_iterations() {
        let mut state: u64 = 0x4646_495F_5630_3830;
        let mut next_u64 = || -> u64 {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };

        let mut raw = [0u8; 96];
        let mut out_mat = TactMaterial {
            roughness: 0.0,
            grain_density: 0.0,
            friction: 0.0,
            stiffness: 0.0,
            damping: 0.0,
            transient_impact: 0.0,
            resonant_freq_hz: 10.0,
            has_thermal: 0,
            temperature_c: 0.0,
            thermal_conductivity: 0.0,
        };
        let mut out_touch = TactBleTouchPacket {
            material_id: 0,
            flags: 0,
            seq: 0,
            slide_velocity_m_s: 0.0,
            normal_force_n: 0.0,
        };
        let mut out_caps = TactBleDeviceCaps {
            capability_bitmask: 0,
            sample_rate_hz: 0,
            actuator_type: 0,
            max_material_slots: 0,
            fw_major: 0,
            fw_minor: 0,
        };
        let mut tl_player = TactTimelinePlayer {
            _opaque: [0xDEAD_BEEF_CAFE_BABEu64; 48],
        };
        let mut decoder = TactFrameDecoder {
            _opaque: [0xDEAD_BEEF_CAFE_BABEu64; 136],
        };
        unsafe {
            assert_eq!(opentact_frame_decoder_init(&mut decoder), TactStatus::Ok);
        }

        for iter in 0..5_000usize {
            let len = (next_u64() as usize) % (raw.len() + 1);
            for b in raw[..len].iter_mut() {
                *b = (next_u64() >> 56) as u8;
            }
            if iter % 7 == 0 && len >= 4 {
                raw[..4].copy_from_slice(b"TACT");
            }

            unsafe {
                if iter % 11 == 0 {
                    let _ = opentact_decode(core::ptr::null(), len, &mut out_mat);
                    let _ = opentact_timeline_init(&mut tl_player, core::ptr::null(), len, 8_000.0);
                    let _ = opentact_ble_decode_touch(core::ptr::null(), len, &mut out_touch);
                    let _ = opentact_ble_decode_device_caps(core::ptr::null(), len, &mut out_caps);
                } else {
                    let _ = opentact_decode(raw.as_ptr(), len, &mut out_mat);
                    let _ = opentact_timeline_init(&mut tl_player, raw.as_ptr(), len, 8_000.0);
                    let _ = opentact_ble_decode_touch(raw.as_ptr(), len, &mut out_touch);
                    let _ = opentact_ble_decode_device_caps(raw.as_ptr(), len, &mut out_caps);
                }

                assert_eq!(opentact_frame_decoder_reset(&mut decoder), TactStatus::Ok);
                let mut flags_out = 0u8;
                let mut ptr_out: *const u8 = core::ptr::null();
                let mut len_out = 0usize;
                for &b in &raw[..len] {
                    let _ = opentact_frame_decoder_push_byte(
                        &mut decoder,
                        b,
                        &mut flags_out,
                        &mut ptr_out,
                        &mut len_out,
                    );
                }
            }
        }
    }
}
