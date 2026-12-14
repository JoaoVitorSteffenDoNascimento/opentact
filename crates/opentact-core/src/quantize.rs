//! Pure `#![no_std]` perceptual quantization and dequantization routines.
//!
//! All operations use deterministic linear arithmetic over `f32` and `u8` with zero dependency on
//! `std` or `libm`.

use crate::schema::{check_range, Field, TactError};

/// Minimum representable resonant frequency in Hertz (`10.0 Hz`).
pub const FREQ_MIN_HZ: f32 = 10.0;

/// Maximum representable resonant frequency in Hertz (`400.0 Hz`).
pub const FREQ_MAX_HZ: f32 = 400.0;

/// Total resonant frequency span in Hertz (`390.0 Hz`).
pub const FREQ_SPAN_HZ: f32 = FREQ_MAX_HZ - FREQ_MIN_HZ;

/// Minimum representable surface temperature in degrees Celsius (`0.0 °C`).
pub const TEMP_MIN_C: f32 = 0.0;

/// Maximum representable surface temperature in degrees Celsius (`63.75 °C`).
pub const TEMP_MAX_C: f32 = 63.75;

/// Fixed temperature quantization step in degrees Celsius (`0.25 °C`).
pub const TEMP_STEP_C: f32 = 0.25;

/// Theoretical maximum quantization error for normalized `[0.0, 1.0]` fields (`±1/510`).
pub const NORM_MAX_ERROR: f32 = 1.0 / 510.0;

/// Theoretical maximum quantization error for resonant frequency (`±390/510 Hz`).
pub const FREQ_MAX_ERROR_HZ: f32 = FREQ_SPAN_HZ / 510.0;

/// Theoretical maximum quantization error for temperature (`±0.125 °C`).
pub const TEMP_MAX_ERROR_C: f32 = TEMP_STEP_C * 0.5;

/// Minimum representable contact normal force in Newtons (`0.0 N`).
pub const FORCE_MIN_N: f32 = 0.0;

/// Maximum representable contact normal force in Newtons (`10.0 N`).
pub const FORCE_MAX_N: f32 = 10.0;

/// Theoretical maximum quantization error for normal force (`±10/510 N`).
pub const FORCE_MAX_ERROR_N: f32 = FORCE_MAX_N / 510.0;

/// Minimum representable sliding velocity in meters per second (`0.0 m/s`).
pub const VELOCITY_MIN_MS: f32 = 0.0;

/// Maximum representable sliding velocity in meters per second (`2.0 m/s`).
pub const VELOCITY_MAX_MS: f32 = 2.0;

/// Theoretical maximum quantization error for sliding velocity (`±2/510 m/s`).
pub const VELOCITY_MAX_ERROR_MS: f32 = VELOCITY_MAX_MS / 510.0;

/// Rounds a non-negative `f32` already known to be within `[0.0, 255.0]` to the nearest `u8`.
#[inline]
fn round_to_u8(scaled: f32) -> u8 {
    let clamped = scaled.clamp(0.0, 255.0);
    (clamped + 0.5) as u8
}

/// Quantizes a normalized parameter in `0.0 ..= 1.0` to `u8`.
///
/// Formula: `q = floor(v * 255.0 + 0.5)`.
#[inline]
pub fn quantize_unit(field: Field, value: f32) -> Result<u8, TactError> {
    check_range(field, value, 0.0, 1.0)?;
    Ok(round_to_u8(value * 255.0))
}

/// Dequantizes a `u8` back into a normalized `f32` in `0.0 ..= 1.0`.
///
/// Formula: `v = q / 255.0`.
#[inline]
pub fn dequantize_unit(raw: u8) -> f32 {
    (raw as f32) / 255.0
}

/// Quantizes a resonant frequency in `10.0 ..= 400.0` Hz to `u8`.
///
/// Formula: `q = floor(((hz - 10.0) / 390.0) * 255.0 + 0.5)`.
#[inline]
pub fn quantize_freq_hz(hz: f32) -> Result<u8, TactError> {
    check_range(Field::ResonantFreqHz, hz, FREQ_MIN_HZ, FREQ_MAX_HZ)?;
    let normalized = (hz - FREQ_MIN_HZ) / FREQ_SPAN_HZ;
    Ok(round_to_u8(normalized * 255.0))
}

/// Dequantizes a `u8` back into a resonant frequency in `10.0 ..= 400.0` Hz.
///
/// Formula: `hz = 10.0 + (q / 255.0) * 390.0`.
#[inline]
pub fn dequantize_freq_hz(raw: u8) -> f32 {
    FREQ_MIN_HZ + ((raw as f32) / 255.0) * FREQ_SPAN_HZ
}

/// Quantizes a resting surface temperature in `0.0 ..= 63.75` °C to `u8` (`0.25 °C` steps).
///
/// Formula: `q = floor(t * 4.0 + 0.5)`.
#[inline]
pub fn quantize_temp_c(temp_c: f32) -> Result<u8, TactError> {
    check_range(Field::TemperatureC, temp_c, TEMP_MIN_C, TEMP_MAX_C)?;
    Ok(round_to_u8(temp_c * 4.0))
}

/// Dequantizes a `u8` back into degrees Celsius (`0.0 ..= 63.75 °C`).
///
/// Formula: `t = q * 0.25`.
#[inline]
pub fn dequantize_temp_c(raw: u8) -> f32 {
    (raw as f32) * TEMP_STEP_C
}

/// Quantizes a contact normal force in `0.0 ..= 10.0` N to `u8`.
///
/// Formula: `q = floor((f / 10.0) * 255.0 + 0.5)`.
#[inline]
pub fn quantize_force_n(force_n: f32) -> Result<u8, TactError> {
    check_range(Field::NormalForceN, force_n, FORCE_MIN_N, FORCE_MAX_N)?;
    Ok(round_to_u8((force_n / FORCE_MAX_N) * 255.0))
}

/// Dequantizes a `u8` back into contact normal force in `0.0 ..= 10.0` N.
#[inline]
pub fn dequantize_force_n(raw: u8) -> f32 {
    ((raw as f32) / 255.0) * FORCE_MAX_N
}

/// Quantizes a sliding velocity in `0.0 ..= 2.0` m/s to `u8`.
///
/// Formula: `q = floor((v / 2.0) * 255.0 + 0.5)`.
#[inline]
pub fn quantize_velocity_ms(velocity_m_s: f32) -> Result<u8, TactError> {
    check_range(Field::VelocityMs, velocity_m_s, VELOCITY_MIN_MS, VELOCITY_MAX_MS)?;
    Ok(round_to_u8((velocity_m_s / VELOCITY_MAX_MS) * 255.0))
}

/// Dequantizes a `u8` back into sliding velocity in `0.0 ..= 2.0` m/s.
#[inline]
pub fn dequantize_velocity_ms(raw: u8) -> f32 {
    ((raw as f32) / 255.0) * VELOCITY_MAX_MS
}
