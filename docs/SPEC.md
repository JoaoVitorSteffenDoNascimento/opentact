# OpenTact Binary Protocol Specification (RFC v0.8)

- **Format Name:** OpenTact
- **File Extension:** `.tact`
- **MIME Type (Provisional):** `application/vnd.opentact`
- **Protocol Version:** `0.1` (`0x01`, single-material payloads) / `0.3` (`0x03`, Timeline payloads) / Conformance & Hardware Bridges v0.8
- **Byte Order:** Big-Endian (Network Byte Order)
- **License:** [CC-BY-4.0](LICENSE-SPEC.md)
- **Status:** Draft Standard (v0.8)

---

## 1. Abstract & Design Goals

OpenTact is an ultra-lightweight, hardware-agnostic, physics-based binary micro-format for describing tactile surface materials—analogous to **MIDI** or **glTF** for touch. Instead of storing heavy actuator-specific vibration waveforms or fixed timelines, `.tact` payloads encode compact perceptual surface parameters (`roughness`, `grain_density`, `friction`, `stiffness`, `damping`, `transient_impact`, `resonant_freq_hz`, and optional thermal properties) so that any 3D engine, video pipeline, browser, XR runtime, or prosthetic/actuator firmware can synthesize tactile feedback dynamically based on contact velocity and hardware capabilities.

### Core Constraints

1. **Single-Packet BLE MTU Budget (`<= 20 bytes`):** A complete v0.1 material payload—including thermal properties—fits within **20 bytes**, matching the standard Bluetooth Low Energy 4.0 ATT payload limit (23-byte MTU minus 3-byte ATT header) with zero fragmentation.
2. **`#![no_std]`, Zero-Allocation Core:** Decoders and encoders operate strictly over `&[u8]` / `&mut [u8]` slices with zero heap allocation, zero external dependencies, and zero panicking paths.
3. **Perceptual Quantization:** Continuous physical floats are quantized into single-byte (`u8`) representations with explicit, hardware-deterministic linear equations and bounded perceptual error.
4. **Forward Compatibility via TLV:** A fixed 7-byte big-endian header precedes modular Type-Length-Value (TLV) chunks, enabling older decoders to skip unknown future chunks safely.

---

## 2. Byte Order & Primitive Types

All multi-byte integer fields in OpenTact are encoded in **big-endian (network byte order)**.

| Symbol | Width | Description |
| :--- | :---: | :--- |
| `u8` | 1 byte | Unsigned 8-bit integer |
| `u16` | 2 bytes | Unsigned 16-bit integer (big-endian) |
| `[u8; N]` | N bytes | Fixed-length byte array |

---

## 3. Wire Layout Overview

An OpenTact v0.1 binary payload consists of a fixed **7-byte header** immediately followed by one or more **TLV chunks** until the end of the payload:

```text
+-----------------------------------+
| Fixed Header (7 bytes)            |
+-----------------------------------+
| TLV Chunk #1 (e.g., 0x01, 9 B)    |
+-----------------------------------+
| TLV Chunk #2 (optional, e.g. 4 B) |
+-----------------------------------+
| ... future TLV chunks (if any)    |
+-----------------------------------+
```

---

## 4. Fixed Header (`7 bytes`)

| Offset | Size | Field | Type | Value / Description |
| :---: | :---: | :--- | :---: | :--- |
| `0x00..0x04` | 4 B | `magic` | `[u8; 4]` | Fixed ASCII signature `"TACT"` (`0x54 0x41 0x43 0x54`). |
| `0x04` | 1 B | `version` | `u8` | Packed nibbles: high 4 bits = `major`, low 4 bits = `minor`. v0.1 = `0x01`. |
| `0x05..0x07` | 2 B | `capabilities` | `u16` | Big-endian capability bitmask describing material features. |

### 4.1 Version Byte Encoding

```text
Bit:    7   6   5   4   3   2   1   0
      +---------------+---------------+
      |  major (u4)   |  minor (u4)   |
      +---------------+---------------+
```

- `version_major = (version >> 4) & 0x0F`
- `version_minor = version & 0x0F`
- For v0.1: `major = 0`, `minor = 1`, encoded as `0x01`.

### 4.2 Capability Bitmask (`u16`, Big-Endian)

