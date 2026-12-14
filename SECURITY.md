# Security Policy

## Supported Versions

OpenTact is currently in pre-1.0 (`0.5.x`) active development. Security fixes are applied to the latest minor release on `main`.

## Reporting a Vulnerability

**Please do not report security vulnerabilities through public GitHub issues.**

If you discover a memory safety flaw, integer overflow, out-of-bounds read/write, infinite loop, panic-on-untrusted-input, or FFI contract bug, report it privately to the maintainers:

- **Email:** `security@opentact.org` (or GitHub Private Vulnerability Reporting via the **Security** tab)
- **Expected Response:** Acknowledgment within 72 hours and a triage update within 7 days.

Include a minimal `.tact` or wire-frame hex reproducer, target platform, and Rust/C compiler version when possible.

## Threat Model & Parser Guarantees

Because `.tact` payloads and UART/BLE wire frames may arrive from untrusted wireless peers, 3D assets, or browser downloads:

1. **`opentact-core` and `opentact-synth` (`#![forbid(unsafe_code)]`):** Must never panic (`unwrap`/`expect`/`panic` denied in non-test builds), never allocate on the heap, and must validate all TLV lengths, VLQ bounds, float finiteness (`!is_nan()`/`is_finite()`), and CRC-16/CCITT-FALSE checksums using checked arithmetic.
2. **`opentact-ffi` (C99 ABI):** Must guard all raw pointers against `NULL`, validate opaque struct magic words (`TactSynth`, `TactTimelinePlayer`, `TactFrameDecoder`) against uninitialized stack memory, and explicitly document zero-copy buffer lifetime contracts in `include/opentact.h`.

## Medical, Prosthetic, and Actuator Safety Notice

OpenTact is a compact **tactile description and signal-synthesis library**. It does **not** implement hardware current limiting, thermal cutoff, skin-burn protection, or medical device isolation.

Integrators deploying OpenTact in **prosthetic limbs, wearable thermal/Peltier actuators, or high-power voice-coil/LRA drivers** are solely responsible for enforcing hardware-level voltage, current, duty-cycle, and temperature safety limits (`IEC 60601` / `ISO 13482` or applicable regional regulations) downstream of the OpenTact synthesizer output.
