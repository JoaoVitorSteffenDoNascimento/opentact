//! Big-endian OpenTact v0.1 encoder, decoder, and forward-compatible TLV chunk iterator.

use crate::{
    quantize::{
        dequantize_freq_hz, dequantize_temp_c, dequantize_unit, quantize_freq_hz, quantize_temp_c,
        quantize_unit,
    },
    schema::{Field, Header, Material, TactError, ThermalProperties},
    CHUNK_SURFACE_MECHANICS, CHUNK_SURFACE_MECHANICS_LEN, CHUNK_THERMAL, CHUNK_THERMAL_LEN,
    HEADER_SIZE, MAGIC, TLV_HEADER_SIZE, VERSION_BYTE, VERSION_MAJOR,
};

/// A zero-copy view of a raw TLV chunk in an OpenTact binary stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawChunk<'a> {
    /// Byte offset of this chunk's `type` byte within the full `.tact` payload.
    pub offset: usize,
    /// TLV chunk type identifier (`0x01` = `SURFACE_MECHANICS`, `0x02` = `THERMAL`, etc.).
    pub chunk_type: u8,
    /// Borrowed payload slice of length `L`.
    pub payload: &'a [u8],
}

/// Zero-allocation iterator over TLV chunks following the 7-byte `.tact` header.
#[derive(Debug, Clone, Copy)]
pub struct ChunkIter<'a> {
    buf: &'a [u8],
    cursor: usize,
}

impl<'a> ChunkIter<'a> {
    /// Creates an iterator starting immediately after the fixed 7-byte header.
    ///
    /// Returns [`TactError::UnexpectedEof`] if `input` is shorter than [`HEADER_SIZE`].
    pub fn from_payload(input: &'a [u8]) -> Result<Self, TactError> {
        if input.len() < HEADER_SIZE {
            return Err(TactError::UnexpectedEof);
        }
        Ok(Self {
            buf: input,
            cursor: HEADER_SIZE,
        })
    }
}

impl<'a> Iterator for ChunkIter<'a> {
    type Item = Result<RawChunk<'a>, TactError>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.cursor >= self.buf.len() {
            return None;
        }

        let offset = self.cursor;
        let Some(&chunk_type) = self.buf.get(offset) else {
            self.cursor = self.buf.len();
            return Some(Err(TactError::UnexpectedEof));
        };
        let Some(len_offset) = offset.checked_add(1) else {
            self.cursor = self.buf.len();
            return Some(Err(TactError::UnexpectedEof));
        };
        let Some(&len_u8) = self.buf.get(len_offset) else {
            self.cursor = self.buf.len();
            return Some(Err(TactError::UnexpectedEof));
        };

        let Some(payload_start) = offset.checked_add(TLV_HEADER_SIZE) else {
            self.cursor = self.buf.len();
            return Some(Err(TactError::UnexpectedEof));
        };
        let Some(payload_end) = payload_start.checked_add(len_u8 as usize) else {
            self.cursor = self.buf.len();
            return Some(Err(TactError::UnexpectedEof));
        };

        let Some(payload) = self.buf.get(payload_start..payload_end) else {
            self.cursor = self.buf.len();
            return Some(Err(TactError::UnexpectedEof));
        };

        self.cursor = payload_end;
        Some(Ok(RawChunk {
            offset,
            chunk_type,
            payload,
        }))
    }
}

/// Bounds-checked sequential slice writer with zero panicking index paths.
struct SliceWriter<'a> {
    buf: &'a mut [u8],
    pos: usize,
}

impl<'a> SliceWriter<'a> {
    fn new(buf: &'a mut [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    fn write_byte(&mut self, byte: u8, required: usize) -> Result<(), TactError> {
        let available = self.buf.len();
        let slot = self.buf.get_mut(self.pos).ok_or(TactError::BufferTooSmall {
            required,
            available,
        })?;
        *slot = byte;
        self.pos += 1;
        Ok(())
    }

