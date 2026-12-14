# OpenTact (`.tact`)

**An ultra-lightweight, hardware-agnostic, physics-based binary micro-format for tactile materials — "MIDI / glTF for Touch."**

[![License: MIT OR Apache-2.0](https://img.shields.io/badge/License-MIT%20OR%20Apache--2.0-blue.svg)](LICENSE-MIT)
[![Spec: CC-BY-4.0](https://img.shields.io/badge/Spec-CC--BY--4.0-lightgrey.svg)](docs/LICENSE-SPEC.md)
[![Protocol Version](https://img.shields.io/badge/Protocol-v0.8-informational.svg)](docs/SPEC.md)
[![Core](https://img.shields.io/badge/opentact--core-%23!%5Bno__std%5D%20%7C%200%20deps-brightgreen.svg)](crates/opentact-core/Cargo.toml)
[![C99 ABI](https://img.shields.io/badge/FFI-C99%20Zero--Malloc-orange.svg)](include/opentact.h)
[![WASM](https://img.shields.io/badge/WASM-wasm32%20no__std%20%7C%2023%20KB-purple.svg)](crates/opentact-wasm/Cargo.toml)

**English** | [简体中文](docs/i18n/README.zh-CN.md) | [Español](docs/i18n/README.es.md) | [Português](docs/i18n/README.pt-BR.md) | [日本語](docs/i18n/README.ja.md) | [Deutsch](docs/i18n/README.de.md) | [Français](docs/i18n/README.fr.md) | [한국어](docs/i18n/README.ko.md) | [Русский](docs/i18n/README.ru.md) | [हिन्दी](docs/i18n/README.hi.md)

---

## Why OpenTact?

Conventional haptic pipelines bake sensations into heavy actuator-specific audio waveforms (`.wav` / PCM) or fixed keyframe timelines. Those assets:
- Fail to adapt dynamically to **user contact velocity, normal force, or surface curvature**;
- Break across different actuator hardware (LRA, VCM, ERM, piezoelectric, ultrasonic, or thermal Peltier elements);
- Are orders of magnitude too large for **single-packet BLE streaming** or real-time XR/prosthetic buses.

**OpenTact (`.tact`)** solves this by encoding **compact perceptual physics** instead of pre-rendered waveforms:
- `roughness`, `grain_density`, `friction`, `stiffness`, `damping`, `transient_impact`, `resonant_freq_hz`
- Optional `thermal` properties (`temperature_c`, `conductivity`)

Any 3D engine, video pipeline, browser, or embedded prosthetic controller decodes a **16–20 byte `.tact` payload** in nanoseconds and synthesizes real-time tactile feedback matched to its own actuator physics and interaction velocity.

---

## Architecture

OpenTact is structured as a modular Cargo workspace designed for maximum portability:

```text
opentact/
├── docs/SPEC.md              # Normative OpenTact v0.8 Binary Protocol RFC (CC-BY-4.0)
├── docs/PUBLISHING.md        # crates.io & PyPI manual publishing checklist
├── vectors/                  # Official cross-language conformance test vectors (v0.8)
├── include/opentact.h        # Standalone C99/C++ FFI header (codec, synth, timeline, framing, BLE)
├── examples/c_embedded/      # Bare-metal C99 reference firmware (zero malloc/free)
├── examples/esp32_ble_lra/   # ESP32 BLE GATT + I2S LRA firmware & C99 host simulator (v0.7)
├── presets/                  # Calibrated reference .tact.json materials & timelines
├── bindings/python/          # Native Python ML bindings (PyO3 + Maturin, excluded from cargo workspace)
├── integrations/blender/     # Official Blender 4.x Material UI & glTF 2.0 extension add-on
├── integrations/unity/       # Unity C# blittable P/Invoke bindings & 3D collision MonoBehaviour (v0.8)
└── crates/
    ├── opentact-core/        # #![no_std], 0 external deps, 0 heap alloc, #![forbid(unsafe_code)]
    ├── opentact-synth/       # #![no_std], 0 external deps, deterministic 10-400 Hz tactile DSP
    ├── opentact-capture/     # Pure-Rust WAV -> .tact physical parameter inference (v0.6)
    ├── opentact-wasm/        # #![no_std] on wasm32, 0 external deps, static atomic WASM engine
    ├── opentact-ffi/         # Thin C ABI (staticlib + cdylib) for C/C++, Unreal, Unity, FFmpeg
    └── opentact-cli/         # Native `opentact` CLI (compile, decode, inspect, export, capture)
```

### Target Platforms
- **Microcontrollers & Prosthetics (ESP32, STM32, nRF52):** `opentact-core` and `opentact-synth` compile with `#![no_std]`, zero dependencies, and zero heap allocation directly over `&[u8]` / `&mut [u8]` slices, with UART/BLE CRC-16 wire framing (`FrameDecoder`) and `--target c-header` firmware asset generation.
- **Real-Time Engines & Media Pipelines (C/C++, Unreal Engine, Unity, FFmpeg):** Link `opentact_ffi` (`staticlib` / `cdylib`) with [`include/opentact.h`](include/opentact.h).
- **Web Browsers (`wasm32-unknown-unknown`):** `crates/opentact-wasm` provides a zero-dependency **23 KB** `cdylib` runtime embedded directly into `--target preview` HTML files (with automatic Web Audio fallback).

---

## Wire Format Overview (Big-Endian, `<= 20 bytes`)

Every `.tact` payload fits inside a **single Bluetooth Low Energy 4.0 ATT payload (20 bytes)** with zero packet fragmentation:

1. **Fixed Header (`7 bytes`):**
   - `0x00..0x04`: ASCII magic `"TACT"`
   - `0x04`: Version byte (`major: u4 | minor: u4`, `0x01` for `v0.1`)
   - `0x05..0x07`: Big-endian `u16` capability bitmask (`CAP_MECHANICAL`, `CAP_TRANSIENT`, `CAP_THERMAL`)
2. **Modular TLV Chunks (`[type: u8][length: u8][value: length bytes]`):**
   - `0x01` `SURFACE_MECHANICS` (`9 bytes` total, mandatory): 7 perceptually quantized `u8` parameters
   - `0x02` `THERMAL` (`4 bytes` total, optional): temperature (`0.0..=63.75 °C` in `0.25 °C` steps) and thermal conductivity
   - `0x03..0xFF`: Reserved for future extensions — v0.1 decoders safely skip unknown TLV chunks using checked arithmetic.

See [`docs/SPEC.md`](docs/SPEC.md) for the complete byte-by-byte RFC and quantization equations.

---

## CLI Quickstart

Build and test the workspace:

```bash
cargo test --workspace
```

Compile a human-readable `.tact.json` material into a `.tact` binary:

```bash
cargo run -p opentact-cli -- compile presets/polished_aluminum.tact.json -o polished_aluminum.tact
```

Inspect the binary section-by-section (annotated hex dump + physical values):

```bash
cargo run -p opentact-cli -- inspect polished_aluminum.tact
```

Decode a `.tact` binary (single material or Timeline) back to JSON:

```bash
cargo run -p opentact-cli -- decode polished_aluminum.tact
```

### Video Timeline, 3D glTF 2.0, and WAV Normalization (v0.3)

Compile and inspect a multi-material synchronized scene ([`desk_interaction.tact.json`](presets/timelines/desk_interaction.tact.json)):

```bash
cargo run -p opentact-cli -- compile presets/timelines/desk_interaction.tact.json -o desk_interaction.tact
cargo run -p opentact-cli -- inspect desk_interaction.tact
```

Render a full Timeline (or single material) to 16-bit mono WAV normalized to **-1.0 dBFS** (`~0.8913` peak) for physical testing:

```bash
cargo run -p opentact-cli -- export desk_interaction.tact --target wav --normalize -o desk_interaction.wav
```

Export a `.tact` material as a glTF 2.0 `EXT_opentact_material` fragment (inline 28-char Base64 or external `--uri`):

```bash
cargo run -p opentact-cli -- export polished_aluminum.tact --target gltf -o polished_aluminum.gltf.json
```

### Exporting Real Tactile Signals (`wav`, `ahap`, `preview`)

Synthesize a 16-bit mono tactile `.wav` waveform (initial impact + velocity slide ramp):

```bash
cargo run -p opentact-cli -- export polished_aluminum.tact --target wav -o polished_aluminum.wav --duration 2.0 --velocity 0.15
```

Convert a `.tact` material into an Apple Core Haptics **AHAP v1.0** pattern for iOS/macOS:

```bash
cargo run -p opentact-cli -- export coarse_sandpaper.tact --target ahap -o coarse_sandpaper.ahap
```

Generate a self-contained HTML5 interactive preview (open directly via `file://` in any browser; embeds `opentact-wasm` if built for `wasm32-unknown-unknown`):

```bash
cargo run -p opentact-cli -- export coarse_sandpaper.tact --target preview -o coarse_sandpaper.html
```

### Bare-Metal Firmware C99 Header, Timeline AHAP, and Embedded Framing (v0.4)

Embed any `.tact` material or Timeline directly into firmware flash with zero filesystem:

```bash
cargo run -p opentact-cli -- export desk_interaction.tact --target c-header -o desk_interaction.h
```

Export a full multi-material Timeline scene directly to Apple Core Haptics **AHAP v1.0**:

```bash
cargo run -p opentact-cli -- export desk_interaction.tact --target ahap -o desk_interaction.ahap
```

Build the optional zero-dependency **23 KB** WebAssembly engine (when `wasm32-unknown-unknown` is installed) for `--target preview`:

```bash
cargo build -p opentact-wasm --target wasm32-unknown-unknown --release
```

### Material Capture from Recordings, Python/ML & Blender 4.x (v0.6)

Infer a compact `<= 20 B` `.tact` binary directly from a piezo/accelerometer `.wav` contact recording:

```bash
cargo run -p opentact-cli -- capture recording.wav -o captured.tact --json captured.tact.json --velocity 0.15
```

Use native Python bindings ([`bindings/python/`](bindings/python)) for dataset extraction and real-time `TactileSynth` generation in ML pipelines, or install [`integrations/blender/opentact_blender.py`](integrations/blender/opentact_blender.py) in Blender 4.0+ to author tactile materials and export glTF 2.0 assets with `EXT_opentact_material` embedded automatically.

---

## Testing `.wav` Tactile Output on Real Hardware

Because OpenTact synthesizes tactile energy strictly within the human mechanoreceptor band (**10 Hz – 400 Hz**), exported `.wav` files can be physically felt without specialized lab rigs:

1. **Speaker Cone / Over-Ear Headphone Driver:** Play the exported `.wav` at moderate volume (start around 30–40%) while gently resting a fingertip against the outer dust cap/surround of a desktop woofer or the earcup/driver housing of over-ear headphones. You will feel the crisp transient tap followed by velocity-modulated surface grain.
2. **PlayStation DualSense (USB Audio Haptics):** Connect a DualSense controller via USB-C and select its **DualSense Wireless Controller Speaker** (channels 3–4 on Linux/macOS/Windows multi-channel audio or standard mono/stereo routing on voice-coil channel pairs) as the playback output for `coarse_sandpaper.wav` vs `polished_aluminum.wav` to feel the internal VCM actuators directly in your hands.
3. **Browser Preview (`--target preview`):** Open the generated `.html` file directly in desktop or mobile Chrome/Safari/Firefox and drag across the virtual surface to feel real-time velocity-coupled Web Audio vibration (with automatic `navigator.vibrate` fallback on Android).

---

## C / C++ FFI Example

Build the shared and static libraries:

```bash
cargo build --release -p opentact-ffi
```

Include [`include/opentact.h`](include/opentact.h) in your C/C++ firmware or engine plugin:

```c
#include "include/opentact.h"
#include <stdio.h>

int main(void) {
    TactMaterial mat = {
        .roughness = 0.04f,
        .grain_density = 0.08f,
        .friction = 0.18f,
        .stiffness = 0.98f,
        .damping = 0.12f,
        .transient_impact = 0.72f,
        .resonant_freq_hz = 340.0f,
        .has_thermal = 1,
        .temperature_c = 19.5f,
        .thermal_conductivity = 0.95f
    };

    uint8_t packet[OPENTACT_MAX_MATERIAL_BYTES];
    size_t len = 0;

    if (opentact_encode(&mat, packet, sizeof(packet), &len) == TACT_OK) {
        printf("Encoded %zu bytes (BLE single-packet ready)\n", len);
    }

    TactMaterial decoded;
    if (opentact_decode(packet, len, &decoded) == TACT_OK) {
        printf("Decoded resonant_freq_hz=%.2f Hz\n", decoded.resonant_freq_hz);
    }

    /* Zero-malloc real-time synthesis (stack-allocated, safe for embedded/audio threads) */
    TactSynth synth;
    if (opentact_synth_init(&synth, &decoded, 44100, 0) == TACT_OK) {
        TactTouchState touch = { .slide_velocity_m_s = 0.18f, .normal_force_n = 1.5f, .trigger_impact = 1 };
        float pcm[256];
        opentact_synth_set_touch(&synth, &touch);
        opentact_synth_render(&synth, pcm, 256);
    }
    return 0;
}
```

---

## Cross-Format Payload Size Comparison

| Asset | Format | Measured Size | vs `.tact` Binary |
| :--- | :--- | :---: | :---: |
| Single Material (`coarse_sandpaper`) | **OpenTact `.tact`** (20 B binary) | **20 B** | **1.0x** (BLE 4.0 single packet) |
| Single Material (`coarse_sandpaper`) | OpenTact `.tact.json` | 417 B | 20.9x larger |
| Single Material (`polished_aluminum`) | glTF `EXT_opentact_material` JSON (28-char Base64) | 356 B | Inline 3D fragment |
| Single Material (`coarse_sandpaper`, 2.0 s) | Apple Core Haptics `.ahap` | 2,195 B | 109.8x larger |
| Single Material (`coarse_sandpaper`, 2.0 s) | PCM 16-bit 44.1 kHz `.wav` | 176,444 B | **8,822x larger** |
| **4.0 s Multi-Material Scene (`desk_interaction`)** | **OpenTact Timeline `.tact`** (4 materials, 14 events) | **114 B** | **1.0x** |
| 4.0 s Multi-Material Scene (`desk_interaction`) | OpenTact Timeline `.tact.json` | 2,703 B | 23.7x larger |
| 4.0 s Multi-Material Scene (`desk_interaction`, 4.3 s) | PCM 16-bit 44.1 kHz `.wav` | 379,304 B | **3,327x larger** |
| Browser DSP Engine (`opentact-wasm`, release) | `wasm32-unknown-unknown` `.wasm` binary | **23 KB** | Zero external deps, `#![no_std]` |

---

## Preset Size Comparison (JSON vs `.tact`)

Measured directly across the 6 calibrated presets in [`presets/`](presets):

| Preset | Profile | `.tact.json` Size | `.tact` Binary Size | Compression Ratio | Size Reduction | Fits 1 BLE Packet (`<= 20 B`) |
| :--- | :--- | :---: | :---: | :---: | :---: | :---: |
| [`coarse_sandpaper`](presets/coarse_sandpaper.tact.json) | Full (Mechanical + Thermal) | 417 B | **20 B** | 20.85x | 95.2% | Yes |
| [`polished_aluminum`](presets/polished_aluminum.tact.json) | Full (Mechanical + Thermal) | 423 B | **20 B** | 21.15x | 95.3% | Yes |
| [`oak_wood`](presets/oak_wood.tact.json) | Full (Mechanical + Thermal) | 426 B | **20 B** | 21.30x | 95.3% | Yes |
| [`soft_rubber`](presets/soft_rubber.tact.json) | Full (Mechanical + Thermal) | 421 B | **20 B** | 21.05x | 95.2% | Yes |
| [`mechanical_switch`](presets/mechanical_switch.tact.json) | Mechanical-only (No Thermal) | 361 B | **16 B** | 22.56x | 95.6% | Yes (`4 B` spare) |
| [`denim_fabric`](presets/denim_fabric.tact.json) | Full (Mechanical + Thermal) | 426 B | **20 B** | 21.30x | 95.3% | Yes |

---

## Bare-Metal C99 Reference Firmware (`examples/c_embedded`)

Build and run the zero-`malloc` C99 reference firmware demonstrating UART CRC-16 framing (`TactFrameDecoder`), flash-resident `.h` asset loading (`--target c-header`), and real-time Timeline + live touch synthesis:

```bash
make -C examples/c_embedded run
```

### Official BLE GATT Service & ESP32 LRA Reference (`examples/esp32_ble_lra`)

OpenTact standardizes a dedicated BLE GATT service (`54414354-0001-4000-8000-4f50454e5441`, see [`docs/SPEC.md`](docs/SPEC.md) Section 17) combining single-packet `16–20 B` material loads with `8 B` `BleTouchPacket` real-time streaming and `8 B` `BleDeviceCaps` hardware discovery. Run the zero-`malloc` C99 host simulator without physical hardware:

```bash
make -C examples/esp32_ble_lra test
```

### Conformance Suite, Unity C# & Browser Live Bridges (v0.8)

- **Cross-Language Conformance Vectors ([`vectors/conformance_v0.8.json`](vectors/conformance_v0.8.json)):** Canonical hex payloads for materials, Timelines, BLE GATT packets, CRC-16 UART frames, negative error cases, and forward-compatible chunk skipping, paired with `25,000+` zero-panic deterministic fuzz iterations in `opentact-core` and `5,000` in `opentact-ffi`.
- **Unity / C# ([`integrations/unity/`](integrations/unity)):** Blittable P/Invoke wrapper ([`OpenTact.cs`](integrations/unity/OpenTact.cs)) and thread-safe 3D collision audio synthesizer ([`OpenTactSurface.cs`](integrations/unity/OpenTactSurface.cs)).
- **Live Playground Bridges ([`scripts/build_pages.sh`](scripts/build_pages.sh)):** Interactive Timeline (`114 B`) scrubbing player, Chrome **Web Bluetooth** ESP32 streaming (`54414354-0001..0004-4000-8000-4f50454e5441`), and **Gamepad API** dual-rumble synthesis.

See [`docs/PUBLISHING.md`](docs/PUBLISHING.md) for `crates.io` and `PyPI` release instructions.

---

## Modular Governance & Contributing

OpenTact uses a Linux-style subsystem maintainership model ([`.github/CODEOWNERS`](.github/CODEOWNERS)):

| Sector | Path | Owner / Rules |
| :--- | :--- | :--- |
| Protocol RFC | [`docs/SPEC.md`](docs/SPEC.md) | `@opentact/spec-editors` (`CC-BY-4.0`) |
| Core Codec & Framing | [`crates/opentact-core/`](crates/opentact-core) | `@opentact/core-maintainers` (`#![no_std]`, `#![forbid(unsafe_code)]`, 0 deps) |
| Physical DSP Engine | [`crates/opentact-synth/`](crates/opentact-synth) | `@opentact/dsp-maintainers` (`#![no_std]`, `#![forbid(unsafe_code)]`, 0 external deps) |
| Capture & Inference | [`crates/opentact-capture/`](crates/opentact-capture) | `@opentact/dsp-maintainers` (pure Rust, 0 external deps) |
| C99 ABI & Headers | [`crates/opentact-ffi/`](crates/opentact-ffi), [`include/opentact.h`](include/opentact.h) | `@opentact/ffi-maintainers` |
| WebAssembly Runtime | [`crates/opentact-wasm/`](crates/opentact-wasm) | `@opentact/wasm-maintainers` |
| Python, Blender & Unity | [`bindings/python/`](bindings/python), [`integrations/blender/`](integrations/blender), [`integrations/unity/`](integrations/unity) | `@opentact/cli-maintainers` |
| CLI & Exporters | [`crates/opentact-cli/`](crates/opentact-cli) | `@opentact/cli-maintainers` |
| Presets & Examples | [`presets/`](presets), [`examples/`](examples) | `@opentact/presets-maintainers` |

See [`CONTRIBUTING.md`](CONTRIBUTING.md) and [`SECURITY.md`](SECURITY.md) before submitting PRs or security reports.

---

## License

- **Code** (`crates/`, `include/`, `examples/`): Dual-licensed under **MIT OR Apache-2.0** ([`LICENSE-MIT`](LICENSE-MIT), [`LICENSE-APACHE`](LICENSE-APACHE)).
- **Protocol Specification** (`docs/SPEC.md`): Licensed under **CC-BY-4.0** ([`docs/LICENSE-SPEC.md`](docs/LICENSE-SPEC.md)).
