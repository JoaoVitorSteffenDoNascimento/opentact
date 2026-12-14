# OpenTact (`.tact`)

**Un microformato binario ultraligero, independiente del hardware y basado en la física para materiales táctiles — «el MIDI / glTF del tacto».**

[![License: MIT OR Apache-2.0](https://img.shields.io/badge/License-MIT%20OR%20Apache--2.0-blue.svg)](../../LICENSE-MIT)
[![Spec: CC-BY-4.0](https://img.shields.io/badge/Spec-CC--BY--4.0-lightgrey.svg)](../LICENSE-SPEC.md)
[![Protocol Version](https://img.shields.io/badge/Protocol-v0.5-informational.svg)](../SPEC.md)
[![Core](https://img.shields.io/badge/opentact--core-%23!%5Bno__std%5D%20%7C%200%20deps-brightgreen.svg)](../../crates/opentact-core/Cargo.toml)
[![C99 ABI](https://img.shields.io/badge/FFI-C99%20Zero--Malloc-orange.svg)](../../include/opentact.h)
[![WASM](https://img.shields.io/badge/WASM-wasm32%20no__std%20%7C%2023%20KB-purple.svg)](../../crates/opentact-wasm/Cargo.toml)

[English](../../README.md) | [简体中文](README.zh-CN.md) | **Español** | [Português](README.pt-BR.md) | [日本語](README.ja.md) | [Deutsch](README.de.md) | [Français](README.fr.md) | [한국어](README.ko.md) | [Русский](README.ru.md) | [हिन्दी](README.hi.md)

---

## ¿Por qué OpenTact?

Los flujos hápticos convencionales hornean las sensaciones en pesadas formas de onda de audio dependientes del actuador (`.wav` / PCM) o en líneas de tiempo fijas. Esos recursos:
- No logran adaptarse dinámicamente a la **velocidad de contacto, la fuerza normal o la curvatura de la superficie** del usuario;
- Dejan de ser portables entre distintos actuadores físicos (LRA, VCM, ERM, piezoeléctricos, ultrasónicos o elementos térmicos Peltier);
- Son órdenes de magnitud demasiado grandes para la **transmisión BLE en un solo paquete** o buses XR/protésicos en tiempo real.

**OpenTact (`.tact`)** resuelve esto codificando **física perceptual compacta** en lugar de formas de onda pre-renderizadas:
- `roughness`, `grain_density`, `friction`, `stiffness`, `damping`, `transient_impact`, `resonant_freq_hz`
- Propiedades `thermal` opcionales (`temperature_c`, `conductivity`)

Cualquier motor 3D, pipeline de vídeo, navegador o controlador protésico embebido decodifica un **payload `.tact` de 16–20 bytes** en nanosegundos y sintetiza retroalimentación táctil en tiempo real ajustada a la física de su propio actuador y a la velocidad de interacción.

---

## Arquitectura

OpenTact está organizado como un workspace modular de Cargo diseñado para máxima portabilidad:

```text
opentact/
├── docs/SPEC.md              # RFC normativa del protocolo binario OpenTact v0.5 (CC-BY-4.0)
├── include/opentact.h        # Cabecera FFI independiente C99/C++ (codec, synth, timeline, framing)
├── examples/c_embedded/      # Firmware de referencia C99 bare-metal (cero malloc/free)
├── presets/                  # Materiales y líneas de tiempo de referencia calibrados (.tact.json)
└── crates/
    ├── opentact-core/        # #![no_std], 0 deps externas, 0 heap alloc, #![forbid(unsafe_code)]
    ├── opentact-synth/       # #![no_std], 0 deps externas, DSP táctil determinista 10-400 Hz
    ├── opentact-wasm/        # #![no_std] en wasm32, 0 deps externas, motor WASM atómico estático
    ├── opentact-ffi/         # ABI C delgada (staticlib + cdylib) para C/C++, Unreal, Unity, FFmpeg
    └── opentact-cli/         # CLI nativa `opentact` (compile, decode, inspect, export)
```

### Plataformas objetivo
- **Microcontroladores y prótesis (ESP32, STM32, nRF52):** `opentact-core` y `opentact-synth` compilan con `#![no_std]`, cero dependencias y cero asignación en heap directamente sobre slices `&[u8]` / `&mut [u8]`, con entramado UART/BLE CRC-16 (`FrameDecoder`) y generación de activos de firmware `--target c-header`.
- **Motores en tiempo real y pipelines multimedia (C/C++, Unreal Engine, Unity, FFmpeg):** Enlaza `opentact_ffi` (`staticlib` / `cdylib`) con [`include/opentact.h`](../../include/opentact.h).
- **Navegadores Web (`wasm32-unknown-unknown`):** `crates/opentact-wasm` proporciona un runtime `cdylib` de **23 KB** sin dependencias embebido directamente en archivos HTML `--target preview` (con respaldo automático de Web Audio).

---

## Resumen del formato binario (Big-Endian, `<= 20 bytes`)

Cada payload `.tact` de material único cabe dentro de un **único paquete ATT de Bluetooth Low Energy 4.0 (20 bytes)** sin fragmentación:

1. **Cabecera fija (`7 bytes`):**
   - `0x00..0x04`: Firma ASCII `"TACT"`
   - `0x04`: Byte de versión (`major: u4 | minor: u4`, `0x01` para `v0.1`)
   - `0x05..0x07`: Máscara de bits de capacidades `u16` big-endian (`CAP_MECHANICAL`, `CAP_TRANSIENT`, `CAP_THERMAL`)
2. **Bloques TLV modulares (`[type: u8][length: u8][value: length bytes]`):**
   - `0x01` `SURFACE_MECHANICS` (`9 bytes` en total, obligatorio): 7 parámetros `u8` cuantizados perceptualmente
   - `0x02` `THERMAL` (`4 bytes` en total, opcional): temperatura (`0.0..=63.75 °C` en pasos de `0.25 °C`) y conductividad térmica
   - `0x03..0xFF`: Reservados para extensiones futuras — los decodificadores v0.1 omiten bloques TLV desconocidos de forma segura usando aritmética comprobada.

Consulta [`docs/SPEC.md`](../SPEC.md) para la RFC byte a byte completa y las ecuaciones de cuantización.

---

## Inicio rápido con la CLI

Compilar y probar el workspace:

```bash
cargo test --workspace
```

Compilar un material `.tact.json` legible por humanos a un binario `.tact`:

```bash
cargo run -p opentact-cli -- compile presets/polished_aluminum.tact.json -o polished_aluminum.tact
```

Inspeccionar el binario sección por sección (volcado hexadecimal anotado + valores físicos):

```bash
cargo run -p opentact-cli -- inspect polished_aluminum.tact
```

Decodificar un binario `.tact` (material único o Timeline) de vuelta a JSON:

```bash
cargo run -p opentact-cli -- decode polished_aluminum.tact
```

### Timeline de vídeo, glTF 2.0 3D y normalización WAV (v0.3)

Compilar e inspeccionar una escena sincronizada multimaterial ([`desk_interaction.tact.json`](../../presets/timelines/desk_interaction.tact.json)):

```bash
cargo run -p opentact-cli -- compile presets/timelines/desk_interaction.tact.json -o desk_interaction.tact
cargo run -p opentact-cli -- inspect desk_interaction.tact
```

Renderizar una Timeline completa (o un material único) a WAV mono de 16 bits normalizado a **-1.0 dBFS** (pico `~0.8913`) para pruebas físicas:

```bash
cargo run -p opentact-cli -- export desk_interaction.tact --target wav --normalize -o desk_interaction.wav
```

Exportar un material `.tact` como fragmento glTF 2.0 `EXT_opentact_material` (Base64 en línea de 28 caracteres o `--uri` externo):

```bash
cargo run -p opentact-cli -- export polished_aluminum.tact --target gltf -o polished_aluminum.gltf.json
```

### Exportación de señales táctiles reales (`wav`, `ahap`, `preview`)

Sintetizar una forma de onda `.wav` táctil mono de 16 bits (impacto inicial + rampa de velocidad de deslizamiento):

```bash
cargo run -p opentact-cli -- export polished_aluminum.tact --target wav -o polished_aluminum.wav --duration 2.0 --velocity 0.15
```

Convertir un material `.tact` en un patrón Apple Core Haptics **AHAP v1.0** para iOS/macOS:

```bash
cargo run -p opentact-cli -- export coarse_sandpaper.tact --target ahap -o coarse_sandpaper.ahap
```

Generar una vista previa interactiva HTML5 autocontenida (ábrela directamente vía `file://` en cualquier navegador; incrusta `opentact-wasm` si se ha compilado para `wasm32-unknown-unknown`):

```bash
cargo run -p opentact-cli -- export coarse_sandpaper.tact --target preview -o coarse_sandpaper.html
```

### Cabecera C99 bare-metal, AHAP de Timeline y framing embebido (v0.4)

Incrustar cualquier material o Timeline `.tact` directamente en la memoria flash del firmware sin sistema de archivos:

```bash
cargo run -p opentact-cli -- export desk_interaction.tact --target c-header -o desk_interaction.h
```

Exportar una escena Timeline multimaterial completa directamente a Apple Core Haptics **AHAP v1.0**:

```bash
cargo run -p opentact-cli -- export desk_interaction.tact --target ahap -o desk_interaction.ahap
```

Compilar el motor WebAssembly opcional sin dependencias de **23 KB** (cuando `wasm32-unknown-unknown` está instalado) para `--target preview`:

```bash
cargo build -p opentact-wasm --target wasm32-unknown-unknown --release
```

---

## Cómo probar la salida táctil `.wav` en hardware real

Dado que OpenTact sintetiza energía táctil estrictamente dentro de la banda de mecanorreceptores humanos (**10 Hz – 400 Hz**), los archivos `.wav` exportados se pueden sentir físicamente sin equipo especializado de laboratorio:

1. **Cono de altavoz / transductor de auriculares circumaurales:** Reproduce el `.wav` exportado a volumen moderado (empieza alrededor del 30–40%) mientras apoyas suavemente la yema del dedo en la tapa central o suspensión de un woofer de escritorio, o en la carcasa del auricular. Sentirás un toque transitorio nítido seguido del grano superficial modulado por la velocidad.
2. **PlayStation DualSense (Audio Háptico por USB):** Conecta un mando DualSense por USB-C y selecciona **DualSense Wireless Controller Speaker** (canales 3–4 en audio multicanal en Linux/macOS/Windows o enrutamiento mono/estéreo estándar hacia los pares de bobinas de voz) como salida para comparar `coarse_sandpaper.wav` frente a `polished_aluminum.wav` directamente en tus manos.
3. **Vista previa en navegador (`--target preview`):** Abre el archivo `.html` generado en Chrome/Safari/Firefox de escritorio o móvil y arrastra sobre la superficie virtual para sentir vibración Web Audio acoplada a la velocidad en tiempo real (con respaldo automático `navigator.vibrate` en Android).

---

## Ejemplo FFI en C / C++

Compila las bibliotecas compartida y estática:

```bash
cargo build --release -p opentact-ffi
```

Incluye [`include/opentact.h`](../../include/opentact.h) en tu firmware C/C++ o plugin de motor:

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

## Comparación de tamaño entre formatos

| Recurso | Formato | Tamaño medido | vs Binario `.tact` |
| :--- | :--- | :---: | :---: |
| Material único (`coarse_sandpaper`) | **OpenTact `.tact`** (binario 20 B) | **20 B** | **1.0x** (1 paquete BLE 4.0) |
| Material único (`coarse_sandpaper`) | OpenTact `.tact.json` | 417 B | 20.9x mayor |
| Material único (`polished_aluminum`) | glTF `EXT_opentact_material` JSON (Base64 de 28 chars) | 356 B | Fragmento 3D en línea |
| Material único (`coarse_sandpaper`, 2.0 s) | Apple Core Haptics `.ahap` | 2,195 B | 109.8x mayor |
| Material único (`coarse_sandpaper`, 2.0 s) | PCM 16-bit 44.1 kHz `.wav` | 176,444 B | **8,822x mayor** |
| **Escena multimaterial de 4.0 s (`desk_interaction`)** | **OpenTact Timeline `.tact`** (4 materiales, 14 eventos) | **114 B** | **1.0x** |
| Escena multimaterial de 4.0 s (`desk_interaction`) | OpenTact Timeline `.tact.json` | 2,703 B | 23.7x mayor |
| Escena multimaterial de 4.0 s (`desk_interaction`, 4.3 s) | PCM 16-bit 44.1 kHz `.wav` | 379,304 B | **3,327x mayor** |
| Motor DSP de navegador (`opentact-wasm`, release) | Binario `.wasm` (`wasm32-unknown-unknown`) | **23 KB** | Cero deps externas, `#![no_std]` |

---

## Comparación de tamaño de presets (JSON vs `.tact`)

Medido directamente sobre los 6 presets calibrados en [`presets/`](../../presets):

| Preset | Perfil | Tamaño `.tact.json` | Tamaño binario `.tact` | Ratio de compresión | Reducción | Cabe en 1 paquete BLE (`<= 20 B`) |
| :--- | :--- | :---: | :---: | :---: | :---: | :---: |
| [`coarse_sandpaper`](../../presets/coarse_sandpaper.tact.json) | Completo (Mecánico + Térmico) | 417 B | **20 B** | 20.85x | 95.2% | Sí |
| [`polished_aluminum`](../../presets/polished_aluminum.tact.json) | Completo (Mecánico + Térmico) | 423 B | **20 B** | 21.15x | 95.3% | Sí |
| [`oak_wood`](../../presets/oak_wood.tact.json) | Completo (Mecánico + Térmico) | 426 B | **20 B** | 21.30x | 95.3% | Sí |
| [`soft_rubber`](../../presets/soft_rubber.tact.json) | Completo (Mecánico + Térmico) | 421 B | **20 B** | 21.05x | 95.2% | Sí |
| [`mechanical_switch`](../../presets/mechanical_switch.tact.json) | Solo mecánico (Sin térmico) | 361 B | **16 B** | 22.56x | 95.6% | Sí (`4 B` libres) |
| [`denim_fabric`](../../presets/denim_fabric.tact.json) | Completo (Mecánico + Térmico) | 426 B | **20 B** | 21.30x | 95.3% | Sí |

---

## Firmware de referencia C99 bare-metal (`examples/c_embedded`)

Compila y ejecuta el firmware de referencia C99 sin `malloc` que demuestra el entramado UART CRC-16 (`TactFrameDecoder`), la carga de activos `.h` residentes en flash (`--target c-header`) y la síntesis en tiempo real de Timeline y toque en vivo:

```bash
make -C examples/c_embedded run
```

---

## Gobernanza modular y contribuciones

OpenTact utiliza un modelo de mantenimiento por subsistemas al estilo Linux ([`.github/CODEOWNERS`](../../.github/CODEOWNERS)):

| Sector | Ruta | Responsable / Reglas |
| :--- | :--- | :--- |
| RFC del protocolo | [`docs/SPEC.md`](../SPEC.md) | `@opentact/spec-editors` (`CC-BY-4.0`) |
| Codec y framing base | [`crates/opentact-core/`](../../crates/opentact-core) | `@opentact/core-maintainers` (`#![no_std]`, `#![forbid(unsafe_code)]`, 0 deps) |
| Motor DSP físico | [`crates/opentact-synth/`](../../crates/opentact-synth) | `@opentact/dsp-maintainers` (`#![no_std]`, `#![forbid(unsafe_code)]`, 0 deps externas) |
| ABI C99 y cabeceras | [`crates/opentact-ffi/`](../../crates/opentact-ffi), [`include/opentact.h`](../../include/opentact.h) | `@opentact/ffi-maintainers` |
| Runtime WebAssembly | [`crates/opentact-wasm/`](../../crates/opentact-wasm) | `@opentact/wasm-maintainers` |
| CLI y exportadores | [`crates/opentact-cli/`](../../crates/opentact-cli) | `@opentact/cli-maintainers` |
| Presets y ejemplos | [`presets/`](../../presets), [`examples/`](../../examples) | `@opentact/presets-maintainers` |

Consulta [`CONTRIBUTING.md`](../../CONTRIBUTING.md) y [`SECURITY.md`](../../SECURITY.md) antes de enviar Pull Requests o reportes de seguridad.

---

## Licencia

- **Código** (`crates/`, `include/`, `examples/`): Doble licencia bajo **MIT OR Apache-2.0** ([`LICENSE-MIT`](../../LICENSE-MIT), [`LICENSE-APACHE`](../../LICENSE-APACHE)).
- **Especificación del protocolo** (`docs/SPEC.md`): Licencia **CC-BY-4.0** ([`docs/LICENSE-SPEC.md`](../LICENSE-SPEC.md)).
