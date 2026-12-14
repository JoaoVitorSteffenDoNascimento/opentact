# OpenTact (`.tact`)

**Сверхлёгкий, аппаратно-независимый, основанный на физике бинарный микроформат для тактильных материалов — «MIDI / glTF для осязания».**

[![License: MIT OR Apache-2.0](https://img.shields.io/badge/License-MIT%20OR%20Apache--2.0-blue.svg)](../../LICENSE-MIT)
[![Spec: CC-BY-4.0](https://img.shields.io/badge/Spec-CC--BY--4.0-lightgrey.svg)](../LICENSE-SPEC.md)
[![Protocol Version](https://img.shields.io/badge/Protocol-v0.5-informational.svg)](../SPEC.md)
[![Core](https://img.shields.io/badge/opentact--core-%23!%5Bno__std%5D%20%7C%200%20deps-brightgreen.svg)](../../crates/opentact-core/Cargo.toml)
[![C99 ABI](https://img.shields.io/badge/FFI-C99%20Zero--Malloc-orange.svg)](../../include/opentact.h)
[![WASM](https://img.shields.io/badge/WASM-wasm32%20no__std%20%7C%2023%20KB-purple.svg)](../../crates/opentact-wasm/Cargo.toml)

[English](../../README.md) | [简体中文](README.zh-CN.md) | [Español](README.es.md) | [Português](README.pt-BR.md) | [日本語](README.ja.md) | [Deutsch](README.de.md) | [Français](README.fr.md) | [한국어](README.ko.md) | **Русский** | [हिन्दी](README.hi.md)

---

## Почему OpenTact?

Традиционные тактильные пайплайны запекают ощущения в тяжёлые аудиосигналы под конкретный актуатор (`.wav` / PCM) или жёсткие временные шкалы ключевых кадров. Такие ресурсы:
- не адаптируются динамически к **скорости контакта, силе нажатия и кривизне поверхности**;
- не переносятся между разными типами актуаторов (LRA, VCM, ERM, пьезо-, ультразвуковыми или термоэлементами Пельтье);
- на порядки слишком велики для **передачи по BLE в одном пакете** или шин XR/протезирования реального времени.

**OpenTact (`.tact`)** решает эту задачу, кодируя **компактную перцептивную физику** вместо предрендеренных волн:
- `roughness`, `grain_density`, `friction`, `stiffness`, `damping`, `transient_impact`, `resonant_freq_hz`
- Опциональные параметры `thermal` (`temperature_c`, `conductivity`)

Любой 3D-движок, видеопайплайн, браузер или контроллер протеза декодирует **полезную нагрузку `.tact` размером 16–20 байт** за наносекунды и синтезирует тактильную отдачу в реальном времени с учётом физики собственного актуатора и скорости взаимодействия.

---

## Архитектура

OpenTact организован как модульный workspace Cargo, спроектированный для максимальной переносимости:

```text
opentact/
├── docs/SPEC.md              # Нормативная RFC бинарного протокола OpenTact v0.5 (CC-BY-4.0)
├── include/opentact.h        # Автономный заголовок FFI C99/C++ (кодек, синтез, таймлайн, фрейминг)
├── examples/c_embedded/      # Эталонная bare-metal прошивка на C99 (без malloc/free)
├── presets/                  # Калиброванные эталонные материалы и таймлайны (.tact.json)
└── crates/
    ├── opentact-core/        # #![no_std], 0 внеш. зависимостей, 0 heap-аллокаций, #![forbid(unsafe_code)]
    ├── opentact-synth/       # #![no_std], 0 внеш. зависимостей, детерминированный тактильный DSP 10–400 Гц
    ├── opentact-wasm/        # #![no_std] на wasm32, 0 внеш. зависимостей, статический атомарный WASM-движок
    ├── opentact-ffi/         # Тонкий C ABI (staticlib + cdylib) для C/C++, Unreal, Unity, FFmpeg
    └── opentact-cli/         # Нативная CLI `opentact` (compile, decode, inspect, export)
```

### Целевые платформы
- **Микроконтроллеры и протезы (ESP32, STM32, nRF52):** `opentact-core` и `opentact-synth` компилируются с `#![no_std]`, нулём зависимостей и без выделения памяти в куче поверх срезов `&[u8]` / `&mut [u8]`, обеспечивая фрейминг UART/BLE с CRC-16 (`FrameDecoder`) и генерацию ассетов для прошивок через `--target c-header`.
- **Движки реального времени и медиапайплайны (C/C++, Unreal Engine, Unity, FFmpeg):** Линкуйте `opentact_ffi` (`staticlib` / `cdylib`) с [`include/opentact.h`](../../include/opentact.h).
- **Веб-браузеры (`wasm32-unknown-unknown`):** `crates/opentact-wasm` предоставляет runtime `cdylib` размером **23 KB** без зависимостей, встраиваемый напрямую в HTML-файлы `--target preview` (с автоматическим откатом на Web Audio).

---

## Обзор бинарного формата (Big-Endian, `<= 20 bytes`)

Каждый пакет `.tact` для одного материала целиком помещается в **один ATT-пакет Bluetooth Low Energy 4.0 (20 байт)** без фрагментации:

1. **Фиксированный заголовок (`7 bytes`):**
   - `0x00..0x04`: ASCII-сигнатура `"TACT"`
   - `0x04`: Байт версии (`major: u4 | minor: u4`, `0x01` для `v0.1`)
   - `0x05..0x07`: Битовая маска возможностей `u16` big-endian (`CAP_MECHANICAL`, `CAP_TRANSIENT`, `CAP_THERMAL`)
2. **Модульные TLV-чанки (`[type: u8][length: u8][value: length bytes]`):**
   - `0x01` `SURFACE_MECHANICS` (всего `9 bytes`, обязательный): 7 перцептивно квантованных параметров `u8`
   - `0x02` `THERMAL` (всего `4 bytes`, опциональный): температура (`0.0..=63.75 °C` с шагом `0.25 °C`) и теплопроводность
   - `0x03..0xFF`: Зарезервировано для будущих расширений — декодеры v0.1 безопасно пропускают неизвестные TLV-чанки с проверяемой арифметикой.

Полную побайтовую RFC и уравнения квантования см. в [`docs/SPEC.md`](../SPEC.md).

---

## Быстрый старт CLI

Сборка и тестирование workspace:

```bash
cargo test --workspace
```

Компиляция читаемого файла `.tact.json` в бинарный `.tact`:

```bash
cargo run -p opentact-cli -- compile presets/polished_aluminum.tact.json -o polished_aluminum.tact
```

Посекционный разбор бинарного файла (аннотированный hex-дамп + физические параметры):

```bash
cargo run -p opentact-cli -- inspect polished_aluminum.tact
```

Декодирование бинарного `.tact` (один материал или Timeline) обратно в JSON:

```bash
cargo run -p opentact-cli -- decode polished_aluminum.tact
```

### Видеотаймлайн, 3D glTF 2.0 и нормализация WAV (v0.3)

Компиляция и инспекция синхронизированной мультиматериальной сцены ([`desk_interaction.tact.json`](../../presets/timelines/desk_interaction.tact.json)):

```bash
cargo run -p opentact-cli -- compile presets/timelines/desk_interaction.tact.json -o desk_interaction.tact
cargo run -p opentact-cli -- inspect desk_interaction.tact
```

Рендеринг полного таймлайна (или одного материала) в 16-битный моно WAV с нормализацией до **-1.0 dBFS** (пик `~0.8913`) для физических испытаний:

```bash
cargo run -p opentact-cli -- export desk_interaction.tact --target wav --normalize -o desk_interaction.wav
```

Экспорт материала `.tact` как фрагмента glTF 2.0 `EXT_opentact_material` (встроенный Base64 из 28 символов или внешний `--uri`):

```bash
cargo run -p opentact-cli -- export polished_aluminum.tact --target gltf -o polished_aluminum.gltf.json
```

### Экспорт реальных тактильных сигналов (`wav`, `ahap`, `preview`)

Синтез 16-битного моно тактильного `.wav` (начальный удар + линейное ускорение скольжения):

```bash
cargo run -p opentact-cli -- export polished_aluminum.tact --target wav -o polished_aluminum.wav --duration 2.0 --velocity 0.15
```

Конвертация материала `.tact` в паттерн Apple Core Haptics **AHAP v1.0** для iOS/macOS:

```bash
cargo run -p opentact-cli -- export coarse_sandpaper.tact --target ahap -o coarse_sandpaper.ahap
```

Генерация автономного интерактивного HTML5-превью (открывается напрямую через `file://` в любом браузере; встраивает `opentact-wasm`, если он собран для `wasm32-unknown-unknown`):

```bash
cargo run -p opentact-cli -- export coarse_sandpaper.tact --target preview -o coarse_sandpaper.html
```

### Заголовок C99 bare-metal, Timeline AHAP и встроенный фрейминг (v0.4)

Встраивание любого материала или таймлайна `.tact` во flash-память прошивки без файловой системы:

```bash
cargo run -p opentact-cli -- export desk_interaction.tact --target c-header -o desk_interaction.h
```

Прямой экспорт всей мультиматериальной сцены Timeline в Apple Core Haptics **AHAP v1.0**:

```bash
cargo run -p opentact-cli -- export desk_interaction.tact --target ahap -o desk_interaction.ahap
```

Сборка опционального WebAssembly-движка размером **23 KB** без зависимостей (при установленном target `wasm32-unknown-unknown`) для `--target preview`:

```bash
cargo build -p opentact-wasm --target wasm32-unknown-unknown --release
```

---

## Тестирование тактильного `.wav` на реальном оборудовании

Поскольку OpenTact синтезирует тактильную энергию строго в диапазоне механорецепторов человека (**10 Гц – 400 Гц**), экспортированные `.wav`-файлы можно ощутить физически без лабораторного стенда:

1. **Диффузор динамика / полноразмерные наушники:** Включите экспортированный `.wav` на умеренной громкости (начните с 30–40%), слегка прикоснувшись кончиком пальца к центральному пылезащитному колпачку/подвесу настольного вуфера или к чашке наушников. Вы почувствуете чёткий импульс касания и зернистость поверхности, меняющуюся от скорости.
2. **PlayStation DualSense (USB Audio Haptics):** Подключите геймпад DualSense по USB-C и выберите **DualSense Wireless Controller Speaker** (каналы 3–4 в многоканальном аудио Linux/macOS/Windows или стандартная маршрутизация моно/стерео на пары звуковых катушек), чтобы сравнить `coarse_sandpaper.wav` и `polished_aluminum.wav` напрямую через встроенные VCM-актуаторы.
3. **Превью в браузере (`--target preview`):** Откройте сгенерированный `.html` в Chrome/Safari/Firefox на ПК или смартфоне и проведите по виртуальной поверхности, чтобы ощутить вибрацию Web Audio, связанную со скоростью в реальном времени (с автоматическим fallback `navigator.vibrate` на Android).

---

## Пример FFI на C / C++

Сборка динамической и статической библиотек:

```bash
cargo build --release -p opentact-ffi
```

Подключите [`include/opentact.h`](../../include/opentact.h) в вашей прошивке C/C++ или плагине движка:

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

## Сравнение размеров в разных форматах

| Ресурс | Формат | Измеренный размер | Относительно `.tact` |
| :--- | :--- | :---: | :---: |
| Один материал (`coarse_sandpaper`) | **OpenTact `.tact`** (бинарник 20 Б) | **20 B** | **1.0x** (1 пакет BLE 4.0) |
| Один материал (`coarse_sandpaper`) | OpenTact `.tact.json` | 417 B | в 20.9x больше |
| Один материал (`polished_aluminum`) | glTF `EXT_opentact_material` JSON (Base64 28 симв.) | 356 B | Встроенный 3D-фрагмент |
| Один материал (`coarse_sandpaper`, 2.0 с) | Apple Core Haptics `.ahap` | 2,195 B | в 109.8x больше |
| Один материал (`coarse_sandpaper`, 2.0 с) | PCM 16-bit 44.1 kHz `.wav` | 176,444 B | **в 8,822x больше** |
| **Мультиматериальная сцена 4.0 с (`desk_interaction`)** | **OpenTact Timeline `.tact`** (4 материала, 14 событий) | **114 B** | **1.0x** |
| Мультиматериальная сцена 4.0 с (`desk_interaction`) | OpenTact Timeline `.tact.json` | 2,703 B | в 23.7x больше |
| Мультиматериальная сцена 4.0 с (`desk_interaction`, 4.3 с) | PCM 16-bit 44.1 kHz `.wav` | 379,304 B | **в 3,327x больше** |
| Браузерный DSP-движок (`opentact-wasm`, release) | Бинарник `.wasm` (`wasm32-unknown-unknown`) | **23 KB** | 0 внеш. зависимостей, `#![no_std]` |

---

## Сравнение размеров пресетов (JSON vs `.tact`)

Измерено напрямую по 6 калиброванным пресетам в [`presets/`](../../presets):

| Пресет | Профиль | Размер `.tact.json` | Бинарный `.tact` | Коэф. сжатия | Сокращение | В 1 пакете BLE (`<= 20 B`) |
| :--- | :--- | :---: | :---: | :---: | :---: | :---: |
| [`coarse_sandpaper`](../../presets/coarse_sandpaper.tact.json) | Полный (Механика + Термо) | 417 B | **20 B** | 20.85x | 95.2% | Да |
| [`polished_aluminum`](../../presets/polished_aluminum.tact.json) | Полный (Механика + Термо) | 423 B | **20 B** | 21.15x | 95.3% | Да |
| [`oak_wood`](../../presets/oak_wood.tact.json) | Полный (Механика + Термо) | 426 B | **20 B** | 21.30x | 95.3% | Да |
| [`soft_rubber`](../../presets/soft_rubber.tact.json) | Полный (Механика + Термо) | 421 B | **20 B** | 21.05x | 95.2% | Да |
| [`mechanical_switch`](../../presets/mechanical_switch.tact.json) | Только механика (Без термо) | 361 B | **16 B** | 22.56x | 95.6% | Да (`4 B` запас) |
| [`denim_fabric`](../../presets/denim_fabric.tact.json) | Полный (Механика + Термо) | 426 B | **20 B** | 21.30x | 95.3% | Да |

---

## Эталонная bare-metal прошивка C99 (`examples/c_embedded`)

Соберите и запустите эталонную прошивку на C99 без `malloc`, демонстрирующую фрейминг UART CRC-16 (`TactFrameDecoder`), загрузку `.h`-ресурса из flash (`--target c-header`) и синтез таймлайна и живого касания в реальном времени:

```bash
make -C examples/c_embedded run
```

---

## Модульное управление и участие в разработке

OpenTact использует модель сопровождения по подсистемам в стиле Linux ([`.github/CODEOWNERS`](../../.github/CODEOWNERS)):

| Сектор | Путь | Ответственные / Правила |
| :--- | :--- | :--- |
| RFC протокола | [`docs/SPEC.md`](../SPEC.md) | `@opentact/spec-editors` (`CC-BY-4.0`) |
| Базовый кодек и фрейминг | [`crates/opentact-core/`](../../crates/opentact-core) | `@opentact/core-maintainers` (`#![no_std]`, `#![forbid(unsafe_code)]`, 0 deps) |
| Физический DSP-движок | [`crates/opentact-synth/`](../../crates/opentact-synth) | `@opentact/dsp-maintainers` (`#![no_std]`, `#![forbid(unsafe_code)]`, 0 внеш. deps) |
| C99 ABI и заголовки | [`crates/opentact-ffi/`](../../crates/opentact-ffi), [`include/opentact.h`](../../include/opentact.h) | `@opentact/ffi-maintainers` |
| WebAssembly runtime | [`crates/opentact-wasm/`](../../crates/opentact-wasm) | `@opentact/wasm-maintainers` |
| CLI и экспортеры | [`crates/opentact-cli/`](../../crates/opentact-cli) | `@opentact/cli-maintainers` |
| Пресеты и примеры | [`presets/`](../../presets), [`examples/`](../../examples) | `@opentact/presets-maintainers` |

Перед отправкой PR или сообщений об уязвимостях ознакомьтесь с [`CONTRIBUTING.md`](../../CONTRIBUTING.md) и [`SECURITY.md`](../../SECURITY.md).

---

## Лицензия

- **Код** (`crates/`, `include/`, `examples/`): Двойная лицензия **MIT OR Apache-2.0** ([`LICENSE-MIT`](../../LICENSE-MIT), [`LICENSE-APACHE`](../../LICENSE-APACHE)).
- **Спецификация протокола** (`docs/SPEC.md`): Лицензия **CC-BY-4.0** ([`docs/LICENSE-SPEC.md`](../LICENSE-SPEC.md)).