| Bit | Mask | Name | Description |
| :---: | :---: | :--- | :--- |
| `0` | `0x0001` | `CAP_MECHANICAL` | Mechanical surface properties present (`0x01` or `0x03`). |
| `1` | `0x0002` | `CAP_TRANSIENT` | Transient impact response is active (`transient_impact > 0.0` or Timeline `Impact` event). |
| `2` | `0x0004` | `CAP_THERMAL` | Thermal surface properties present (`0x02` or palette entry with `PALETTE_FLAG_THERMAL`). |
| `3` | `0x0008` | `CAP_TIMELINE` | Timeline scene stream (`0x03 MATERIAL_PALETTE` + `0x04 TIMELINE_EVENTS`, v0.3). |
| `4..15` | `0xFFF0` | `RESERVED` | Must be `0` when written by v0.3 encoders; ignored by v0.1–v0.3 decoders. |

---

## 5. TLV Chunk Framing

Every chunk following offset `0x07` has the following framing:

| Offset (Rel.) | Size | Field | Type | Description |
| :---: | :---: | :--- | :---: | :--- |
| `+0` | 1 B | `type` | `u8` | Chunk type identifier (`0x00..0xFF`). |
| `+1` | 1 B | `length` | `u8` | Payload byte length `L` (`0..255`), excluding the 2-byte TLV header. |
| `+2..+2+L` | `L` B | `value` | `[u8; L]` | Chunk-specific payload bytes. |

### 5.1 Registered Chunk IDs (v0.1 – v0.3)

| Chunk ID | Name | Context | Payload Length (`L`) | Total Chunk Size |
| :---: | :--- | :---: | :---: | :---: |
| `0x00` | Reserved | Forbidden / Reserved | — | — |
| `0x01` | `SURFACE_MECHANICS` | Single Material (**Required**) | `7` bytes | `9` bytes |
| `0x02` | `THERMAL` | Single Material (**Optional**) | `2` bytes | `4` bytes |
| `0x03` | `MATERIAL_PALETTE` | Timeline (1+ chained chunks) | `<= 255` bytes (whole records) | `2 + L` bytes |
| `0x04` | `TIMELINE_EVENTS` | Timeline (1+ chained chunks) | `<= 255` bytes (whole events) | `2 + L` bytes |
| `0x05..0xFF` | Future Extensions | Unknown to v0.3 | `L` bytes | `2 + L` bytes |

---

## 6. Chunk Definitions

### 6.1 Chunk `0x01`: `SURFACE_MECHANICS` (`9 bytes` total)

Encodes the core mechanical and vibrotactile surface parameters. This chunk is **mandatory** in v0.1.

| Offset (Rel.) | Size | Field | Wire Type | Physical Range | Perceptual Meaning |
| :---: | :---: | :--- | :---: | :--- | :--- |
| `+0` | 1 B | `type` | `u8` | `0x01` | Chunk ID `SURFACE_MECHANICS`. |
| `+1` | 1 B | `length` | `u8` | `0x07` | Payload length (7 bytes). |
| `+2` | 1 B | `roughness` | `u8` | `0.0 ..= 1.0` | Macro/micro surface height variation (`0` = glass-smooth, `1` = coarse grit). |
| `+3` | 1 B | `grain_density` | `u8` | `0.0 ..= 1.0` | Spatial frequency of surface ridges/grains (`0` = uniform, `1` = dense fine texture). |
| `+4` | 1 B | `friction` | `u8` | `0.0 ..= 1.0` | Kinetic/static lateral resistance (`0` = ice/PTFE, `1` = high-grip rubber). |
| `+5` | 1 B | `stiffness` | `u8` | `0.0 ..= 1.0` | Normal compliance / hardness (`0` = soft foam, `1` = rigid metal/stone). |
| `+6` | 1 B | `damping` | `u8` | `0.0 ..= 1.0` | Energy absorption / decay rate (`0` = long ringing resonance, `1` = deadened). |
| `+7` | 1 B | `transient_impact` | `u8` | `0.0 ..= 1.0` | Sharp initial contact click/snap amplitude (`0` = none, `1` = crisp switch snap). |
| `+8` | 1 B | `resonant_freq_hz` | `u8` | `10.0 ..= 400.0 Hz` | Primary vibrotactile resonant mode in Hertz. |

