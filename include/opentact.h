/**
 * @file opentact.h
 * @brief C99/C++ FFI declarations for the OpenTact (.tact) binary tactile protocol and synthesizer.
 *
 * Link against the `opentact_ffi` static or dynamic library built from `crates/opentact-ffi`.
 */

#ifndef OPENTACT_H
#define OPENTACT_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/** Packed protocol version byte for v0.1 (`major = 0`, `minor = 1`). */
#define OPENTACT_VERSION_BYTE 0x01u

/** Maximum encoded size in bytes of a complete v0.1 material payload (BLE 4.0 ATT limit). */
#define OPENTACT_MAX_MATERIAL_BYTES 20u

/** Encoded size in bytes of a mechanical-only v0.1 material payload (thermal omitted). */
#define OPENTACT_MECHANICAL_ONLY_BYTES 16u

/** Conversion factor mapping Timeline Impact.intensity [0.0, 1.0] to normal_force_n. */
#define OPENTACT_IMPACT_INTENSITY_TO_FORCE_N 3.0f

/** Maximum payload length per embedded wire frame (bytes). */
#define TACT_FRAME_MAX_PAYLOAD 1024u

/** Embedded wire frame framing overhead (2 B SYNC + 1 B FLAGS + 2 B LEN + 2 B CRC16). */
#define TACT_FRAME_OVERHEAD 7u

/** Maximum total encoded wire frame length in bytes (`1024 + 7`). */
#define TACT_FRAME_MAX_WIRE_SIZE 1031u

/** Wire frame flag: payload carries a `.tact` material or Timeline binary asset. */
#define TACT_MSG_TACT_ASSET 0x01u

/** Wire frame flag: payload carries real-time touch state (`velocity`, `normal_force`). */
#define TACT_MSG_TOUCH_STATE 0x02u

/** Wire frame flag: payload triggers an immediate transient impact. */
#define TACT_MSG_TRIGGER_IMPACT 0x03u

/** Wire frame flag: link-layer acknowledgment (0-byte payload). */
#define TACT_MSG_ACK 0x80u

/** Official OpenTact BLE GATT Primary Service UUID (`54414354-0001-4000-8000-4f50454e5441`). */
#define OPENTACT_BLE_SERVICE_UUID "54414354-0001-4000-8000-4f50454e5441"

/** BLE GATT Characteristic UUID for single-material `.tact` payloads (`16-20 B`). */
#define OPENTACT_BLE_CHAR_MATERIAL_LOAD_UUID "54414354-0002-4000-8000-4f50454e5441"

/** BLE GATT Characteristic UUID for low-latency 8-byte `Touch Control` streaming. */
#define OPENTACT_BLE_CHAR_TOUCH_CONTROL_UUID "54414354-0003-4000-8000-4f50454e5441"

/** BLE GATT Characteristic UUID for reading 8-byte static `Device Capabilities`. */
#define OPENTACT_BLE_CHAR_DEVICE_CAPS_UUID "54414354-0004-4000-8000-4f50454e5441"

/** Encoded wire size in bytes of `TactBleTouchPacket`. */
#define TACT_BLE_TOUCH_PACKET_SIZE 8u

/** Encoded wire size in bytes of `TactBleDeviceCaps`. */
#define TACT_BLE_DEVICE_CAPS_SIZE 8u

/** Touch Control flag bit 0: surface contact active. */
#define TACT_BLE_TOUCH_FLAG_ACTIVE 0x01u

/** Touch Control flag bit 1: rising edge triggers transient impact. */
#define TACT_BLE_TOUCH_FLAG_TRIGGER_IMPACT 0x02u

/** Touch Control flag bit 2: selects `material_id` slot for the next `Material Load` write. */
#define TACT_BLE_TOUCH_FLAG_SELECT_LOAD_SLOT 0x04u

/** Actuator type ID: Linear Resonant Actuator (LRA). */
#define TACT_ACTUATOR_LRA 0x01u
/** Actuator type ID: Voice Coil Motor (VCM). */
#define TACT_ACTUATOR_VCM 0x02u
/** Actuator type ID: Eccentric Rotating Mass (ERM). */
#define TACT_ACTUATOR_ERM 0x03u
/** Actuator type ID: Piezoelectric transducer. */
#define TACT_ACTUATOR_PIEZO 0x04u
/** Actuator type ID: Ultrasonic phased array. */
#define TACT_ACTUATOR_ULTRASONIC 0x05u
/** Actuator type ID: Peltier/resistive thermal element. */
#define TACT_ACTUATOR_THERMAL 0x06u

