//! Zero-allocation Timeline palette (`0x03`), VLQ event stream (`0x04`), and streaming iterators.
//!
//! Chained `0x03` and `0x04` TLV chunks strictly preserve whole-record boundaries: a palette entry
//! or a VLQ-prefixed event is never split across two TLV chunks.

use crate::{
    codec::{decode_header, ChunkIter},
    quantize::{
        dequantize_force_n, dequantize_freq_hz, dequantize_temp_c, dequantize_unit,
        dequantize_velocity_ms, quantize_force_n, quantize_freq_hz, quantize_temp_c,
        quantize_unit, quantize_velocity_ms,
    },
    schema::{Field, Material, TactError, ThermalProperties},
    CAP_MECHANICAL, CAP_THERMAL, CAP_TIMELINE, CAP_TRANSIENT, CHUNK_MATERIAL_PALETTE,
    CHUNK_TIMELINE_EVENTS, EVENT_IMPACT, EVENT_SLIDE, EVENT_TOUCH_END, EVENT_TOUCH_START, MAGIC,
    MAX_VLQ_VALUE, PALETTE_FLAG_THERMAL, VERSION_BYTE_TIMELINE,
};

/// A material entry stored in a `MATERIAL_PALETTE` (`0x03`) chunk.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PaletteEntry {
    /// Palette index (`0..=255`) referenced by Timeline events.
    pub material_id: u8,
    /// Tactile material definition.
    pub material: Material,
}

/// Payload variant for a decoded Timeline event (`TIMELINE_EVENTS` `0x04`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TimelineEventKind {
    /// Activate `material_id` and begin surface contact with `normal_force_n` (`0.0 ..= 10.0 N`).
    TouchStart {
        /// Target palette material identifier.
        material_id: u8,
        /// Contact normal force in Newtons.
        normal_force_n: f32,
    },
    /// Update lateral sliding velocity (`0.0 ..= 2.0 m/s`) and normal force (`0.0 ..= 10.0 N`).
    Slide {
        /// Lateral sliding speed in meters per second.
        velocity_m_s: f32,
        /// Contact normal force in Newtons.
        normal_force_n: f32,
    },
    /// Trigger a transient impact on `material_id` with normalized `intensity` (`0.0 ..= 1.0`).
    Impact {
        /// Target palette material identifier.
        material_id: u8,
        /// Normalized transient impact intensity (`0.0 ..= 1.0`).
        intensity: f32,
    },
    /// End active surface contact (`velocity = 0.0`, `normal_force = 0.0`).
    TouchEnd,
}

/// A single delta-timed event decoded from a `TIMELINE_EVENTS` (`0x04`) stream.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TimelineEvent {
    /// Relative delay since the previous event in milliseconds (encoded as 1–4 byte VLQ).
    pub delta_ms: u32,
    /// Accumulated absolute timestamp in milliseconds from timeline start (`0 ms`).
    pub timestamp_ms: u64,
    /// Event opcode and decoded physical parameters.
    pub kind: TimelineEventKind,
}

/// 256-bit stack bitset for zero-allocation `material_id` uniqueness checks.
#[derive(Debug, Clone, Copy, Default)]
struct IdBitset([u64; 4]);

impl IdBitset {
    #[inline]
    fn contains(&self, id: u8) -> bool {
        let word = (id as usize) >> 6;
        let bit = (id as usize) & 63;
        let Some(&w) = self.0.get(word) else {
            return false;
        };
        (w & (1u64 << bit)) != 0
    }

    #[inline]
    fn insert(&mut self, id: u8) -> bool {
        let word = (id as usize) >> 6;
        let bit = (id as usize) & 63;
        let Some(slot) = self.0.get_mut(word) else {
            return false;
        };
        let mask = 1u64 << bit;
        let was_present = (*slot & mask) != 0;
        *slot |= mask;
        !was_present
    }
}

/// Encodes `value` (`0 ..= MAX_VLQ_VALUE`) into big-endian MIDI-style VLQ bytes (1–4 bytes).
pub fn encode_vlq(value: u32, out: &mut [u8]) -> Result<usize, TactError> {
    if value > MAX_VLQ_VALUE {
        return Err(TactError::InvalidVlq);
    }

    let mut tmp = [0u8; 4];
    let mut count = 0usize;
    let mut v = value;

    loop {
        let byte = (v & 0x7F) as u8;
        if let Some(slot) = tmp.get_mut(count) {
            *slot = if count == 0 { byte } else { byte | 0x80 };
        }
        count += 1;
        v >>= 7;
        if v == 0 {
            break;
        }
    }

    if out.len() < count {
        return Err(TactError::BufferTooSmall {
            required: count,
            available: out.len(),
        });
    }

    for i in 0..count {
        let src_idx = count - 1 - i;
        let (Some(&b), Some(dst)) = (tmp.get(src_idx), out.get_mut(i)) else {
            return Err(TactError::InvalidVlq);
        };
        *dst = b;
    }

    Ok(count)
}