### 6.2 Chunk `0x02`: `THERMAL` (`4 bytes` total)

Encodes optional thermal surface behavior for Peltier/thermal-haptic displays and prosthetic temperature feedback.

| Offset (Rel.) | Size | Field | Wire Type | Physical Range | Perceptual Meaning |
| :---: | :---: | :--- | :---: | :--- | :--- |
| `+0` | 1 B | `type` | `u8` | `0x02` | Chunk ID `THERMAL`. |
| `+1` | 1 B | `length` | `u8` | `0x02` | Payload length (2 bytes). |
| `+2` | 1 B | `temperature_c` | `u8` | `0.0 ..= 63.75 °C` | Resting surface temperature in degrees Celsius (`0.25 °C` resolution). |
| `+3` | 1 B | `conductivity` | `u8` | `0.0 ..= 1.0` | Normalized thermal effusivity / heat-draw rate (`0` = insulator, `1` = high-conductivity metal). |

---

## 7. Quantization & Dequantization Equations

All quantization equations use pure linear arithmetic executable in `#![no_std]` environments without `libm`. Values MUST be finite and within their defined physical domain prior to quantization; out-of-range or `NaN`/`Inf` values MUST be rejected by encoders.

### 7.1 Normalized Unit Properties (`0.0 ..= 1.0`)

Applies to `roughness`, `grain_density`, `friction`, `stiffness`, `damping`, `transient_impact`, and `thermal.conductivity`.

- **Quantize (`f32 -> u8`):**
  $$q = \left\lfloor v \cdot 255.0 + 0.5 \right\rfloor \in [0, 255]$$
- **Dequantize (`u8 -> f32`):**
  $$v' = \frac{q}{255.0}$$
- **Step Size:** $\Delta = \frac{1}{255} \approx 0.00392157$
- **Maximum Quantization Error:** $\pm \frac{1}{510} \approx \pm 0.00196078$ ($< 0.2\%$)

### 7.2 Resonant Frequency (`10.0 ..= 400.0 Hz`)

Covers the primary human Pacinian and Meissner mechanoreceptor sensitivity band (`10 Hz` to `400 Hz`).

- **Quantize (`f32 -> u8`):**
  $$q = \left\lfloor \frac{f - 10.0}{390.0} \cdot 255.0 + 0.5 \right\rfloor \in [0, 255]$$
- **Dequantize (`u8 -> f32`):**
  $$f' = 10.0 + \frac{q}{255.0} \cdot 390.0$$
- **Step Size:** $\Delta = \frac{390}{255} \approx 1.52941\text{ Hz}$
- **Maximum Quantization Error:** $\pm \frac{390}{510} \approx \pm 0.76471\text{ Hz}$

### 7.3 Surface Temperature (`0.0 ..= 63.75 °C`)

Covers cool-to-warm safe skin-contact temperatures with exact quarter-degree steps.

- **Quantize (`f32 -> u8`):**
  $$q = \left\lfloor t \cdot 4.0 + 0.5 \right\rfloor \in [0, 255]$$
- **Dequantize (`u8 -> f32`):**
  $$t' = q \cdot 0.25$$
- **Step Size:** $\Delta = 0.25\ ^\circ\text{C}$
- **Maximum Quantization Error:** $\pm 0.125\ ^\circ\text{C}$

---

## 8. Decoder Validation & Forward-Compatibility Rules

A compliant OpenTact v0.1 decoder MUST enforce the following rules without panicking or allocating:

1. **Header Validation:**
   - Input length MUST be `>= 7` bytes (otherwise `UnexpectedEof`).
   - Bytes `0..4` MUST equal `"TACT"` (otherwise `InvalidMagic`).
   - `version_major` MUST equal `0` and `version_minor` MUST be `>= 1` (otherwise `UnsupportedVersion`).
   - Decoders MUST accept `version_major == 0` with `version_minor > 1` (e.g., `0x02`, `0x0F`) and ignore reserved bits (`bits 3..15`) in `capabilities`.
2. **TLV Traversal:**
   - Every chunk MUST have at least 2 bytes (`type`, `length`) and `length` payload bytes remaining (otherwise `UnexpectedEof`).
   - Cursor advancement MUST use checked integer arithmetic (`2 + length`) to avoid overflow.
   - Chunks with unknown `type` (e.g., `>= 0x03`) MUST be skipped cleanly without error.