/**
 * Status codes returned by OpenTact C API functions.
 */
typedef enum TactStatus {
    /** Operation completed successfully. */
    TACT_OK = 0,
    /** A required pointer argument was NULL. */
    TACT_ERR_NULL_POINTER = -1,
    /** Payload did not start with the 4-byte "TACT" signature. */
    TACT_ERR_INVALID_MAGIC = -2,
    /** Protocol version is unsupported by this v0.1 decoder. */
    TACT_ERR_UNSUPPORTED_VERSION = -3,
    /** Caller output buffer is smaller than the required encoded payload size. */
    TACT_ERR_BUFFER_TOO_SMALL = -4,
    /** Payload ended prematurely before completing the header or a TLV chunk. */
    TACT_ERR_UNEXPECTED_EOF = -5,
    /** Required TLV chunk 0x01 (SURFACE_MECHANICS) was missing. */
    TACT_ERR_MISSING_REQUIRED_CHUNK = -6,
    /** A known TLV chunk appeared more than once in the same payload. */
    TACT_ERR_DUPLICATE_CHUNK = -7,
    /** A known TLV chunk declared an invalid payload length. */
    TACT_ERR_INVALID_CHUNK_LENGTH = -8,
    /** One or more physical parameters were NaN, infinite, or outside valid bounds. */
    TACT_ERR_OUT_OF_RANGE = -9,
    /** Synthesizer handle was not initialized via `opentact_synth_init`. */
    TACT_ERR_UNINITIALIZED = -10,
    /** Timeline palette or VLQ event stream is malformed or inconsistent. */
    TACT_ERR_INVALID_TIMELINE = -11,
    /** Embedded wire frame CRC-16/CCITT-FALSE check failed. */
    TACT_ERR_CRC_MISMATCH = -12,
    /** Embedded wire frame payload exceeded 1024 bytes. */
    TACT_ERR_FRAME_PAYLOAD_TOO_LARGE = -13,
    /** Alias for `TACT_ERR_FRAME_PAYLOAD_TOO_LARGE`. */
    TACT_ERR_FRAME_TOO_LARGE = -13
} TactStatus;

/**
 * Hardware-agnostic physical surface material parameters.
 */
typedef struct TactMaterial {
    /** Normalized surface height variation in [0.0, 1.0]. */
    float roughness;
    /** Normalized spatial density of surface grains/ridges in [0.0, 1.0]. */
    float grain_density;
    /** Normalized lateral friction coefficient in [0.0, 1.0]. */
    float friction;
    /** Normalized normal compliance/rigidity in [0.0, 1.0]. */
    float stiffness;
    /** Normalized energy dissipation/damping in [0.0, 1.0]. */
    float damping;
    /** Normalized initial contact impact snap amplitude in [0.0, 1.0]. */
    float transient_impact;
    /** Primary vibrotactile resonant mode in Hertz in [10.0, 400.0]. */
    float resonant_freq_hz;
    /** Non-zero when thermal properties are active; 0 to omit the THERMAL chunk. */
    uint8_t has_thermal;
    /** Resting surface temperature in degrees Celsius in [0.0, 63.75]. */
    float temperature_c;
    /** Normalized thermal effusivity/conductivity in [0.0, 1.0]. */
    float thermal_conductivity;
} TactMaterial;

/**
 * Returns the packed OpenTact protocol version byte (`0x01` for v0.1).
 */
uint8_t opentact_version_byte(void);

/**
 * Returns the required encoded size in bytes (16 or 20), or 0 if `material` is NULL.
 */
size_t opentact_encoded_size(const TactMaterial *material);

/**
 * Encodes `material` into big-endian `.tact` wire format inside `out_buf`.
 *
 * @param material Pointer to input material struct.
 * @param out_buf  Destination byte buffer (at least `opentact_encoded_size(material)` bytes).
 * @param out_cap  Capacity of `out_buf` in bytes.
 * @param out_len  Output pointer receiving the actual written byte count on success.
 * @return `TACT_OK` on success, or a negative `TactStatus` error code.
 */
int32_t opentact_encode(
    const TactMaterial *material,
    uint8_t *out_buf,
    size_t out_cap,
    size_t *out_len
);

