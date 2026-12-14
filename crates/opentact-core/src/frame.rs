//! Zero-allocation embedded wire framing and CRC-16/CCITT-FALSE verification.
//!
//! Designed for streaming `.tact` payloads and real-time control commands over UART, SPI, I2C,
//! and BLE GATT links without heap allocation.
//!
//! Frame layout (all multi-byte fields big-endian):
//! `SYNC[2] (0xAA, 0x55) | FLAGS[1] | LEN[2] (<= 1024) | PAYLOAD[LEN] | CRC16[2]`

use crate::schema::TactError;

/// Two-byte start-of-frame synchronization preamble (`0xAA`, `0x55`).
pub const FRAME_SYNC: [u8; 2] = [0xAA, 0x55];

/// Frame header size in bytes (`SYNC[2] + FLAGS[1] + LEN[2]`).
pub const FRAME_HEADER_SIZE: usize = 5;

/// Trailing CRC-16 size in bytes.
pub const FRAME_CRC_SIZE: usize = 2;

/// Total framing overhead in bytes (`7` bytes: `5` header + `2` CRC).
pub const FRAME_OVERHEAD: usize = FRAME_HEADER_SIZE + FRAME_CRC_SIZE;

/// Maximum payload length per wire frame (`1024` bytes).
pub const FRAME_MAX_PAYLOAD: usize = 1024;

/// Maximum total encoded frame length in bytes (`1031` bytes).
pub const FRAME_MAX_BYTES: usize = FRAME_OVERHEAD + FRAME_MAX_PAYLOAD;

/// Frame flag: payload carries a `.tact` material or Timeline asset.
pub const MSG_TACT_ASSET: u8 = 0x01;

/// Frame flag: payload carries real-time touch state update (`velocity`, `normal_force`).
pub const MSG_TOUCH_STATE: u8 = 0x02;

/// Frame flag: payload triggers an immediate transient impact.
pub const MSG_TRIGGER_IMPACT: u8 = 0x03;

/// Frame flag: link-layer acknowledgment (typically 0-byte payload).
pub const MSG_ACK: u8 = 0x80;

/// Updates a running CRC-16/CCITT-FALSE checksum (`poly = 0x1021`, `init = 0xFFFF`) by one byte.
#[inline]
pub fn crc16_update(mut crc: u16, byte: u8) -> u16 {
    crc ^= u16::from(byte) << 8;
    for _ in 0..8 {
        if (crc & 0x8000) != 0 {
            crc = (crc << 1) ^ 0x1021;
        } else {
            crc <<= 1;
        }
    }
    crc
}

/// Computes CRC-16/CCITT-FALSE (`poly = 0x1021`, `init = 0xFFFF`, no reflection/xorout).
pub fn crc16_ccitt_false(data: &[u8]) -> u16 {
    let mut crc: u16 = 0xFFFF;
    for &b in data {
        crc = crc16_update(crc, b);
    }
    crc
}

/// Encodes `flags` and `payload` (`<= 1024` bytes) into a wire frame inside `out_buf`.
///
/// CRC-16/CCITT-FALSE is computed over `FLAGS || LEN_BE[2] || PAYLOAD`.
/// Returns total bytes written (`7 + payload.len()`).
pub fn encode_frame(flags: u8, payload: &[u8], out_buf: &mut [u8]) -> Result<usize, TactError> {
    if payload.len() > FRAME_MAX_PAYLOAD {
        return Err(TactError::FramePayloadTooLarge {
            length: payload.len(),
            max: FRAME_MAX_PAYLOAD,
        });
    }
    let required = FRAME_OVERHEAD + payload.len();
    if out_buf.len() < required {
        return Err(TactError::BufferTooSmall {
            required,
            available: out_buf.len(),
        });
    }

    let len_be = (payload.len() as u16).to_be_bytes();
    let mut crc: u16 = 0xFFFF;
    crc = crc16_update(crc, flags);
    crc = crc16_update(crc, len_be[0]);
    crc = crc16_update(crc, len_be[1]);
    for &b in payload {
        crc = crc16_update(crc, b);
    }
    let crc_be = crc.to_be_bytes();

    if let Some(hdr) = out_buf.get_mut(0..5) {
        hdr.copy_from_slice(&[FRAME_SYNC[0], FRAME_SYNC[1], flags, len_be[0], len_be[1]]);
    }
    if let Some(body) = out_buf.get_mut(5..5 + payload.len()) {
        body.copy_from_slice(payload);
    }
    if let Some(tail) = out_buf.get_mut(5 + payload.len()..required) {
        tail.copy_from_slice(&crc_be);
    }

    Ok(required)
}

