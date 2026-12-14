# OpenTact (`.tact`)

**Um microformato binário ultraleve, independente de hardware e baseado em física para materiais táteis — o "MIDI / glTF para o tato".**

[![License: MIT OR Apache-2.0](https://img.shields.io/badge/License-MIT%20OR%20Apache--2.0-blue.svg)](../../LICENSE-MIT)
[![Spec: CC-BY-4.0](https://img.shields.io/badge/Spec-CC--BY--4.0-lightgrey.svg)](../LICENSE-SPEC.md)
[![Protocol Version](https://img.shields.io/badge/Protocol-v0.5-informational.svg)](../SPEC.md)
[![Core](https://img.shields.io/badge/opentact--core-%23!%5Bno__std%5D%20%7C%200%20deps-brightgreen.svg)](../../crates/opentact-core/Cargo.toml)
[![C99 ABI](https://img.shields.io/badge/FFI-C99%20Zero--Malloc-orange.svg)](../../include/opentact.h)
[![WASM](https://img.shields.io/badge/WASM-wasm32%20no__std%20%7C%2023%20KB-purple.svg)](../../crates/opentact-wasm/Cargo.toml)

[English](../../README.md) | [简体中文](README.zh-CN.md) | [Español](README.es.md) | **Português** | [日本語](README.ja.md) | [Deutsch](README.de.md) | [Français](README.fr.md) | [한국어](README.ko.md) | [Русский](README.ru.md) | [हिन्दी](README.hi.md)

---

## Por que OpenTact?

Pipelines hápticos convencionais assam sensações em formas de onda de áudio pesadas e específicas para cada atuador (`.wav` / PCM) ou em linhas do tempo de quadros-chave fixos. Esses arquivos:
- Não se adaptam dinamicamente à **velocidade de contato, força normal ou curvatura da superfície** do usuário;
- Quebram entre diferentes hardwares de atuadores (LRA, VCM, ERM, piezoelétricos, ultrassônicos ou elementos térmicos Peltier);
- São ordens de grandeza grandes demais para **streaming BLE em pacote único** ou barramentos XR/protéticos em tempo real.

**OpenTact (`.tact`)** resolve isso codificando **física perceptual compacta** em vez de formas de onda pré-renderizadas:
- `roughness`, `grain_density`, `friction`, `stiffness`, `damping`, `transient_impact`, `resonant_freq_hz`
- Propriedades `thermal` opcionais (`temperature_c`, `conductivity`)

Qualquer motor 3D, pipeline de vídeo, navegador ou controlador protético embarcado decodifica um **payload `.tact` de 16–20 bytes** em nanossegundos e sintetiza feedback tátil em tempo real adaptado à física do seu próprio atuador e à velocidade da interação.

---

## Arquitetura

O OpenTact é estruturado como um Cargo workspace modular projetado para máxima portabilidade:

```text
opentact/
├── docs/SPEC.md              # RFC normativa do protocolo binário OpenTact v0.5 (CC-BY-4.0)
├── include/opentact.h        # Cabeçalho FFI autônomo C99/C++ (codec, synth, timeline, framing)
├── examples/c_embedded/      # Firmware de referência C99 bare-metal (zero malloc/free)
├── presets/                  # Materiais e timelines de referência calibrados (.tact.json)
└── crates/
    ├── opentact-core/        # #![no_std], 0 deps externas, 0 alocação na heap, #![forbid(unsafe_code)]
    ├── opentact-synth/       # #![no_std], 0 deps externas, DSP tátil determinístico de 10-400 Hz
    ├── opentact-wasm/        # #![no_std] em wasm32, 0 deps externas, engine WASM atômica estática
    ├── opentact-ffi/         # ABI C fina (staticlib + cdylib) para C/C++, Unreal, Unity, FFmpeg
    └── opentact-cli/         # CLI nativa `opentact` (compile, decode, inspect, export)
```

### Plataformas-Alvo
- **Microcontroladores e Próteses (ESP32, STM32, nRF52):** `opentact-core` e `opentact-synth` compilam com `#![no_std]`, zero dependências e zero alocação na heap diretamente sobre slices `&[u8]` / `&mut [u8]`, com framing UART/BLE CRC-16 (`FrameDecoder`) e geração de assets para firmware via `--target c-header`.
- **Motores em Tempo Real e Pipelines de Mídia (C/C++, Unreal Engine, Unity, FFmpeg):** Vincule `opentact_ffi` (`staticlib` / `cdylib`) com [`include/opentact.h`](../../include/opentact.h).
- **Navegadores Web (`wasm32-unknown-unknown`):** `crates/opentact-wasm` fornece um runtime `cdylib` de **23 KB** sem dependências embutido diretamente nos arquivos HTML `--target preview` (com fallback automático para Web Audio).

---

## Visão Geral do Formato Binário (Big-Endian, `<= 20 bytes`)

Todo payload `.tact` de material único cabe dentro de um **único pacote ATT Bluetooth Low Energy 4.0 (20 bytes)** sem fragmentação:

1. **Cabeçalho Fixo (`7 bytes`):**
   - `0x00..0x04`: Magic ASCII `"TACT"`
   - `0x04`: Byte de versão (`major: u4 | minor: u4`, `0x01` para `v0.1`)
   - `0x05..0x07`: Bitmask de capacidades `u16` big-endian (`CAP_MECHANICAL`, `CAP_TRANSIENT`, `CAP_THERMAL`)
2. **Chunks TLV Modulares (`[type: u8][length: u8][value: length bytes]`):**
   - `0x01` `SURFACE_MECHANICS` (`9 bytes` no total, obrigatório): 7 parâmetros `u8` quantizados perceptualmente
   - `0x02` `THERMAL` (`4 bytes` no total, opcional): temperatura (`0.0..=63.75 °C` em passos de `0.25 °C`) e condutividade térmica
   - `0x03..0xFF`: Reservados para extensões futuras — decodificadores v0.1 pulam chunks TLV desconhecidos com segurança usando aritmética verificada.

Consulte [`docs/SPEC.md`](../SPEC.md) para a RFC byte a byte completa e as equações de quantização.

---

## Guia Rápido da CLI

Compile e teste todo o workspace:

```bash
cargo test --workspace
```

Compile um material `.tact.json` legível para um binário `.tact`:

```bash
cargo run -p opentact-cli -- compile presets/polished_aluminum.tact.json -o polished_aluminum.tact
```

Inspecione o binário seção por seção (hex dump anotado + valores físicos):

```bash
cargo run -p opentact-cli -- inspect polished_aluminum.tact
```

Decodifique um binário `.tact` (material único ou Timeline) de volta para JSON:

```bash
cargo run -p opentact-cli -- decode polished_aluminum.tact
```

### Timeline de Vídeo, glTF 2.0 3D e Normalização WAV (v0.3)

Compile e inspecione uma cena multimaterial sincronizada ([`desk_interaction.tact.json`](../../presets/timelines/desk_interaction.tact.json)):

```bash
cargo run -p opentact-cli -- compile presets/timelines/desk_interaction.tact.json -o desk_interaction.tact
cargo run -p opentact-cli -- inspect desk_interaction.tact
```

Renderize uma Timeline completa (ou material único) para WAV mono de 16 bits normalizado em **-1.0 dBFS** (pico `~0.8913`) para testes físicos:

```bash
cargo run -p opentact-cli -- export desk_interaction.tact --target wav --normalize -o desk_interaction.wav
```

Exporte um material `.tact` como fragmento glTF 2.0 `EXT_opentact_material` (Base64 inline de 28 caracteres ou `--uri` externo):

```bash
cargo run -p opentact-cli -- export polished_aluminum.tact --target gltf -o polished_aluminum.gltf.json
```

### Exportação de Sinais Táteis Reais (`wav`, `ahap`, `preview`)

Sintetize uma forma de onda `.wav` tátil mono de 16 bits (impacto inicial + rampa de velocidade de deslizamento):

```bash
cargo run -p opentact-cli -- export polished_aluminum.tact --target wav -o polished_aluminum.wav --duration 2.0 --velocity 0.15
```

Converta um material `.tact` em um padrão Apple Core Haptics **AHAP v1.0** para iOS/macOS:

```bash
cargo run -p opentact-cli -- export coarse_sandpaper.tact --target ahap -o coarse_sandpaper.ahap
```

Gere um preview interativo HTML5 autocontido (abra diretamente via `file://` em qualquer navegador; embute `opentact-wasm` se compilado para `wasm32-unknown-unknown`):

```bash
cargo run -p opentact-cli -- export coarse_sandpaper.tact --target preview -o coarse_sandpaper.html
```

### Header C99 Bare-Metal, AHAP de Timeline e Framing Embarcado (v0.4)

Incorpore qualquer material ou Timeline `.tact` diretamente na flash do firmware sem sistema de arquivos:

```bash
cargo run -p opentact-cli -- export desk_interaction.tact --target c-header -o desk_interaction.h
```

Exporte uma cena Timeline multimaterial completa diretamente para Apple Core Haptics **AHAP v1.0**:

```bash
cargo run -p opentact-cli -- export desk_interaction.tact --target ahap -o desk_interaction.ahap
```

Compile o motor WebAssembly opcional sem dependências de **23 KB** (quando `wasm32-unknown-unknown` estiver instalado) para o `--target preview`:

```bash
cargo build -p opentact-wasm --target wasm32-unknown-unknown --release
```

---

## Testando a Saída Tátil `.wav` em Hardware Real

Como o OpenTact sintetiza energia tátil estritamente na faixa dos mecanorreceptores humanos (**10 Hz – 400 Hz**), os arquivos `.wav` exportados podem ser sentidos fisicamente sem equipamentos de laboratório:

1. **Cone de Alto-Falante / Driver de Fone Over-Ear:** Reproduza o `.wav` exportado em volume moderado (comece em torno de 30–40%) enquanto encosta suavemente a ponta do dedo na calota central/suspensão de um woofer ou na carcaça do fone. Você sentirá o toque transiente nítido seguido da granulação da superfície modulada pela velocidade.
2. **PlayStation DualSense (Háptica via Áudio USB):** Conecte um controle DualSense via USB-C e selecione **DualSense Wireless Controller Speaker** (canais 3–4 em áudio multicanal no Linux/macOS/Windows ou roteamento mono/estéreo padrão nos pares de bobina de voz) como saída de áudio para sentir `coarse_sandpaper.wav` vs `polished_aluminum.wav` diretamente pelos atuadores VCM internos.
3. **Preview no Navegador (`--target preview`):** Abra o arquivo `.html` gerado no Chrome/Safari/Firefox (desktop ou celular) e arraste pela superfície virtual para sentir vibração Web Audio acoplada à velocidade em tempo real (com fallback automático para `navigator.vibrate` no Android).

---

## Exemplo FFI em C / C++

Compile as bibliotecas compartilhada e estática:

```bash
cargo build --release -p opentact-ffi
```

Inclua [`include/opentact.h`](../../include/opentact.h) no seu firmware C/C++ ou plugin de motor:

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

## Comparação de Tamanho Entre Formatos

| Ativo | Formato | Tamanho Medido | vs Binário `.tact` |
| :--- | :--- | :---: | :---: |
| Material Único (`coarse_sandpaper`) | **OpenTact `.tact`** (binário 20 B) | **20 B** | **1.0x** (pacote único BLE 4.0) |
| Material Único (`coarse_sandpaper`) | OpenTact `.tact.json` | 417 B | 20.9x maior |
| Material Único (`polished_aluminum`) | glTF `EXT_opentact_material` JSON (Base64 28 chars) | 356 B | Fragmento 3D inline |
| Material Único (`coarse_sandpaper`, 2.0 s) | Apple Core Haptics `.ahap` | 2,195 B | 109.8x maior |
| Material Único (`coarse_sandpaper`, 2.0 s) | PCM 16-bit 44.1 kHz `.wav` | 176,444 B | **8,822x maior** |
| **Cena Multimaterial de 4.0 s (`desk_interaction`)** | **OpenTact Timeline `.tact`** (4 materiais, 14 eventos) | **114 B** | **1.0x** |
| Cena Multimaterial de 4.0 s (`desk_interaction`) | OpenTact Timeline `.tact.json` | 2,703 B | 23.7x maior |
| Cena Multimaterial de 4.0 s (`desk_interaction`, 4.3 s) | PCM 16-bit 44.1 kHz `.wav` | 379,304 B | **3,327x maior** |
| Motor DSP no Navegador (`opentact-wasm`, release) | Binário `.wasm` (`wasm32-unknown-unknown`) | **23 KB** | Zero deps externas, `#![no_std]` |

---

## Comparação de Tamanho de Presets (JSON vs `.tact`)

Medido diretamente nos 6 presets calibrados em [`presets/`](../../presets):

| Preset | Perfil | Tamanho `.tact.json` | Tamanho Binário `.tact` | Taxa de Compressão | Redução | Cabe em 1 Pacote BLE (`<= 20 B`) |
| :--- | :--- | :---: | :---: | :---: | :---: | :---: |
| [`coarse_sandpaper`](../../presets/coarse_sandpaper.tact.json) | Completo (Mecânico + Térmico) | 417 B | **20 B** | 20.85x | 95.2% | Sim |
| [`polished_aluminum`](../../presets/polished_aluminum.tact.json) | Completo (Mecânico + Térmico) | 423 B | **20 B** | 21.15x | 95.3% | Sim |
| [`oak_wood`](../../presets/oak_wood.tact.json) | Completo (Mecânico + Térmico) | 426 B | **20 B** | 21.30x | 95.3% | Sim |
| [`soft_rubber`](../../presets/soft_rubber.tact.json) | Completo (Mecânico + Térmico) | 421 B | **20 B** | 21.05x | 95.2% | Sim |
| [`mechanical_switch`](../../presets/mechanical_switch.tact.json) | Apenas Mecânico (Sem Térmico) | 361 B | **16 B** | 22.56x | 95.6% | Sim (`4 B` livres) |
| [`denim_fabric`](../../presets/denim_fabric.tact.json) | Completo (Mecânico + Térmico) | 426 B | **20 B** | 21.30x | 95.3% | Sim |

---

## Firmware de Referência C99 Bare-Metal (`examples/c_embedded`)

Compile e execute o firmware de referência em C99 sem `malloc`, demonstrando framing UART CRC-16 (`TactFrameDecoder`), carregamento de asset `.h` residente em flash (`--target c-header`) e síntese em tempo real de Timeline e toque ao vivo:

```bash
make -C examples/c_embedded run
```

---

## Governança Modular e Contribuições

O OpenTact adota um modelo de manutenção por subsistemas no estilo Linux ([`.github/CODEOWNERS`](../../.github/CODEOWNERS)):

| Setor | Caminho | Mantenedor / Regras |
| :--- | :--- | :--- |
| RFC do Protocolo | [`docs/SPEC.md`](../SPEC.md) | `@opentact/spec-editors` (`CC-BY-4.0`) |
| Codec e Framing Base | [`crates/opentact-core/`](../../crates/opentact-core) | `@opentact/core-maintainers` (`#![no_std]`, `#![forbid(unsafe_code)]`, 0 deps) |
| Motor DSP Físico | [`crates/opentact-synth/`](../../crates/opentact-synth) | `@opentact/dsp-maintainers` (`#![no_std]`, `#![forbid(unsafe_code)]`, 0 deps externas) |
| ABI C99 e Headers | [`crates/opentact-ffi/`](../../crates/opentact-ffi), [`include/opentact.h`](../../include/opentact.h) | `@opentact/ffi-maintainers` |
| Runtime WebAssembly | [`crates/opentact-wasm/`](../../crates/opentact-wasm) | `@opentact/wasm-maintainers` |
| CLI e Exportadores | [`crates/opentact-cli/`](../../crates/opentact-cli) | `@opentact/cli-maintainers` |
| Presets e Exemplos | [`presets/`](../../presets), [`examples/`](../../examples) | `@opentact/presets-maintainers` |

Leia [`CONTRIBUTING.md`](../../CONTRIBUTING.md) e [`SECURITY.md`](../../SECURITY.md) antes de enviar PRs ou relatos de segurança.

---

## Licença

- **Código** (`crates/`, `include/`, `examples/`): Licença dupla **MIT OR Apache-2.0** ([`LICENSE-MIT`](../../LICENSE-MIT), [`LICENSE-APACHE`](../../LICENSE-APACHE)).
- **Especificação do Protocolo** (`docs/SPEC.md`): Licenciada sob **CC-BY-4.0** ([`docs/LICENSE-SPEC.md`](../LICENSE-SPEC.md)).
