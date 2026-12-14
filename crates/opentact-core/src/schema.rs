//! Strongly-typed schema, physical bounds validation, and error definitions for OpenTact v0.1.

use core::fmt;

use crate::{
    quantize::{FREQ_MAX_HZ, FREQ_MIN_HZ, TEMP_MAX_C, TEMP_MIN_C},
    CAP_MECHANICAL, CAP_THERMAL, CAP_TRANSIENT, MAX_MATERIAL_BYTES, MECHANICAL_ONLY_BYTES,
};

/// Identifies a physical material parameter for diagnostics and validation errors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    /// Surface micro/macro height variation (`0.0 ..= 1.0`).
    Roughness,
    /// Spatial density of surface grains or ridges (`0.0 ..= 1.0`).
    GrainDensity,
    /// Lateral kinetic/static friction resistance (`0.0 ..= 1.0`).
    Friction,
    /// Normal compliance / surface rigidity (`0.0 ..= 1.0`).
    Stiffness,
    /// Energy dissipation / vibration decay rate (`0.0 ..= 1.0`).
    Damping,
    /// Initial contact transient snap/click intensity (`0.0 ..= 1.0`).
    TransientImpact,
    /// Primary vibrotactile resonant mode in Hertz (`10.0 ..= 400.0`).
    ResonantFreqHz,
    /// Resting surface temperature in degrees Celsius (`0.0 ..= 63.75`).
    TemperatureC,
    /// Normalized thermal effusivity / conductivity (`0.0 ..= 1.0`).
    ThermalConductivity,
    /// Dynamic contact normal force in Newtons (`0.0 ..= 10.0`).
    NormalForceN,
    /// Dynamic lateral slide velocity in meters per second (`0.0 ..= 2.0`).
    VelocityMs,
    /// Normalized transient impact intensity (`0.0 ..= 1.0`).
    Intensity,
    /// BLE GATT actuator class identifier (`1 ..= 6`).
    ActuatorType,
}

impl Field {
    /// Returns the canonical snake_case field identifier used in `.tact.json` and diagnostics.
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Roughness => "roughness",
            Self::GrainDensity => "grain_density",
            Self::Friction => "friction",
            Self::Stiffness => "stiffness",
            Self::Damping => "damping",
            Self::TransientImpact => "transient_impact",
            Self::ResonantFreqHz => "resonant_freq_hz",
            Self::TemperatureC => "temperature_c",
            Self::ThermalConductivity => "conductivity",
            Self::NormalForceN => "normal_force_n",
            Self::VelocityMs => "velocity_m_s",
            Self::Intensity => "intensity",
            Self::ActuatorType => "actuator_type",
        }
    }
}

impl fmt::Display for Field {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Typed error returned by OpenTact validation, encoding, and decoding operations.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TactError {
    /// Input does not begin with the 4-byte `"TACT"` magic signature.
    InvalidMagic([u8; 4]),
    /// Protocol version is unsupported by this v0.1 decoder.
    UnsupportedVersion {
        /// Decoded major version nibble.
        major: u8,
        /// Decoded minor version nibble.
        minor: u8,
    },
    /// Caller-supplied output buffer is smaller than the required encoded payload size.
    BufferTooSmall {
        /// Minimum bytes required to encode the payload.
        required: usize,
        /// Available bytes in the caller buffer.
        available: usize,
    },
    /// Input ended prematurely before completing the header or a TLV chunk.
    UnexpectedEof,
    /// A required TLV chunk (e.g., `0x01` `SURFACE_MECHANICS`) was not present.
    MissingRequiredChunk(u8),
    /// A known TLV chunk appeared more than once in the same payload.
    DuplicateChunk(u8),
    /// A known TLV chunk had an unexpected payload length.
    InvalidChunkLength {
        /// TLV chunk type identifier.
        chunk_type: u8,
        /// Expected payload length in bytes.
        expected: u8,
        /// Actual payload length declared in the stream.
        actual: u8,
    },
    /// A physical parameter was `NaN`, infinite, or outside its allowed domain.
    OutOfRange {
        /// The offending physical field.
        field: Field,
        /// The invalid value provided.
        value: f32,
    },
    /// A Variable-Length Quantity (VLQ) exceeded 4 bytes, overflowed `MAX_VLQ_VALUE`, or was truncated mid-sequence.
    InvalidVlq,
    /// A Timeline event carried an unrecognized opcode byte.
    InvalidEventOpcode(u8),
    /// A `MATERIAL_PALETTE` stream defined the same `material_id` more than once.
    DuplicateMaterialId(u8),
    /// A Timeline event referenced a `material_id` absent from the palette.
    UnknownMaterialId(u8),
    /// A Timeline payload lacked required palette entries or event records.
    MissingTimelineData,
    /// Embedded wire frame CRC-16/CCITT-FALSE verification failed.
    CrcMismatch {
        /// CRC-16 computed over `FLAGS || LEN || PAYLOAD`.
        expected: u16,
        /// CRC-16 received in the trailing 2 bytes of the frame.
        actual: u16,
    },
    /// Embedded wire frame payload length exceeded `FRAME_MAX_PAYLOAD` (1024 bytes).
    FramePayloadTooLarge {
        /// Declared or provided payload byte length.
        length: usize,
        /// Maximum supported payload length (`1024` bytes).
        max: usize,
    },
}

impl fmt::Display for TactError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidMagic(magic) => write!(
                f,
                "invalid magic bytes: {:02X} {:02X} {:02X} {:02X} (expected \"TACT\")",
                magic[0], magic[1], magic[2], magic[3]
            ),
            Self::UnsupportedVersion { major, minor } => {
                write!(f, "unsupported OpenTact version v{major}.{minor}")
            }
            Self::BufferTooSmall {
                required,
                available,
            } => write!(
                f,
                "output buffer too small: required {required} bytes, got {available}"
            ),
            Self::UnexpectedEof => f.write_str("unexpected end of .tact input"),
            Self::MissingRequiredChunk(id) => {
                write!(f, "missing required TLV chunk 0x{id:02X}")
            }
            Self::DuplicateChunk(id) => {
                write!(f, "duplicate TLV chunk 0x{id:02X}")
            }
            Self::InvalidChunkLength {
                chunk_type,
                expected,
                actual,
            } => write!(
                f,
                "invalid length for chunk 0x{chunk_type:02X}: expected {expected} bytes, got {actual}"
            ),
            Self::OutOfRange { field, value } => {
                write!(f, "field '{field}' value {value} is out of valid range")
            }
            Self::InvalidVlq => f.write_str("invalid or truncated VLQ delta timestamp"),
            Self::InvalidEventOpcode(op) => {
                write!(f, "unknown timeline event opcode 0x{op:02X}")
            }
            Self::DuplicateMaterialId(id) => {
                write!(f, "duplicate material_id {id} in material palette")
            }
            Self::UnknownMaterialId(id) => {
                write!(f, "timeline references unknown material_id {id}")
            }
            Self::MissingTimelineData => {
                f.write_str("timeline payload requires at least one palette material and one event")
            }
            Self::CrcMismatch { expected, actual } => {
                write!(f, "wire frame CRC-16 mismatch: expected 0x{expected:04X}, got 0x{actual:04X}")
            }
            Self::FramePayloadTooLarge { length, max } => {
                write!(f, "wire frame payload too large: {length} bytes (max {max})")
            }
        }
    }
}

