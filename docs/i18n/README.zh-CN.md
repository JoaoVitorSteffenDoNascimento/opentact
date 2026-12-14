# OpenTact (`.tact`)

**超轻量级、硬件无关、基于物理的触觉材质二进制微格式——“触觉领域的 MIDI / glTF”。**

[![License: MIT OR Apache-2.0](https://img.shields.io/badge/License-MIT%20OR%20Apache--2.0-blue.svg)](../../LICENSE-MIT)
[![Spec: CC-BY-4.0](https://img.shields.io/badge/Spec-CC--BY--4.0-lightgrey.svg)](../LICENSE-SPEC.md)
[![Protocol Version](https://img.shields.io/badge/Protocol-v0.5-informational.svg)](../SPEC.md)
[![Core](https://img.shields.io/badge/opentact--core-%23!%5Bno__std%5D%20%7C%200%20deps-brightgreen.svg)](../../crates/opentact-core/Cargo.toml)
[![C99 ABI](https://img.shields.io/badge/FFI-C99%20Zero--Malloc-orange.svg)](../../include/opentact.h)
[![WASM](https://img.shields.io/badge/WASM-wasm32%20no__std%20%7C%2023%20KB-purple.svg)](../../crates/opentact-wasm/Cargo.toml)

[English](../../README.md) | **简体中文** | [Español](README.es.md) | [Português](README.pt-BR.md) | [日本語](README.ja.md) | [Deutsch](README.de.md) | [Français](README.fr.md) | [한국어](README.ko.md) | [Русский](README.ru.md) | [हिन्दी](README.hi.md)

---

## 为什么选择 OpenTact？

传统的触觉管线将触感烘焙为体积庞大、绑定特定执行器的音频波形（`.wav` / PCM）或固定关键帧时间轴。这些资产存在以下问题：
- 无法根据**用户的接触速度、法向力或表面曲率**动态自适应；
- 在不同执行器硬件之间缺乏可移植性（LRA、VCM、ERM、压电致动器、超声波或热电 Peltier 元件）；
- 体积过大，无法适配**单包 BLE 低功耗蓝牙流传输**或实时 XR / 义肢控制总线。

**OpenTact (`.tact`)** 通过编码**紧凑的感知物理参数**替代预渲染波形来解决这一问题：
- `roughness`、`grain_density`、`friction`、`stiffness`、`damping`、`transient_impact`、`resonant_freq_hz`
- 可选 `thermal` 热学属性（`temperature_c`、`conductivity`）

任何 3D 引擎、视频管线、浏览器或嵌入式义肢控制器都可在纳秒内解码 **16–20 字节的 `.tact` 负载**，并结合自身执行器物理特性与交互速度实时合成触觉反馈。

---

## 架构概览

OpenTact 采用模块化 Cargo 工作空间结构，追求极致可移植性：

```text
opentact/
├── docs/SPEC.md              # 规范性 OpenTact v0.5 二进制协议 RFC (CC-BY-4.0)
├── include/opentact.h        # 独立 C99/C++ FFI 头文件（编解码、合成、时间轴、成帧）
├── examples/c_embedded/      # 裸机 C99 参考固件（零 malloc/free）
├── presets/                  # 经过校准的参考 .tact.json 材质与时间轴
└── crates/
    ├── opentact-core/        # #![no_std]，0 外部依赖，0 堆分配，#![forbid(unsafe_code)]
    ├── opentact-synth/       # #![no_std]，0 外部依赖，确定性 10–400 Hz 触觉 DSP
    ├── opentact-wasm/        # wasm32 下 #![no_std]，0 外部依赖，静态原子 WASM 引擎
    ├── opentact-ffi/         # 轻量 C ABI（staticlib + cdylib），面向 C/C++、Unreal、Unity、FFmpeg
    └── opentact-cli/         # 原生 `opentact` CLI（compile、decode、inspect、export）
```

### 目标平台
- **微控制器与智能义肢（ESP32、STM32、nRF52）：** `opentact-core` 和 `opentact-synth` 使用 `#![no_std]`、零依赖和零堆分配直接操作 `&[u8]` / `&mut [u8]` 切片，并提供 UART/BLE CRC-16 线缆成帧（`FrameDecoder`）与 `--target c-header` 固件资产生成。
- **实时引擎与媒体管线（C/C++、Unreal Engine、Unity、FFmpeg）：** 将 `opentact_ffi`（`staticlib` / `cdylib`）与 [`include/opentact.h`](../../include/opentact.h) 链接集成。
- **Web 浏览器（`wasm32-unknown-unknown`）：** `crates/opentact-wasm` 提供零依赖的 **23 KB** `cdylib` 运行时，直接内嵌到 `--target preview` HTML 文件中（无 WASM 时自动降级为 Web Audio 回退方案）。

---

## 线协议格式概览（大端序，`<= 20 bytes`）

每个单材质 `.tact` 负载都可完整放入**单个 Bluetooth Low Energy 4.0 ATT 数据包（20 字节）**中，无需分片：

1. **固定头部（`7 bytes`）：**
   - `0x00..0x04`：ASCII 魔数 `"TACT"`
   - `0x04`：版本字节（`major: u4 | minor: u4`，`v0.1` 为 `0x01`）
   - `0x05..0x07`：大端序 `u16` 能力位掩码（`CAP_MECHANICAL`、`CAP_TRANSIENT`、`CAP_THERMAL`）
2. **模块化 TLV 块（`[type: u8][length: u8][value: length bytes]`）：**
   - `0x01` `SURFACE_MECHANICS`（总计 `9 bytes`，必选）：7 个经过感知量化的 `u8` 参数
   - `0x02` `THERMAL`（总计 `4 bytes`，可选）：温度（`0.0..=63.75 °C`，步长 `0.25 °C`）与热导率
   - `0x03..0xFF`：保留用于未来扩展——v0.1 解码器使用受检算术安全跳过未知 TLV 块。

完整的逐字节 RFC 与量化方程请参阅 [`docs/SPEC.md`](../SPEC.md)。

---

## CLI 快速开始

构建并测试整个工作空间：

```bash
cargo test --workspace
```

将人类可读的 `.tact.json` 材质编译为 `.tact` 二进制文件：

```bash
cargo run -p opentact-cli -- compile presets/polished_aluminum.tact.json -o polished_aluminum.tact
```

逐节检查二进制结构（带注释的十六进制转储 + 物理参数）：

```bash
cargo run -p opentact-cli -- inspect polished_aluminum.tact
```

将 `.tact` 二进制（单材质或 Timeline）解码回 JSON：

```bash
cargo run -p opentact-cli -- decode polished_aluminum.tact
```

### 视频时间轴、3D glTF 2.0 与 WAV 归一化（v0.3）

编译并检查多材质同步场景（[`desk_interaction.tact.json`](../../presets/timelines/desk_interaction.tact.json)）：

```bash
cargo run -p opentact-cli -- compile presets/timelines/desk_interaction.tact.json -o desk_interaction.tact
cargo run -p opentact-cli -- inspect desk_interaction.tact
```

将完整时间轴（或单材质）渲染为 16 位单声道 WAV 并归一化至 **-1.0 dBFS**（峰值约 `~0.8913`），便于物理实测：

```bash
cargo run -p opentact-cli -- export desk_interaction.tact --target wav --normalize -o desk_interaction.wav
```

将 `.tact` 材质导出为 glTF 2.0 `EXT_opentact_material` 片段（内联 28 字符 Base64 或外部 `--uri`）：

```bash
cargo run -p opentact-cli -- export polished_aluminum.tact --target gltf -o polished_aluminum.gltf.json
```

### 导出真实触觉信号（`wav`、`ahap`、`preview`）

合成 16 位单声道触觉 `.wav` 波形（初始冲击 + 速度滑动斜坡）：

```bash
cargo run -p opentact-cli -- export polished_aluminum.tact --target wav -o polished_aluminum.wav --duration 2.0 --velocity 0.15
```

将 `.tact` 材质转换为适用于 iOS/macOS 的 Apple Core Haptics **AHAP v1.0** 模式文件：

```bash
cargo run -p opentact-cli -- export coarse_sandpaper.tact --target ahap -o coarse_sandpaper.ahap
```

生成独立的 HTML5 交互式预览（直接在任意浏览器通过 `file://` 打开；若已为 `wasm32-unknown-unknown` 编译则自动嵌入 `opentact-wasm`）：

```bash
cargo run -p opentact-cli -- export coarse_sandpaper.tact --target preview -o coarse_sandpaper.html
```

### 裸机固件 C99 头文件、时间轴 AHAP 与嵌入式成帧（v0.4）

将任意 `.tact` 材质或时间轴直接嵌入无文件系统的固件 Flash：

```bash
cargo run -p opentact-cli -- export desk_interaction.tact --target c-header -o desk_interaction.h
```

将完整的多材质时间轴场景直接导出为 Apple Core Haptics **AHAP v1.0**：

```bash
cargo run -p opentact-cli -- export desk_interaction.tact --target ahap -o desk_interaction.ahap
```

编译可选的零依赖 **23 KB** WebAssembly 引擎（需已安装 `wasm32-unknown-unknown` 目标）供 `--target preview` 使用：

```bash
cargo build -p opentact-wasm --target wasm32-unknown-unknown --release
```

---

## 在真实硬件上测试 `.wav` 触觉输出

由于 OpenTact 严格在人类机械感受器频段（**10 Hz – 400 Hz**）内合成触觉能量，无需专业实验室设备即可直接触感体验导出的 `.wav` 文件：

1. **扬声器振膜 / 头戴式耳机单元：** 以中等音量播放导出的 `.wav`（建议从 30–40% 开始），同时将指尖轻触桌面低音单元的外防尘帽/悬边或头戴耳机腔体外壳。您将感受到清脆的瞬态敲击以及随速度调制的表面颗粒感。
2. **PlayStation DualSense（USB 音频触觉）：** 通过 USB-C 连接 DualSense 手柄，并将其 **DualSense Wireless Controller Speaker** 选为播放输出设备（在 Linux/macOS/Windows 多声道音频中为第 3–4 声道，或音圈通道对的标准单声道/立体声路由），即可直接比较 `coarse_sandpaper.wav` 与 `polished_aluminum.wav` 在内置 VCM 致动器上的手感差异。
3. **浏览器预览（`--target preview`）：** 在桌面或移动版 Chrome/Safari/Firefox 中直接打开生成的 `.html` 文件，在虚拟表面上拖动即可感受实时速度耦合的 Web Audio 振动（在 Android 上自动启用 `navigator.vibrate` 回退）。

---

## C / C++ FFI 示例

构建动态库与静态库：

```bash
cargo build --release -p opentact-ffi
```

在您的 C/C++ 固件或引擎插件中包含 [`include/opentact.h`](../../include/opentact.h)：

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

## 跨格式负载大小对比

| 资产 | 格式 | 实测大小 | 对比 `.tact` 二进制 |
| :--- | :--- | :---: | :---: |
| 单材质（`coarse_sandpaper`） | **OpenTact `.tact`**（20 B 二进制） | **20 B** | **1.0x**（BLE 4.0 单包） |
| 单材质（`coarse_sandpaper`） | OpenTact `.tact.json` | 417 B | 大 20.9 倍 |
| 单材质（`polished_aluminum`） | glTF `EXT_opentact_material` JSON（28 字符 Base64） | 356 B | 内联 3D 片段 |
| 单材质（`coarse_sandpaper`，2.0 s） | Apple Core Haptics `.ahap` | 2,195 B | 大 109.8 倍 |
| 单材质（`coarse_sandpaper`，2.0 s） | PCM 16-bit 44.1 kHz `.wav` | 176,444 B | **大 8,822 倍** |
| **4.0 s 多材质场景（`desk_interaction`）** | **OpenTact Timeline `.tact`**（4 材质，14 事件） | **114 B** | **1.0x** |
| 4.0 s 多材质场景（`desk_interaction`） | OpenTact Timeline `.tact.json` | 2,703 B | 大 23.7 倍 |
| 4.0 s 多材质场景（`desk_interaction`，4.3 s） | PCM 16-bit 44.1 kHz `.wav` | 379,304 B | **大 3,327 倍** |
| 浏览器 DSP 引擎（`opentact-wasm`，release） | `wasm32-unknown-unknown` `.wasm` 二进制 | **23 KB** | 零外部依赖，`#![no_std]` |

---

## 预设大小对比（JSON vs `.tact`）

基于 [`presets/`](../../presets) 中 6 个已校准预设的实测结果：

| 预设 | 配置档案 | `.tact.json` 大小 | `.tact` 二进制大小 | 压缩比 | 体积缩减 | 适配单 BLE 包（`<= 20 B`） |
| :--- | :--- | :---: | :---: | :---: | :---: | :---: |
| [`coarse_sandpaper`](../../presets/coarse_sandpaper.tact.json) | 完整（力学 + 热学） | 417 B | **20 B** | 20.85x | 95.2% | 是 |
| [`polished_aluminum`](../../presets/polished_aluminum.tact.json) | 完整（力学 + 热学） | 423 B | **20 B** | 21.15x | 95.3% | 是 |
| [`oak_wood`](../../presets/oak_wood.tact.json) | 完整（力学 + 热学） | 426 B | **20 B** | 21.30x | 95.3% | 是 |
| [`soft_rubber`](../../presets/soft_rubber.tact.json) | 完整（力学 + 热学） | 421 B | **20 B** | 21.05x | 95.2% | 是 |
| [`mechanical_switch`](../../presets/mechanical_switch.tact.json) | 仅力学（无热学） | 361 B | **16 B** | 22.56x | 95.6% | 是（余 `4 B`） |
| [`denim_fabric`](../../presets/denim_fabric.tact.json) | 完整（力学 + 热学） | 426 B | **20 B** | 21.30x | 95.3% | 是 |

---

## 裸机 C99 参考固件（`examples/c_embedded`）

构建并运行零 `malloc` 的 C99 参考固件，演示 UART CRC-16 成帧（`TactFrameDecoder`）、Flash 常驻 `.h` 资产加载（`--target c-header`）以及实时时间轴与交互触摸合成：

```bash
make -C examples/c_embedded run
```

---

## 模块化治理与贡献指南

OpenTact 采用类似 Linux 内核的子系统维护者模型（[`.github/CODEOWNERS`](../../.github/CODEOWNERS)）：

| 板块 | 路径 | 维护者 / 规范要求 |
| :--- | :--- | :--- |
| 协议规范 RFC | [`docs/SPEC.md`](../SPEC.md) | `@opentact/spec-editors`（`CC-BY-4.0`） |
| 核心编解码与成帧 | [`crates/opentact-core/`](../../crates/opentact-core) | `@opentact/core-maintainers`（`#![no_std]`、`#![forbid(unsafe_code)]`、0 依赖） |
| 物理 DSP 引擎 | [`crates/opentact-synth/`](../../crates/opentact-synth) | `@opentact/dsp-maintainers`（`#![no_std]`、`#![forbid(unsafe_code)]`、0 外部依赖） |
| C99 ABI 与头文件 | [`crates/opentact-ffi/`](../../crates/opentact-ffi)、[`include/opentact.h`](../../include/opentact.h) | `@opentact/ffi-maintainers` |
| WebAssembly 运行时 | [`crates/opentact-wasm/`](../../crates/opentact-wasm) | `@opentact/wasm-maintainers` |
| CLI 与导出器 | [`crates/opentact-cli/`](../../crates/opentact-cli) | `@opentact/cli-maintainers` |
| 预设与示例 | [`presets/`](../../presets)、[`examples/`](../../examples) | `@opentact/presets-maintainers` |

提交 PR 或报告安全问题前，请参阅 [`CONTRIBUTING.md`](../../CONTRIBUTING.md) 和 [`SECURITY.md`](../../SECURITY.md)。

---

## 许可证

- **代码**（`crates/`、`include/`、`examples/`）：采用 **MIT OR Apache-2.0** 双重许可（[`LICENSE-MIT`](../../LICENSE-MIT)、[`LICENSE-APACHE`](../../LICENSE-APACHE)）。
- **协议规范**（`docs/SPEC.md`）：采用 **CC-BY-4.0** 许可（[`docs/LICENSE-SPEC.md`](../LICENSE-SPEC.md)）。