3. **Chunk Integrity:**
   - Known chunks MUST match their exact expected `length` (`0x01 -> 7`, `0x02 -> 2`; otherwise `InvalidChunkLength`).
   - Known chunks MUST NOT appear more than once in the same material payload (otherwise `DuplicateChunk`).
   - Chunk `0x01` (`SURFACE_MECHANICS`) MUST be present (otherwise `MissingRequiredChunk(0x01)`).
   - Decoders SHOULD accept known chunks in any order.

---

## 9. Byte Budget & Annotated Wire Example

| Profile | Fixed Header | `SURFACE_MECHANICS` (`0x01`) | `THERMAL` (`0x02`) | Total Size | BLE 4.0 ATT (20 B) |
| :--- | :---: | :---: | :---: | :---: | :---: |
| Mechanical-only (`thermal = None`) | 7 B | 9 B | — | **16 B** | Fits (`4 B` spare) |
| Complete Material (all 9 fields) | 7 B | 9 B | 4 B | **20 B** | **Fits (exact 20 B)** |

### Annotated 20-Byte Example (`coarse_sandpaper`)

```text
Offset  Bytes               Section / Meaning
------  ------------------  -------------------------------------------------------
0x00    54 41 43 54         Header.magic = "TACT"
0x04    01                  Header.version = v0.1 (major=0, minor=1)
0x05    00 07               Header.capabilities = 0x0007 (MECHANICAL | TRANSIENT | THERMAL)
0x07    01 07               TLV Chunk 0x01 (SURFACE_MECHANICS), length = 7
0x09    EB                  roughness        = 235 -> 0.9216
0x0A    CC                  grain_density    = 204 -> 0.8000
0x0B    D9                  friction         = 217 -> 0.8510
0x0C    E0                  stiffness        = 224 -> 0.8784
0x0D    8C                  damping          = 140 -> 0.5490
0x0E    40                  transient_impact =  64 -> 0.2510
0x0F    88                  resonant_freq_hz = 136 -> 218.00 Hz
0x10    02 02               TLV Chunk 0x02 (THERMAL), length = 2
0x12    58                  temperature_c    =  88 -> 22.00 C
0x13    26                  conductivity     =  38 -> 0.1490
------  ------------------  -------------------------------------------------------
Total: 20 bytes
```

---

## 10. Reference Physical Synthesis & Platform Mapping (v0.2)

OpenTact v0.2 adds a deterministic `#![no_std]` physical synthesis reference engine (`opentact-synth`) and platform exporters (`opentact export`). Because `.tact` stores hardware-agnostic surface physics rather than fixed waveforms, renderers translate parameters dynamically at runtime.

### 10.1 Tactile Audio / Actuator Synthesis (`10 Hz – 400 Hz`)

| `.tact` Parameter | DSP Role in `opentact-synth` |
| :--- | :--- |
| `roughness` | Scales continuous micro-noise and grain impulse excitation amplitude. |
| `grain_density` | Governs stochastic `xorshift32` impulse emission rate during lateral sliding (`slide_velocity_m_s`). |
| `friction` | Drives low-frequency stick-slip modulation (`12–120 Hz`) scaled by sliding speed and `normal_force_n`. |
| `stiffness` | Increases initial impact gain, second-harmonic crispness, and transient click strength. |
| `damping` | Controls biquad bandpass quality factor $Q \in [0.8, 4.0]$ and ADSR impact decay $\tau \in [15, 155]\text{ ms}$. |
| `transient_impact` | Scales initial contact modal burst triggered on touch-down (`trigger_impact`). |
| `resonant_freq_hz` | Sets biquad bandpass center frequency and damped modal oscillator pitch (`10–400 Hz`), followed by a `400 Hz` Butterworth low-pass conditioner and soft-clipper in `(-1.0, 1.0)`. |

### 10.2 Apple Core Haptics (`AHAP v1.0`) Reference Mapping

