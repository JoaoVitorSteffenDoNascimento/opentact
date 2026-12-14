//! Official OpenTact BLE GATT profile constants and compact real-time packet codecs.
//!
//! Strictly `#![no_std]`, zero heap allocation, and zero external dependencies.

use crate::{
    quantize::{dequantize_force_n, dequantize_velocity_ms, quantize_force_n, quantize_velocity_ms},
    schema::{Field, TactError},
};

/// Official OpenTact BLE GATT Primary Service UUID (`"TACT"` prefix + `"OPENTA"` suffix).
pub const BLE_SERVICE_UUID: &str = "54414354-0001-4000-8000-4f50454e5441";

/// BLE GATT characteristic UUID for writing single-material `.tact` payloads (`16-20 B`).
pub const BLE_CHAR_MATERIAL_LOAD_UUID: &str = "54414354-0002-4000-8000-4f50454e5441";

/// BLE GATT characteristic UUID for low-latency `BleTouchPacket` (`8 B`) writes.
pub const BLE_CHAR_TOUCH_CONTROL_UUID: &str = "54414354-0003-4000-8000-4f50454e5441";

/// BLE GATT characteristic UUID for reading static device capabilities (`8 B` [`BleDeviceCaps`]).
pub const BLE_CHAR_DEVICE_CAPS_UUID: &str = "54414354-0004-4000-8000-4f50454e5441";

/// 128-bit big-endian UUID bytes for [`BLE_SERVICE_UUID`].
pub const BLE_SERVICE_UUID_BYTES: [u8; 16] = [
    0x54, 0x41, 0x43, 0x54, 0x00, 0x01, 0x40, 0x00, 0x80, 0x00, 0x4f, 0x50, 0x45, 0x4e, 0x54, 0x41,
];

/// 128-bit big-endian UUID bytes for [`BLE_CHAR_MATERIAL_LOAD_UUID`].
pub const BLE_CHAR_MATERIAL_LOAD_UUID_BYTES: [u8; 16] = [
    0x54, 0x41, 0x43, 0x54, 0x00, 0x02, 0x40, 0x00, 0x80, 0x00, 0x4f, 0x50, 0x45, 0x4e, 0x54, 0x41,
];

/// 128-bit big-endian UUID bytes for [`BLE_CHAR_TOUCH_CONTROL_UUID`].
pub const BLE_CHAR_TOUCH_CONTROL_UUID_BYTES: [u8; 16] = [
    0x54, 0x41, 0x43, 0x54, 0x00, 0x03, 0x40, 0x00, 0x80, 0x00, 0x4f, 0x50, 0x45, 0x4e, 0x54, 0x41,
];

/// 128-bit big-endian UUID bytes for [`BLE_CHAR_DEVICE_CAPS_UUID`].
pub const BLE_CHAR_DEVICE_CAPS_UUID_BYTES: [u8; 16] = [
    0x54, 0x41, 0x43, 0x54, 0x00, 0x04, 0x40, 0x00, 0x80, 0x00, 0x4f, 0x50, 0x45, 0x4e, 0x54, 0x41,
];

/// Wire size in bytes of [`BleTouchPacket`] (`8 bytes`).
pub const BLE_TOUCH_PACKET_SIZE: usize = 8;

/// Wire size in bytes of [`BleDeviceCaps`] (`8 bytes`).
pub const BLE_DEVICE_CAPS_SIZE: usize = 8;

/// Touch control flag bit 0: surface contact is currently active (`1`) vs released (`0`).
pub const BLE_TOUCH_FLAG_ACTIVE: u8 = 0x01;

/// Touch control flag bit 1: rising edge triggers an immediate contact transient impact.
pub const BLE_TOUCH_FLAG_TRIGGER_IMPACT: u8 = 0x02;

/// Touch control flag bit 2: selects `material_id` as the target slot for the next `Material Load` write.
pub const BLE_TOUCH_FLAG_SELECT_LOAD_SLOT: u8 = 0x04;

/// Physical actuator classification reported by [`BleDeviceCaps`].
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActuatorType {
    /// Linear Resonant Actuator (high-Q narrowband vibrotactile).
    Lra = 0x01,
    /// Voice Coil Motor / wideband linear driver (DualSense-class).
    Vcm = 0x02,
    /// Eccentric Rotating Mass motor.
    Erm = 0x03,
    /// Piezoelectric ceramic / film actuator.
    Piezo = 0x04,
    /// Ultrasonic mid-air phased array.
    Ultrasonic = 0x05,
    /// Peltier / resistive thermal feedback element.
    Thermal = 0x06,
}

impl ActuatorType {
    /// Converts a raw protocol byte into an [`ActuatorType`].
    pub const fn from_u8(raw: u8) -> Option<Self> {
        match raw {
            0x01 => Some(Self::Lra),
            0x02 => Some(Self::Vcm),
            0x03 => Some(Self::Erm),
            0x04 => Some(Self::Piezo),
            0x05 => Some(Self::Ultrasonic),
            0x06 => Some(Self::Thermal),
            _ => None,
        }
    }
}

