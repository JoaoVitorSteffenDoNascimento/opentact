# OpenTact (`.tact`)

**Ein ultraleichtes, hardwareunabhängiges, physikbasiertes binäres Mikroformat für taktile Materialien – „MIDI / glTF für den Tastsinn“.**

[![License: MIT OR Apache-2.0](https://img.shields.io/badge/License-MIT%20OR%20Apache--2.0-blue.svg)](../../LICENSE-MIT)
[![Spec: CC-BY-4.0](https://img.shields.io/badge/Spec-CC--BY--4.0-lightgrey.svg)](../LICENSE-SPEC.md)
[![Protocol Version](https://img.shields.io/badge/Protocol-v0.5-informational.svg)](../SPEC.md)
[![Core](https://img.shields.io/badge/opentact--core-%23!%5Bno__std%5D%20%7C%200%20deps-brightgreen.svg)](../../crates/opentact-core/Cargo.toml)
[![C99 ABI](https://img.shields.io/badge/FFI-C99%20Zero--Malloc-orange.svg)](../../include/opentact.h)
[![WASM](https://img.shields.io/badge/WASM-wasm32%20no__std%20%7C%2023%20KB-purple.svg)](../../crates/opentact-wasm/Cargo.toml)

[English](../../README.md) | [简体中文](README.zh-CN.md) | [Español](README.es.md) | [Português](README.pt-BR.md) | [日本語](README.ja.md) | **Deutsch** | [Français](README.fr.md) | [한국어](README.ko.md) | [Русский](README.ru.md) | [हिन्दी](README.hi.md)

---

## Warum OpenTact?

Herkömmliche Haptik-Pipelines backen Empfindungen in große, aktorspezifische Audiowellenformen (`.wav` / PCM) oder starre Keyframe-Timelines ein. Diese Assets:
- passen sich nicht dynamisch an **Kontaktgeschwindigkeit, Normalkraft oder Oberflächenkrümmung** an;
- versagen beim Wechsel zwischen unterschiedlicher Aktor-Hardware (LRA, VCM, ERM, Piezo, Ultraschall oder thermische Peltier-Elemente);
- sind um Größenordnungen zu groß für **Single-Packet-BLE-Streaming** oder Echtzeit-XR-/Prothetik-Busse.

**OpenTact (`.tact`)** löst dies, indem **kompakte perzeptuelle Physik** statt vorberechneter Wellenformen kodiert wird:
- `roughness`, `grain_density`, `friction`, `stiffness`, `damping`, `transient_impact`, `resonant_freq_hz`
- Optionale `thermal`-Eigenschaften (`temperature_c`, `conductivity`)

Jede 3D-Engine, Video-Pipeline, jeder Browser und jede eingebettete Prothesensteuerung dekodiert eine **16–20 Byte `.tact`-Nutzlast** in Nanosekunden und synthetisiert taktiles Feedback in Echtzeit passend zur eigenen Aktorik und Interaktionsgeschwindigkeit.

---

## Architektur

OpenTact ist als modularer Cargo-Workspace für maximale Portabilität aufgebaut:

```text
opentact/
├── docs/SPEC.md              # Normative OpenTact v0.5 Binärprotokoll-RFC (CC-BY-4.0)
├── include/opentact.h        # Eigenständiger C99/C++-FFI-Header (Codec, Synth, Timeline, Framing)
├── examples/c_embedded/      # Bare-Metal-C99-Referenzfirmware (null malloc/free)
├── presets/                  # Kalibrierte Referenzmaterialien & Timelines (.tact.json)
└── crates/
    ├── opentact-core/        # #![no_std], 0 externe Abh., 0 Heap-Allokation, #![forbid(unsafe_code)]
    ├── opentact-synth/       # #![no_std], 0 externe Abh., deterministische 10–400-Hz-Taktil-DSP
    ├── opentact-wasm/        # #![no_std] auf wasm32, 0 externe Abh., statische atomare WASM-Engine
    ├── opentact-ffi/         # Dünne C-ABI (staticlib + cdylib) für C/C++, Unreal, Unity, FFmpeg
    └── opentact-cli/         # Native `opentact`-CLI (compile, decode, inspect, export)
```

### Zielplattformen
- **Mikrocontroller & Prothetik (ESP32, STM32, nRF52):** `opentact-core` und `opentact-synth` kompilieren mit `#![no_std]`, null Abhängigkeiten und null Heap-Allokation direkt auf `&[u8]` / `&mut [u8]`-Slices, inklusive UART/BLE-CRC-16-Framing (`FrameDecoder`) und `--target c-header`-Firmware-Generierung.
- **Echtzeit-Engines & Media-Pipelines (C/C++, Unreal Engine, Unity, FFmpeg):** Linken Sie `opentact_ffi` (`staticlib` / `cdylib`) mit [`include/opentact.h`](../../include/opentact.h).
- **Webbrowser (`wasm32-unknown-unknown`):** `crates/opentact-wasm` liefert eine abhängigkeitsfreie **23 KB**-`cdylib`-Laufzeitumgebung, die direkt in `--target preview`-HTML-Dateien eingebettet wird (mit automatischem Web-Audio-Fallback).

---

## Wire-Format-Überblick (Big-Endian, `<= 20 bytes`)

Jede Einzelmaterial-`.tact`-Nutzlast passt ohne Fragmentierung in ein **einzelnes Bluetooth-Low-Energy-4.0-ATT-Paket (20 Byte)**:

1. **Fester Header (`7 bytes`):**
   - `0x00..0x04`: ASCII-Magic `"TACT"`
   - `0x04`: Versionsbyte (`major: u4 | minor: u4`, `0x01` für `v0.1`)
   - `0x05..0x07`: Big-Endian `u16` Capability-Bitmaske (`CAP_MECHANICAL`, `CAP_TRANSIENT`, `CAP_THERMAL`)
2. **Modulare TLV-Chunks (`[type: u8][length: u8][value: length bytes]`):**
   - `0x01` `SURFACE_MECHANICS` (`9 bytes` gesamt, verpflichtend): 7 perzeptuell quantisierte `u8`-Parameter
   - `0x02` `THERMAL` (`4 bytes` gesamt, optional): Temperatur (`0.0..=63.75 °C` in `0.25 °C`-Schritten) und Wärmeleitfähigkeit
   - `0x03..0xFF`: Reserviert für zukünftige Erweiterungen — v0.1-Decoder überspringen unbekannte TLV-Chunks sicher mit geprüfter Arithmetik.

Die vollständige Byte-für-Byte-RFC sowie Quantisierungsgleichungen finden Sie in [`docs/SPEC.md`](../SPEC.md).

---

## CLI-Schnellstart

Workspace bauen und testen:

```bash
cargo test --workspace
```

Ein menschenlesbares `.tact.json`-Material in eine `.tact`-Binärdatei kompilieren:

```bash
cargo run -p opentact-cli -- compile presets/polished_aluminum.tact.json -o polished_aluminum.tact
```

Binärdatei abschnittsweise inspizieren (kommentierter Hex-Dump + physikalische Werte):

```bash
cargo run -p opentact-cli -- inspect polished_aluminum.tact
```

Eine `.tact`-Binärdatei (Einzelmaterial oder Timeline) zurück nach JSON dekodieren:

```bash
cargo run -p opentact-cli -- decode polished_aluminum.tact
```

### Video-Timeline, 3D glTF 2.0 und WAV-Normalisierung (v0.3)

Eine synchronisierte Multimaterial-Szene kompilieren und inspizieren ([`desk_interaction.tact.json`](../../presets/timelines/desk_interaction.tact.json)):

```bash
cargo run -p opentact-cli -- compile presets/timelines/desk_interaction.tact.json -o desk_interaction.tact
cargo run -p opentact-cli -- inspect desk_interaction.tact
```

Eine vollständige Timeline (oder ein Einzelmaterial) als 16-Bit-Mono-WAV normalisiert auf **-1.0 dBFS** (Spitze `~0.8913`) für physische Tests rendern:

```bash
cargo run -p opentact-cli -- export desk_interaction.tact --target wav --normalize -o desk_interaction.wav
```

Ein `.tact`-Material als glTF-2.0-`EXT_opentact_material`-Fragment exportieren (Inline-28-Zeichen-Base64 oder externes `--uri`):

```bash
cargo run -p opentact-cli -- export polished_aluminum.tact --target gltf -o polished_aluminum.gltf.json
```

### Export realer Taktilsignale (`wav`, `ahap`, `preview`)

Eine taktile 16-Bit-Mono-`.wav`-Wellenform synthetisieren (Initialimpuls + Gleitgeschwindigkeitsrampe):

```bash
cargo run -p opentact-cli -- export polished_aluminum.tact --target wav -o polished_aluminum.wav --duration 2.0 --velocity 0.15
```

Ein `.tact`-Material in ein Apple Core Haptics **AHAP v1.0**-Muster für iOS/macOS umwandeln:

```bash
cargo run -p opentact-cli -- export coarse_sandpaper.tact --target ahap -o coarse_sandpaper.ahap
```

Eine eigenständige interaktive HTML5-Vorschau erzeugen (direkt per `file://` im Browser öffnen; bettet `opentact-wasm` ein, falls für `wasm32-unknown-unknown` kompiliert):

```bash
cargo run -p opentact-cli -- export coarse_sandpaper.tact --target preview -o coarse_sandpaper.html
```

### Bare-Metal-C99-Header, Timeline-AHAP und Embedded-Framing (v0.4)

Beliebiges `.tact`-Material oder Timeline ohne Dateisystem direkt in den Firmware-Flash einbetten:

```bash
cargo run -p opentact-cli -- export desk_interaction.tact --target c-header -o desk_interaction.h
```

Eine vollständige Multimaterial-Timeline-Szene direkt als Apple Core Haptics **AHAP v1.0** exportieren:

```bash
cargo run -p opentact-cli -- export desk_interaction.tact --target ahap -o desk_interaction.ahap
```

Die optionale, abhängigkeitsfreie **23 KB**-WebAssembly-Engine für `--target preview` bauen (wenn `wasm32-unknown-unknown` installiert ist):

```bash
cargo build -p opentact-wasm --target wasm32-unknown-unknown --release
```

---

## Taktile `.wav`-Ausgabe auf echter Hardware testen

Da OpenTact taktile Energie strikt innerhalb des menschlichen Mechanorezeptor-Bandes (**10 Hz – 400 Hz**) synthetisiert, lassen sich exportierte `.wav`-Dateien ohne Laborausrüstung direkt physisch erfühlen:

1. **Lautsprechermembran / Over-Ear-Kopfhörer:** Spielen Sie die exportierte `.wav`-Datei bei moderater Lautstärke ab (beginnen Sie bei etwa 30–40%) und legen Sie eine Fingerspitze sanft auf die Staubschutzkalotte/Sicke eines Tisch-Woofers oder auf das Treibergehäuse eines Kopfhörers. Sie spüren den präzisen Transient-Impuls gefolgt von der geschwindigkeitsmodulierten Oberflächenkörnung.
2. **PlayStation DualSense (USB-Audio-Haptik):** Verbinden Sie einen DualSense-Controller per USB-C und wählen Sie **DualSense Wireless Controller Speaker** (Kanäle 3–4 unter Linux/macOS/Windows-Mehrkanalaudio bzw. Standard-Mono/Stereo-Routing auf den Schwingspulenpaaren) als Ausgabegerät, um `coarse_sandpaper.wav` vs. `polished_aluminum.wav` direkt über die internen VCM-Aktoren zu fühlen.
3. **Browser-Vorschau (`--target preview`):** Öffnen Sie die erzeugte `.html`-Datei direkt in Chrome/Safari/Firefox auf Desktop oder Mobilgerät und ziehen Sie über die virtuelle Oberfläche, um geschwindigkeitsgekoppelte Web-Audio-Vibration in Echtzeit zu erleben (mit automatischem `navigator.vibrate`-Fallback auf Android).

---

## C / C++ FFI-Beispiel

Shared- und Static-Libraries bauen:

```bash
cargo build --release -p opentact-ffi
```

Binden Sie [`include/opentact.h`](../../include/opentact.h) in Ihre C/C++-Firmware oder Ihr Engine-Plugin ein:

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

## Größenvergleich über Formate hinweg

| Asset | Format | Gemessene Größe | vs. `.tact`-Binärdatei |
| :--- | :--- | :---: | :---: |
| Einzelmaterial (`coarse_sandpaper`) | **OpenTact `.tact`** (20 B Binär) | **20 B** | **1.0x** (1 BLE-4.0-Paket) |
| Einzelmaterial (`coarse_sandpaper`) | OpenTact `.tact.json` | 417 B | 20.9x größer |
| Einzelmaterial (`polished_aluminum`) | glTF `EXT_opentact_material` JSON (28-Zeichen-Base64) | 356 B | Inline-3D-Fragment |
| Einzelmaterial (`coarse_sandpaper`, 2.0 s) | Apple Core Haptics `.ahap` | 2,195 B | 109.8x größer |
| Einzelmaterial (`coarse_sandpaper`, 2.0 s) | PCM 16-bit 44.1 kHz `.wav` | 176,444 B | **8,822x größer** |
| **4.0-s-Multimaterial-Szene (`desk_interaction`)** | **OpenTact Timeline `.tact`** (4 Materialien, 14 Events) | **114 B** | **1.0x** |
| 4.0-s-Multimaterial-Szene (`desk_interaction`) | OpenTact Timeline `.tact.json` | 2,703 B | 23.7x größer |
| 4.0-s-Multimaterial-Szene (`desk_interaction`, 4.3 s) | PCM 16-bit 44.1 kHz `.wav` | 379,304 B | **3,327x größer** |
| Browser-DSP-Engine (`opentact-wasm`, Release) | `wasm32-unknown-unknown` `.wasm`-Binary | **23 KB** | 0 externe Abh., `#![no_std]` |

---

## Preset-Größenvergleich (JSON vs. `.tact`)

Direkt gemessen anhand der 6 kalibrierten Presets in [`presets/`](../../presets):

| Preset | Profil | `.tact.json`-Größe | `.tact`-Binärgröße | Kompressionsrate | Einsparung | Passt in 1 BLE-Paket (`<= 20 B`) |
| :--- | :--- | :---: | :---: | :---: | :---: | :---: |
| [`coarse_sandpaper`](../../presets/coarse_sandpaper.tact.json) | Vollständig (Mechanik + Thermik) | 417 B | **20 B** | 20.85x | 95.2% | Ja |
| [`polished_aluminum`](../../presets/polished_aluminum.tact.json) | Vollständig (Mechanik + Thermik) | 423 B | **20 B** | 21.15x | 95.3% | Ja |
| [`oak_wood`](../../presets/oak_wood.tact.json) | Vollständig (Mechanik + Thermik) | 426 B | **20 B** | 21.30x | 95.3% | Ja |
| [`soft_rubber`](../../presets/soft_rubber.tact.json) | Vollständig (Mechanik + Thermik) | 421 B | **20 B** | 21.05x | 95.2% | Ja |
| [`mechanical_switch`](../../presets/mechanical_switch.tact.json) | Nur Mechanik (Ohne Thermik) | 361 B | **16 B** | 22.56x | 95.6% | Ja (`4 B` frei) |
| [`denim_fabric`](../../presets/denim_fabric.tact.json) | Vollständig (Mechanik + Thermik) | 426 B | **20 B** | 21.30x | 95.3% | Ja |

---

## Bare-Metal-C99-Referenzfirmware (`examples/c_embedded`)

Bauen und starten Sie die `malloc`-freie C99-Referenzfirmware zur Demonstration von UART-CRC-16-Framing (`TactFrameDecoder`), flash-residentem `.h`-Asset-Laden (`--target c-header`) sowie Echtzeit-Timeline- und Live-Touch-Synthese:

```bash
make -C examples/c_embedded run
```

---

## Modulare Governance & Mitwirkung

OpenTact folgt einem Linux-ähnlichen Subsystem-Maintainer-Modell ([`.github/CODEOWNERS`](../../.github/CODEOWNERS)):

| Sektor | Pfad | Maintainer / Regeln |
| :--- | :--- | :--- |
| Protokoll-RFC | [`docs/SPEC.md`](../SPEC.md) | `@opentact/spec-editors` (`CC-BY-4.0`) |
| Core-Codec & Framing | [`crates/opentact-core/`](../../crates/opentact-core) | `@opentact/core-maintainers` (`#![no_std]`, `#![forbid(unsafe_code)]`, 0 Abh.) |
| Physische DSP-Engine | [`crates/opentact-synth/`](../../crates/opentact-synth) | `@opentact/dsp-maintainers` (`#![no_std]`, `#![forbid(unsafe_code)]`, 0 ext. Abh.) |
| C99-ABI & Header | [`crates/opentact-ffi/`](../../crates/opentact-ffi), [`include/opentact.h`](../../include/opentact.h) | `@opentact/ffi-maintainers` |
| WebAssembly-Runtime | [`crates/opentact-wasm/`](../../crates/opentact-wasm) | `@opentact/wasm-maintainers` |
| CLI & Exporter | [`crates/opentact-cli/`](../../crates/opentact-cli) | `@opentact/cli-maintainers` |
| Presets & Beispiele | [`presets/`](../../presets), [`examples/`](../../examples) | `@opentact/presets-maintainers` |

Bitte lesen Sie [`CONTRIBUTING.md`](../../CONTRIBUTING.md) und [`SECURITY.md`](../../SECURITY.md), bevor Sie Pull Requests oder Sicherheitsmeldungen einreichen.

---

## Lizenz

- **Code** (`crates/`, `include/`, `examples/`): Dual-lizenziert unter **MIT OR Apache-2.0** ([`LICENSE-MIT`](../../LICENSE-MIT), [`LICENSE-APACHE`](../../LICENSE-APACHE)).
- **Protokollspezifikation** (`docs/SPEC.md`): Lizenziert unter **CC-BY-4.0** ([`docs/LICENSE-SPEC.md`](../LICENSE-SPEC.md)).
