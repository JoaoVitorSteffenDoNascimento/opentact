# Contributing to OpenTact

Thank you for contributing to **OpenTact (`.tact`)**! OpenTact follows a **modular subsystem model** modeled after Linux kernel maintainership so each layer stays small, auditable, and dependency-clean.

## Repository Sectors

| Sector | Path | Constraints |
| :--- | :--- | :--- |
| **Protocol RFC** | `docs/SPEC.md` | Licensed under `CC-BY-4.0`; wire format changes require backward-compatibility review. |
| **Core Codec & Framing** | `crates/opentact-core/` | Strictly `#![no_std]`, `#![forbid(unsafe_code)]`, **0 external crates**, **0 heap allocation**, no `unwrap()`/`panic!`. |
| **Physical DSP Engine** | `crates/opentact-synth/` | Strictly `#![no_std]`, `#![forbid(unsafe_code)]`, **0 external crates** (only `opentact-core`), **0 heap allocation**. |
| **C99 FFI & Header** | `crates/opentact-ffi/`, `include/opentact.h` | Zero `malloc`/`free`, compile-time `size_of`/`align_of` asserts, strict C99 (`-Wall -Wextra -pedantic`). |
| **WebAssembly Runtime** | `crates/opentact-wasm/` | `#![no_std]` on `wasm32`, `#![deny(unsafe_code)]`, zero external crates (`wasm-bindgen` forbidden), atomic static buffers. |
| **CLI & Exporters** | `crates/opentact-cli/` | Native `std` tooling; keep dependencies minimal (`serde`, `serde_json`). |
| **Examples & Presets** | `examples/`, `presets/` | Single-material `.tact` presets MUST stay `<= 20 bytes` (BLE 4.0 ATT single-packet limit). |

## Mandatory Architectural Rules

1. **Zero Bloat in Core/DSP/WASM:** Pull requests introducing `std`, `alloc`, `unsafe` blocks, or external dependencies into `opentact-core` or `opentact-synth` will not be merged.
2. **Backwards Compatibility & SemVer:**
   - Single-material `.tact` payloads (`version = 0x01`, `16–20 B`) MUST remain bit-for-bit decodable across all `0.x` releases.
   - Any new capabilities MUST use unused bits in `capabilities` (`u16` BE) and modular TLV chunks (`0x05..0xFF`) so older decoders skip them safely.
   - Crate versions follow Semantic Versioning (`0.y.z` while protocol is in draft).
3. **C99 Header Synchronization:** Every change to `crates/opentact-ffi` public symbols or `#[repr(C)]` types MUST update `include/opentact.h` in the same PR and pass `cc -fsyntax-only -std=c99 -Wall -Wextra -pedantic include/opentact.h`.

## Proposing a New TLV Chunk or Protocol Extension

1. Open an issue using the **Protocol / TLV Spec Proposal** template (`area:spec`).
2. Specify:
   - Exact TLV chunk ID (`0x05..0xFF`) and capability bitmask flag (if applicable).
   - Byte-by-byte big-endian layout and payload length `L <= 255`.
   - Closed-form `#![no_std]` quantization & dequantization equations with bounded error.
   - Forward-compatibility behavior for v0.1–v0.5 decoders.
3. Submit a companion PR updating `docs/SPEC.md`, `crates/opentact-core`, and round-trip/fuzz tests.

## Pre-Submission Checklist

```bash
cargo check -p opentact-core -p opentact-synth --no-default-features
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cc -fsyntax-only -std=c99 -Wall -Wextra -pedantic include/opentact.h
```

## Licensing

By contributing code, you agree that your contributions are dual-licensed under **MIT OR Apache-2.0** (`LICENSE-MIT`, `LICENSE-APACHE`), and specification text changes in `docs/SPEC.md` are licensed under **CC-BY-4.0** (`docs/LICENSE-SPEC.md`).