| `.tact` Element | AHAP v1.0 Construct | Mapping Summary |
| :--- | :--- | :--- |
| Contact impact (`transient_impact`, `stiffness`) | `HapticTransient` at `Time = 0.0` | `HapticIntensity = clamp(transient_impact * (0.4 + 0.6 * stiffness))`; `HapticSharpness` blends `stiffness` and normalized `resonant_freq_hz`. |
| Sliding texture (`roughness`, `friction`, `grain_density`, `damping`) | `HapticContinuous` + `ParameterCurve` (`HapticIntensityControl`, `HapticSharpnessControl`) | Base intensity derives from `roughness` and `friction`; base sharpness derives from `resonant_freq_hz`, `grain_density`, and `1 - damping`; control points shape acceleration, grain ripple, and deceleration. |

---

## 11. Timeline & Video Scene Streaming (v0.3)

OpenTact v0.3 introduces multi-material synchronized scenes (`version = 0x03`, `CAP_TIMELINE = 0x0008`) for video tracks, animations, and interactive demos while keeping single-material v0.1 payloads (`0x01`, `16–20 B`) completely unchanged.

### 11.1 Whole-Record Chunk-Chaining Invariant

Because each TLV chunk length `L` is an unsigned `u8` (`0..=255`), longer palettes and event streams are split across multiple consecutive `0x03` or `0x04` TLV chunks. Encoders **MUST** place complete records inside each chunk—a palette entry or a VLQ-prefixed event **MUST NEVER** span across two TLV chunks. This guarantees zero-allocation streaming via `PaletteIter<'a>` and `TimelineIter<'a>`.

### 11.2 Chunk `0x03`: `MATERIAL_PALETTE`

Packed sequence of palette entries:

| Offset (Rel.) | Size | Field | Type | Description |
| :---: | :---: | :--- | :---: | :--- |
| `+0` | 1 B | `material_id` | `u8` | Unique palette identifier (`0..=255`). Duplicates MUST be rejected (`DuplicateMaterialId`). |
| `+1` | 1 B | `flags` | `u8` | Bit 0 (`0x01`) = `PALETTE_FLAG_THERMAL` (2 thermal bytes follow); bits 1..7 reserved (`0`). |
| `+2..+9` | 7 B | `mechanics` | `[u8; 7]` | Identical layout and quantization to `SURFACE_MECHANICS` (`0x01`). |
| `+9..+11` | 2 B | `thermal` | `[u8; 2]` | Present only when `flags & 0x01 != 0`; identical to `THERMAL` (`0x02`). |

### 11.3 Chunk `0x04`: `TIMELINE_EVENTS` (MIDI-Style VLQ)

Packed sequence of delta-timed events `[delta_ms: VLQ (1..4 B)][opcode: u8][payload: 0..2 B]`:

- **VLQ Encoding (`delta_ms`):** Big-endian 7-bit base-128 integer (`0 ..= 268_435_455 ms`, up to 4 bytes). Bit 7 (`0x80`) indicates continuation. Decoders MUST reject sequences exceeding 4 bytes or chunks ending with bit `0x80` set (`InvalidVlq`).
- **Dynamic Field Quantization:**
  - `normal_force_n` (`0.0 ..= 10.0 N`): $q = \lfloor (f / 10.0) \cdot 255.0 + 0.5 \rfloor$, $f' = (q / 255.0) \cdot 10.0$.
  - `velocity_m_s` (`0.0 ..= 2.0 m/s`): $q = \lfloor (v / 2.0) \cdot 255.0 + 0.5 \rfloor$, $v' = (q / 255.0) \cdot 2.0$.
  - `intensity` (`0.0 ..= 1.0`): standard unit quantization (`q / 255.0`).

| Opcode | Event | Payload After Opcode | Total Record Size | Semantics |
| :---: | :--- | :--- | :---: | :--- |
| `0x01` | `TouchStart` | `material_id: u8`, `normal_force_q: u8` | 4–5 B | Switch to `material_id` and begin surface contact. |
| `0x02` | `Slide` | `velocity_q: u8`, `normal_force_q: u8` | 4–5 B | Update lateral sliding velocity (`m/s`) and normal force (`N`). |
| `0x03` | `Impact` | `material_id: u8`, `intensity_q: u8` | 4–5 B | Switch to `material_id` **before** triggering transient impact with `normal_force_n = intensity * 3.0 N`. |
| `0x04` | `TouchEnd` | *(none)* | 2–3 B | End contact (`velocity = 0.0`, `normal_force = 0.0`). |

