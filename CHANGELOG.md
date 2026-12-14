# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.8.0] - 2026-12-14

### Added
- **Pre-v1.0 Hardening (`vectors/conformance_v0.8.json` & Deterministic Fuzzing):** Added official cross-language conformance test vectors covering `16 B` / `20 B` materials, `114 B` Timeline (`desk_interaction.tact`), `8 B` BLE GATT packets + RFC 1982 wrap-around, CRC-16 wire frames, negative error cases, and forward-compatible unknown TLV chunk skipping, alongside 25,000-iteration `opentact-core` and 5,000-iteration `opentact-ffi` deterministic zero-panic fuzz tests.
- **Unity / C# P/Invoke Integration (`integrations/unity/`):** Added pure-C# blittable wrapper (`OpenTact.cs`, `byte`-only structs, 1:1 21-symbol parity with `include/opentact.h` and `opentact-ffi`), thread-safe `MonoBehaviour` reference (`OpenTactSurface.cs`), and automated anti-drift validation in `phase8.rs`.
- **Playground Timeline & Hardware Bridges (`scripts/build_pages.sh`):** Added interactive `Timeline / Video-Sync Player` tab (`desk_interaction.tact` with VLQ event tracking and clean seek/scrubbing), **Web Bluetooth** ESP32 bridge (in-flight Promise lock + ~50 Hz throttle), and **Gamepad API** dual-rumble bridge.
- **C/C++ SDK Release Packaging & Clean CI (`.github/workflows/release.yml`, `pages.yml`):** Added `build-c-sdk` matrix job producing `opentact-c-sdk-<tag>-<target>` archives (`include/opentact.h`, platform `cdylib`/`staticlib`, `pkg-config` `.pc`, `OpenTact.cs`), and restricted `pages.yml` triggers to `main` + `workflow_dispatch`.

## [0.7.0] - 2026-12-14

### Added
- **Official BLE GATT Profile (`opentact-core::ble`, `opentact-ffi`, `include/opentact.h`, `docs/SPEC.md` Section 17):** Standardized 128-bit UUIDs (`54414354-0001..0004-4000-8000-4f50454e5441`), 8-byte `BleTouchPacket` (including `SELECT_LOAD_SLOT` bit `0x04`, RFC 1982 circular `seq` arithmetic, and write-0/ignore-on-decode reserved bytes), and 8-byte `BleDeviceCaps` (`LRA`, `VCM`, `ERM`, `Piezo`, `Ultrasonic`, `Thermal`).
- **ESP32 BLE GATT + I2S LRA Reference Firmware (`examples/esp32_ble_lra/`):** Added zero-`malloc` Arduino/ESP32 firmware (`opentact_ble_lra.ino`) and portable strict-C99 host simulator (`host_sim.c`, `Makefile`).
- **Interactive 3D / Multi-Material glTF + WASM Playground (`scripts/build_pages.sh`):** Added `assets/desk_scene.gltf` with 4 `EXT_opentact_material` surfaces (`oak_wood`, `mechanical_switch`, `polished_aluminum`, `soft_rubber`) rendered on a perspective HTML5 canvas backed directly by the `~23 KB` embedded `opentact_wasm.wasm` runtime, working seamlessly under both `file://` and GitHub Pages.
- **Automated Multiplatform Release & Packaging Readiness (`.github/workflows/release.yml`, `docs/PUBLISHING.md`):** Added tag-triggered release builds for CLI binaries + SHA-256 (`linux`, `macos-arm64`, `windows`), installable Blender 4.x add-on `.zip`, and `abi3-py39` Python wheels (`PyO3/maturin-action`), plus `cargo package --list` CI checks and explicit internal dependency versions (`0.7.0`).

## [0.6.0] - 2026-12-14

