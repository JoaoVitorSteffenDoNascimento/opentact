# OpenTact (`.tact`)

**超軽量・ハードウェア非依存・物理ベースの触覚マテリアル向けバイナリ・マイクロフォーマット — 「触覚のための MIDI / glTF」。**

[![License: MIT OR Apache-2.0](https://img.shields.io/badge/License-MIT%20OR%20Apache--2.0-blue.svg)](../../LICENSE-MIT)
[![Spec: CC-BY-4.0](https://img.shields.io/badge/Spec-CC--BY--4.0-lightgrey.svg)](../LICENSE-SPEC.md)
[![Protocol Version](https://img.shields.io/badge/Protocol-v0.5-informational.svg)](../SPEC.md)
[![Core](https://img.shields.io/badge/opentact--core-%23!%5Bno__std%5D%20%7C%200%20deps-brightgreen.svg)](../../crates/opentact-core/Cargo.toml)
[![C99 ABI](https://img.shields.io/badge/FFI-C99%20Zero--Malloc-orange.svg)](../../include/opentact.h)
[![WASM](https://img.shields.io/badge/WASM-wasm32%20no__std%20%7C%2023%20KB-purple.svg)](../../crates/opentact-wasm/Cargo.toml)

[English](../../README.md) | [简体中文](README.zh-CN.md) | [Español](README.es.md) | [Português](README.pt-BR.md) | **日本語** | [Deutsch](README.de.md) | [Français](README.fr.md) | [한국어](README.ko.md) | [Русский](README.ru.md) | [हिन्दी](README.hi.md)

---

## なぜ OpenTact なのか？

従来のハプティクス（触覚）パイプラインでは、アクチュエータ固有の重い音声波形（`.wav` / PCM）や固定キーフレームのタイムラインとして触感を焼き込んでいました。これらのアセットには次の課題があります：
- **ユーザーの接触速度・垂直抗力・表面曲率**に応じて動的に適応できない；
- 異なるアクチュエータハードウェア（LRA、VCM、ERM、ピエゾ、超音波、ペルチェ熱電素子）間で互換性が失われる；
- **単一パケットでの BLE ストリーミング**やリアルタイム XR / 義手制御バスにはサイズが大きすぎる。

**OpenTact (`.tact`)** は、事前レンダリング波形の代わりに**コンパクトな知覚物理パラメータ**を符号化することでこの問題を解決します：
- `roughness`、`grain_density`、`friction`、`stiffness`、`damping`、`transient_impact`、`resonant_freq_hz`
- オプションの `thermal` 熱特性（`temperature_c`、`conductivity`）

あらゆる 3D エンジン、映像パイプライン、ブラウザ、組み込み義手コントローラは **16–20 バイトの `.tact` ペイロード**をナノ秒単位でデコードし、自身のアクチュエータ物理特性と操作速度に合わせた触覚フィードバックをリアルタイム合成できます。

---

## アーキテクチャ

OpenTact は高い移植性を重視したモジュラー構成の Cargo ワークスペースです：

```text
opentact/
├── docs/SPEC.md              # 規範的 OpenTact v0.5 バイナリプロトコル RFC (CC-BY-4.0)
├── include/opentact.h        # 単体 C99/C++ FFI ヘッダ（コーデック、シンセ、タイムライン、フレーミング）
├── examples/c_embedded/      # ベアメタル C99 リファレンスファームウェア（malloc/free ゼロ）
├── presets/                  # 校正済みリファレンス .tact.json マテリアル＆タイムライン
└── crates/
    ├── opentact-core/        # #![no_std]、外部依存 0、ヒープ確保 0、#![forbid(unsafe_code)]
    ├── opentact-synth/       # #![no_std]、外部依存 0、決定的 10–400 Hz 触覚 DSP
    ├── opentact-wasm/        # wasm32 上で #![no_std]、外部依存 0、静的アトミック WASM エンジン
    ├── opentact-ffi/         # C/C++、Unreal、Unity、FFmpeg 向け軽量 C ABI (staticlib + cdylib)
    └── opentact-cli/         # ネイティブ `opentact` CLI（compile、decode、inspect、export）
```

### ターゲットプラットフォーム
- **マイクロコントローラ＆義手（ESP32、STM32、nRF52）：** `opentact-core` と `opentact-synth` は `#![no_std]`・依存ゼロ・ヒープ確保ゼロで `&[u8]` / `&mut [u8]` スライス上で直接動作し、UART/BLE CRC-16 フレーミング（`FrameDecoder`）や `--target c-header` ファームウェアアセット生成を備えています。
- **リアルタイムエンジン＆メディアパイプライン（C/C++、Unreal Engine、Unity、FFmpeg）：** `opentact_ffi`（`staticlib` / `cdylib`）と [`include/opentact.h`](../../include/opentact.h) をリンクします。
- **Web ブラウザ（`wasm32-unknown-unknown`）：** `crates/opentact-wasm` は外部依存ゼロの **23 KB** `cdylib` ランタイムを提供し、`--target preview` HTML ファイルへ直接埋め込まれます（Web Audio フォールバック付き）。

---

## ワイヤフォーマット概要（ビッグエンディアン、`<= 20 bytes`）

単一マテリアルの `.tact` ペイロードはすべて、パケット分割なしで**単一の Bluetooth Low Energy 4.0 ATT パケット（20 バイト）**に収まります：

1. **固定ヘッダ（`7 bytes`）：**
   - `0x00..0x04`：ASCII マジック `"TACT"`
   - `0x04`：バージョンバイト（`major: u4 | minor: u4`、`v0.1` は `0x01`）
   - `0x05..0x07`：ビッグエンディアン `u16` ケーパビリティビットマスク（`CAP_MECHANICAL`、`CAP_TRANSIENT`、`CAP_THERMAL`）
2. **モジュラー TLV チャンク（`[type: u8][length: u8][value: length bytes]`）：**
   - `0x01` `SURFACE_MECHANICS`（合計 `9 bytes`、必須）：知覚量子化された 7 つの `u8` パラメータ
   - `0x02` `THERMAL`（合計 `4 bytes`、任意）：温度（`0.0..=63.75 °C`、`0.25 °C` 刻み）および熱伝導率
   - `0x03..0xFF`：将来の拡張用予約 — v0.1 デコーダはチェック付き算術により未知の TLV チャンクを安全にスキップします。

完全なバイト単位 RFC と量子化数式については [`docs/SPEC.md`](../SPEC.md) を参照してください。

---

## CLI クイックスタート

ワークスペースのビルドとテスト：

```bash
cargo test --workspace
```

人間が読める `.tact.json` マテリアルを `.tact` バイナリへコンパイル：

```bash
cargo run -p opentact-cli -- compile presets/polished_aluminum.tact.json -o polished_aluminum.tact
```

バイナリをセクションごとに検証（注釈付き Hex ダンプ + 物理値）：

```bash
cargo run -p opentact-cli -- inspect polished_aluminum.tact
```

`.tact` バイナリ（単一マテリアルまたは Timeline）を JSON へデコード：

```bash
cargo run -p opentact-cli -- decode polished_aluminum.tact
```

### 映像タイムライン、3D glTF 2.0、WAV 正規化（v0.3）

マルチマテリアル同期シーン（[`desk_interaction.tact.json`](../../presets/timelines/desk_interaction.tact.json)）をコンパイル＆検証：

```bash
cargo run -p opentact-cli -- compile presets/timelines/desk_interaction.tact.json -o desk_interaction.tact
cargo run -p opentact-cli -- inspect desk_interaction.tact
```

タイムライン全体（または単一マテリアル）を実機テスト向けに **-1.0 dBFS**（ピーク `~0.8913`）へ正規化した 16-bit モノラル WAV へレンダリング：

```bash
cargo run -p opentact-cli -- export desk_interaction.tact --target wav --normalize -o desk_interaction.wav
```

`.tact` マテリアルを glTF 2.0 `EXT_opentact_material` フラグメント（インライン 28 文字 Base64 または外部 `--uri`）としてエクスポート：

```bash
cargo run -p opentact-cli -- export polished_aluminum.tact --target gltf -o polished_aluminum.gltf.json
```

### 実触覚信号のエクスポート（`wav`、`ahap`、`preview`）

16-bit モノラル触覚 `.wav` 波形を合成（初期インパクト + 滑走速度ランプ）：

```bash
cargo run -p opentact-cli -- export polished_aluminum.tact --target wav -o polished_aluminum.wav --duration 2.0 --velocity 0.15
```

`.tact` マテリアルを iOS/macOS 向けの Apple Core Haptics **AHAP v1.0** パターンへ変換：

```bash
cargo run -p opentact-cli -- export coarse_sandpaper.tact --target ahap -o coarse_sandpaper.ahap
```

自己完結型の HTML5 インタラクティブプレビューを生成（任意のブラウザで `file://` 経由で直接開けます；`wasm32-unknown-unknown` 向けにビルド済みなら `opentact-wasm` を埋め込みます）：

```bash
cargo run -p opentact-cli -- export coarse_sandpaper.tact --target preview -o coarse_sandpaper.html
```

### ベアメタル C99 ヘッダ、タイムライン AHAP、組み込みフレーミング（v0.4）

ファイルシステムなしで任意の `.tact` マテリアルまたはタイムラインをファームウェアのフラッシュへ直接埋め込み：

```bash
cargo run -p opentact-cli -- export desk_interaction.tact --target c-header -o desk_interaction.h
```

マルチマテリアルタイムラインシーン全体を Apple Core Haptics **AHAP v1.0** へ直接エクスポート：

```bash
cargo run -p opentact-cli -- export desk_interaction.tact --target ahap -o desk_interaction.ahap
```

`--target preview` 用のオプションである依存ゼロ・**23 KB** WebAssembly エンジンをビルド（`wasm32-unknown-unknown` 導入時）：

```bash
cargo build -p opentact-wasm --target wasm32-unknown-unknown --release
```

---

## 実機ハードウェアでの `.wav` 触覚出力テスト

OpenTact は人間の機械受容器帯域（**10 Hz – 400 Hz**）内に限定して触覚エネルギーを合成するため、専用ラボ機器なしでエクスポート済み `.wav` ファイルを物理的に体感できます：

1. **スピーカーコーン / オーバーイヤーヘッドホン：** エクスポートした `.wav` を適度な音量（最初は 30–40% 程度）で再生し、デスクトップウーファーの中央ダストキャップ／エッジまたはヘッドホン筐体に指先を軽く当ててください。鋭いトランジェントの打鍵感に続き、速度変調された表面の粒子感が伝わります。
2. **PlayStation DualSense（USB オーディオハプティクス）：** DualSense コントローラを USB-C で接続し、再生先として **DualSense Wireless Controller Speaker**（Linux/macOS/Windows のマルチチャンネル音声における ch 3–4、またはボイスコイル対へのモノ/ステレオ出力）を選択すると、`coarse_sandpaper.wav` と `polished_aluminum.wav` の違いを内蔵 VCM アクチュエータで直接体感できます。
3. **ブラウザプレビュー（`--target preview`）：** 生成した `.html` ファイルをデスクトップまたはモバイルの Chrome/Safari/Firefox で直接開き、仮想表面上をドラッグしてリアルタイム速度連動 Web Audio 振動を体験できます（Android では `navigator.vibrate` フォールバック対応）。

---

## C / C++ FFI サンプル

共有ライブラリと静的ライブラリをビルド：

```bash
cargo build --release -p opentact-ffi
```

C/C++ ファームウェアやエンジンプラグインに [`include/opentact.h`](../../include/opentact.h) をインクルードします：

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

## フォーマット別ペイロードサイズ比較

| アセット | フォーマット | 実測サイズ | `.tact` バイナリ比 |
| :--- | :--- | :---: | :---: |
| 単一マテリアル（`coarse_sandpaper`） | **OpenTact `.tact`**（20 B バイナリ） | **20 B** | **1.0x**（BLE 4.0 単一パケット） |
| 単一マテリアル（`coarse_sandpaper`） | OpenTact `.tact.json` | 417 B | 20.9x 大きい |
| 単一マテリアル（`polished_aluminum`） | glTF `EXT_opentact_material` JSON（28文字 Base64） | 356 B | インライン 3D フラグメント |
| 単一マテリアル（`coarse_sandpaper`、2.0 秒） | Apple Core Haptics `.ahap` | 2,195 B | 109.8x 大きい |
| 単一マテリアル（`coarse_sandpaper`、2.0 秒） | PCM 16-bit 44.1 kHz `.wav` | 176,444 B | **8,822x 大きい** |
| **4.0 秒マルチマテリアルシーン（`desk_interaction`）** | **OpenTact Timeline `.tact`**（4材質・14イベント） | **114 B** | **1.0x** |
| 4.0 秒マルチマテリアルシーン（`desk_interaction`） | OpenTact Timeline `.tact.json` | 2,703 B | 23.7x 大きい |
| 4.0 秒マルチマテリアルシーン（`desk_interaction`、4.3 秒） | PCM 16-bit 44.1 kHz `.wav` | 379,304 B | **3,327x 大きい** |
| ブラウザ DSP エンジン（`opentact-wasm`、release） | `wasm32-unknown-unknown` `.wasm` バイナリ | **23 KB** | 外部依存ゼロ、`#![no_std]` |

---

## プリセットサイズ比較（JSON vs `.tact`）

[`presets/`](../../presets) に収録された 6 つの校正済みプリセットでの実測値：

| プリセット | プロファイル | `.tact.json` サイズ | `.tact` バイナリサイズ | 圧縮率 | 削減率 | 1 BLE パケット収容（`<= 20 B`） |
| :--- | :--- | :---: | :---: | :---: | :---: | :---: |
| [`coarse_sandpaper`](../../presets/coarse_sandpaper.tact.json) | フル（力学 + 熱） | 417 B | **20 B** | 20.85x | 95.2% | 可 |
| [`polished_aluminum`](../../presets/polished_aluminum.tact.json) | フル（力学 + 熱） | 423 B | **20 B** | 21.15x | 95.3% | 可 |
| [`oak_wood`](../../presets/oak_wood.tact.json) | フル（力学 + 熱） | 426 B | **20 B** | 21.30x | 95.3% | 可 |
| [`soft_rubber`](../../presets/soft_rubber.tact.json) | フル（力学 + 熱） | 421 B | **20 B** | 21.05x | 95.2% | 可 |
| [`mechanical_switch`](../../presets/mechanical_switch.tact.json) | 力学のみ（熱なし） | 361 B | **16 B** | 22.56x | 95.6% | 可（残り `4 B`） |
| [`denim_fabric`](../../presets/denim_fabric.tact.json) | フル（力学 + 熱） | 426 B | **20 B** | 21.30x | 95.3% | 可 |

---

## ベアメタル C99 リファレンスファームウェア（`examples/c_embedded`）

UART CRC-16 フレーミング（`TactFrameDecoder`）、フラッシュ常駐 `.h` アセット読み込み（`--target c-header`）、リアルタイムタイムライン＆ライブタッチ合成を実証する `malloc` ゼロの C99 リファレンスファームウェアをビルド＆実行します：

```bash
make -C examples/c_embedded run
```

---

## モジュラーガバナンス＆コントリビューション

OpenTact は Linux カーネル型のサブシステムメンテナモデルを採用しています（[`.github/CODEOWNERS`](../../.github/CODEOWNERS)）：

| セクタ | パス | メンテナ / ルール |
| :--- | :--- | :--- |
| プロトコル RFC | [`docs/SPEC.md`](../SPEC.md) | `@opentact/spec-editors`（`CC-BY-4.0`） |
| コアコーデック＆フレーミング | [`crates/opentact-core/`](../../crates/opentact-core) | `@opentact/core-maintainers`（`#![no_std]`、`#![forbid(unsafe_code)]`、依存 0） |
| 物理 DSP エンジン | [`crates/opentact-synth/`](../../crates/opentact-synth) | `@opentact/dsp-maintainers`（`#![no_std]`、`#![forbid(unsafe_code)]`、外部依存 0） |
| C99 ABI＆ヘッダ | [`crates/opentact-ffi/`](../../crates/opentact-ffi)、[`include/opentact.h`](../../include/opentact.h) | `@opentact/ffi-maintainers` |
| WebAssembly ランタイム | [`crates/opentact-wasm/`](../../crates/opentact-wasm) | `@opentact/wasm-maintainers` |
| CLI＆エクスポータ | [`crates/opentact-cli/`](../../crates/opentact-cli) | `@opentact/cli-maintainers` |
| プリセット＆サンプル | [`presets/`](../../presets)、[`examples/`](../../examples) | `@opentact/presets-maintainers` |

PR やセキュリティ報告を提出する前に [`CONTRIBUTING.md`](../../CONTRIBUTING.md) と [`SECURITY.md`](../../SECURITY.md) をご確認ください。

---

## ライセンス

- **コード**（`crates/`、`include/`、`examples/`）：**MIT OR Apache-2.0** デュアルライセンス（[`LICENSE-MIT`](../../LICENSE-MIT)、[`LICENSE-APACHE`](../../LICENSE-APACHE)）。
- **プロトコル仕様**（`docs/SPEC.md`）：**CC-BY-4.0** ライセンス（[`docs/LICENSE-SPEC.md`](../LICENSE-SPEC.md)）。