Unknown opcodes MUST fail with `InvalidEventOpcode`, and references to missing `material_id` values MUST fail with `UnknownMaterialId`.

---

## 12. glTF 2.0 Extension (`EXT_opentact_material`)

OpenTact materials attach directly to glTF 2.0 materials via the `EXT_opentact_material` extension. A conforming glTF asset declares `"EXT_opentact_material"` in top-level `"extensionsUsed"` and embeds **either** inline Base64 `"data"` **or** an external `"uri"` (mutually exclusive):

```json
{
  "extensionsUsed": ["EXT_opentact_material"],
  "materials": [
    {
      "name": "polished_aluminum",
      "extensions": {
        "EXT_opentact_material": {
          "version": "0.3",
          "mimeType": "application/vnd.opentact",
          "byteLength": 20,
          "data": "VEFDVAEABwEHChQu+h+42AICTvI="
        }
      }
    }
  ]
}
```

A 20-byte `.tact` payload encodes to **28 ASCII Base64 characters**, allowing 3D engines (Three.js, Blender, Unreal) to bundle tactile physics inline with zero external asset requests.

---

## 13. Embedded Wire Framing & CRC-16/CCITT-FALSE (v0.4)

For unreliable byte-stream transports such as UART, SPI, I2C, and BLE GATT notifications, OpenTact v0.4 specifies a zero-allocation framing envelope (`crates/opentact-core/src/frame.rs`):

```text
+----------+----------+----------+----------+------------------+------------+
| SYNC (2) | FLAGS(1) | LEN  (2) | PAYLOAD  | CRC-16 (2 B, BE) |            |
| 0xAA 0x55| MSG_*    | u16 (BE) | 0..1024B | poly=0x1021      |            |
+----------+----------+----------+----------+------------------+------------+
                     |<---------- CRC-16 coverage ------------>|
```

| Field | Size | Description |
| :--- | :---: | :--- |
| `SYNC` | 2 B | Fixed preamble `0xAA`, `0x55`. |
| `FLAGS` | 1 B | `MSG_TACT_ASSET` (`0x01`), `MSG_TOUCH_STATE` (`0x02`), `MSG_TRIGGER_IMPACT` (`0x03`), `MSG_ACK` (`0x80`). |
| `LEN` | 2 B | Unsigned big-endian payload byte count (`0 ..= 1024`). Lengths `> 1024` MUST be rejected (`FramePayloadTooLarge`). |
| `PAYLOAD` | `LEN` B | Framed `.tact` binary or control packet. |
| `CRC16` | 2 B | Big-endian **CRC-16/CCITT-FALSE** (`poly = 0x1021`, `init = 0xFFFF`, `xorout = 0x0000`, unreflected) computed across `FLAGS || LEN || PAYLOAD`. Check vector: `"123456789"` = `0x29B1`. |

Decoders (`FrameDecoder`) process bytes one at a time without heap allocation, resynchronizing across noise and repeated `0xAA` bytes, and emitting `TactError::CrcMismatch` on bit errors.

---

## 14. Bare-Metal C-Header & WebAssembly Runtime (v0.4)

- **Bare-Metal C99 Header (`--target c-header`):** Exports a standalone `.h` file defining `OPENTACT_<SYMBOL>_SIZE`, `OPENTACT_<SYMBOL>_IS_TIMELINE`, `OPENTACT_<SYMBOL>_MATERIAL_COUNT`, `OPENTACT_<SYMBOL>_DURATION_MS`, and `static const uint8_t OPENTACT_<SYMBOL>_DATA[]` for firmware without filesystems.
- **Zero-Alloc WebAssembly Runtime (`crates/opentact-wasm`):** Compiles `#![no_std]` for `wasm32-unknown-unknown` (`cdylib`) with zero external crates (`wasm-bindgen` not required) using static atomic buffers (`1024` B input staging, `512` `f32` PCM output frames). `opentact export --target preview` embeds the `.wasm` module in Base64 when available and falls back seamlessly to Web Audio API synthesis otherwise.

---

## 15. C99 Embedded Integration & Reference Pipeline (v0.5)

[`include/opentact.h`](../include/opentact.h) exposes the complete bare-metal pipeline without heap allocation (`malloc`/`free` never required):