/// Compact `8-byte` BLE GATT `Touch Control` streaming packet (Big-Endian).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BleTouchPacket {
    /// Loaded material slot index (`0..=255`).
    pub material_id: u8,
    /// Lateral contact sliding velocity in `0.0 ..= 2.0 m/s`.
    pub slide_velocity_m_s: f32,
    /// Normal contact force in `0.0 ..= 10.0 N`.
    pub normal_force_n: f32,
    /// Control bitmask (`BLE_TOUCH_FLAG_*`).
    pub flags: u8,
    /// Monotonic 16-bit sequence counter evaluated with RFC 1982 serial arithmetic.
    pub seq: u16,
}

impl BleTouchPacket {
    /// Returns `true` if `BLE_TOUCH_FLAG_ACTIVE` (`0x01`) is set.
    #[inline]
    pub const fn is_active(&self) -> bool {
        (self.flags & BLE_TOUCH_FLAG_ACTIVE) != 0
    }

    /// Returns `true` if `BLE_TOUCH_FLAG_TRIGGER_IMPACT` (`0x02`) is set.
    #[inline]
    pub const fn triggers_impact(&self) -> bool {
        (self.flags & BLE_TOUCH_FLAG_TRIGGER_IMPACT) != 0
    }

    /// Returns `true` if `BLE_TOUCH_FLAG_SELECT_LOAD_SLOT` (`0x04`) is set.
    #[inline]
    pub const fn selects_load_slot(&self) -> bool {
        (self.flags & BLE_TOUCH_FLAG_SELECT_LOAD_SLOT) != 0
    }

    /// Encodes this packet into `out` (`8` bytes, big-endian, `reserved = 0x0000`).
    pub fn encode(&self, out: &mut [u8]) -> Result<usize, TactError> {
        if out.len() < BLE_TOUCH_PACKET_SIZE {
            return Err(TactError::BufferTooSmall {
                required: BLE_TOUCH_PACKET_SIZE,
                available: out.len(),
            });
        }
        let vel_q = quantize_velocity_ms(self.slide_velocity_m_s)?;
        let force_q = quantize_force_n(self.normal_force_n)?;
        let seq_be = self.seq.to_be_bytes();

        out[0] = self.material_id;
        out[1] = vel_q;
        out[2] = force_q;
        out[3] = self.flags;
        out[4] = seq_be[0];
        out[5] = seq_be[1];
        // Write 0 to reserved bytes for forward compatibility.
        out[6] = 0;
        out[7] = 0;
        Ok(BLE_TOUCH_PACKET_SIZE)
    }

    /// Decodes an `8-byte` big-endian `Touch Control` packet, ignoring `reserved` bytes `[6..8]`.
    pub fn decode(input: &[u8]) -> Result<Self, TactError> {
        if input.len() < BLE_TOUCH_PACKET_SIZE {
            return Err(TactError::UnexpectedEof);
        }
        Ok(Self {
            material_id: input[0],
            slide_velocity_m_s: dequantize_velocity_ms(input[1]),
            normal_force_n: dequantize_force_n(input[2]),
            flags: input[3],
            seq: u16::from_be_bytes([input[4], input[5]]),
        })
    }
}

/// Evaluates whether `new_seq` is strictly newer than `last_seq` using RFC 1982 modular
/// 16-bit serial number arithmetic (`(new_seq.wrapping_sub(last_seq) as i16) > 0`).
#[inline]
pub const fn is_seq_newer(new_seq: u16, last_seq: u16) -> bool {
    (new_seq.wrapping_sub(last_seq) as i16) > 0
}

/// Static `8-byte` BLE GATT `Device Capabilities` record (Big-Endian).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BleDeviceCaps {
    /// Supported OpenTact capability bitmask (`CAP_MECHANICAL`, `CAP_TRANSIENT`, etc.).
    pub capability_bitmask: u16,
    /// Native hardware DSP / actuator sample rate in Hertz (e.g., `8000`).
    pub sample_rate_hz: u16,
    /// Primary actuator hardware class.
    pub actuator_type: ActuatorType,
    /// Maximum simultaneous material slots retained in RAM (default `0` slot always present).
    pub max_material_slots: u8,
    /// Firmware major version number.
    pub fw_major: u8,
    /// Firmware minor version number.
    pub fw_minor: u8,
}

