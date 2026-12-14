//! OpenTact (`*.tact`) core binary codec.
//!
//! This crate is strictly `#![no_std]`, has zero external dependencies, performs zero heap
//! allocations, and forbids `unsafe` code. It operates purely on caller-provided `&[u8]` and
//! `&mut [u8]` buffers so it can run on microcontrollers (ESP32, STM32), real-time audio/haptic
//! threads, WebAssembly, and FFI targets alike.

#![no_std]
#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]

pub mod ble;
pub mod codec;
pub mod frame;
pub mod quantize;
pub mod schema;
pub mod timeline;

/// Fixed 4-byte ASCII magic signature at the start of every `.tact` payload (`"TACT"`).
pub const MAGIC: [u8; 4] = *b"TACT";

/// Current major protocol version (`0`).
pub const VERSION_MAJOR: u8 = 0;

/// Current minor protocol version (`1`).
pub const VERSION_MINOR: u8 = 1;

/// Packed v0.1 version byte (`major << 4 | minor` = `0x01`).
pub const VERSION_BYTE: u8 = (VERSION_MAJOR << 4) | VERSION_MINOR;

/// Minor protocol version introducing Timeline & glTF v0.3 (`3`).
pub const VERSION_MINOR_V03: u8 = 3;

/// Packed v0.3 version byte used by Timeline `.tact` payloads (`0x03`).
pub const VERSION_BYTE_TIMELINE: u8 = (VERSION_MAJOR << 4) | VERSION_MINOR_V03;

/// Fixed header size in bytes (`magic[4] + version[1] + capabilities[2]`).
pub const HEADER_SIZE: usize = 7;

/// TLV chunk header size in bytes (`type[1] + length[1]`).
pub const TLV_HEADER_SIZE: usize = 2;

/// TLV chunk ID for mandatory mechanical surface properties.
pub const CHUNK_SURFACE_MECHANICS: u8 = 0x01;

/// Expected payload length (in bytes) of [`CHUNK_SURFACE_MECHANICS`].
pub const CHUNK_SURFACE_MECHANICS_LEN: u8 = 7;

/// TLV chunk ID for optional thermal surface properties.
pub const CHUNK_THERMAL: u8 = 0x02;

/// Expected payload length (in bytes) of [`CHUNK_THERMAL`].
pub const CHUNK_THERMAL_LEN: u8 = 2;

/// TLV chunk ID for chained material palette entries in Timeline payloads (`v0.3`).
pub const CHUNK_MATERIAL_PALETTE: u8 = 0x03;

/// TLV chunk ID for chained VLQ-timed event streams in Timeline payloads (`v0.3`).
pub const CHUNK_TIMELINE_EVENTS: u8 = 0x04;

/// Palette entry flag bit indicating 2 trailing thermal bytes (`temperature_c`, `conductivity`).
pub const PALETTE_FLAG_THERMAL: u8 = 0x01;

/// Timeline event opcode: contact start (`material_id`, `normal_force_q`).
pub const EVENT_TOUCH_START: u8 = 0x01;

/// Timeline event opcode: lateral slide update (`velocity_q`, `normal_force_q`).
pub const EVENT_SLIDE: u8 = 0x02;

/// Timeline event opcode: transient impact (`material_id`, `intensity_q`).
pub const EVENT_IMPACT: u8 = 0x03;

/// Timeline event opcode: contact end (0-byte payload).
pub const EVENT_TOUCH_END: u8 = 0x04;

/// Maximum representable MIDI-style 4-byte VLQ delta time in milliseconds (`268,435,455 ms`).
pub const MAX_VLQ_VALUE: u32 = 0x0FFF_FFFF;

/// Encoded byte size of a mechanical-only `.tact` v0.1 payload.
pub const MECHANICAL_ONLY_BYTES: usize =
    HEADER_SIZE + TLV_HEADER_SIZE + (CHUNK_SURFACE_MECHANICS_LEN as usize);