/// Borrowed view of a validated wire frame yielded by [`FrameDecoder`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameView<'a> {
    /// Message type flags byte (`MSG_*`).
    pub flags: u8,
    /// Borrowed slice containing the frame payload (`0..=1024` bytes).
    pub payload: &'a [u8],
    /// Verified 16-bit big-endian CRC-16/CCITT-FALSE value.
    pub crc16: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RxState {
    WaitSync0,
    WaitSync1,
    ReadFlags,
    ReadLenHi,
    ReadLenLo,
    ReadPayload,
    ReadCrcHi,
    ReadCrcLo,
}

/// Zero-allocation byte-by-byte UART/SPI/BLE wire frame decoder state machine.
#[derive(Debug, Clone)]
pub struct FrameDecoder {
    state: RxState,
    flags: u8,
    len: usize,
    pos: usize,
    crc_running: u16,
    crc_hi: u8,
    buf: [u8; FRAME_MAX_PAYLOAD],
}

impl Default for FrameDecoder {
    fn default() -> Self {
        Self::new()
    }
}

impl FrameDecoder {
    /// Creates a new [`FrameDecoder`] awaiting the `0xAA 0x55` sync preamble.
    pub const fn new() -> Self {
        Self {
            state: RxState::WaitSync0,
            flags: 0,
            len: 0,
            pos: 0,
            crc_running: 0xFFFF,
            crc_hi: 0,
            buf: [0u8; FRAME_MAX_PAYLOAD],
        }
    }

    /// Resets the state machine back to `WaitSync0`.
    pub fn reset(&mut self) {
        self.state = RxState::WaitSync0;
        self.flags = 0;
        self.len = 0;
        self.pos = 0;
        self.crc_running = 0xFFFF;
        self.crc_hi = 0;
    }