impl BleDeviceCaps {
    /// Encodes `BleDeviceCaps` into `out` (`8` bytes, big-endian).
    pub fn encode(&self, out: &mut [u8]) -> Result<usize, TactError> {
        if out.len() < BLE_DEVICE_CAPS_SIZE {
            return Err(TactError::BufferTooSmall {
                required: BLE_DEVICE_CAPS_SIZE,
                available: out.len(),
            });
        }
        let caps_be = self.capability_bitmask.to_be_bytes();
        let sr_be = self.sample_rate_hz.to_be_bytes();

        out[0] = caps_be[0];
        out[1] = caps_be[1];
        out[2] = sr_be[0];
        out[3] = sr_be[1];
        out[4] = self.actuator_type as u8;
        out[5] = self.max_material_slots;
        out[6] = self.fw_major;
        out[7] = self.fw_minor;
        Ok(BLE_DEVICE_CAPS_SIZE)
    }

    /// Decodes an `8-byte` big-endian `Device Capabilities` record.
    pub fn decode(input: &[u8]) -> Result<Self, TactError> {
        if input.len() < BLE_DEVICE_CAPS_SIZE {
            return Err(TactError::UnexpectedEof);
        }
        let raw_actuator = input[4];
        let Some(actuator_type) = ActuatorType::from_u8(raw_actuator) else {
            return Err(TactError::OutOfRange {
                field: Field::ActuatorType,
                value: f32::from(raw_actuator),
            });
        };
        Ok(Self {
            capability_bitmask: u16::from_be_bytes([input[0], input[1]]),
            sample_rate_hz: u16::from_be_bytes([input[2], input[3]]),
            actuator_type,
            max_material_slots: input[5],
            fw_major: input[6],
            fw_minor: input[7],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        quantize::{FORCE_MAX_ERROR_N, VELOCITY_MAX_ERROR_MS},
        CAP_MECHANICAL, CAP_THERMAL, CAP_TRANSIENT,
    };

    #[test]
    fn touch_packet_round_trip_and_forward_compat_reserved_bytes() {
        let pkt = BleTouchPacket {
            material_id: 2,
            slide_velocity_m_s: 0.42,
            normal_force_n: 2.35,
            flags: BLE_TOUCH_FLAG_ACTIVE
                | BLE_TOUCH_FLAG_TRIGGER_IMPACT
                | BLE_TOUCH_FLAG_SELECT_LOAD_SLOT,
            seq: 1029,
        };
        let mut wire = [0xFFu8; BLE_TOUCH_PACKET_SIZE];
        let written = pkt.encode(&mut wire).unwrap();
        assert_eq!(written, 8);
        assert_eq!(wire[6], 0);
        assert_eq!(wire[7], 0);

        // Simulate future extensions placing non-zero metadata into reserved bytes [6..8].
        wire[6] = 0xAA;
        wire[7] = 0x55;
        let decoded = BleTouchPacket::decode(&wire).unwrap();
        assert_eq!(decoded.material_id, 2);
        assert!((decoded.slide_velocity_m_s - pkt.slide_velocity_m_s).abs() <= VELOCITY_MAX_ERROR_MS + 1e-6);
        assert!((decoded.normal_force_n - pkt.normal_force_n).abs() <= FORCE_MAX_ERROR_N + 1e-6);
        assert!(decoded.is_active());
        assert!(decoded.triggers_impact());
        assert!(decoded.selects_load_slot());
        assert_eq!(decoded.seq, 1029);
    }

    #[test]
    fn rfc1982_circular_sequence_handles_wrap_around() {
        assert!(is_seq_newer(1, 0));
        assert!(!is_seq_newer(0, 0));
        assert!(!is_seq_newer(0, 1));

        // Wrap-around from 65535 -> 0
        assert!(is_seq_newer(0, 65535));
        assert!(is_seq_newer(42, 65530));
        assert!(!is_seq_newer(65535, 0));

        // Half-space boundary
        assert!(is_seq_newer(32767, 0));
        assert!(!is_seq_newer(32768, 0));
    }

    #[test]
    fn device_caps_round_trip_and_error_bounds() {
        let caps = BleDeviceCaps {
            capability_bitmask: CAP_MECHANICAL | CAP_TRANSIENT | CAP_THERMAL,
            sample_rate_hz: 8000,
            actuator_type: ActuatorType::Lra,
            max_material_slots: 4,
            fw_major: 0,
            fw_minor: 7,
        };
        let mut buf = [0u8; BLE_DEVICE_CAPS_SIZE];
        assert_eq!(caps.encode(&mut buf).unwrap(), 8);
        assert_eq!(BleDeviceCaps::decode(&buf).unwrap(), caps);

        // Error paths
        let mut small = [0u8; 4];
        assert!(matches!(caps.encode(&mut small), Err(TactError::BufferTooSmall { .. })));
        assert_eq!(BleDeviceCaps::decode(&small), Err(TactError::UnexpectedEof));
        assert_eq!(BleTouchPacket::decode(&small), Err(TactError::UnexpectedEof));

        buf[4] = 0x7F; // Unknown actuator type
        assert!(matches!(
            BleDeviceCaps::decode(&buf),
            Err(TactError::OutOfRange {
                field: Field::ActuatorType,
                ..
            })
        ));
    }
}