/// Decodes a big-endian MIDI-style VLQ integer (`0 ..= MAX_VLQ_VALUE`) from `input`.
///
/// Returns `Ok((value, bytes_consumed))`. Returns [`TactError::InvalidVlq`] if the sequence
/// exceeds 4 continuation bytes or if `input` terminates while bit `0x80` is still set.
pub fn decode_vlq(input: &[u8]) -> Result<(u32, usize), TactError> {
    if input.is_empty() {
        return Err(TactError::UnexpectedEof);
    }

    let mut value: u32 = 0;
    for (idx, &byte) in input.iter().take(4).enumerate() {
        value = (value << 7) | u32::from(byte & 0x7F);
        if (byte & 0x80) == 0 {
            return Ok((value, idx + 1));
        }
        // Reached end of slice with continuation bit still set, or reached 4th byte with 0x80 set.
        if idx == 3 || idx + 1 == input.len() {
            return Err(TactError::InvalidVlq);
        }
    }

    Err(TactError::InvalidVlq)
}

/// Zero-allocation iterator over `MATERIAL_PALETTE` (`0x03`) entries in a `.tact` payload.
#[derive(Debug, Clone, Copy)]
pub struct PaletteIter<'a> {
    chunks: ChunkIter<'a>,
    current_payload: &'a [u8],
    cursor: usize,
    seen: IdBitset,
    done_err: bool,
}

impl<'a> PaletteIter<'a> {
    /// Creates a palette iterator starting after the fixed 7-byte header.
    pub fn from_payload(input: &'a [u8]) -> Result<Self, TactError> {
        let _header = decode_header(input)?;
        let chunks = ChunkIter::from_payload(input)?;
        Ok(Self {
            chunks,
            current_payload: &[],
            cursor: 0,
            seen: IdBitset::default(),
            done_err: false,
        })
    }
}

impl<'a> Iterator for PaletteIter<'a> {
    type Item = Result<PaletteEntry, TactError>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.done_err {
            return None;
        }

        while self.cursor >= self.current_payload.len() {
            match self.chunks.next() {
                Some(Ok(chunk)) => {
                    if chunk.chunk_type == CHUNK_MATERIAL_PALETTE {
                        self.current_payload = chunk.payload;
                        self.cursor = 0;
                    }
                }
                Some(Err(e)) => {
                    self.done_err = true;
                    return Some(Err(e));
                }
                None => return None,
            }
        }

        let start = self.cursor;
        let payload = self.current_payload;
        let (
            Some(&material_id),
            Some(&flags),
            Some(&r),
            Some(&g),
            Some(&f),
            Some(&s),
            Some(&d),
            Some(&tr),
            Some(&fq),
        ) = (
            payload.get(start),
            payload.get(start + 1),
            payload.get(start + 2),
            payload.get(start + 3),
            payload.get(start + 4),
            payload.get(start + 5),
            payload.get(start + 6),
            payload.get(start + 7),
            payload.get(start + 8),
        )
        else {
            self.done_err = true;
            return Some(Err(TactError::UnexpectedEof));
        };

        let mut next_cursor = start + 9;
        let thermal = if (flags & PALETTE_FLAG_THERMAL) != 0 {
            let (Some(&t_raw), Some(&c_raw)) =
                (payload.get(next_cursor), payload.get(next_cursor + 1))
            else {
                self.done_err = true;
                return Some(Err(TactError::UnexpectedEof));
            };
            next_cursor += 2;
            Some(ThermalProperties {
                temperature_c: dequantize_temp_c(t_raw),
                conductivity: dequantize_unit(c_raw),
            })
        } else {
            None
        };

        if !self.seen.insert(material_id) {
            self.done_err = true;
            return Some(Err(TactError::DuplicateMaterialId(material_id)));
        }

        self.cursor = next_cursor;
        Some(Ok(PaletteEntry {
            material_id,
            material: Material {
                roughness: dequantize_unit(r),
                grain_density: dequantize_unit(g),
                friction: dequantize_unit(f),
                stiffness: dequantize_unit(s),
                damping: dequantize_unit(d),
                transient_impact: dequantize_unit(tr),
                resonant_freq_hz: dequantize_freq_hz(fq),
                thermal,
            },
        }))
    }
}

/// Looks up `material_id` in the `.tact` palette with zero heap allocation.
pub fn find_palette_material(input: &[u8], material_id: u8) -> Result<Option<Material>, TactError> {
    let mut iter = PaletteIter::from_payload(input)?;
    for entry_res in &mut iter {
        let entry = entry_res?;
        if entry.material_id == material_id {
            return Ok(Some(entry.material));
        }
    }
    Ok(None)
}

/// Zero-allocation streaming iterator over `TIMELINE_EVENTS` (`0x04`) records.
#[derive(Debug, Clone, Copy)]
pub struct TimelineIter<'a> {
    chunks: ChunkIter<'a>,
    current_payload: &'a [u8],
    cursor: usize,
    timestamp_ms: u64,
    done_err: bool,
}