    /// Feeds one received byte from a serial/BLE stream into the decoder.
    ///
    /// Returns:
    /// - `None` while more bytes are needed,
    /// - `Some(Ok(FrameView))` when a complete CRC-verified frame arrives,
    /// - `Some(Err(TactError))` on `FramePayloadTooLarge` or `CrcMismatch` (decoder auto-resets).
    pub fn push_byte(&mut self, byte: u8) -> Option<Result<FrameView<'_>, TactError>> {
        match self.state {
            RxState::WaitSync0 => {
                if byte == FRAME_SYNC[0] {
                    self.state = RxState::WaitSync1;
                }
                None
            }
            RxState::WaitSync1 => {
                if byte == FRAME_SYNC[1] {
                    self.crc_running = 0xFFFF;
                    self.state = RxState::ReadFlags;
                } else if byte != FRAME_SYNC[0] {
                    self.state = RxState::WaitSync0;
                }
                None
            }
            RxState::ReadFlags => {
                self.flags = byte;
                self.crc_running = crc16_update(self.crc_running, byte);
                self.state = RxState::ReadLenHi;
                None
            }
            RxState::ReadLenHi => {
                self.len = usize::from(byte) << 8;
                self.crc_running = crc16_update(self.crc_running, byte);
                self.state = RxState::ReadLenLo;
                None
            }
            RxState::ReadLenLo => {
                self.len |= usize::from(byte);
                self.crc_running = crc16_update(self.crc_running, byte);
                if self.len > FRAME_MAX_PAYLOAD {
                    let bad_len = self.len;
                    self.reset();
                    return Some(Err(TactError::FramePayloadTooLarge {
                        length: bad_len,
                        max: FRAME_MAX_PAYLOAD,
                    }));
                }
                self.pos = 0;
                self.state = if self.len == 0 {
                    RxState::ReadCrcHi
                } else {
                    RxState::ReadPayload
                };
                None
            }
            RxState::ReadPayload => {
                if let Some(slot) = self.buf.get_mut(self.pos) {
                    *slot = byte;
                }
                self.crc_running = crc16_update(self.crc_running, byte);
                self.pos += 1;
                if self.pos >= self.len {
                    self.state = RxState::ReadCrcHi;
                }
                None
            }
            RxState::ReadCrcHi => {
                self.crc_hi = byte;
                self.state = RxState::ReadCrcLo;
                None
            }
            RxState::ReadCrcLo => {
                let actual_crc = u16::from_be_bytes([self.crc_hi, byte]);
                let expected_crc = self.crc_running;
                let flags = self.flags;
                let len = self.len;
                self.reset();

                if actual_crc != expected_crc {
                    return Some(Err(TactError::CrcMismatch {
                        expected: expected_crc,
                        actual: actual_crc,
                    }));
                }

                let payload = self.buf.get(..len).unwrap_or(&[]);
                Some(Ok(FrameView {
                    flags,
                    payload,
                    crc16: actual_crc,
                }))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{encode, Material, ThermalProperties};

    #[test]
    fn crc16_ccitt_false_standard_vector() {
        // Standard check value for ASCII "123456789" under CRC-16/CCITT-FALSE
        assert_eq!(crc16_ccitt_false(b"123456789"), 0x29B1);
    }

    #[test]
    fn frame_round_trip_with_tact_payload_and_zero_length_ack() {
        let mat = Material {
            roughness: 0.92,
            grain_density: 0.80,
            friction: 0.85,
            stiffness: 0.88,
            damping: 0.55,
            transient_impact: 0.25,
            resonant_freq_hz: 218.0,
            thermal: Some(ThermalProperties {
                temperature_c: 22.0,
                conductivity: 0.15,
            }),
        };
        let mut tact_pkt = [0u8; 20];
        let tact_len = encode(&mat, &mut tact_pkt).unwrap();

        let mut frame1 = [0u8; 64];
        let f1_len = encode_frame(MSG_TACT_ASSET, &tact_pkt[..tact_len], &mut frame1).unwrap();
        assert_eq!(f1_len, FRAME_OVERHEAD + 20);

        let mut frame2 = [0u8; 16];
        let f2_len = encode_frame(MSG_ACK, &[], &mut frame2).unwrap();
        assert_eq!(f2_len, FRAME_OVERHEAD);

        let mut rx = FrameDecoder::new();

        // Feed leading UART noise + repeated 0xAA before SYNC, then fragmented frame1
        for &noise in &[0x00u8, 0xFF, 0xAA, 0x13, 0x55] {
            assert!(rx.push_byte(noise).is_none());
        }

        // Feed repeated 0xAA right before 0x55 of frame1
        assert!(rx.push_byte(0xAA).is_none());
        for (i, &b) in frame1[..f1_len].iter().enumerate() {
            let res = rx.push_byte(b);
            if i + 1 < f1_len {
                assert!(res.is_none());
            } else {
                let view = res.unwrap().unwrap();
                assert_eq!(view.flags, MSG_TACT_ASSET);
                assert_eq!(view.payload, &tact_pkt[..tact_len]);
            }
        }

        // Immediately feed frame2 (0-byte ACK) consecutively
        for (i, &b) in frame2[..f2_len].iter().enumerate() {
            let res = rx.push_byte(b);
            if i + 1 < f2_len {
                assert!(res.is_none());
            } else {
                let view = res.unwrap().unwrap();
                assert_eq!(view.flags, MSG_ACK);
                assert!(view.payload.is_empty());
            }
        }
    }

    #[test]
    fn frame_detects_bit_flips_and_rejects_oversized_payloads() {
        let payload = [0x11u8, 0x22, 0x33, 0x44, 0x55];
        let mut frame = [0u8; 32];
        let flen = encode_frame(MSG_TOUCH_STATE, &payload, &mut frame).unwrap();

        // Flip 1 bit in payload and verify CrcMismatch
        let mut corrupted = frame;
        corrupted[6] ^= 0x04;
        let mut rx = FrameDecoder::new();
        let mut got_err: Option<TactError> = None;
        for &b in &corrupted[..flen] {
            if let Some(res) = rx.push_byte(b) {
                got_err = Some(res.unwrap_err());
                break;
            }
        }
        assert!(matches!(got_err, Some(TactError::CrcMismatch { .. })));

        // Flip 1 bit in CRC and verify CrcMismatch
        let mut bad_crc = frame;
        bad_crc[flen - 1] ^= 0x01;
        got_err = None;
        for &b in &bad_crc[..flen] {
            if let Some(res) = rx.push_byte(b) {
                got_err = Some(res.unwrap_err());
                break;
            }
        }
        assert!(matches!(got_err, Some(TactError::CrcMismatch { .. })));

        // Encoder rejects > 1024 B payload
        let too_big = [0u8; FRAME_MAX_PAYLOAD + 1];
        let mut out = [0u8; FRAME_MAX_BYTES + 8];
        assert_eq!(
            encode_frame(MSG_TACT_ASSET, &too_big, &mut out),
            Err(TactError::FramePayloadTooLarge {
                length: FRAME_MAX_PAYLOAD + 1,
                max: FRAME_MAX_PAYLOAD
            })
        );

        // Decoder rejects > 1024 B declared LEN immediately at ReadLenLo
        let bad_len_hdr = [0xAA, 0x55, MSG_TACT_ASSET, 0x04, 0x01]; // 1025
        let mut hdr_err: Option<TactError> = None;
        for &b in &bad_len_hdr {
            if let Some(res) = rx.push_byte(b) {
                hdr_err = Some(res.unwrap_err());
                break;
            }
        }
        assert_eq!(
            hdr_err,
            Some(TactError::FramePayloadTooLarge {
                length: 1025,
                max: FRAME_MAX_PAYLOAD
            })
        );
    }
}