    fn write_bytes(&mut self, bytes: &[u8], required: usize) -> Result<(), TactError> {
        for &b in bytes {
            self.write_byte(b, required)?;
        }
        Ok(())
    }
}

/// Encodes a [`Material`] into big-endian `.tact` v0.1 wire format in `out`.
///
/// Returns the exact number of bytes written (`16` without thermal, `20` with thermal).
/// Never allocates and never panics.
pub fn encode(material: &Material, out: &mut [u8]) -> Result<usize, TactError> {
    let roughness = quantize_unit(Field::Roughness, material.roughness)?;
    let grain_density = quantize_unit(Field::GrainDensity, material.grain_density)?;
    let friction = quantize_unit(Field::Friction, material.friction)?;
    let stiffness = quantize_unit(Field::Stiffness, material.stiffness)?;
    let damping = quantize_unit(Field::Damping, material.damping)?;
    let transient_impact = quantize_unit(Field::TransientImpact, material.transient_impact)?;
    let resonant_freq = quantize_freq_hz(material.resonant_freq_hz)?;

    let thermal_bytes = match &material.thermal {
        Some(t) => Some((
            quantize_temp_c(t.temperature_c)?,
            quantize_unit(Field::ThermalConductivity, t.conductivity)?,
        )),
        None => None,
    };

    let required = material.encoded_size();
    let available = out.len();
    if available < required {
        return Err(TactError::BufferTooSmall {
            required,
            available,
        });
    }

    let caps = material.capabilities().to_be_bytes();
    let mut writer = SliceWriter::new(out);

    // 7-byte fixed header
    writer.write_bytes(&MAGIC, required)?;
    writer.write_byte(VERSION_BYTE, required)?;
    writer.write_bytes(&caps, required)?;

    // Chunk 0x01: SURFACE_MECHANICS
    writer.write_byte(CHUNK_SURFACE_MECHANICS, required)?;
    writer.write_byte(CHUNK_SURFACE_MECHANICS_LEN, required)?;
    writer.write_bytes(
        &[
            roughness,
            grain_density,
            friction,
            stiffness,
            damping,
            transient_impact,
            resonant_freq,
        ],
        required,
    )?;

    // Chunk 0x02: THERMAL (optional)
    if let Some((temp_q, cond_q)) = thermal_bytes {
        writer.write_byte(CHUNK_THERMAL, required)?;
        writer.write_byte(CHUNK_THERMAL_LEN, required)?;
        writer.write_bytes(&[temp_q, cond_q], required)?;
    }

    Ok(writer.pos)
}

/// Validates and decodes the fixed 7-byte header of a `.tact` payload.
///
/// Accepts `major == 0` with `minor >= 1` for forward compatibility with future `0.x` revisions.
pub fn decode_header(input: &[u8]) -> Result<Header, TactError> {
    let Some(hdr) = input.get(..HEADER_SIZE) else {
        return Err(TactError::UnexpectedEof);
    };

    let (Some(&m0), Some(&m1), Some(&m2), Some(&m3)) =
        (hdr.first(), hdr.get(1), hdr.get(2), hdr.get(3))
    else {
        return Err(TactError::UnexpectedEof);
    };
    let magic = [m0, m1, m2, m3];
    if magic != MAGIC {
        return Err(TactError::InvalidMagic(magic));
    }

    let Some(&version_byte) = hdr.get(4) else {
        return Err(TactError::UnexpectedEof);
    };
    let version_major = (version_byte >> 4) & 0x0F;
    let version_minor = version_byte & 0x0F;
    if version_major != VERSION_MAJOR || version_minor == 0 {
        return Err(TactError::UnsupportedVersion {
            major: version_major,
            minor: version_minor,
        });
    }

    let (Some(&c0), Some(&c1)) = (hdr.get(5), hdr.get(6)) else {
        return Err(TactError::UnexpectedEof);
    };
    let capabilities = u16::from_be_bytes([c0, c1]);

    Ok(Header {
        version_major,
        version_minor,
        capabilities,
    })
}