impl<'a> TimelineIter<'a> {
    /// Creates a streaming event iterator starting after the fixed 7-byte header.
    pub fn from_payload(input: &'a [u8]) -> Result<Self, TactError> {
        let _header = decode_header(input)?;
        let chunks = ChunkIter::from_payload(input)?;
        Ok(Self {
            chunks,
            current_payload: &[],
            cursor: 0,
            timestamp_ms: 0,
            done_err: false,
        })
    }
}

impl<'a> Iterator for TimelineIter<'a> {
    type Item = Result<TimelineEvent, TactError>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.done_err {
            return None;
        }

        while self.cursor >= self.current_payload.len() {
            match self.chunks.next() {
                Some(Ok(chunk)) => {
                    if chunk.chunk_type == CHUNK_TIMELINE_EVENTS {
                        self.current_payload = chunk.payload;
                        self.cursor = 0;
                    }
                }
                Some(Err(e)) => {
                    self.done_err = true;
                    return Some(Err(e));
                }
                None => return None,
            }
        }

        let Some(slice) = self.current_payload.get(self.cursor..) else {
            self.done_err = true;
            return Some(Err(TactError::UnexpectedEof));
        };

        let (delta_ms, vlq_len) = match decode_vlq(slice) {
            Ok(pair) => pair,
            Err(e) => {
                self.done_err = true;
                return Some(Err(e));
            }
        };

        let Some(after_vlq) = slice.get(vlq_len..) else {
            self.done_err = true;
            return Some(Err(TactError::UnexpectedEof));
        };

        let Some(&opcode) = after_vlq.first() else {
            self.done_err = true;
            return Some(Err(TactError::UnexpectedEof));
        };

        let (kind, payload_len) = match opcode {
            EVENT_TOUCH_START => {
                let (Some(&material_id), Some(&force_q)) = (after_vlq.get(1), after_vlq.get(2))
                else {
                    self.done_err = true;
                    return Some(Err(TactError::UnexpectedEof));
                };
                (
                    TimelineEventKind::TouchStart {
                        material_id,
                        normal_force_n: dequantize_force_n(force_q),
                    },
                    3usize,
                )
            }
            EVENT_SLIDE => {
                let (Some(&vel_q), Some(&force_q)) = (after_vlq.get(1), after_vlq.get(2)) else {
                    self.done_err = true;
                    return Some(Err(TactError::UnexpectedEof));
                };
                (
                    TimelineEventKind::Slide {
                        velocity_m_s: dequantize_velocity_ms(vel_q),
                        normal_force_n: dequantize_force_n(force_q),
                    },
                    3usize,
                )
            }
            EVENT_IMPACT => {
                let (Some(&material_id), Some(&intensity_q)) = (after_vlq.get(1), after_vlq.get(2))
                else {
                    self.done_err = true;
                    return Some(Err(TactError::UnexpectedEof));
                };
                (
                    TimelineEventKind::Impact {
                        material_id,
                        intensity: dequantize_unit(intensity_q),
                    },
                    3usize,
                )
            }
            EVENT_TOUCH_END => (TimelineEventKind::TouchEnd, 1usize),
            unknown => {
                self.done_err = true;
                return Some(Err(TactError::InvalidEventOpcode(unknown)));
            }
        };

        self.cursor += vlq_len + payload_len;
        self.timestamp_ms = self.timestamp_ms.saturating_add(u64::from(delta_ms));

        Some(Ok(TimelineEvent {
            delta_ms,
            timestamp_ms: self.timestamp_ms,
            kind,
        }))
    }
}

/// Validates a Timeline `.tact` payload (palette uniqueness, event syntax, material references)
/// and returns the total duration in milliseconds (`timestamp_ms` of the last event).
pub fn validate_timeline(input: &[u8]) -> Result<u64, TactError> {
    let header = decode_header(input)?;
    if (header.capabilities & CAP_TIMELINE) == 0 {
        return Err(TactError::MissingTimelineData);
    }

    let mut palette_ids = IdBitset::default();
    let mut palette_count = 0usize;
    for entry_res in PaletteIter::from_payload(input)? {
        let entry = entry_res?;
        palette_ids.insert(entry.material_id);
        palette_count += 1;
    }
    if palette_count == 0 {
        return Err(TactError::MissingTimelineData);
    }

    let mut event_count = 0usize;
    let mut last_ts = 0u64;
    for ev_res in TimelineIter::from_payload(input)? {
        let ev = ev_res?;
        match ev.kind {
            TimelineEventKind::TouchStart { material_id, .. }
            | TimelineEventKind::Impact { material_id, .. } => {
                if !palette_ids.contains(material_id) {
                    return Err(TactError::UnknownMaterialId(material_id));
                }
            }
            TimelineEventKind::Slide { .. } | TimelineEventKind::TouchEnd => {}
        }
        last_ts = ev.timestamp_ms;
        event_count += 1;
    }

    if event_count == 0 {
        return Err(TactError::MissingTimelineData);
    }

    Ok(last_ts)
}