impl core::error::Error for TactError {}

/// Decoded fixed 7-byte header of an OpenTact `.tact` payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    /// Protocol major version (4-bit nibble).
    pub version_major: u8,
    /// Protocol minor version (4-bit nibble).
    pub version_minor: u8,
    /// Big-endian 16-bit capability bitmask (`CAP_*` flags).
    pub capabilities: u16,
}

/// Optional thermal properties carried in TLV chunk `0x02` (`THERMAL`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThermalProperties {
    /// Resting surface temperature in degrees Celsius (`0.0 ..= 63.75`).
    pub temperature_c: f32,
    /// Normalized thermal effusivity / heat-draw rate (`0.0 ..= 1.0`).
    pub conductivity: f32,
}

impl ThermalProperties {
    /// Validates that both thermal parameters are finite and within specification bounds.
    pub fn validate(&self) -> Result<(), TactError> {
        check_range(Field::TemperatureC, self.temperature_c, TEMP_MIN_C, TEMP_MAX_C)?;
        check_range(Field::ThermalConductivity, self.conductivity, 0.0, 1.0)?;
        Ok(())
    }
}

/// Hardware-agnostic, physics-based description of a tactile surface material.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Material {
    /// Macro/micro surface height variation (`0.0 ..= 1.0`).
    pub roughness: f32,
    /// Spatial density of surface grains or ridges (`0.0 ..= 1.0`).
    pub grain_density: f32,
    /// Lateral kinetic/static friction coefficient (`0.0 ..= 1.0`).
    pub friction: f32,
    /// Normal compliance / surface rigidity (`0.0 ..= 1.0`).
    pub stiffness: f32,
    /// Energy dissipation / vibration damping (`0.0 ..= 1.0`).
    pub damping: f32,
    /// Sharp initial contact snap/click amplitude (`0.0 ..= 1.0`).
    pub transient_impact: f32,
    /// Primary vibrotactile resonant mode in Hertz (`10.0 ..= 400.0`).
    pub resonant_freq_hz: f32,
    /// Optional thermal surface properties (`0.0 ..= 63.75 °C` and conductivity).
    pub thermal: Option<ThermalProperties>,
}

impl Material {
    /// Validates that all physical fields are finite and within their allowed ranges.
    pub fn validate(&self) -> Result<(), TactError> {
        check_range(Field::Roughness, self.roughness, 0.0, 1.0)?;
        check_range(Field::GrainDensity, self.grain_density, 0.0, 1.0)?;
        check_range(Field::Friction, self.friction, 0.0, 1.0)?;
        check_range(Field::Stiffness, self.stiffness, 0.0, 1.0)?;
        check_range(Field::Damping, self.damping, 0.0, 1.0)?;
        check_range(Field::TransientImpact, self.transient_impact, 0.0, 1.0)?;
        check_range(
            Field::ResonantFreqHz,
            self.resonant_freq_hz,
            FREQ_MIN_HZ,
            FREQ_MAX_HZ,
        )?;
        if let Some(thermal) = &self.thermal {
            thermal.validate()?;
        }
        Ok(())
    }

    /// Returns the exact encoded binary size in bytes (`16` without thermal, `20` with thermal).
    pub const fn encoded_size(&self) -> usize {
        if self.thermal.is_some() {
            MAX_MATERIAL_BYTES
        } else {
            MECHANICAL_ONLY_BYTES
        }
    }

    /// Computes the v0.1 capability bitmask (`u16`) corresponding to this material.
    pub fn capabilities(&self) -> u16 {
        let mut caps = CAP_MECHANICAL;
        if self.transient_impact > 0.0 {
            caps |= CAP_TRANSIENT;
        }
        if self.thermal.is_some() {
            caps |= CAP_THERMAL;
        }
        caps
    }
}

#[inline]
pub(crate) fn check_range(field: Field, value: f32, min: f32, max: f32) -> Result<(), TactError> {
    if value.is_finite() && value >= min && value <= max {
        Ok(())
    } else {
        Err(TactError::OutOfRange { field, value })
    }
}