/// Maximum encoded byte size of a complete `.tact` v0.1 payload (BLE 4.0 ATT single-packet limit).
pub const MAX_MATERIAL_BYTES: usize =
    MECHANICAL_ONLY_BYTES + TLV_HEADER_SIZE + (CHUNK_THERMAL_LEN as usize);

/// Capability bitmask flag: `SURFACE_MECHANICS` chunk (`0x01`) is present.
pub const CAP_MECHANICAL: u16 = 0x0001;

/// Capability bitmask flag: transient impact response is active (`transient_impact > 0.0`).
pub const CAP_TRANSIENT: u16 = 0x0002;

/// Capability bitmask flag: `THERMAL` chunk (`0x02`) is present.
pub const CAP_THERMAL: u16 = 0x0004;

/// Capability bitmask flag: Timeline palette (`0x03`) and events (`0x04`) are present (`v0.3`).
pub const CAP_TIMELINE: u16 = 0x0008;

pub use ble::{
    is_seq_newer, ActuatorType, BleDeviceCaps, BleTouchPacket, BLE_CHAR_DEVICE_CAPS_UUID,
    BLE_CHAR_DEVICE_CAPS_UUID_BYTES, BLE_CHAR_MATERIAL_LOAD_UUID,
    BLE_CHAR_MATERIAL_LOAD_UUID_BYTES, BLE_CHAR_TOUCH_CONTROL_UUID,
    BLE_CHAR_TOUCH_CONTROL_UUID_BYTES, BLE_DEVICE_CAPS_SIZE, BLE_SERVICE_UUID,
    BLE_SERVICE_UUID_BYTES, BLE_TOUCH_FLAG_ACTIVE, BLE_TOUCH_FLAG_SELECT_LOAD_SLOT,
    BLE_TOUCH_FLAG_TRIGGER_IMPACT, BLE_TOUCH_PACKET_SIZE,
};
pub use codec::{decode, decode_header, encode, ChunkIter, RawChunk};
pub use frame::{
    crc16_ccitt_false, encode_frame, FrameDecoder, FrameView, FRAME_CRC_SIZE, FRAME_HEADER_SIZE,
    FRAME_MAX_BYTES, FRAME_MAX_PAYLOAD, FRAME_OVERHEAD, FRAME_SYNC, MSG_ACK, MSG_TACT_ASSET,
    MSG_TOUCH_STATE, MSG_TRIGGER_IMPACT,
};
pub use schema::{Field, Header, Material, TactError, ThermalProperties};
pub use timeline::{
    decode_vlq, encode_timeline, encode_vlq, find_palette_material, timeline_duration_ms,
    validate_timeline, PaletteEntry, PaletteIter, TimelineEvent, TimelineEventKind, TimelineIter,
};

#[cfg(test)]
mod fuzz_tests {
    use super::*;

    struct XorShift64(u64);

    impl XorShift64 {
        fn next_u64(&mut self) -> u64 {
            let mut x = self.0;
            x ^= x >> 12;
            x ^= x << 25;
            x ^= x >> 27;
            self.0 = x;
            x.wrapping_mul(0x2545_F491_4F6C_DD1D)
        }

        fn next_u8(&mut self) -> u8 {
            (self.next_u64() >> 56) as u8
        }

        fn next_usize(&mut self, max_inclusive: usize) -> usize {
            (self.next_u64() as usize) % (max_inclusive + 1)
        }
    }