/// Computes the total duration in milliseconds of a Timeline `.tact` payload.
pub fn timeline_duration_ms(input: &[u8]) -> Result<u64, TactError> {
    validate_timeline(input)
}

/// Quantizes a [`Material`] into a compact 9-byte or 11-byte palette record inside `out[..11]`.
fn encode_palette_record(entry: &PaletteEntry, out: &mut [u8; 11]) -> Result<(usize, u16), TactError> {
    let m = &entry.material;
    let r = quantize_unit(Field::Roughness, m.roughness)?;
    let g = quantize_unit(Field::GrainDensity, m.grain_density)?;
    let f = quantize_unit(Field::Friction, m.friction)?;
    let s = quantize_unit(Field::Stiffness, m.stiffness)?;
    let d = quantize_unit(Field::Damping, m.damping)?;
    let tr = quantize_unit(Field::TransientImpact, m.transient_impact)?;
    let fq = quantize_freq_hz(m.resonant_freq_hz)?;

    let mut caps = CAP_MECHANICAL;
    if m.transient_impact > 0.0 {
        caps |= CAP_TRANSIENT;
    }

    out[0] = entry.material_id;
    out[2] = r;
    out[3] = g;
    out[4] = f;
    out[5] = s;
    out[6] = d;
    out[7] = tr;
    out[8] = fq;

    if let Some(t) = &m.thermal {
        out[1] = PALETTE_FLAG_THERMAL;
        out[9] = quantize_temp_c(t.temperature_c)?;
        out[10] = quantize_unit(Field::ThermalConductivity, t.conductivity)?;
        caps |= CAP_THERMAL;
        Ok((11, caps))
    } else {
        out[1] = 0;
        Ok((9, caps))
    }
}

/// Encodes one Timeline event (`delta_ms` VLQ + opcode + payload) into `out[..7]`.
fn encode_event_record(
    ev: &TimelineEvent,
    palette_ids: &IdBitset,
    out: &mut [u8; 7],
) -> Result<(usize, bool), TactError> {
    let vlq_len = encode_vlq(ev.delta_ms, out)?;
    let mut has_transient = false;

    let payload_len = match ev.kind {
        TimelineEventKind::TouchStart {
            material_id,
            normal_force_n,
        } => {
            if !palette_ids.contains(material_id) {
                return Err(TactError::UnknownMaterialId(material_id));
            }
            let force_q = quantize_force_n(normal_force_n)?;
            let Some(dst) = out.get_mut(vlq_len..vlq_len + 3) else {
                return Err(TactError::InvalidVlq);
            };
            dst.copy_from_slice(&[EVENT_TOUCH_START, material_id, force_q]);
            3usize
        }
        TimelineEventKind::Slide {
            velocity_m_s,
            normal_force_n,
        } => {
            let vel_q = quantize_velocity_ms(velocity_m_s)?;
            let force_q = quantize_force_n(normal_force_n)?;
            let Some(dst) = out.get_mut(vlq_len..vlq_len + 3) else {
                return Err(TactError::InvalidVlq);
            };
            dst.copy_from_slice(&[EVENT_SLIDE, vel_q, force_q]);
            3usize
        }
        TimelineEventKind::Impact {
            material_id,
            intensity,
        } => {
            if !palette_ids.contains(material_id) {
                return Err(TactError::UnknownMaterialId(material_id));
            }
            let int_q = quantize_unit(Field::Intensity, intensity)?;
            if intensity > 0.0 {
                has_transient = true;
            }
            let Some(dst) = out.get_mut(vlq_len..vlq_len + 3) else {
                return Err(TactError::InvalidVlq);
            };
            dst.copy_from_slice(&[EVENT_IMPACT, material_id, int_q]);
            3usize
        }
        TimelineEventKind::TouchEnd => {
            let Some(op) = out.get_mut(vlq_len) else {
                return Err(TactError::InvalidVlq);
            };
            *op = EVENT_TOUCH_END;
            1usize
        }
    };

    Ok((vlq_len + payload_len, has_transient))
}

fn count_chained_chunks<T, F>(items: &[T], mut measure: F) -> Result<usize, TactError>
where
    F: FnMut(&T) -> Result<usize, TactError>,
{
    let mut total_bytes = 0usize;
    let mut current_chunk_payload = 0usize;

    for item in items {
        let len = measure(item)?;
        if current_chunk_payload == 0 {
            total_bytes += 2; // chunk header
            current_chunk_payload = len;
            total_bytes += len;
        } else if current_chunk_payload + len <= 255 {
            current_chunk_payload += len;
            total_bytes += len;
        } else {
            total_bytes += 2 + len;
            current_chunk_payload = len;
        }
    }
    Ok(total_bytes)
}