### Added
- **WAV Material Capture & Inference (`crates/opentact-capture`, `opentact capture`):** Pure-Rust tactile parameter inference from real `.wav` / PCM contact recordings featuring 4th-order Butterworth anti-aliasing before `4 kHz` decimation, gain-invariant peak normalization, transient vs. slide segmentation, a 79-bin (`10–400 Hz`) Goertzel bank, and closed-loop coordinate-descent refinement against `opentact-synth`.
- **Native Python Bindings for ML (`bindings/python`):** Excluded from default Cargo workspace (`exclude = ["bindings/python"]`), built via PyO3 + Maturin (`abi3-py39`), exposing `compile_json`, `encode_material`, `decode_bytes`, `capture_wav`, and `TactileSynth` (`render` / buffer-protocol `render_array`) alongside `.pyi` stubs and `batch_dataset_capture.py`.
- **Official Blender 4.x Add-on (`integrations/blender/opentact_blender.py`):** Single-file Material Properties UI + `glTF2ExportUserExtension` wrapping `EXT_opentact_material` in `gltf2_io_extensions.Extension`, with byte-for-byte parity against the Rust encoder across all 6 calibrated presets.
- **CI Integration & Spec v0.6:** Added `python-and-blender` job in `.github/workflows/ci.yml` and Section 16 in `docs/SPEC.md`.

## [0.5.0] - 2026-12-14

### Added
- **C99 Wire Framing ABI (`opentact-ffi` / `include/opentact.h`):** Added stack-allocated `TactFrameDecoder`, `opentact_frame_encode`, `opentact_frame_decoder_init`, `opentact_frame_decoder_reset`, and `opentact_frame_decoder_push_byte`, along with `TACT_FRAME_*` and `TACT_MSG_*` C99 constants.
- **Bare-Metal C99 Reference Firmware (`examples/c_embedded`):** Added zero-`malloc` C99 reference pipeline demonstrating flash-resident asset loading (`desk_interaction_asset.h`), UART CRC-16 frame reception, `TactTimelinePlayer` + `TactSynth` real-time rendering (`32,256` frames at `8 kHz`), and portable Linux/macOS `Makefile`.
- **Open-Source Governance & Licensing:** Added dual `MIT OR Apache-2.0` licensing (`LICENSE-MIT`, `LICENSE-APACHE`), `CC-BY-4.0` protocol specification license (`docs/LICENSE-SPEC.md`), `.github/CODEOWNERS`, `CONTRIBUTING.md`, `SECURITY.md`, issue/PR templates, and multi-sector GitHub Actions CI (`.github/workflows/ci.yml`).
- **Interactive WASM Playground & Multilingual Docs:** Added `scripts/build_pages.sh` and `.github/workflows/pages.yml` for automated GitHub Pages deployment, plus full documentation translations across 10 languages in `docs/i18n/`.
- **CLI Direct JSON Export:** Extended `opentact export` to accept `.tact.json` inputs directly in addition to compiled `.tact` binaries.
- **Protocol Specification (RFC v0.5):** Added Section 15 covering the C99 Embedded Integration & Reference Pipeline in `docs/SPEC.md`.

### Changed
- Updated crate manifests (`Cargo.toml` across all 5 crates) with complete crates.io metadata (`readme`, `keywords`, `categories`).

## [0.4.0]

### Added
- **Zero-Alloc Wire Framing (`opentact-core::frame`):** Implemented `encode_frame` and byte-by-byte `FrameDecoder` state machine (`0xAA 0x55` sync, flags, 16-bit big-endian length up to `1024 B`, payload, CRC-16/CCITT-FALSE) with `TactError::CrcMismatch` and `TactError::FramePayloadTooLarge`.
- **Bare-Metal Asset Exporter (`--target c-header`):** Added C99 flash-resident header generation (`crates/opentact-cli/src/export_cheader.rs`).
- **Timeline Apple AHAP Support:** Extended `--target ahap` to export complete multi-material Timeline scenes (`HapticContinuous` parameter curves + `HapticTransient` impacts).
- **Zero-Dependency WebAssembly Runtime (`crates/opentact-wasm`):** Added `#![no_std]` (`wasm32`) static atomic synthesis engine (`~23 KB` release `.wasm`) embedded automatically as Base64 into `--target preview` HTML5 files.
- **Protocol Specification (RFC v0.4):** Documented Embedded Wire Framing & CRC-16 (Section 13) and C-Header & WebAssembly Runtime (Section 14) in `docs/SPEC.md`.

## [0.3.0]