/**
 * Decodes a big-endian `.tact` binary payload into `out_material`.
 *
 * Unknown future TLV chunks are skipped safely for forward compatibility.
 *
 * @param data         Pointer to raw `.tact` bytes.
 * @param data_len     Length of `data` in bytes.
 * @param out_material Output pointer receiving decoded material parameters.
 * @return `TACT_OK` on success, or a negative `TactStatus` error code.
 */
int32_t opentact_decode(
    const uint8_t *data,
    size_t data_len,
    TactMaterial *out_material
);

/**
 * Dynamic touch interaction state for real-time synthesis.
 */
typedef struct TactTouchState {
    /** Lateral sliding speed across the surface in meters per second (m/s). */
    float slide_velocity_m_s;
    /** Normal contact force in Newtons (N). */
    float normal_force_n;
    /** Non-zero triggers a one-shot contact transient on the next render call. */
    uint8_t trigger_impact;
} TactTouchState;

/**
 * Fixed-size, stack-allocatable tactile synthesizer state (zero malloc/free).
 */
typedef struct TactSynth {
    /** Opaque 8-byte aligned backing storage; do not access directly. */
    uint64_t _opaque[32];
} TactSynth;

/**
 * Initializes a caller-allocated `TactSynth` instance (stack or static RAM; zeroing not required).
 *
 * @param synth          Pointer to caller-owned `TactSynth` storage.
 * @param material       Pointer to validated input `TactMaterial`.
 * @param sample_rate_hz Output sample rate in Hertz (clamped to >= 1000 Hz, e.g. 8000 or 44100).
 * @param seed           Deterministic PRNG seed (0 selects default `"TACT"` seed).
 * @return `TACT_OK` on success, or a negative `TactStatus` error code.
 */
int32_t opentact_synth_init(
    TactSynth *synth,
    const TactMaterial *material,
    uint32_t sample_rate_hz,
    uint32_t seed
);

/**
 * Updates the active touch state on an initialized `TactSynth`.
 *
 * @param synth Pointer to initialized `TactSynth`.
 * @param touch Pointer to `TactTouchState` (finite velocity and normal force).
 * @return `TACT_OK`, `TACT_ERR_NULL_POINTER`, `TACT_ERR_UNINITIALIZED`, or `TACT_ERR_OUT_OF_RANGE`.
 */
int32_t opentact_synth_set_touch(
    TactSynth *synth,
    const TactTouchState *touch
);

/**
 * Immediately triggers a transient impact scaled by `normal_force_n`.
 *
 * Timeline `Impact` events specify normalized `intensity` in [0.0, 1.0], which maps to
 * `normal_force_n = intensity * OPENTACT_IMPACT_INTENSITY_TO_FORCE_N` (1.5 N nominal at 0.5,
 * 3.0 N peak at 1.0).
 *
 * @param synth          Pointer to initialized `TactSynth`.
 * @param normal_force_n Non-negative finite impact force in Newtons.
 * @return `TACT_OK`, `TACT_ERR_NULL_POINTER`, `TACT_ERR_UNINITIALIZED`, or `TACT_ERR_OUT_OF_RANGE`.
 */
int32_t opentact_synth_trigger_impact(
    TactSynth *synth,
    float normal_force_n
);

/**
 * Renders `num_samples` normalized float samples in [-1.0, 1.0] into `out_samples`.
 *
 * @param synth       Pointer to initialized `TactSynth`.
 * @param out_samples Destination buffer of at least `num_samples` floats.
 * @param num_samples Number of mono samples to synthesize.
 * @return `TACT_OK`, `TACT_ERR_NULL_POINTER`, or `TACT_ERR_UNINITIALIZED`.
 */
int32_t opentact_synth_render(
    TactSynth *synth,
    float *out_samples,
    size_t num_samples
);

/**
 * Fixed-size, stack-allocatable Timeline stream player (zero malloc/free).
 */
typedef struct TactTimelinePlayer {
    /** Opaque 8-byte aligned backing storage; do not access directly. */
    uint64_t _opaque[48];
} TactTimelinePlayer;