    #[test]
    fn deterministic_zero_panic_fuzz_25000_iterations() {
        let mut rng = XorShift64(0x5441_4354_0000_0008);
        let seeds: [&[u8]; 6] = [
            // mechanical_switch (16 B)
            &[
                0x54, 0x41, 0x43, 0x54, 0x01, 0x00, 0x03, 0x01, 0x07, 0x1A, 0x0D, 0x33, 0xE6, 0x40,
                0xF5, 0xB4,
            ],
            // polished_aluminum (20 B)
            &[
                0x54, 0x41, 0x43, 0x54, 0x01, 0x00, 0x07, 0x01, 0x07, 0x0A, 0x14, 0x2E, 0xFA, 0x1F,
                0xB8, 0xD8, 0x02, 0x02, 0x4E, 0xF2,
            ],
            // BleTouchPacket (8 B)
            &[0x01, 0x26, 0x2E, 0x05, 0xFF, 0xFF, 0x00, 0x00],
            // BleDeviceCaps (8 B)
            &[0x00, 0x07, 0x1F, 0x40, 0x01, 0x04, 0x00, 0x08],
            // UART ACK wire frame (7 B)
            &[0xAA, 0x55, 0x80, 0x00, 0x00, 0xF7, 0xC6],
            // Minimal valid Timeline
            &[
                0x54, 0x41, 0x43, 0x54, 0x03, 0x00, 0x09, 0x03, 0x0A, 0x00, 0x00, 0x1A, 0x0D, 0x33,
                0xE6, 0x40, 0xF5, 0xB4, 0x04, 0x04, 0x00, 0x01, 0x00, 0x1F,
            ],
        ];

        let mut buf = [0u8; 160];
        let mut reencode_buf = [0u8; MAX_MATERIAL_BYTES];
        let mut decoder = FrameDecoder::new();

        for iter in 0..25_000usize {
            let len = if iter % 3 == 0 {
                // Pure random bytes including zero-length boundary
                let l = rng.next_usize(160);
                for b in buf[..l].iter_mut() {
                    *b = rng.next_u8();
                }
                l
            } else {
                // Mutate a valid seed with truncation and random bit flips
                let seed = seeds[iter % seeds.len()];
                let base_len = seed.len().min(buf.len());
                buf[..base_len].copy_from_slice(&seed[..base_len]);
                let extra = rng.next_usize(24).min(buf.len() - base_len);
                for b in buf[base_len..base_len + extra].iter_mut() {
                    *b = rng.next_u8();
                }
                let total_len = base_len + extra;
                let flips = 1 + rng.next_usize(3);
                for _ in 0..flips {
                    if total_len > 0 {
                        let idx = rng.next_usize(total_len - 1);
                        let bit = 1u8 << (rng.next_u64() % 8);
                        buf[idx] ^= bit;
                    }
                }
                if iter % 5 == 0 && total_len > 0 {
                    rng.next_usize(total_len)
                } else {
                    total_len
                }
            };

            let slice = &buf[..len];
            let _ = decode_header(slice);

            if let Ok(mat) = decode(slice) {
                assert!(mat.roughness.is_finite() && (0.0..=1.0).contains(&mat.roughness));
                assert!(
                    mat.resonant_freq_hz.is_finite()
                        && (10.0..=400.0).contains(&mat.resonant_freq_hz)
                );
                let enc_len = encode(&mat, &mut reencode_buf).unwrap();
                assert!(enc_len <= MAX_MATERIAL_BYTES);
            }

            if let Ok(chunks) = ChunkIter::from_payload(slice) {
                for c in chunks.take(64) {
                    if c.is_err() {
                        break;
                    }
                }
            }
            if let Ok(pal) = PaletteIter::from_payload(slice) {
                for p in pal.take(64) {
                    if p.is_err() {
                        break;
                    }
                }
            }
            if let Ok(evs) = TimelineIter::from_payload(slice) {
                for ev in evs.take(128) {
                    if ev.is_err() {
                        break;
                    }
                }
            }
            let _ = validate_timeline(slice);
            let _ = decode_vlq(slice);
            let _ = BleTouchPacket::decode(slice);
            let _ = BleDeviceCaps::decode(slice);

            decoder.reset();
            for &byte in slice {
                if let Some(Ok(_)) = decoder.push_byte(byte) {
                    break;
                }
            }
        }
    }
}