1. **Wire Framing ABI (`TactFrameDecoder`):**
   - `opentact_frame_encode(flags, payload, len, out_buf, out_cap, out_written)` frames assets and control packets with CRC-16/CCITT-FALSE.
   - `opentact_frame_decoder_init(&dec)` / `opentact_frame_decoder_push_byte(&dec, byte, &flags, &ptr, &len)` consumes UART/SPI/BLE bytes incrementally. When returning `1`, `ptr` borrows `dec`'s internal static buffer until the next `push_byte()` or `reset()` call; integrators copy payloads to persistent storage (`static uint8_t rx_asset[TACT_FRAME_MAX_PAYLOAD]`) before continuing reception.
2. **Zero-Copy Timeline Lifetime Contract:**
   - `opentact_timeline_init(&player, tact_bytes, tact_len, sample_rate_hz)` performs zero-copy streaming over `tact_bytes`. The caller MUST keep `tact_bytes` valid, pinned, and immutable throughout all `opentact_timeline_render` and `opentact_timeline_reset` calls.
3. **Reference Firmware (`examples/c_embedded/`):**
   - Demonstrates loading a `--target c-header` flash asset, framing and receiving `TACT_MSG_TACT_ASSET` + `TACT_MSG_TOUCH_STATE` over a noisy simulated UART link, verifying `TACT_ERR_CRC_MISMATCH` on bit-flips, and synthesizing 8 kHz PCM blocks via `TactTimelinePlayer` and `TactSynth` in strict C99 (`-std=c99 -Wall -Wextra -pedantic`).

---

## 16. Reference Capture & Parameter Inference Pipeline (v0.6)

`crates/opentact-capture` (`opentact capture`) implements a deterministic, zero-ML-dependency inference pipeline for recovering `<= 20 B` OpenTact `Material` parameters from real contact recordings (piezo disc, contact microphone, or accelerometer `.wav` files):

1. **Anti-Aliased Tactile Conditioning & Decimation:**
   - Inputs (PCM 8/16/24-bit or float32) are downmixed to mono, filtered with a 4th-order Butterworth low-pass filter (`fc = min(480 Hz, 0.42 * fs)`), and decimated to `4,000 Hz` (`Nyquist = 2,000 Hz`) so out-of-band acoustic energy (`> 1 kHz`) cannot alias into the `10–400 Hz` tactile band.
2. **Gain-Invariant Peak Normalization:**
   - Decimated buffers are normalized by peak magnitude before segmentation and spectral analysis, preserving identical tactile parameters across microphone pre-amp gains and `--normalize` exports. Near-silent or short (`< 200 ms`) inputs fall back cleanly with zero `NaN` values.
3. **Transient vs. Steady-Slide Segmentation & Goertzel Bank:**
   - Short-time RMS envelopes (`5 ms` window, `2.5 ms` hop) isolate the initial impact window (`damping`, `transient_impact`, `stiffness`) from the steady sliding window (`roughness`, `grain_density`, `friction`), evaluated across a `79`-bin Hann-windowed Goertzel bank (`10..=400 Hz` at `5 Hz` spacing).
4. **Closed-Loop Coordinate-Descent Refinement:**
   - Initial analytical estimates are refined via bounded coordinate descent against `opentact_synth::TactileSynth::render_gesture`, minimizing normalized spectral L1 distance and gesture envelope mismatch and reporting `dominant_freq_hz`, `spectral_error`, `envelope_error`, and `fit_score`.

---

## 17. Official OpenTact BLE GATT Profile & Real-Time Control (v0.7)

OpenTact standardizes a low-latency Bluetooth Low Energy GATT service (`crates/opentact-core/src/ble.rs`) that delivers single-packet `<= 20 B` materials (`BLE 4.0 ATT MTU`) alongside compact `8 B` real-time interaction packets without introducing a 4th characteristic.

### 17.1 Standardized 128-Bit UUIDs

All OpenTact GATT UUIDs share the dedicated base `54414354-xxxx-4000-8000-4f50454e5441` (`"TACT"` prefix + `"OPENTA"` ASCII suffix):