/// Decodes a big-endian `.tact` payload into a [`Material`].
///
/// Unknown TLV chunks (`type >= 0x03`) and reserved capability bits are safely skipped for
/// forward compatibility. Never allocates and never panics.
pub fn decode(input: &[u8]) -> Result<Material, TactError> {
    let _header = decode_header(input)?;
    let mut chunks = ChunkIter::from_payload(input)?;

    let mut mechanics: Option<[u8; 7]> = None;
    let mut thermal: Option<ThermalProperties> = None;

    for chunk_res in &mut chunks {
        let chunk = chunk_res?;
        match chunk.chunk_type {
            CHUNK_SURFACE_MECHANICS => {
                if mechanics.is_some() {
                    return Err(TactError::DuplicateChunk(CHUNK_SURFACE_MECHANICS));
                }
                if chunk.payload.len() != CHUNK_SURFACE_MECHANICS_LEN as usize {
                    return Err(TactError::InvalidChunkLength {
                        chunk_type: CHUNK_SURFACE_MECHANICS,
                        expected: CHUNK_SURFACE_MECHANICS_LEN,
                        actual: u8::try_from(chunk.payload.len()).unwrap_or(u8::MAX),
                    });
                }
                let (
                    Some(&b0),
                    Some(&b1),
                    Some(&b2),
                    Some(&b3),
                    Some(&b4),
                    Some(&b5),
                    Some(&b6),
                ) = (
                    chunk.payload.first(),
                    chunk.payload.get(1),
                    chunk.payload.get(2),
                    chunk.payload.get(3),
                    chunk.payload.get(4),
                    chunk.payload.get(5),
                    chunk.payload.get(6),
                )
                else {
                    return Err(TactError::UnexpectedEof);
                };
                mechanics = Some([b0, b1, b2, b3, b4, b5, b6]);
            }
            CHUNK_THERMAL => {
                if thermal.is_some() {
                    return Err(TactError::DuplicateChunk(CHUNK_THERMAL));
                }
                if chunk.payload.len() != CHUNK_THERMAL_LEN as usize {
                    return Err(TactError::InvalidChunkLength {
                        chunk_type: CHUNK_THERMAL,
                        expected: CHUNK_THERMAL_LEN,
                        actual: u8::try_from(chunk.payload.len()).unwrap_or(u8::MAX),
                    });
                }
                let (Some(&t0), Some(&t1)) = (chunk.payload.first(), chunk.payload.get(1)) else {
                    return Err(TactError::UnexpectedEof);
                };
                thermal = Some(ThermalProperties {
                    temperature_c: dequantize_temp_c(t0),
                    conductivity: dequantize_unit(t1),
                });
            }
            // Forward compatibility: ignore any unknown future TLV chunk safely.
            _ => {}
        }
    }

    let Some([r, g, f, s, d, tr, fq]) = mechanics else {
        return Err(TactError::MissingRequiredChunk(CHUNK_SURFACE_MECHANICS));
    };

    Ok(Material {
        roughness: dequantize_unit(r),
        grain_density: dequantize_unit(g),
        friction: dequantize_unit(f),
        stiffness: dequantize_unit(s),
        damping: dequantize_unit(d),
        transient_impact: dequantize_unit(tr),
        resonant_freq_hz: dequantize_freq_hz(fq),
        thermal,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        quantize::{FREQ_MAX_ERROR_HZ, NORM_MAX_ERROR, TEMP_MAX_ERROR_C},
        CAP_MECHANICAL, CAP_THERMAL, CAP_TRANSIENT, MAX_MATERIAL_BYTES, MECHANICAL_ONLY_BYTES,
    };

    fn sample_full_material() -> Material {
        Material {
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
        }
    }

    fn sample_mechanical_only() -> Material {
        Material {
            roughness: 0.18,
            grain_density: 0.10,
            friction: 0.24,
            stiffness: 0.91,
            damping: 0.14,
            transient_impact: 0.96,
            resonant_freq_hz: 310.0,
            thermal: None,
        }
    }

    fn assert_close(actual: f32, expected: f32, tol: f32, label: &str) {
        let diff = (actual - expected).abs();
        assert!(
            diff <= tol + 1e-6,
            "{label}: actual={actual} expected={expected} diff={diff} tol={tol}"
        );
    }

    #[test]
    fn round_trip_full_material_fits_20_bytes() {
        let mat = sample_full_material();
        let mut buf = [0u8; MAX_MATERIAL_BYTES];
        let len = encode(&mat, &mut buf).expect("encode should succeed");
        assert_eq!(len, MAX_MATERIAL_BYTES);
        assert!(len <= 20, "full material must fit inside 20-byte BLE MTU");

        let header = decode_header(&buf[..len]).expect("header should decode");
        assert_eq!(header.version_major, 0);
        assert_eq!(header.version_minor, 1);
        assert_eq!(
            header.capabilities,
            CAP_MECHANICAL | CAP_TRANSIENT | CAP_THERMAL
        );

        let decoded = decode(&buf[..len]).expect("decode should succeed");
        assert_close(decoded.roughness, mat.roughness, NORM_MAX_ERROR, "roughness");
        assert_close(
            decoded.grain_density,
            mat.grain_density,
            NORM_MAX_ERROR,
            "grain_density",
        );
        assert_close(decoded.friction, mat.friction, NORM_MAX_ERROR, "friction");
        assert_close(decoded.stiffness, mat.stiffness, NORM_MAX_ERROR, "stiffness");
        assert_close(decoded.damping, mat.damping, NORM_MAX_ERROR, "damping");
        assert_close(
            decoded.transient_impact,
            mat.transient_impact,
            NORM_MAX_ERROR,
            "transient_impact",
        );
        assert_close(
            decoded.resonant_freq_hz,
            mat.resonant_freq_hz,
            FREQ_MAX_ERROR_HZ,
            "resonant_freq_hz",
        );

        let dt = decoded.thermal.expect("thermal chunk must be present");
        let st = mat.thermal.unwrap();
        assert_close(
            dt.temperature_c,
            st.temperature_c,
            TEMP_MAX_ERROR_C,
            "temperature_c",
        );
        assert_close(
            dt.conductivity,
            st.conductivity,
            NORM_MAX_ERROR,
            "conductivity",
        );
    }

    #[test]
    fn round_trip_mechanical_only_is_16_bytes() {
        let mat = sample_mechanical_only();
        let mut buf = [0u8; 32];
        let len = encode(&mat, &mut buf).expect("encode should succeed");
        assert_eq!(len, MECHANICAL_ONLY_BYTES);
        assert_eq!(len, 16);

        let decoded = decode(&buf[..len]).expect("decode should succeed");
        assert!(decoded.thermal.is_none());
        assert_close(decoded.roughness, mat.roughness, NORM_MAX_ERROR, "roughness");
        assert_close(
            decoded.transient_impact,
            mat.transient_impact,
            NORM_MAX_ERROR,
            "transient_impact",
        );
        assert_close(
            decoded.resonant_freq_hz,
            mat.resonant_freq_hz,
            FREQ_MAX_ERROR_HZ,
            "resonant_freq_hz",
        );
    }

    #[test]
    fn exact_quantization_boundaries() {
        let min_mat = Material {
            roughness: 0.0,
            grain_density: 0.0,
            friction: 0.0,
            stiffness: 0.0,
            damping: 0.0,
            transient_impact: 0.0,
            resonant_freq_hz: 10.0,
            thermal: Some(ThermalProperties {
                temperature_c: 0.0,
                conductivity: 0.0,
            }),
        };
        let mut buf = [0u8; 20];
        let len = encode(&min_mat, &mut buf).unwrap();
        let dec_min = decode(&buf[..len]).unwrap();
        assert_eq!(dec_min, min_mat);
        assert_eq!(
            decode_header(&buf[..len]).unwrap().capabilities,
            CAP_MECHANICAL | CAP_THERMAL
        );

        let max_mat = Material {
            roughness: 1.0,
            grain_density: 1.0,
            friction: 1.0,
            stiffness: 1.0,
            damping: 1.0,
            transient_impact: 1.0,
            resonant_freq_hz: 400.0,
            thermal: Some(ThermalProperties {
                temperature_c: 63.75,
                conductivity: 1.0,
            }),
        };
        let len = encode(&max_mat, &mut buf).unwrap();
        let dec_max = decode(&buf[..len]).unwrap();
        assert_eq!(dec_max, max_mat);
    }

    #[test]
    fn forward_compatibility_skips_unknown_tlv_chunks_and_future_minor_version() {
        let mat = sample_full_material();
        let mut base = [0u8; 20];
        let base_len = encode(&mat, &mut base).unwrap();
        assert_eq!(base_len, 20);

        // Inject:
        // - future minor version 0x02 and reserved capability bit 0x8000
        // - unknown chunk 0x7A (length 3) BEFORE chunk 0x01
        // - unknown chunk 0xFE (length 0) BETWEEN chunk 0x01 and chunk 0x02
        // - unknown chunk 0x99 (length 4) AFTER chunk 0x02
        let mut extended = [0u8; 64];
        let mut idx = 0usize;
        extended[..4].copy_from_slice(&MAGIC);
        extended[4] = 0x02; // v0.2
        extended[5..7].copy_from_slice(&(0x8000u16 | mat.capabilities()).to_be_bytes());
        idx += 7;

        // Unknown chunk 0x7A with 3 bytes
        extended[idx] = 0x7A;
        extended[idx + 1] = 3;
        extended[idx + 2..idx + 5].copy_from_slice(&[0xDE, 0xAD, 0xBE]);
        idx += 5;

        // Chunk 0x01 (9 bytes from base[7..16])
        extended[idx..idx + 9].copy_from_slice(&base[7..16]);
        idx += 9;

        // Zero-length unknown chunk 0xFE
        extended[idx] = 0xFE;
        extended[idx + 1] = 0;
        idx += 2;

        // Chunk 0x02 (4 bytes from base[16..20])
        extended[idx..idx + 4].copy_from_slice(&base[16..20]);
        idx += 4;

        // Trailing unknown chunk 0x99 with 4 bytes
        extended[idx] = 0x99;
        extended[idx + 1] = 4;
        extended[idx + 2..idx + 6].copy_from_slice(&[1, 2, 3, 4]);
        idx += 6;

        let decoded_base = decode(&base[..base_len]).unwrap();
        let decoded_ext = decode(&extended[..idx]).unwrap();
        assert_eq!(decoded_base, decoded_ext);
    }

    #[test]
    fn accepts_known_chunks_in_reverse_order() {
        let mat = sample_full_material();
        let mut base = [0u8; 20];
        let _ = encode(&mat, &mut base).unwrap();

        let mut reordered = [0u8; 20];
        reordered[0..7].copy_from_slice(&base[0..7]);
        reordered[7..11].copy_from_slice(&base[16..20]); // THERMAL first
        reordered[11..20].copy_from_slice(&base[7..16]); // SURFACE_MECHANICS second

        assert_eq!(decode(&base).unwrap(), decode(&reordered).unwrap());
    }

    #[test]
    fn error_invalid_magic() {
        let mut buf = [0u8; 20];
        let _ = encode(&sample_full_material(), &mut buf).unwrap();
        buf[0] = b'X';
        assert_eq!(decode(&buf), Err(TactError::InvalidMagic(*b"XACT")));
    }

    #[test]
    fn error_unsupported_version() {
        let mut buf = [0u8; 20];
        let _ = encode(&sample_full_material(), &mut buf).unwrap();
        buf[4] = 0x10; // v1.0
        assert_eq!(
            decode(&buf),
            Err(TactError::UnsupportedVersion { major: 1, minor: 0 })
        );
        buf[4] = 0x00; // v0.0 invalid
        assert_eq!(
            decode(&buf),
            Err(TactError::UnsupportedVersion { major: 0, minor: 0 })
        );
    }

    #[test]
    fn error_buffer_too_small() {
        let mat = sample_full_material();
        let mut tiny = [0u8; 19];
        assert_eq!(
            encode(&mat, &mut tiny),
            Err(TactError::BufferTooSmall {
                required: 20,
                available: 19
            })
        );
    }

    #[test]
    fn error_truncated_payloads() {
        let mut buf = [0u8; 20];
        let _ = encode(&sample_full_material(), &mut buf).unwrap();

        for truncated_len in [0, 3, 6, 8, 12, 17, 19] {
            assert_eq!(
                decode(&buf[..truncated_len]),
                Err(TactError::UnexpectedEof),
                "expected UnexpectedEof for length {truncated_len}"
            );
        }
    }

    #[test]
    fn error_missing_required_chunk_and_duplicates_and_bad_lengths() {
        // Header + only THERMAL chunk -> MissingRequiredChunk(0x01)
        let header_only_thermal = [
            b'T', b'A', b'C', b'T', 0x01, 0x00, 0x04, // header
            0x02, 0x02, 88, 38, // THERMAL
        ];
        assert_eq!(
            decode(&header_only_thermal),
            Err(TactError::MissingRequiredChunk(CHUNK_SURFACE_MECHANICS))
        );

        // Duplicate SURFACE_MECHANICS chunk
        let mut base = [0u8; 20];
        let _ = encode(&sample_mechanical_only(), &mut base).unwrap();
        let mut dup = [0u8; 25];
        dup[0..16].copy_from_slice(&base[0..16]);
        dup[16..25].copy_from_slice(&base[7..16]);
        assert_eq!(
            decode(&dup),
            Err(TactError::DuplicateChunk(CHUNK_SURFACE_MECHANICS))
        );

        // Wrong length on SURFACE_MECHANICS (6 instead of 7)
        let bad_len = [
            b'T', b'A', b'C', b'T', 0x01, 0x00, 0x01, // header
            0x01, 0x06, 1, 2, 3, 4, 5, 6,
        ];
        assert_eq!(
            decode(&bad_len),
            Err(TactError::InvalidChunkLength {
                chunk_type: CHUNK_SURFACE_MECHANICS,
                expected: 7,
                actual: 6
            })
        );
    }

    #[test]
    fn error_out_of_range_and_non_finite_values() {
        let mut out = [0u8; 20];

        let mut bad_rough = sample_full_material();
        bad_rough.roughness = 1.05;
        assert_eq!(
            encode(&bad_rough, &mut out),
            Err(TactError::OutOfRange {
                field: Field::Roughness,
                value: 1.05
            })
        );

        let mut bad_freq = sample_full_material();
        bad_freq.resonant_freq_hz = 9.5;
        assert_eq!(
            encode(&bad_freq, &mut out),
            Err(TactError::OutOfRange {
                field: Field::ResonantFreqHz,
                value: 9.5
            })
        );

        let mut bad_temp = sample_full_material();
        bad_temp.thermal.as_mut().unwrap().temperature_c = 65.0;
        assert_eq!(
            encode(&bad_temp, &mut out),
            Err(TactError::OutOfRange {
                field: Field::TemperatureC,
                value: 65.0
            })
        );

        let mut nan_mat = sample_full_material();
        nan_mat.damping = f32::NAN;
        assert!(matches!(
            encode(&nan_mat, &mut out),
            Err(TactError::OutOfRange {
                field: Field::Damping,
                ..
            })
        ));
    }
}