/**
 * Validates a `.tact` v0.3 Timeline payload and initializes `player`.
 *
 * Returns `TACT_ERR_INVALID_TIMELINE` for corrupted, truncated, or single-material payloads.
 *
 * ZERO-COPY LIFETIME CONTRACT: `opentact_timeline_init` does not copy or allocate heap memory
 * for the stream. The caller MUST keep the `tact_bytes` buffer valid, pinned, and immutable for
 * the entire duration that `player` is in use (including all `opentact_timeline_render` and
 * `opentact_timeline_reset` calls).
 *
 * @param player         Pointer to caller-owned `TactTimelinePlayer` storage.
 * @param tact_bytes     Pointer to encoded `.tact` Timeline bytes (must outlive `player` usage).
 * @param tact_len       Byte length of `tact_bytes`.
 * @param sample_rate_hz Output sample rate in Hertz ([1000.0, 192000.0]).
 * @return `TACT_OK`, `TACT_ERR_NULL_POINTER`, `TACT_ERR_OUT_OF_RANGE`, or `TACT_ERR_INVALID_TIMELINE`.
 */
int32_t opentact_timeline_init(
    TactTimelinePlayer *player,
    const uint8_t *tact_bytes,
    size_t tact_len,
    float sample_rate_hz
);

/**
 * Renders `frames` mono tactile PCM samples (`[-1.0, 1.0]`) from `player` using `synth`.
 *
 * @param player  Pointer to initialized `TactTimelinePlayer`.
 * @param synth   Pointer to initialized `TactSynth` (material switched automatically on events).
 * @param out_pcm Destination buffer of at least `frames` floats.
 * @param frames  Number of mono frames to synthesize.
 * @return `TACT_OK`, `TACT_ERR_NULL_POINTER`, `TACT_ERR_UNINITIALIZED`, or `TACT_ERR_INVALID_TIMELINE`.
 */
int32_t opentact_timeline_render(
    TactTimelinePlayer *player,
    TactSynth *synth,
    float *out_pcm,
    size_t frames
);

/**
 * Resets `player` back to the start of the Timeline stream (sample 0).
 *
 * @param player Pointer to initialized `TactTimelinePlayer`.
 * @return `TACT_OK`, `TACT_ERR_NULL_POINTER`, `TACT_ERR_UNINITIALIZED`, or `TACT_ERR_INVALID_TIMELINE`.
 */
int32_t opentact_timeline_reset(
    TactTimelinePlayer *player
);

/**
 * Checks whether all Timeline events have been dispatched.
 *
 * @param player Pointer to initialized `TactTimelinePlayer`.
 * @return `1` if finished, `0` if still active, or negative `TactStatus` on error (`< 0`).
 */
int32_t opentact_timeline_is_finished(
    const TactTimelinePlayer *player
);

/**
 * Fixed-size, stack-allocatable embedded UART/SPI/BLE wire frame decoder (zero malloc/free).
 */
typedef struct TactFrameDecoder {
    /** Opaque 8-byte aligned backing storage (`1088` bytes); do not access directly. */
    uint64_t _opaque[136];
} TactFrameDecoder;

/**
 * Encodes `flags` and `payload` (`<= TACT_FRAME_MAX_PAYLOAD` bytes) into a CRC-16 wire frame.
 *
 * `payload` may be NULL only when `payload_len == 0` (for example `TACT_MSG_ACK`).
 *
 * @param flags       Message type flags (`TACT_MSG_*`).
 * @param payload     Input payload bytes (or NULL if `payload_len == 0`).
 * @param payload_len Payload byte count (`0..=1024`).
 * @param out_buf     Destination buffer (`>= payload_len + TACT_FRAME_OVERHEAD` bytes).
 * @param out_cap     Capacity of `out_buf` in bytes.
 * @param out_written Output pointer receiving total encoded wire frame bytes.
 * @return `TACT_OK`, `TACT_ERR_NULL_POINTER`, `TACT_ERR_BUFFER_TOO_SMALL`, or `TACT_ERR_FRAME_PAYLOAD_TOO_LARGE`.
 */
int32_t opentact_frame_encode(
    uint8_t flags,
    const uint8_t *payload,
    size_t payload_len,
    uint8_t *out_buf,
    size_t out_cap,
    size_t *out_written
);

/**
 * Initializes a caller-allocated `TactFrameDecoder` (stack or static RAM; zeroing not required).
 *
 * @param decoder Pointer to caller-owned `TactFrameDecoder` storage.
 * @return `TACT_OK` or `TACT_ERR_NULL_POINTER`.
 */
int32_t opentact_frame_decoder_init(
    TactFrameDecoder *decoder
);

/**
 * Resets an initialized `TactFrameDecoder` back to the initial SYNC search state.
 *
 * @param decoder Pointer to initialized `TactFrameDecoder`.
 * @return `TACT_OK`, `TACT_ERR_NULL_POINTER`, or `TACT_ERR_UNINITIALIZED`.
 */