/// Encodes a material palette and sequence of delta-timed events into a `.tact` v0.3 Timeline payload.
///
/// Palette entries and VLQ events are packed into chained `0x03` / `0x04` TLV chunks (`<= 255` B
/// payload each) without ever splitting a single record across chunk boundaries.
pub fn encode_timeline(
    palette: &[PaletteEntry],
    events: &[TimelineEvent],
    out: &mut [u8],
) -> Result<usize, TactError> {
    if palette.is_empty() || events.is_empty() {
        return Err(TactError::MissingTimelineData);
    }

    // Pass 1: Validate every entry/event, compute capability mask, and measure exact byte budget.
    let mut palette_ids = IdBitset::default();
    let mut capabilities = CAP_TIMELINE;
    let mut rec_buf = [0u8; 11];

    for entry in palette {
        if !palette_ids.insert(entry.material_id) {
            return Err(TactError::DuplicateMaterialId(entry.material_id));
        }
        let (_, entry_caps) = encode_palette_record(entry, &mut rec_buf)?;
        capabilities |= entry_caps;
    }

    let mut ev_buf = [0u8; 7];
    for ev in events {
        let (_, ev_transient) = encode_event_record(ev, &palette_ids, &mut ev_buf)?;
        if ev_transient {
            capabilities |= CAP_TRANSIENT;
        }
    }

    let palette_bytes = count_chained_chunks(palette, |entry| {
        Ok(if entry.material.thermal.is_some() { 11 } else { 9 })
    })?;
    let event_bytes = count_chained_chunks(events, |ev| {
        let (len, _) = encode_event_record(ev, &palette_ids, &mut ev_buf)?;
        Ok(len)
    })?;

    let required = 7 + palette_bytes + event_bytes;
    if out.len() < required {
        return Err(TactError::BufferTooSmall {
            required,
            available: out.len(),
        });
    }

    // Pass 2: Emit 7-byte header + chained 0x03 chunks + chained 0x04 chunks.
    let cap_bytes = capabilities.to_be_bytes();
    let hdr = [
        MAGIC[0],
        MAGIC[1],
        MAGIC[2],
        MAGIC[3],
        VERSION_BYTE_TIMELINE,
        cap_bytes[0],
        cap_bytes[1],
    ];
    let Some(hdr_dst) = out.get_mut(0..7) else {
        return Err(TactError::BufferTooSmall {
            required,
            available: out.len(),
        });
    };
    hdr_dst.copy_from_slice(&hdr);

    let mut pos = 7usize;

    // Emit chained 0x03 MATERIAL_PALETTE chunks
    let mut chunk_hdr_pos: Option<usize> = None;
    let mut chunk_len: usize = 0;
    for entry in palette {
        let (len, _) = encode_palette_record(entry, &mut rec_buf)?;
        let need_new_chunk = chunk_hdr_pos.is_none() || chunk_len + len > 255;
        if need_new_chunk {
            if let Some(hdr_idx) = chunk_hdr_pos {
                if let Some(len_slot) = out.get_mut(hdr_idx + 1) {
                    *len_slot = chunk_len as u8;
                }
            }
            let hdr_idx = pos;
            if let Some(t_slot) = out.get_mut(hdr_idx) {
                *t_slot = CHUNK_MATERIAL_PALETTE;
            }
            if let Some(l_slot) = out.get_mut(hdr_idx + 1) {
                *l_slot = 0;
            }
            chunk_hdr_pos = Some(hdr_idx);
            chunk_len = 0;
            pos += 2;
        }
        if let (Some(src), Some(dst)) = (rec_buf.get(..len), out.get_mut(pos..pos + len)) {
            dst.copy_from_slice(src);
        }
        chunk_len += len;
        pos += len;
    }
    if let Some(hdr_idx) = chunk_hdr_pos {
        if let Some(len_slot) = out.get_mut(hdr_idx + 1) {
            *len_slot = chunk_len as u8;
        }
    }

    // Emit chained 0x04 TIMELINE_EVENTS chunks
    chunk_hdr_pos = None;
    chunk_len = 0;
    for ev in events {
        let (len, _) = encode_event_record(ev, &palette_ids, &mut ev_buf)?;
        let need_new_chunk = chunk_hdr_pos.is_none() || chunk_len + len > 255;
        if need_new_chunk {
            if let Some(hdr_idx) = chunk_hdr_pos {
                if let Some(len_slot) = out.get_mut(hdr_idx + 1) {
                    *len_slot = chunk_len as u8;
                }
            }
            let hdr_idx = pos;
            if let Some(t_slot) = out.get_mut(hdr_idx) {
                *t_slot = CHUNK_TIMELINE_EVENTS;
            }
            if let Some(l_slot) = out.get_mut(hdr_idx + 1) {
                *l_slot = 0;
            }
            chunk_hdr_pos = Some(hdr_idx);
            chunk_len = 0;
            pos += 2;
        }
        if let (Some(src), Some(dst)) = (ev_buf.get(..len), out.get_mut(pos..pos + len)) {
            dst.copy_from_slice(src);
        }
        chunk_len += len;
        pos += len;
    }
    if let Some(hdr_idx) = chunk_hdr_pos {
        if let Some(len_slot) = out.get_mut(hdr_idx + 1) {
            *len_slot = chunk_len as u8;
        }
    }

    Ok(pos)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quantize::{FORCE_MAX_ERROR_N, NORM_MAX_ERROR, VELOCITY_MAX_ERROR_MS};

    fn sample_mat(roughness: f32, thermal: bool) -> Material {
        Material {
            roughness,
            grain_density: 0.5,
            friction: 0.4,
            stiffness: 0.8,
            damping: 0.3,
            transient_impact: 0.6,
            resonant_freq_hz: 200.0,
            thermal: if thermal {
                Some(ThermalProperties {
                    temperature_c: 22.0,
                    conductivity: 0.5,
                })
            } else {
                None
            },
        }
    }

    #[test]
    fn vlq_round_trips_boundaries_and_rejects_invalid() {
        let cases = [
            (0u32, 1usize),
            (127, 1),
            (128, 2),
            (16_383, 2),
            (16_384, 3),
            (2_097_151, 3),
            (2_097_152, 4),
            (MAX_VLQ_VALUE, 4),
        ];

        for (val, expected_len) in cases {
            let mut buf = [0u8; 4];
            let written = encode_vlq(val, &mut buf).unwrap();
            assert_eq!(written, expected_len, "value {val}");
            let (decoded, consumed) = decode_vlq(&buf[..written]).unwrap();
            assert_eq!(decoded, val);
            assert_eq!(consumed, expected_len);
        }

        let mut buf = [0u8; 4];
        assert_eq!(encode_vlq(MAX_VLQ_VALUE + 1, &mut buf), Err(TactError::InvalidVlq));
        assert_eq!(decode_vlq(&[]), Err(TactError::UnexpectedEof));
        assert_eq!(decode_vlq(&[0x81]), Err(TactError::InvalidVlq));
        assert_eq!(decode_vlq(&[0x81, 0x80]), Err(TactError::InvalidVlq));
        assert_eq!(
            decode_vlq(&[0x81, 0x80, 0x80, 0x80]),
            Err(TactError::InvalidVlq)
        );
    }

    #[test]
    fn timeline_round_trip_and_forward_compat_unknown_chunks() {
        let palette = [
            PaletteEntry {
                material_id: 0,
                material: sample_mat(0.3, true),
            },
            PaletteEntry {
                material_id: 1,
                material: sample_mat(0.9, false),
            },
        ];

        let events = [
            TimelineEvent {
                delta_ms: 0,
                timestamp_ms: 0,
                kind: TimelineEventKind::TouchStart {
                    material_id: 0,
                    normal_force_n: 1.4,
                },
            },
            TimelineEvent {
                delta_ms: 300,
                timestamp_ms: 300,
                kind: TimelineEventKind::Slide {
                    velocity_m_s: 0.25,
                    normal_force_n: 1.8,
                },
            },
            TimelineEvent {
                delta_ms: 950,
                timestamp_ms: 1250,
                kind: TimelineEventKind::Impact {
                    material_id: 1,
                    intensity: 0.9,
                },
            },
            TimelineEvent {
                delta_ms: 500,
                timestamp_ms: 1750,
                kind: TimelineEventKind::TouchEnd,
            },
        ];

        let mut bin = [0u8; 128];
        let len = encode_timeline(&palette, &events, &mut bin).unwrap();
        let duration = validate_timeline(&bin[..len]).unwrap();
        assert_eq!(duration, 1750);

        let m1 = find_palette_material(&bin[..len], 1).unwrap().unwrap();
        assert!(m1.thermal.is_none());
        assert!((m1.roughness - 0.9).abs() <= NORM_MAX_ERROR + 1e-6);

        let mut decoded_events = [TimelineEvent {
            delta_ms: 0,
            timestamp_ms: 0,
            kind: TimelineEventKind::TouchEnd,
        }; 4];
        let mut count = 0usize;
        for ev_res in TimelineIter::from_payload(&bin[..len]).unwrap() {
            decoded_events[count] = ev_res.unwrap();
            count += 1;
        }
        assert_eq!(count, 4);
        assert_eq!(decoded_events[2].timestamp_ms, 1250);
        if let TimelineEventKind::Slide {
            velocity_m_s,
            normal_force_n,
        } = decoded_events[1].kind
        {
            assert!((velocity_m_s - 0.25).abs() <= VELOCITY_MAX_ERROR_MS + 1e-6);
            assert!((normal_force_n - 1.8).abs() <= FORCE_MAX_ERROR_N + 1e-6);
        } else {
            panic!("expected Slide event");
        }

        // Inject unknown TLV chunk 0x7F right after header -> must still validate & iterate cleanly
        let mut with_unknown = [0u8; 160];
        with_unknown[0..7].copy_from_slice(&bin[0..7]);
        with_unknown[7] = 0x7F;
        with_unknown[8] = 3;
        with_unknown[9..12].copy_from_slice(&[0xAA, 0xBB, 0xCC]);
        with_unknown[12..12 + (len - 7)].copy_from_slice(&bin[7..len]);
        let ext_len = 12 + (len - 7);

        assert_eq!(validate_timeline(&with_unknown[..ext_len]).unwrap(), 1750);
        assert_eq!(
            TimelineIter::from_payload(&with_unknown[..ext_len])
                .unwrap()
                .count(),
            4
        );
    }

    #[test]
    fn timeline_chains_chunks_cleanly_over_255_bytes_without_splitting_records() {
        // 30 palette entries * 11 B = 330 B -> must span 2 chained 0x03 chunks
        let mut palette = [PaletteEntry {
            material_id: 0,
            material: sample_mat(0.5, true),
        }; 30];
        for (i, entry) in palette.iter_mut().enumerate() {
            entry.material_id = i as u8;
        }

        // 70 events * 5 B = 350 B -> must span 2 chained 0x04 chunks
        let mut events = [TimelineEvent {
            delta_ms: 200,
            timestamp_ms: 0,
            kind: TimelineEventKind::Slide {
                velocity_m_s: 0.2,
                normal_force_n: 1.0,
            },
        }; 70];
        events[0].delta_ms = 0;
        events[0].kind = TimelineEventKind::TouchStart {
            material_id: 29,
            normal_force_n: 1.0,
        };

        let mut bin = [0u8; 1024];
        let len = encode_timeline(&palette, &events, &mut bin).unwrap();

        let mut palette_chunks = 0usize;
        let mut event_chunks = 0usize;
        for c in ChunkIter::from_payload(&bin[..len]).unwrap() {
            let chunk = c.unwrap();
            if chunk.chunk_type == CHUNK_MATERIAL_PALETTE {
                palette_chunks += 1;
                assert_eq!(chunk.payload.len() % 11, 0);
            } else if chunk.chunk_type == CHUNK_TIMELINE_EVENTS {
                event_chunks += 1;
            }
        }
        assert_eq!(palette_chunks, 2);
        assert_eq!(event_chunks, 2);
        assert_eq!(validate_timeline(&bin[..len]).unwrap(), 69 * 200);
        assert_eq!(
            PaletteIter::from_payload(&bin[..len]).unwrap().count(),
            30
        );
        assert_eq!(
            TimelineIter::from_payload(&bin[..len]).unwrap().count(),
            70
        );
    }

    #[test]
    fn defensive_timeline_errors() {
        let mat = sample_mat(0.4, false);
        let dup_palette = [
            PaletteEntry {
                material_id: 3,
                material: mat,
            },
            PaletteEntry {
                material_id: 3,
                material: mat,
            },
        ];
        let valid_ev = [TimelineEvent {
            delta_ms: 0,
            timestamp_ms: 0,
            kind: TimelineEventKind::TouchStart {
                material_id: 3,
                normal_force_n: 1.0,
            },
        }];
        let mut buf = [0u8; 128];
        assert_eq!(
            encode_timeline(&dup_palette, &valid_ev, &mut buf),
            Err(TactError::DuplicateMaterialId(3))
        );

        let good_palette = [PaletteEntry {
            material_id: 0,
            material: mat,
        }];
        let bad_ref_ev = [TimelineEvent {
            delta_ms: 0,
            timestamp_ms: 0,
            kind: TimelineEventKind::Impact {
                material_id: 9,
                intensity: 0.8,
            },
        }];
        assert_eq!(
            encode_timeline(&good_palette, &bad_ref_ev, &mut buf),
            Err(TactError::UnknownMaterialId(9))
        );

        // Craft raw stream with truncated VLQ inside 0x04 chunk -> InvalidVlq
        let end_ev = [TimelineEvent {
            delta_ms: 0,
            timestamp_ms: 0,
            kind: TimelineEventKind::TouchEnd,
        }];
        let len = encode_timeline(&good_palette, &end_ev, &mut buf).unwrap();
        // Corrupt the 0x04 payload to [0x85] (len=1, VLQ with 0x80 set at chunk end)
        let mut bad_vlq = [0u8; 64];
        bad_vlq[..len - 2].copy_from_slice(&buf[..len - 2]);
        bad_vlq[len - 3] = 1; // chunk len = 1
        bad_vlq[len - 2] = 0x85; // truncated VLQ
        assert_eq!(validate_timeline(&bad_vlq[..len - 1]), Err(TactError::InvalidVlq));

        // Unknown opcode 0x7E
        let mut bad_op = [0u8; 64];
        bad_op[..len].copy_from_slice(&buf[..len]);
        bad_op[len - 1] = 0x7E;
        assert_eq!(
            validate_timeline(&bad_op[..len]),
            Err(TactError::InvalidEventOpcode(0x7E))
        );
    }

    #[test]
    fn stress_multichunk_palette_and_events_exact_boundaries() {
        // 26 materials alternating thermal (11 B) and non-thermal (9 B) -> 260 B > 255 B (>= 2 chunks)
        let mut palette = [PaletteEntry {
            material_id: 0,
            material: sample_mat(0.5, false),
        }; 26];
        for (i, entry) in palette.iter_mut().enumerate() {
            let has_thermal = i % 2 == 0;
            let mut m = sample_mat(0.1 + (i as f32) * 0.03, has_thermal);
            m.resonant_freq_hz = 25.0 + (i as f32) * 12.0;
            entry.material_id = (i * 3) as u8;
            entry.material = m;
        }

        // 96 events mixing 1-byte and 2-byte VLQ deltas (> 450 B -> >= 2 chained 0x04 chunks)
        let mut events = [TimelineEvent {
            delta_ms: 0,
            timestamp_ms: 0,
            kind: TimelineEventKind::TouchEnd,
        }; 96];
        let mut expected_ts = [0u64; 96];
        let mut running_ts = 0u64;

        for i in 0..96 {
            let delta_ms: u32 = match i % 5 {
                0 if i == 0 => 0,
                0 => 128,   // 2-byte VLQ boundary
                1 => 250,   // 2-byte VLQ
                2 => 1024,  // 2-byte VLQ
                3 => 127,   // max 1-byte VLQ
                _ => 45,    // 1-byte VLQ
            };
            running_ts += u64::from(delta_ms);
            expected_ts[i] = running_ts;

            let mat_id = palette[i % 26].material_id;
            let kind = match i % 4 {
                0 => TimelineEventKind::TouchStart {
                    material_id: mat_id,
                    normal_force_n: 1.5,
                },
                1 => TimelineEventKind::Slide {
                    velocity_m_s: 0.25,
                    normal_force_n: 1.8,
                },
                2 => TimelineEventKind::Impact {
                    material_id: mat_id,
                    intensity: 0.85,
                },
                _ => TimelineEventKind::TouchEnd,
            };
            events[i] = TimelineEvent {
                delta_ms,
                timestamp_ms: running_ts,
                kind,
            };
        }

        let mut bin = [0u8; 1024];
        let len = encode_timeline(&palette, &events, &mut bin).unwrap();
        assert_eq!(validate_timeline(&bin[..len]).unwrap(), running_ts);

        // Verify per-chunk <= 255 B and zero split records across chunk boundaries
        let mut palette_chunks = 0usize;
        let mut event_chunks = 0usize;
        for chunk_res in ChunkIter::from_payload(&bin[..len]).unwrap() {
            let chunk = chunk_res.unwrap();
            assert!(chunk.payload.len() <= 255);
            if chunk.chunk_type == CHUNK_MATERIAL_PALETTE {
                palette_chunks += 1;
                // Every palette chunk must parse cleanly as whole entries on its own
                let mut cur = 0usize;
                while cur < chunk.payload.len() {
                    let flags = chunk.payload[cur + 1];
                    let entry_len = if (flags & PALETTE_FLAG_THERMAL) != 0 {
                        11
                    } else {
                        9
                    };
                    assert!(cur + entry_len <= chunk.payload.len());
                    cur += entry_len;
                }
                assert_eq!(cur, chunk.payload.len());
            } else if chunk.chunk_type == CHUNK_TIMELINE_EVENTS {
                event_chunks += 1;
                // Every event chunk must parse cleanly as whole VLQ + event records on its own
                let mut cur = 0usize;
                while cur < chunk.payload.len() {
                    let (_, vlq_len) = decode_vlq(&chunk.payload[cur..]).unwrap();
                    let op = chunk.payload[cur + vlq_len];
                    let body_len = match op {
                        EVENT_TOUCH_START | EVENT_SLIDE | EVENT_IMPACT => 3,
                        EVENT_TOUCH_END => 1,
                        other => panic!("unexpected opcode {other}"),
                    };
                    assert!(cur + vlq_len + body_len <= chunk.payload.len());
                    cur += vlq_len + body_len;
                }
                assert_eq!(cur, chunk.payload.len());
            }
        }
        assert!(palette_chunks >= 2, "expected >= 2 chained 0x03 chunks");
        assert!(event_chunks >= 2, "expected >= 2 chained 0x04 chunks");

        // Verify exact accumulated timestamps across all 96 events
        let mut seen_events = 0usize;
        for (idx, ev_res) in TimelineIter::from_payload(&bin[..len]).unwrap().enumerate() {
            let ev = ev_res.unwrap();
            assert_eq!(ev.timestamp_ms, expected_ts[idx]);
            seen_events += 1;
        }
        assert_eq!(seen_events, 96);
        assert_eq!(
            PaletteIter::from_payload(&bin[..len]).unwrap().count(),
            26
        );
    }
}