| Entity | 128-Bit UUID | Properties | Payload |
| :--- | :--- | :--- | :--- |
| **OpenTact Service** | `54414354-0001-4000-8000-4f50454e5441` | Primary Service | — |
| **Material Load** | `54414354-0002-4000-8000-4f50454e5441` | Write / Write Without Response | `16–20 B` `.tact` v0.1 |
| **Touch Control** | `54414354-0003-4000-8000-4f50454e5441` | Write Without Response | `8 B` `BleTouchPacket` |
| **Device Capabilities** | `54414354-0004-4000-8000-4f50454e5441` | Read | `8 B` `BleDeviceCaps` |

### 17.2 `Touch Control` Packet (`8 bytes`, Big-Endian)

| Offset | Size | Field | Encoding & Semantics |
| :---: | :---: | :--- | :--- |
| `0` | `1 B` | `material_id` | Target RAM material slot (`0..=255`). |
| `1` | `1 B` | `velocity_q` | Sliding velocity (`0.0..=2.0 m/s`, Section 8 quantization). |
| `2` | `1 B` | `normal_force_q` | Normal force (`0.0..=10.0 N`, Section 8 quantization). |
| `3` | `1 B` | `flags` | Bit 0 (`0x01`): `ACTIVE`; Bit 1 (`0x02`): `TRIGGER_IMPACT`; Bit 2 (`0x04`): `SELECT_LOAD_SLOT`; Bits 3..7: `0`. |
| `4..6` | `2 B` | `seq` (`u16` BE) | Monotonic sequence number evaluated with RFC 1982 circular arithmetic: `(new_seq.wrapping_sub(last_seq) as i16) > 0`. |
| `6..8` | `2 B` | `reserved` | **Write `0x0000`, ignore on decode** for forward compatibility. |

- **Slot Selection (`SELECT_LOAD_SLOT`, Bit 2):** Because single-material `.tact` packets (`<= 20 B`) omit a `material_id` field, hosts targeting a slot other than the default (`0`) send a `Touch Control` packet with `SELECT_LOAD_SLOT` (`0x04`) and the target `material_id` prior to writing the `.tact` payload to `Material Load`.

### 17.3 `Device Capabilities` Characteristic (`8 bytes`, Big-Endian)

| Offset | Size | Field | Encoding & Semantics |
| :---: | :---: | :--- | :--- |
| `0..2` | `2 B` | `capability_bitmask` (`u16` BE) | Supported OpenTact capability bits (`CAP_*`). |
| `2..4` | `2 B` | `sample_rate_hz` (`u16` BE) | Native actuator/DSP sample rate in Hertz (e.g., `8000`). |
| `4` | `1 B` | `actuator_type` | `0x01` LRA, `0x02` VCM, `0x03` ERM, `0x04` Piezo, `0x05` Ultrasonic, `0x06` Thermal. |
| `5` | `1 B` | `max_material_slots` | Number of simultaneous material slots retained in RAM (e.g., `4`). |
| `6` | `1 B` | `fw_major` | Firmware major version byte. |
| `7` | `1 B` | `fw_minor` | Firmware minor version byte. |

---

## 18. Official Conformance Suite & Live Browser Bridges (v0.8)

1. **Normative Hex Test Vectors (`vectors/conformance_v0.8.json`):**
   - Independent implementations in C, C++, C#, Python, Swift, Kotlin, Go, or JS MUST decode the canonical `16 B` and `20 B` single-material vectors, the `114 B` multi-material Timeline (`4,000 ms`, 14 VLQ events), the `8 B` BLE GATT `BleTouchPacket` / `BleDeviceCaps` records (ignoring non-zero `reserved` bytes `[6..8]`), and CRC-16 UART wire frames within the perceptual tolerances in Section 8, while rejecting all mandatory negative vectors and safely skipping unknown TLV chunks (`0x7F`).
2. **Browser Live Bridges (`scripts/build_pages.sh`):**
   - **Timeline Player (`opentact_wasm_init_timeline`):** Loads `desk_interaction.tact` (`114 B`) into `opentact-wasm`, supporting deterministic seek/scrubbing and real-time VLQ event highlighting.
   - **Web Bluetooth & Gamepad Bridges:** Streams `8 B` `BleTouchPacket` packets to peripherals advertising `54414354-0001-4000-8000-4f50454e5441` using an in-flight write lock alongside ~50 Hz throttling, and maps tactile texture RMS / impact transients to `GamepadHapticActuator.playEffect("dual-rumble")`.