### Added
- **Synchronized Video Timelines (`opentact-core::timeline`):** Added modular chained Palette (`0x03`) and VLQ-encoded Timeline Events (`0x04`) TLV chunks with `CAP_TIMELINE`, zero-alloc `PaletteIter`/`TimelineIter`, and `TimelinePlayer` in `opentact-synth`.
- **C99 Timeline & Real-Time Synth ABI:** Added `TactSynth` (`opentact_synth_init`, `opentact_synth_set_touch`, `opentact_synth_trigger_impact`, `opentact_synth_render`) and zero-copy `TactTimelinePlayer` (`opentact_timeline_init`, `opentact_timeline_render`, `opentact_timeline_reset`, `opentact_timeline_is_finished`) in `opentact-ffi` and `include/opentact.h`.
- **3D glTF 2.0 Integration (`--target gltf`):** Defined and implemented `EXT_opentact_material` extension generation (inline 28-char Base64 or external `--uri`).
- **Audio Normalization & Demo Timeline:** Added `--gain` and `--normalize` (`-1.0 dBFS`) to `--target wav`, plus `presets/timelines/desk_interaction.tact.json` (`114 B` binary).
- **Protocol Specification (RFC v0.3):** Documented Timeline chunks, VLQ encoding, and `EXT_opentact_material` in `docs/SPEC.md`.

## [0.2.0]

### Added
- **Deterministic Physical DSP Engine (`crates/opentact-synth`):** Added `#![no_std]`, `#![forbid(unsafe_code)]`, zero-dependency tactile synthesizer (`10–400 Hz` biquad filter, `xorshift32` grain noise, transient ADSR envelope) reacting to contact velocity, normal force, and impacts.
- **Signal & Preview Exporters (`opentact-cli`):** Added `opentact export` supporting 16-bit mono PCM `.wav` (`--target wav`), Apple Core Haptics `.ahap` v1.0 (`--target ahap`), and self-contained interactive HTML5 canvas/Web Audio/Web Vibration preview (`--target preview`).
- **Protocol Specification (RFC v0.2):** Documented physical-to-DSP and AHAP synthesis mappings in `docs/SPEC.md`.

## [0.1.0]

### Added
- **Core Codec (`crates/opentact-core`):** Strict `#![no_std]`, `#![forbid(unsafe_code)]`, zero-alloc big-endian codec encoding tactile materials into `<= 20 bytes` (single BLE 4.0 ATT MTU packet) with forward-compatible TLV chunk skipping (`SURFACE_MECHANICS` `0x01`, `THERMAL` `0x02`).
- **Perceptual Quantization (`quantize.rs`):** Documented equations for `10–400 Hz` resonant frequency, `0.0–63.75 °C` (`0.25 °C` step) temperature, and normalized surface properties.
- **C99 FFI (`crates/opentact-ffi` / `include/opentact.h`):** Initial C ABI for material encode/decode.
- **CLI & Calibrated Presets (`crates/opentact-cli` / `presets/`):** Added `compile`, `decode`, and `inspect` commands alongside 6 calibrated presets (`coarse_sandpaper`, `polished_aluminum`, `oak_wood`, `soft_rubber`, `mechanical_switch`, `denim_fabric`).
- **Protocol Specification (RFC v0.1):** Initial byte-by-byte binary layout in `docs/SPEC.md`.

[0.8.0]: https://github.com/JoaoVitorSteffenDoNascimento/opentact/releases/tag/v0.8.0
[0.7.0]: https://github.com/JoaoVitorSteffenDoNascimento/opentact/releases/tag/v0.7.0
[0.6.0]: https://github.com/JoaoVitorSteffenDoNascimento/opentact/releases/tag/v0.6.0
[0.5.0]: https://github.com/JoaoVitorSteffenDoNascimento/opentact/releases/tag/v0.5.0
[0.4.0]: https://github.com/JoaoVitorSteffenDoNascimento/opentact/releases/tag/v0.4.0
[0.3.0]: https://github.com/JoaoVitorSteffenDoNascimento/opentact/releases/tag/v0.3.0
[0.2.0]: https://github.com/JoaoVitorSteffenDoNascimento/opentact/releases/tag/v0.2.0
[0.1.0]: https://github.com/JoaoVitorSteffenDoNascimento/opentact/releases/tag/v0.1.0
