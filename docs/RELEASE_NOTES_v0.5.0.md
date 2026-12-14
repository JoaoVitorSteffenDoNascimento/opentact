# OpenTact v0.5.0

**OpenTact (`.tact`)** is a lightweight, hardware-agnostic, physics-based binary micro-format for tactile materials — providing compact perceptual surface parameters and synchronized haptic timelines with `#![no_std]` Rust cores, a zero-`malloc` C99 ABI, and a WebAssembly runtime.

- **Specification:** [`docs/SPEC.md`](SPEC.md) (RFC v0.5, `CC-BY-4.0`)
- **Live WASM Playground:** https://joaovitorsteffendonascimento.github.io/opentact/
- **Repository:** https://github.com/JoaoVitorSteffenDoNascimento/opentact

---

## Measured Technical Metrics (v0.5.0)

| Component / Artifact | Measured Result | Notes |
| :--- | :--- | :--- |
| Single Material (`.tact`) | **20 B** (`16 B` mechanical-only) | Fits inside 1 BLE 4.0 ATT MTU packet; vs. **2,195 B** AHAP (`109.8x`) and **176,444 B** 16-bit 44.1 kHz WAV (`8,822x`) |
| Synchronized Timeline (`desk_interaction`) | **114 B** (4 materials, 14 events, 4,000 ms) | VLQ relative timestamps; vs. **2,703 B** JSON and **379,304 B** WAV (`3,327x`) |
| `opentact-wasm` (`--release`) | **22,963 B** (`~23 KB`) | `wasm32-unknown-unknown`, `#![no_std]`, zero external dependencies |
| Bare-Metal C99 Reference Firmware | **0 `malloc`/`free`**, **32,256 frames** @ 8 kHz | `examples/c_embedded`: flash `.h` asset + UART CRC-16 framing (`TactFrameDecoder`) |
| Automated Verification | **48 tests passing**, **0 Clippy warnings** | `-D warnings`, strict C99 (`-Wall -Wextra -pedantic`), `#![no_std]` verified |
| Documentation | **10 languages** | Root English `README.md` + 9 verified translations in `docs/i18n/` |

---

## What's New in v0.5.0

### 1. C99 Wire Framing ABI (`opentact-ffi` + `include/opentact.h`)
Exposed the `opentact-core::frame` UART/SPI/BLE wire protocol to C99 firmware without dynamic memory allocation:
- Stack-allocated opaque type `TactFrameDecoder` (`uint64_t _opaque[136]`) with compile-time layout assertions.
- Functions: `opentact_frame_encode`, `opentact_frame_decoder_init`, `opentact_frame_decoder_reset`, and byte-by-byte `opentact_frame_decoder_push_byte`.
- Protocol constants: `TACT_FRAME_MAX_PAYLOAD` (`1024`), `TACT_FRAME_OVERHEAD` (`7`), `TACT_FRAME_MAX_WIRE_SIZE` (`1031`), and `TACT_MSG_*` message flags.

### 2. Bare-Metal C99 Reference Firmware (`examples/c_embedded`)
Added a complete microcontroller reference pipeline (`main.c`, `desk_interaction_asset.h`, portable Linux/macOS `Makefile`):
- Loads a flash-resident `.h` asset generated via `opentact export --target c-header`.
- Decodes UART byte streams with CRC-16/CCITT-FALSE verification (`TactFrameDecoder`), rejecting bit flips with `TACT_ERR_CRC_MISMATCH`.
- Drives `TactTimelinePlayer` + `TactSynth` to render real-time `f32` PCM frames without heap allocation.

### 3. Interactive WASM Playground & Multilingual Documentation
- Added `scripts/build_pages.sh` and `.github/workflows/pages.yml` to build `opentact-wasm` (`wasm32-unknown-unknown --release`), export all 6 calibrated material previews with embedded Base64 `.wasm`, verify `\0asm` magic bytes, and deploy to GitHub Pages.
- Extended `opentact export` to compile `.tact.json` inputs directly in memory alongside `.tact` binaries.
- Added 9 translated READMEs under `docs/i18n/` (`zh-CN`, `es`, `pt-BR`, `ja`, `de`, `fr`, `ko`, `ru`, `hi`) validated automatically for language selector bars and relative link integrity.

### 4. Open-Source Governance & Licensing
- Dual-licensed software code (`crates/`, `include/`, `examples/`) under **MIT OR Apache-2.0** ([`LICENSE-MIT`](../LICENSE-MIT), [`LICENSE-APACHE`](../LICENSE-APACHE)).
- Licensed protocol specification (`docs/SPEC.md`) under **CC-BY-4.0** ([`docs/LICENSE-SPEC.md`](LICENSE-SPEC.md)).
- Added `.github/CODEOWNERS`, `CONTRIBUTING.md`, `SECURITY.md`, issue/PR templates, and multi-sector CI (`.github/workflows/ci.yml`).

---

## Quickstart

```bash
# Run full workspace test suite and lint checks
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings

# Compile a calibrated material into a 20-byte BLE packet
cargo run -p opentact-cli -- compile presets/coarse_sandpaper.tact.json -o coarse_sandpaper.tact
cargo run -p opentact-cli -- inspect coarse_sandpaper.tact

# Build and run the bare-metal C99 reference firmware
make -C examples/c_embedded run

# Build the local GitHub Pages WASM playground into dist/pages/
./scripts/build_pages.sh dist/pages
```
