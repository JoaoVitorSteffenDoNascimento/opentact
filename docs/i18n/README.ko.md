# OpenTact (`.tact`)

**촉각 재질을 위한 초경량·하드웨어 독립적·물리 기반 바이너리 마이크로 포맷 — "촉각을 위한 MIDI / glTF".**

[![License: MIT OR Apache-2.0](https://img.shields.io/badge/License-MIT%20OR%20Apache--2.0-blue.svg)](../../LICENSE-MIT)
[![Spec: CC-BY-4.0](https://img.shields.io/badge/Spec-CC--BY--4.0-lightgrey.svg)](../LICENSE-SPEC.md)
[![Protocol Version](https://img.shields.io/badge/Protocol-v0.5-informational.svg)](../SPEC.md)
[![Core](https://img.shields.io/badge/opentact--core-%23!%5Bno__std%5D%20%7C%200%20deps-brightgreen.svg)](../../crates/opentact-core/Cargo.toml)
[![C99 ABI](https://img.shields.io/badge/FFI-C99%20Zero--Malloc-orange.svg)](../../include/opentact.h)
[![WASM](https://img.shields.io/badge/WASM-wasm32%20no__std%20%7C%2023%20KB-purple.svg)](../../crates/opentact-wasm/Cargo.toml)

[English](../../README.md) | [简体中文](README.zh-CN.md) | [Español](README.es.md) | [Português](README.pt-BR.md) | [日本語](README.ja.md) | [Deutsch](README.de.md) | [Français](README.fr.md) | **한국어** | [Русский](README.ru.md) | [हिन्दी](README.hi.md)

---

## 왜 OpenTact인가?

기존 햅틱 파이프라인은 감각을 무겁고 액추에이터에 종속된 오디오 파형(`.wav` / PCM)이나 고정 키프레임 타임라인으로 구워 넣습니다. 이러한 에셋은 다음 한계가 있습니다:
- 사용자의 **접촉 속도, 수직항력 또는 표면 곡률**에 동적으로 적응하지 못함;
- 서로 다른 액추에이터 하드웨어(LRA, VCM, ERM, 피에조, 초음파 또는 펠티에 열전 소자) 간에 호환되지 않음;
- **단일 패킷 BLE 스트리밍**이나 실시간 XR / 의수 제어 버스에 사용하기에는 크기가 몇 자릿수 이상 큼.

**OpenTact (`.tact`)**는 사전 렌더링된 파형 대신 **압축된 지각 물리 파라미터**를 인코딩하여 이를 해결합니다:
- `roughness`, `grain_density`, `friction`, `stiffness`, `damping`, `transient_impact`, `resonant_freq_hz`
- 선택적 `thermal` 열 특성 (`temperature_c`, `conductivity`)

모든 3D 엔진, 비디오 파이프라인, 브라우저 또는 임베디드 의수 컨트롤러는 **16–20바이트 `.tact` 페이로드**를 나노초 단위로 디코딩하여 자체 액추에이터 물성과 상호작용 속도에 맞는 실시간 촉각 피드백을 합성할 수 있습니다.

---

## 아키텍처

OpenTact는 최대의 이식성을 목표로 설계된 모듈식 Cargo 워크스페이스입니다:

```text
opentact/
├── docs/SPEC.md              # 규범적 OpenTact v0.5 바이너리 프로토콜 RFC (CC-BY-4.0)
├── include/opentact.h        # 독립 실행형 C99/C++ FFI 헤더 (코덱, 신스, 타임라인, 프레이밍)
├── examples/c_embedded/      # 베어메탈 C99 레퍼런스 펌웨어 (제로 malloc/free)
├── presets/                  # 보정된 레퍼런스 .tact.json 재질 및 타임라인
└── crates/
    ├── opentact-core/        # #![no_std], 외부 의존성 0, 힙 할당 0, #![forbid(unsafe_code)]
    ├── opentact-synth/       # #![no_std], 외부 의존성 0, 결정론적 10–400 Hz 촉각 DSP
    ├── opentact-wasm/        # wasm32용 #![no_std], 외부 의존성 0, 정적 원자적 WASM 엔진
    ├── opentact-ffi/         # C/C++, Unreal, Unity, FFmpeg용 경량 C ABI (staticlib + cdylib)
    └── opentact-cli/         # 네이티브 `opentact` CLI (compile, decode, inspect, export)
```

### 타겟 플랫폼
- **마이크로컨트롤러 및 의수(ESP32, STM32, nRF52):** `opentact-core`와 `opentact-synth`는 `#![no_std]`, 의존성 0, 힙 할당 0으로 `&[u8]` / `&mut [u8]` 슬라이스 위에서 직접 동작하며, UART/BLE CRC-16 프레이밍(`FrameDecoder`)과 `--target c-header` 펌웨어 에셋 생성을 제공합니다.
- **실시간 엔진 및 미디어 파이프라인(C/C++, Unreal Engine, Unity, FFmpeg):** `opentact_ffi` (`staticlib` / `cdylib`)와 [`include/opentact.h`](../../include/opentact.h)를 링크하세요.
- **웹 브라우저(`wasm32-unknown-unknown`):** `crates/opentact-wasm`은 의존성 없는 **23 KB** `cdylib` 런타임을 제공하며 `--target preview` HTML 파일에 직접 임베드됩니다(자동 Web Audio 폴백 포함).

---

## 와이어 포맷 개요 (빅 엔디안, `<= 20 bytes`)

모든 단일 재질 `.tact` 페이로드는 패킷 분할 없이 **단일 Bluetooth Low Energy 4.0 ATT 패킷(20바이트)**에 들어갑니다:

1. **고정 헤더 (`7 bytes`):**
   - `0x00..0x04`: ASCII 매직 `"TACT"`
   - `0x04`: 버전 바이트 (`major: u4 | minor: u4`, `v0.1`은 `0x01`)
   - `0x05..0x07`: 빅 엔디안 `u16` 기능 비트마스크 (`CAP_MECHANICAL`, `CAP_TRANSIENT`, `CAP_THERMAL`)
2. **모듈형 TLV 청크 (`[type: u8][length: u8][value: length bytes]`):**
   - `0x01` `SURFACE_MECHANICS` (총 `9 bytes`, 필수): 지각 양자화된 7개의 `u8` 파라미터
   - `0x02` `THERMAL` (총 `4 bytes`, 선택): 온도(`0.0..=63.75 °C`, `0.25 °C` 단위) 및 열전도율
   - `0x03..0xFF`: 향후 확장을 위해 예약됨 — v0.1 디코더는 검증된 산술 연산으로 알 수 없는 TLV 청크를 안전하게 건너뜁니다.

전체 바이트 단위 RFC와 양자화 수식은 [`docs/SPEC.md`](../SPEC.md)를 참고하세요.

---

## CLI 빠른 시작

워크스페이스 빌드 및 테스트:

```bash
cargo test --workspace
```

사람이 읽을 수 있는 `.tact.json` 재질을 `.tact` 바이너리로 컴파일:

```bash
cargo run -p opentact-cli -- compile presets/polished_aluminum.tact.json -o polished_aluminum.tact
```

바이너리를 섹션별로 검사 (주석이 달린 헥스 덤프 + 물리 값):

```bash
cargo run -p opentact-cli -- inspect polished_aluminum.tact
```

`.tact` 바이너리(단일 재질 또는 Timeline)를 다시 JSON으로 디코딩:

```bash
cargo run -p opentact-cli -- decode polished_aluminum.tact
```

### 비디오 타임라인, 3D glTF 2.0 및 WAV 정규화 (v0.3)

다중 재질 동기화 씬([`desk_interaction.tact.json`](../../presets/timelines/desk_interaction.tact.json)) 컴파일 및 검사:

```bash
cargo run -p opentact-cli -- compile presets/timelines/desk_interaction.tact.json -o desk_interaction.tact
cargo run -p opentact-cli -- inspect desk_interaction.tact
```

전체 타임라인(또는 단일 재질)을 물리적 테스트용 **-1.0 dBFS**(피크 `~0.8913`)로 정규화된 16비트 모노 WAV로 렌더링:

```bash
cargo run -p opentact-cli -- export desk_interaction.tact --target wav --normalize -o desk_interaction.wav
```

`.tact` 재질을 glTF 2.0 `EXT_opentact_material` 프래그먼트(인라인 28자 Base64 또는 외부 `--uri`)로 내보내기:

```bash
cargo run -p opentact-cli -- export polished_aluminum.tact --target gltf -o polished_aluminum.gltf.json
```

### 실제 촉각 신호 내보내기 (`wav`, `ahap`, `preview`)

16비트 모노 촉각 `.wav` 파형 합성 (초기 충격 + 슬라이드 속도 램프):

```bash
cargo run -p opentact-cli -- export polished_aluminum.tact --target wav -o polished_aluminum.wav --duration 2.0 --velocity 0.15
```

`.tact` 재질을 iOS/macOS용 Apple Core Haptics **AHAP v1.0** 패턴으로 변환:

```bash
cargo run -p opentact-cli -- export coarse_sandpaper.tact --target ahap -o coarse_sandpaper.ahap
```

독립 실행형 HTML5 인터랙티브 미리보기 생성 (모든 브라우저에서 `file://`로 바로 열기 가능; `wasm32-unknown-unknown`용으로 빌드된 경우 `opentact-wasm` 임베드):

```bash
cargo run -p opentact-cli -- export coarse_sandpaper.tact --target preview -o coarse_sandpaper.html
```

### 베어메탈 C99 헤더, 타임라인 AHAP 및 임베디드 프레이밍 (v0.4)

파일시스템 없이 임의의 `.tact` 재질이나 타임라인을 펌웨어 플래시에 직접 임베드:

```bash
cargo run -p opentact-cli -- export desk_interaction.tact --target c-header -o desk_interaction.h
```

다중 재질 타임라인 씬 전체를 Apple Core Haptics **AHAP v1.0**으로 직접 내보내기:

```bash
cargo run -p opentact-cli -- export desk_interaction.tact --target ahap -o desk_interaction.ahap
```

`--target preview`를 위한 선택적 제로 의존성 **23 KB** WebAssembly 엔진 빌드 (`wasm32-unknown-unknown` 설치 시):

```bash
cargo build -p opentact-wasm --target wasm32-unknown-unknown --release
```

---

## 실제 하드웨어에서 `.wav` 촉각 출력 테스트

OpenTact는 인간 기계수용기 대역(**10 Hz – 400 Hz**) 내에서만 촉각 에너지를 합성하므로, 전문 실험 장비 없이도 내보낸 `.wav` 파일을 직접 체감할 수 있습니다:

1. **스피커 콘 / 오버이어 헤드폰 드라이버:** 내보낸 `.wav`를 적당한 볼륨(30–40%부터 시작)으로 재생하면서 데스크톱 우퍼의 중앙 더스트 캡/서라운드나 헤드폰 하우징에 손가락 끝을 가볍게 대세요. 선명한 과도 탭에 이어 속도에 따라 변조되는 표면 입자감을 느낄 수 있습니다.
2. **PlayStation DualSense (USB 오디오 햅틱):** DualSense 컨트롤러를 USB-C로 연결하고 출력 장치를 **DualSense Wireless Controller Speaker**(Linux/macOS/Windows 다채널 오디오의 3–4번 채널 또는 보이스 코일 채널 쌍에 대한 모노/스테레오 라우팅)로 지정하면 `coarse_sandpaper.wav`와 `polished_aluminum.wav`의 차이를 내부 VCM 액추에이터로 직접 느낄 수 있습니다.
3. **브라우저 미리보기 (`--target preview`):** 생성된 `.html` 파일을 데스크톱/모바일 Chrome·Safari·Firefox에서 열어 가상 표면을 드래그하면 실시간 속도 연동 Web Audio 진동을 체감할 수 있습니다(Android에서는 `navigator.vibrate` 자동 폴백 지원).

---

## C / C++ FFI 예제

공유 및 정적 라이브러리 빌드:

```bash
cargo build --release -p opentact-ffi
```

C/C++ 펌웨어나 엔진 플러그인에 [`include/opentact.h`](../../include/opentact.h)를 포함하세요:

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

## 포맷별 페이로드 크기 비교

| 에셋 | 포맷 | 측정 크기 | `.tact` 바이너리 대비 |
| :--- | :--- | :---: | :---: |
| 단일 재질 (`coarse_sandpaper`) | **OpenTact `.tact`** (20 B 바이너리) | **20 B** | **1.0x** (BLE 4.0 단일 패킷) |
| 단일 재질 (`coarse_sandpaper`) | OpenTact `.tact.json` | 417 B | 20.9x 더 큼 |
| 단일 재질 (`polished_aluminum`) | glTF `EXT_opentact_material` JSON (28자 Base64) | 356 B | 인라인 3D 프래그먼트 |
| 단일 재질 (`coarse_sandpaper`, 2.0 s) | Apple Core Haptics `.ahap` | 2,195 B | 109.8x 더 큼 |
| 단일 재질 (`coarse_sandpaper`, 2.0 s) | PCM 16-bit 44.1 kHz `.wav` | 176,444 B | **8,822x 더 큼** |
| **4.0 s 다중 재질 씬 (`desk_interaction`)** | **OpenTact Timeline `.tact`** (4개 재질, 14개 이벤트) | **114 B** | **1.0x** |
| 4.0 s 다중 재질 씬 (`desk_interaction`) | OpenTact Timeline `.tact.json` | 2,703 B | 23.7x 더 큼 |
| 4.0 s 다중 재질 씬 (`desk_interaction`, 4.3 s) | PCM 16-bit 44.1 kHz `.wav` | 379,304 B | **3,327x 더 큼** |
| 브라우저 DSP 엔진 (`opentact-wasm`, release) | `wasm32-unknown-unknown` `.wasm` 바이너리 | **23 KB** | 외부 의존성 0, `#![no_std]` |

---

## 프리셋 크기 비교 (JSON vs `.tact`)

[`presets/`](../../presets)에 있는 6개의 보정된 프리셋에서 직접 측정:

| 프리셋 | 프로파일 | `.tact.json` 크기 | `.tact` 바이너리 크기 | 압축률 | 절감률 | 1 BLE 패킷 수용 (`<= 20 B`) |
| :--- | :--- | :---: | :---: | :---: | :---: | :---: |
| [`coarse_sandpaper`](../../presets/coarse_sandpaper.tact.json) | 전체 (역학 + 열) | 417 B | **20 B** | 20.85x | 95.2% | 예 |
| [`polished_aluminum`](../../presets/polished_aluminum.tact.json) | 전체 (역학 + 열) | 423 B | **20 B** | 21.15x | 95.3% | 예 |
| [`oak_wood`](../../presets/oak_wood.tact.json) | 전체 (역학 + 열) | 426 B | **20 B** | 21.30x | 95.3% | 예 |
| [`soft_rubber`](../../presets/soft_rubber.tact.json) | 전체 (역학 + 열) | 421 B | **20 B** | 21.05x | 95.2% | 예 |
| [`mechanical_switch`](../../presets/mechanical_switch.tact.json) | 역학 전용 (열 제외) | 361 B | **16 B** | 22.56x | 95.6% | 예 (`4 B` 여유) |
| [`denim_fabric`](../../presets/denim_fabric.tact.json) | 전체 (역학 + 열) | 426 B | **20 B** | 21.30x | 95.3% | 예 |

---

## 베어메탈 C99 레퍼런스 펌웨어 (`examples/c_embedded`)

UART CRC-16 프레이밍(`TactFrameDecoder`), 플래시 상주 `.h` 에셋 로딩(`--target c-header`), 실시간 타임라인 및 라이브 터치 합성을 시연하는 `malloc` 없는 C99 레퍼런스 펌웨어를 빌드하고 실행합니다:

```bash
make -C examples/c_embedded run
```

---

## 모듈형 거버넌스 및 기여 방법

OpenTact는 Linux 스타일의 서브시스템 메인테이너 모델을 따릅니다 ([`.github/CODEOWNERS`](../../.github/CODEOWNERS)):

| 섹터 | 경로 | 메인테이너 / 규칙 |
| :--- | :--- | :--- |
| 프로토콜 RFC | [`docs/SPEC.md`](../SPEC.md) | `@opentact/spec-editors` (`CC-BY-4.0`) |
| 코어 코덱 및 프레이밍 | [`crates/opentact-core/`](../../crates/opentact-core) | `@opentact/core-maintainers` (`#![no_std]`, `#![forbid(unsafe_code)]`, 의존성 0) |
| 물리 DSP 엔진 | [`crates/opentact-synth/`](../../crates/opentact-synth) | `@opentact/dsp-maintainers` (`#![no_std]`, `#![forbid(unsafe_code)]`, 외부 의존성 0) |
| C99 ABI 및 헤더 | [`crates/opentact-ffi/`](../../crates/opentact-ffi), [`include/opentact.h`](../../include/opentact.h) | `@opentact/ffi-maintainers` |
| WebAssembly 런타임 | [`crates/opentact-wasm/`](../../crates/opentact-wasm) | `@opentact/wasm-maintainers` |
| CLI 및 익스포터 | [`crates/opentact-cli/`](../../crates/opentact-cli) | `@opentact/cli-maintainers` |
| 프리셋 및 예제 | [`presets/`](../../presets), [`examples/`](../../examples) | `@opentact/presets-maintainers` |

PR 또는 보안 제보를 제출하기 전에 [`CONTRIBUTING.md`](../../CONTRIBUTING.md) 및 [`SECURITY.md`](../../SECURITY.md)를 확인하세요.

---

## 라이선스

- **코드** (`crates/`, `include/`, `examples/`): **MIT OR Apache-2.0** 이중 라이선스 ([`LICENSE-MIT`](../../LICENSE-MIT), [`LICENSE-APACHE`](../../LICENSE-APACHE)).
- **프로토콜 명세** (`docs/SPEC.md`): **CC-BY-4.0** 라이선스 ([`docs/LICENSE-SPEC.md`](../LICENSE-SPEC.md)).
