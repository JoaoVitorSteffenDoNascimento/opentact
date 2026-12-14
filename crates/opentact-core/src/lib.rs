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
