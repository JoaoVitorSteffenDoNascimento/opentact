# OpenTact Official Conformance Test Vectors (`v0.8`)

[`conformance_v0.8.json`](conformance_v0.8.json) defines normative hexadecimal test vectors for independent OpenTact implementations (C, C++, C#, Python, Swift, Kotlin, Go, TypeScript/WASM).

## Sections Covered

- `materials`: Valid single-material `.tact` payloads (`16 B` mechanical-only and `20 B` mechanical+thermal) and expected quantized physical values within perceptual tolerances (`docs/SPEC.md`).
- `timelines`: Multi-material `desk_interaction.tact` (`114 B`) with accumulated `timestamp_ms` and VLQ `delta_ms` expectations across all 14 events.
- `ble_touch_packets` & `ble_device_caps`: `8 B` BLE GATT packets (including `SELECT_LOAD_SLOT = 0x04` and forward-compatibility ignoring non-zero `reserved` bytes) plus RFC 1982 circular sequence cases.
- `wire_frames`: Valid CRC-16/CCITT-FALSE UART/SPI/BLE frames (`MSG_TACT_ASSET`, empty `MSG_ACK`) and bit-flip rejection (`crc_mismatch`).
- `negative_cases` & `forward_compat_cases`: Mandatory rejection tests (`invalid_magic`, `unexpected_eof`, 5-byte `invalid_vlq`, `duplicate_material_id`, invalid BLE `actuator_type`) and forward-compatible unknown TLV chunk skipping (`0x7F`).
