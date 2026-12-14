# OpenTact (`.tact`)

**स्पर्श सामग्री के लिए एक अल्ट्रा-लाइटवेट, हार्डवेयर-स्वतंत्र, भौतिकी-आधारित बाइनरी माइक्रो-फ़ॉर्मेट — "स्पर्श के लिए MIDI / glTF"।**

[![License: MIT OR Apache-2.0](https://img.shields.io/badge/License-MIT%20OR%20Apache--2.0-blue.svg)](../../LICENSE-MIT)
[![Spec: CC-BY-4.0](https://img.shields.io/badge/Spec-CC--BY--4.0-lightgrey.svg)](../LICENSE-SPEC.md)
[![Protocol Version](https://img.shields.io/badge/Protocol-v0.5-informational.svg)](../SPEC.md)
[![Core](https://img.shields.io/badge/opentact--core-%23!%5Bno__std%5D%20%7C%200%20deps-brightgreen.svg)](../../crates/opentact-core/Cargo.toml)
[![C99 ABI](https://img.shields.io/badge/FFI-C99%20Zero--Malloc-orange.svg)](../../include/opentact.h)
[![WASM](https://img.shields.io/badge/WASM-wasm32%20no__std%20%7C%2023%20KB-purple.svg)](../../crates/opentact-wasm/Cargo.toml)

[English](../../README.md) | [简体中文](README.zh-CN.md) | [Español](README.es.md) | [Português](README.pt-BR.md) | [日本語](README.ja.md) | [Deutsch](README.de.md) | [Français](README.fr.md) | [한국어](README.ko.md) | [Русский](README.ru.md) | **हिन्दी**

---

## OpenTact क्यों?

पारंपरिक हैप्टिक पाइपलाइन संवेदनाओं को भारी, एक्ट्यूएटर-विशिष्ट ऑडियो वेवफ़ॉर्म (`.wav` / PCM) या निश्चित कीफ़्रेम टाइमलाइन में बेक कर देती हैं। ये एसेट्स:
- उपयोगकर्ता के **संपर्क वेग, सामान्य बल या सतह की वक्रता** के अनुसार गतिशील रूप से अनुकूलित नहीं हो पाते;
- अलग-अलग एक्ट्यूएटर हार्डवेयर (LRA, VCM, ERM, पीज़ोइलेक्ट्रिक, अल्ट्रासोनिक, या थर्मल पेल्टियर तत्व) के बीच काम नहीं करते;
- **सिंगल-पैकेट BLE स्ट्रीमिंग** या रीयल-टाइम XR / प्रोस्थेटिक बसों के लिए बहुत बड़े होते हैं।

**OpenTact (`.tact`)** प्री-रेंडर्ड वेवफ़ॉर्म के बजाय **कॉम्पैक्ट अवधारणात्मक भौतिकी (perceptual physics)** को एन्कोड करके इसे हल करता है:
- `roughness`, `grain_density`, `friction`, `stiffness`, `damping`, `transient_impact`, `resonant_freq_hz`
- वैकल्पिक `thermal` गुण (`temperature_c`, `conductivity`)

कोई भी 3D इंजन, वीडियो पाइपलाइन, ब्राउज़र या एम्बेडेड प्रोस्थेटिक कंट्रोलर नैनोसेकंड में **16–20 बाइट `.tact` पेलोड** को डिकोड करता है और अपने स्वयं के एक्ट्यूएटर भौतिकी व इंटरैक्शन गति के अनुरूप रीयल-टाइम स्पर्श फ़ीडबैक संश्लेषित करता है।

---

## आर्किटेक्चर

OpenTact को अधिकतम पोर्टेबिलिटी के लिए एक मॉड्यूलर Cargo वर्कस्पेस के रूप में डिज़ाइन किया गया है:

```text
opentact/
├── docs/SPEC.md              # मानक OpenTact v0.5 बाइनरी प्रोटोकॉल RFC (CC-BY-4.0)
├── include/opentact.h        # स्टैंडअलोन C99/C++ FFI हेडर (कोडेक, सिंथ, टाइमलाइन, फ़्रेमिंग)
├── examples/c_embedded/      # बेयर-मेटल C99 रेफ़रेंस फ़र्मवेयर (शून्य malloc/free)
├── presets/                  # कैलिब्रेटेड रेफ़रेंस .tact.json सामग्री व टाइमलाइन
└── crates/
    ├── opentact-core/        # #![no_std], 0 बाहरी निर्भरता, 0 हीप आवंटन, #![forbid(unsafe_code)]
    ├── opentact-synth/       # #![no_std], 0 बाहरी निर्भरता, नियतात्मक 10–400 Hz टैक्टाइल DSP
    ├── opentact-wasm/        # wasm32 पर #![no_std], 0 बाहरी निर्भरता, स्टैटिक एटॉमिक WASM इंजन
    ├── opentact-ffi/         # C/C++, Unreal, Unity, FFmpeg के लिए पतला C ABI (staticlib + cdylib)
    └── opentact-cli/         # नेटिव `opentact` CLI (compile, decode, inspect, export)
```

### लक्षित प्लेटफ़ॉर्म
- **माइक्रोकंट्रोलर और प्रोस्थेटिक्स (ESP32, STM32, nRF52):** `opentact-core` और `opentact-synth` `#![no_std]`, शून्य निर्भरता और शून्य हीप आवंटन के साथ सीधे `&[u8]` / `&mut [u8]` स्लाइस पर चलते हैं, जिसमें UART/BLE CRC-16 वायर फ़्रेमिंग (`FrameDecoder`) और `--target c-header` फ़र्मवेयर एसेट जनरेशन शामिल हैं।
- **रीयल-टाइम इंजन और मीडिया पाइपलाइन (C/C++, Unreal Engine, Unity, FFmpeg):** [`include/opentact.h`](../../include/opentact.h) के साथ `opentact_ffi` (`staticlib` / `cdylib`) को लिंक करें।
- **वेब ब्राउज़र (`wasm32-unknown-unknown`):** `crates/opentact-wasm` बिना किसी निर्भरता वाला **23 KB** का `cdylib` रनटाइम प्रदान करता है जो सीधे `--target preview` HTML फ़ाइलों में एम्बेड होता है (स्वचालित Web Audio फ़ॉलबैक के साथ)।

---

## वायर फ़ॉर्मेट अवलोकन (Big-Endian, `<= 20 bytes`)

प्रत्येक सिंगल-मटेरियल `.tact` पेलोड बिना किसी फ़्रैगमेंटेशन के **एकल Bluetooth Low Energy 4.0 ATT पैकेट (20 बाइट)** में समा जाता है:

1. **निश्चित हेडर (`7 bytes`):**
   - `0x00..0x04`: ASCII मैजिक `"TACT"`
   - `0x04`: वर्ज़न बाइट (`major: u4 | minor: u4`, `v0.1` के लिए `0x01`)
   - `0x05..0x07`: Big-endian `u16` कैपेबिलिटी बिटमास्क (`CAP_MECHANICAL`, `CAP_TRANSIENT`, `CAP_THERMAL`)
2. **मॉड्यूलर TLV चंक्स (`[type: u8][length: u8][value: length bytes]`):**
   - `0x01` `SURFACE_MECHANICS` (कुल `9 bytes`, अनिवार्य): 7 अवधारणात्मक रूप से क्वांटाइज़ किए गए `u8` पैरामीटर
   - `0x02` `THERMAL` (कुल `4 bytes`, वैकल्पिक): तापमान (`0.25 °C` चरणों में `0.0..=63.75 °C`) और तापीय चालकता
   - `0x03..0xFF`: भविष्य के विस्तार के लिए आरक्षित — v0.1 डिकोडर जांचे गए अंकगणित (checked arithmetic) का उपयोग करके अज्ञात TLV चंक्स को सुरक्षित रूप से छोड़ देते हैं।

पूर्ण बाइट-दर-बाइट RFC और क्वांटाइज़ेशन समीकरणों के लिए [`docs/SPEC.md`](../SPEC.md) देखें।

---

## CLI त्वरित प्रारंभ

वर्कस्पेस बिल्ड और टेस्ट करें:

```bash
cargo test --workspace
```

पठनीय `.tact.json` सामग्री को `.tact` बाइनरी में कंपाइल करें:

```bash
cargo run -p opentact-cli -- compile presets/polished_aluminum.tact.json -o polished_aluminum.tact
```

बाइनरी का सेक्शन-दर-सेक्शन निरीक्षण करें (एनोटेटेड हेक्स डंप + भौतिक मान):

```bash
cargo run -p opentact-cli -- inspect polished_aluminum.tact
```

`.tact` बाइनरी (सिंगल मटेरियल या Timeline) को वापस JSON में डिकोड करें:

```bash
cargo run -p opentact-cli -- decode polished_aluminum.tact
```

### वीडियो टाइमलाइन, 3D glTF 2.0 और WAV नॉर्मलाइज़ेशन (v0.3)

मल्टी-मटेरियल सिंक्रोनाइज़्ड सीन ([`desk_interaction.tact.json`](../../presets/timelines/desk_interaction.tact.json)) कंपाइल और इंस्पेक्ट करें:

```bash
cargo run -p opentact-cli -- compile presets/timelines/desk_interaction.tact.json -o desk_interaction.tact
cargo run -p opentact-cli -- inspect desk_interaction.tact
```

भौतिक परीक्षण के लिए पूर्ण टाइमलाइन (या सिंगल मटेरियल) को **-1.0 dBFS** (`~0.8913` पीक) पर नॉर्मलाइज़ किए गए 16-बिट मोनो WAV में रेंडर करें:

```bash
cargo run -p opentact-cli -- export desk_interaction.tact --target wav --normalize -o desk_interaction.wav
```

`.tact` सामग्री को glTF 2.0 `EXT_opentact_material` फ़्रैगमेंट (इनलाइन 28-अक्षर Base64 या बाहरी `--uri`) के रूप में एक्सपोर्ट करें:

```bash
cargo run -p opentact-cli -- export polished_aluminum.tact --target gltf -o polished_aluminum.gltf.json
```

### वास्तविक स्पर्श सिग्नल एक्सपोर्ट करना (`wav`, `ahap`, `preview`)

16-बिट मोनो टैक्टाइल `.wav` वेवफ़ॉर्म संश्लेषित करें (प्रारंभिक इम्पैक्ट + स्लाइड वेग रैंप):

```bash
cargo run -p opentact-cli -- export polished_aluminum.tact --target wav -o polished_aluminum.wav --duration 2.0 --velocity 0.15
```

iOS/macOS के लिए `.tact` सामग्री को Apple Core Haptics **AHAP v1.0** पैटर्न में बदलें:

```bash
cargo run -p opentact-cli -- export coarse_sandpaper.tact --target ahap -o coarse_sandpaper.ahap
```

एक स्व-निहित HTML5 इंटरैक्टिव प्रीव्यू जनरेट करें (किसी भी ब्राउज़र में `file://` के माध्यम से सीधे खोलें; यदि `wasm32-unknown-unknown` के लिए बिल्ड है तो `opentact-wasm` एम्बेड होता है):

```bash
cargo run -p opentact-cli -- export coarse_sandpaper.tact --target preview -o coarse_sandpaper.html
```

### बेयर-मेटल C99 हेडर, टाइमलाइन AHAP और एम्बेडेड फ़्रेमिंग (v0.4)

बिना फ़ाइलसिस्टम के किसी भी `.tact` सामग्री या टाइमलाइन को सीधे फ़र्मवेयर फ़्लैश में एम्बेड करें:

```bash
cargo run -p opentact-cli -- export desk_interaction.tact --target c-header -o desk_interaction.h
```

संपूर्ण मल्टी-मटेरियल टाइमलाइन सीन को सीधे Apple Core Haptics **AHAP v1.0** में एक्सपोर्ट करें:

```bash
cargo run -p opentact-cli -- export desk_interaction.tact --target ahap -o desk_interaction.ahap
```

`--target preview` के लिए वैकल्पिक शून्य-निर्भरता **23 KB** WebAssembly इंजन बिल्ड करें (जब `wasm32-unknown-unknown` इंस्टॉल हो):

```bash
cargo build -p opentact-wasm --target wasm32-unknown-unknown --release
```

---

## वास्तविक हार्डवेयर पर `.wav` स्पर्श आउटपुट का परीक्षण

चूँकि OpenTact विशेष रूप से मानव मैकेनोरिसेप्टर बैंड (**10 Hz – 400 Hz**) के भीतर ही स्पर्श ऊर्जा संश्लेषित करता है, इसलिए एक्सपोर्ट की गई `.wav` फ़ाइलों को बिना किसी विशेष लैब उपकरण के सीधे महसूस किया जा सकता है:

1. **स्पीकर कोन / ओवर-ईयर हेडफ़ोन ड्राइवर:** एक्सपोर्ट की गई `.wav` को मध्यम वॉल्यूम (लगभग 30–40% से शुरू करें) पर चलाएं और अपनी उंगली की नोक को डेस्कटॉप वूफ़र के बाहरी डस्ट कैप/सराउंड या ओवर-ईयर हेडफ़ोन के ईयरकप पर हल्के से रखें। आप वेग के अनुसार बदलती सतह की बनावट के साथ स्पष्ट क्षणिक आघात महसूस करेंगे।
2. **PlayStation DualSense (USB ऑडियो हैप्टिक्स):** USB-C से DualSense कंट्रोलर कनेक्ट करें और आउटपुट के रूप में **DualSense Wireless Controller Speaker** (Linux/macOS/Windows मल्टी-चैनल ऑडियो पर चैनल 3–4 या वॉइस-कॉइल चैनल जोड़ियों पर मानक मोनो/स्टीरियो रूटिंग) चुनें ताकि आप अपने हाथों में सीधे `coarse_sandpaper.wav` बनाम `polished_aluminum.wav` का अंतर महसूस कर सकें।
3. **ब्राउज़र प्रीव्यू (`--target preview`):** डेस्कटॉप या मोबाइल Chrome/Safari/Firefox में जनरेट की गई `.html` फ़ाइल खोलें और वर्चुअल सतह पर ड्रैग करके रीयल-टाइम वेग-युग्मित Web Audio कंपन महसूस करें (Android पर स्वचालित `navigator.vibrate` फ़ॉलबैक के साथ)।

---

## C / C++ FFI उदाहरण

शेयर्ड और स्टैटिक लाइब्रेरी बिल्ड करें:

```bash
cargo build --release -p opentact-ffi
```

अपने C/C++ फ़र्मवेयर या इंजन प्लगइन में [`include/opentact.h`](../../include/opentact.h) शामिल करें:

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

## क्रॉस-फ़ॉर्मेट पेलोड आकार तुलना

| एसेट | फ़ॉर्मेट | मापा गया आकार | `.tact` बाइनरी की तुलना में |
| :--- | :--- | :---: | :---: |
| सिंगल मटेरियल (`coarse_sandpaper`) | **OpenTact `.tact`** (20 B बाइनरी) | **20 B** | **1.0x** (BLE 4.0 सिंगल पैकेट) |
| सिंगल मटेरियल (`coarse_sandpaper`) | OpenTact `.tact.json` | 417 B | 20.9x बड़ा |
| सिंगल मटेरियल (`polished_aluminum`) | glTF `EXT_opentact_material` JSON (28-अक्षर Base64) | 356 B | इनलाइन 3D फ़्रैगमेंट |
| सिंगल मटेरियल (`coarse_sandpaper`, 2.0 s) | Apple Core Haptics `.ahap` | 2,195 B | 109.8x बड़ा |
| सिंगल मटेरियल (`coarse_sandpaper`, 2.0 s) | PCM 16-bit 44.1 kHz `.wav` | 176,444 B | **8,822x बड़ा** |
| **4.0 s मल्टी-मटेरियल सीन (`desk_interaction`)** | **OpenTact Timeline `.tact`** (4 सामग्री, 14 इवेंट्स) | **114 B** | **1.0x** |
| 4.0 s मल्टी-मटेरियल सीन (`desk_interaction`) | OpenTact Timeline `.tact.json` | 2,703 B | 23.7x बड़ा |
| 4.0 s मल्टी-मटेरियल सीन (`desk_interaction`, 4.3 s) | PCM 16-bit 44.1 kHz `.wav` | 379,304 B | **3,327x बड़ा** |
| ब्राउज़र DSP इंजन (`opentact-wasm`, release) | `wasm32-unknown-unknown` `.wasm` बाइनरी | **23 KB** | 0 बाहरी निर्भरता, `#![no_std]` |

---

## प्रीसेट आकार तुलना (JSON बनाम `.tact`)

[`presets/`](../../presets) में स्थित 6 कैलिब्रेटेड प्रीसेट पर सीधे मापा गया:

| प्रीसेट | प्रोफ़ाइल | `.tact.json` आकार | `.tact` बाइनरी आकार | संपीड़न अनुपात | आकार में कमी | 1 BLE पैकेट (`<= 20 B`) में फिट |
| :--- | :--- | :---: | :---: | :---: | :---: | :---: |
| [`coarse_sandpaper`](../../presets/coarse_sandpaper.tact.json) | पूर्ण (यांत्रिक + तापीय) | 417 B | **20 B** | 20.85x | 95.2% | हाँ |
| [`polished_aluminum`](../../presets/polished_aluminum.tact.json) | पूर्ण (यांत्रिक + तापीय) | 423 B | **20 B** | 21.15x | 95.3% | हाँ |
| [`oak_wood`](../../presets/oak_wood.tact.json) | पूर्ण (यांत्रिक + तापीय) | 426 B | **20 B** | 21.30x | 95.3% | हाँ |
| [`soft_rubber`](../../presets/soft_rubber.tact.json) | पूर्ण (यांत्रिक + तापीय) | 421 B | **20 B** | 21.05x | 95.2% | हाँ |
| [`mechanical_switch`](../../presets/mechanical_switch.tact.json) | केवल यांत्रिक (तापीय रहित) | 361 B | **16 B** | 22.56x | 95.6% | हाँ (`4 B` शेष) |
| [`denim_fabric`](../../presets/denim_fabric.tact.json) | पूर्ण (यांत्रिक + तापीय) | 426 B | **20 B** | 21.30x | 95.3% | हाँ |

---

## बेयर-मेटल C99 रेफ़रेंस फ़र्मवेयर (`examples/c_embedded`)

UART CRC-16 फ़्रेमिंग (`TactFrameDecoder`), फ़्लैश-रेज़िडेंट `.h` एसेट लोडिंग (`--target c-header`), और रीयल-टाइम टाइमलाइन व लाइव टच संश्लेषण को प्रदर्शित करने वाले शून्य-`malloc` C99 रेफ़रेंस फ़र्मवेयर को बिल्ड और रन करें:

```bash
make -C examples/c_embedded run
```

---

## मॉड्यूलर गवर्नेंस और योगदान

OpenTact Linux-शैली के सबसिस्टम मेंटेनरशिप मॉडल का उपयोग करता है ([`.github/CODEOWNERS`](../../.github/CODEOWNERS)):

| सेक्टर | पथ | मेंटेनर / नियम |
| :--- | :--- | :--- |
| प्रोटोकॉल RFC | [`docs/SPEC.md`](../SPEC.md) | `@opentact/spec-editors` (`CC-BY-4.0`) |
| कोर कोडेक और फ़्रेमिंग | [`crates/opentact-core/`](../../crates/opentact-core) | `@opentact/core-maintainers` (`#![no_std]`, `#![forbid(unsafe_code)]`, 0 deps) |
| भौतिक DSP इंजन | [`crates/opentact-synth/`](../../crates/opentact-synth) | `@opentact/dsp-maintainers` (`#![no_std]`, `#![forbid(unsafe_code)]`, 0 बाहरी deps) |
| C99 ABI और हेडर | [`crates/opentact-ffi/`](../../crates/opentact-ffi), [`include/opentact.h`](../../include/opentact.h) | `@opentact/ffi-maintainers` |
| WebAssembly रनटाइम | [`crates/opentact-wasm/`](../../crates/opentact-wasm) | `@opentact/wasm-maintainers` |
| CLI और एक्सपोर्टर्स | [`crates/opentact-cli/`](../../crates/opentact-cli) | `@opentact/cli-maintainers` |
| प्रीसेट और उदाहरण | [`presets/`](../../presets), [`examples/`](../../examples) | `@opentact/presets-maintainers` |

PR या सुरक्षा रिपोर्ट सबमिट करने से पहले [`CONTRIBUTING.md`](../../CONTRIBUTING.md) और [`SECURITY.md`](../../SECURITY.md) पढ़ें।

---

## लाइसेंस

- **कोड** (`crates/`, `include/`, `examples/`): **MIT OR Apache-2.0** के तहत दोहरा लाइसेंस ([`LICENSE-MIT`](../../LICENSE-MIT), [`LICENSE-APACHE`](../../LICENSE-APACHE))।
- **प्रोटोकॉल विनिर्देश** (`docs/SPEC.md`): **CC-BY-4.0** के तहत लाइसेंस प्राप्त ([`docs/LICENSE-SPEC.md`](../LICENSE-SPEC.md))।