int32_t opentact_frame_decoder_reset(
    TactFrameDecoder *decoder
);

/**
 * Feeds one received byte into `decoder`.
 *
 * Return semantics:
 * - `1`: A complete CRC-16-verified frame is ready (`*out_flags`, `*out_payload_ptr`, `*out_payload_len` populated).
 *        LIFETIME NOTE: `*out_payload_ptr` points into `decoder`'s internal static buffer and remains valid
 *        ONLY until the next `opentact_frame_decoder_push_byte` or `opentact_frame_decoder_reset` call.
 * - `0`: Byte accepted; waiting for more bytes.
 * - `< 0`: Negative `TactStatus` error (`TACT_ERR_CRC_MISMATCH`, `TACT_ERR_FRAME_PAYLOAD_TOO_LARGE`, etc.).
 *
 * @param decoder         Pointer to initialized `TactFrameDecoder`.
 * @param byte            Next byte from UART/SPI/BLE stream.
 * @param out_flags       Output pointer receiving frame `FLAGS` byte when return is `1`.
 * @param out_payload_ptr Output pointer receiving borrowed payload pointer when return is `1`.
 * @param out_payload_len Output pointer receiving payload length in bytes when return is `1`.
 * @return `1` (frame ready), `0` (incomplete), or negative `TactStatus` error.
 */
int32_t opentact_frame_decoder_push_byte(
    TactFrameDecoder *decoder,
    uint8_t byte,
    uint8_t *out_flags,
    const uint8_t **out_payload_ptr,
    size_t *out_payload_len
);

/**
 * Compact 8-byte BLE GATT `Touch Control` streaming packet.
 */
typedef struct TactBleTouchPacket {
    /** Material slot index (`0..=255`). */
    uint8_t material_id;
    /** Control bitmask (`TACT_BLE_TOUCH_FLAG_*`). */
    uint8_t flags;
    /** Monotonic 16-bit sequence counter evaluated per RFC 1982 circular arithmetic. */
    uint16_t seq;
    /** Lateral sliding speed in `0.0 ..= 2.0 m/s`. */
    float slide_velocity_m_s;
    /** Normal contact force in `0.0 ..= 10.0 N`. */
    float normal_force_n;
} TactBleTouchPacket;

/**
 * Static 8-byte BLE GATT `Device Capabilities` record.
 */
typedef struct TactBleDeviceCaps {
    /** Supported OpenTact capability bitmask. */
    uint16_t capability_bitmask;
    /** Native DSP/actuator sample rate in Hertz (e.g., 8000). */
    uint16_t sample_rate_hz;
    /** Primary actuator class (`TACT_ACTUATOR_*`). */
    uint8_t actuator_type;
    /** Maximum simultaneous material slots in RAM. */
    uint8_t max_material_slots;
    /** Firmware major version. */
    uint8_t fw_major;
    /** Firmware minor version. */
    uint8_t fw_minor;
} TactBleDeviceCaps;

/**
 * Encodes `pkt` into an 8-byte big-endian BLE GATT `Touch Control` packet.
 */
int32_t opentact_ble_encode_touch(
    const TactBleTouchPacket *pkt,
    uint8_t *out_buf,
    size_t out_cap,
    size_t *out_written
);

/**
 * Decodes an 8-byte big-endian BLE GATT `Touch Control` packet (ignoring reserved bytes [6..8]).
 */
int32_t opentact_ble_decode_touch(
    const uint8_t *data,
    size_t data_len,
    TactBleTouchPacket *out_pkt
);

/**
 * Encodes `caps` into an 8-byte big-endian BLE GATT `Device Capabilities` record.
 */
int32_t opentact_ble_encode_device_caps(
    const TactBleDeviceCaps *caps,
    uint8_t *out_buf,
    size_t out_cap,
    size_t *out_written
);

/**
 * Decodes an 8-byte big-endian BLE GATT `Device Capabilities` record.
 */
int32_t opentact_ble_decode_device_caps(
    const uint8_t *data,
    size_t data_len,
    TactBleDeviceCaps *out_caps
);

/**
 * Evaluates whether `new_seq` is strictly newer than `last_seq` using RFC 1982 circular arithmetic.
 *
 * @return `1` if newer, `0` otherwise.
 */
int32_t opentact_ble_seq_is_newer(
    uint16_t new_seq,
    uint16_t last_seq
);

#ifdef __cplusplus
}
#endif

#endif /* OPENTACT_H */
