# OpenTact (`.tact`)

**Un micro-format binaire ultraléger, indépendant du matériel et fondé sur la physique pour les matériaux tactiles — le « MIDI / glTF du toucher ».**

[![License: MIT OR Apache-2.0](https://img.shields.io/badge/License-MIT%20OR%20Apache--2.0-blue.svg)](../../LICENSE-MIT)
[![Spec: CC-BY-4.0](https://img.shields.io/badge/Spec-CC--BY--4.0-lightgrey.svg)](../LICENSE-SPEC.md)
[![Protocol Version](https://img.shields.io/badge/Protocol-v0.5-informational.svg)](../SPEC.md)
[![Core](https://img.shields.io/badge/opentact--core-%23!%5Bno__std%5D%20%7C%200%20deps-brightgreen.svg)](../../crates/opentact-core/Cargo.toml)
[![C99 ABI](https://img.shields.io/badge/FFI-C99%20Zero--Malloc-orange.svg)](../../include/opentact.h)
[![WASM](https://img.shields.io/badge/WASM-wasm32%20no__std%20%7C%2023%20KB-purple.svg)](../../crates/opentact-wasm/Cargo.toml)

[English](../../README.md) | [简体中文](README.zh-CN.md) | [Español](README.es.md) | [Português](README.pt-BR.md) | [日本語](README.ja.md) | [Deutsch](README.de.md) | **Français** | [한국어](README.ko.md) | [Русский](README.ru.md) | [हिन्दी](README.hi.md)

---

## Pourquoi OpenTact ?

Les chaînes haptiques classiques figent les sensations dans de lourdes formes d'onde audio propres à un actionneur (`.wav` / PCM) ou des timelines à images clés fixes. Ces fichiers :
- ne s'adaptent pas dynamiquement à la **vitesse de contact, à la force normale ni à la courbure de la surface** ;
- ne sont pas portables d'un matériel d'actionneur à un autre (LRA, VCM, ERM, piézoélectrique, ultrasons ou éléments thermiques Peltier) ;
- sont de plusieurs ordres de grandeur trop volumineux pour le **streaming BLE en paquet unique** ou les bus XR/prothétiques temps réel.

**OpenTact (`.tact`)** résout ce problème en encodant une **physique perceptuelle compacte** plutôt que des formes d'onde pré-calculées :
- `roughness`, `grain_density`, `friction`, `stiffness`, `damping`, `transient_impact`, `resonant_freq_hz`
- Propriétés `thermal` optionnelles (`temperature_c`, `conductivity`)

N'importe quel moteur 3D, pipeline vidéo, navigateur ou contrôleur de prothèse embarqué décode une **charge utile `.tact` de 16–20 octets** en quelques nanosecondes et synthétise en temps réel un retour tactile adapté à la physique de son propre actionneur et à la vitesse d'interaction.

---

## Architecture

OpenTact est structuré comme un workspace Cargo modulaire conçu pour une portabilité maximale :

```text
opentact/
├── docs/SPEC.md              # RFC normative du protocole binaire OpenTact v0.5 (CC-BY-4.0)
├── include/opentact.h        # En-tête FFI autonome C99/C++ (codec, synth, timeline, framing)
├── examples/c_embedded/      # Firmware de référence C99 bare-metal (zéro malloc/free)
├── presets/                  # Matériaux et timelines de référence calibrés (.tact.json)
└── crates/
    ├── opentact-core/        # #![no_std], 0 dép. externe, 0 alloc. tas, #![forbid(unsafe_code)]
    ├── opentact-synth/       # #![no_std], 0 dép. externe, DSP tactile déterministe 10-400 Hz
    ├── opentact-wasm/        # #![no_std] sur wasm32, 0 dép. externe, moteur WASM atomique statique
    ├── opentact-ffi/         # ABI C fine (staticlib + cdylib) pour C/C++, Unreal, Unity, FFmpeg
    └── opentact-cli/         # CLI native `opentact` (compile, decode, inspect, export)
```

### Plateformes cibles
- **Microcontrôleurs & Prothèses (ESP32, STM32, nRF52) :** `opentact-core` et `opentact-synth` compilent en `#![no_std]`, zéro dépendance et zéro allocation sur le tas directement sur des tranches `&[u8]` / `&mut [u8]`, avec trame UART/BLE CRC-16 (`FrameDecoder`) et génération d'assets firmware `--target c-header`.
- **Moteurs temps réel & Pipelines multimédias (C/C++, Unreal Engine, Unity, FFmpeg) :** Liez `opentact_ffi` (`staticlib` / `cdylib`) avec [`include/opentact.h`](../../include/opentact.h).
- **Navigateurs Web (`wasm32-unknown-unknown`) :** `crates/opentact-wasm` fournit un runtime `cdylib` de **23 KB** sans aucune dépendance, embarqué directement dans les fichiers HTML `--target preview` (avec repli automatique Web Audio).

---

## Aperçu du format binaire (Big-Endian, `<= 20 bytes`)

Chaque charge utile `.tact` mono-matériau tient dans un **unique paquet ATT Bluetooth Low Energy 4.0 (20 octets)** sans fragmentation :

1. **En-tête fixe (`7 bytes`) :**
   - `0x00..0x04` : Magique ASCII `"TACT"`
   - `0x04` : Octet de version (`major: u4 | minor: u4`, `0x01` pour `v0.1`)
   - `0x05..0x07` : Masque de bits de capacités `u16` big-endian (`CAP_MECHANICAL`, `CAP_TRANSIENT`, `CAP_THERMAL`)
2. **Blocs TLV modulaires (`[type: u8][length: u8][value: length bytes]`) :**
   - `0x01` `SURFACE_MECHANICS` (`9 bytes` au total, obligatoire) : 7 paramètres `u8` quantifiés perceptuellement
   - `0x02` `THERMAL` (`4 bytes` au total, optionnel) : température (`0.0..=63.75 °C` par pas de `0.25 °C`) et conductivité thermique
   - `0x03..0xFF` : Réservés aux extensions futures — les décodeurs v0.1 ignorent en toute sécurité les blocs TLV inconnus grâce à une arithmétique vérifiée.

Consultez [`docs/SPEC.md`](../SPEC.md) pour la RFC octet par octet complète et les équations de quantification.

---

## Démarrage rapide avec la CLI

Compiler et tester le workspace :

```bash
cargo test --workspace
```

Compiler un matériau `.tact.json` lisible en binaire `.tact` :

```bash
cargo run -p opentact-cli -- compile presets/polished_aluminum.tact.json -o polished_aluminum.tact
```

Inspecter le binaire section par section (dump hexadécimal annoté + grandeurs physiques) :

```bash
cargo run -p opentact-cli -- inspect polished_aluminum.tact
```

Décoder un binaire `.tact` (matériau unique ou Timeline) vers JSON :

```bash
cargo run -p opentact-cli -- decode polished_aluminum.tact
```

### Timeline vidéo, glTF 2.0 3D et normalisation WAV (v0.3)

Compiler et inspecter une scène synchronisée multi-matériaux ([`desk_interaction.tact.json`](../../presets/timelines/desk_interaction.tact.json)) :

```bash
cargo run -p opentact-cli -- compile presets/timelines/desk_interaction.tact.json -o desk_interaction.tact
cargo run -p opentact-cli -- inspect desk_interaction.tact
```

Rendre une Timeline complète (ou un matériau unique) en WAV mono 16 bits normalisé à **-1.0 dBFS** (crête `~0.8913`) pour les tests physiques :

```bash
cargo run -p opentact-cli -- export desk_interaction.tact --target wav --normalize -o desk_interaction.wav
```

Exporter un matériau `.tact` sous forme de fragment glTF 2.0 `EXT_opentact_material` (Base64 intégré de 28 caractères ou `--uri` externe) :

```bash
cargo run -p opentact-cli -- export polished_aluminum.tact --target gltf -o polished_aluminum.gltf.json
```

### Export de signaux tactiles réels (`wav`, `ahap`, `preview`)

Synthétiser une forme d'onde tactile `.wav` mono 16 bits (impact initial + rampe de vitesse de glissement) :

```bash
cargo run -p opentact-cli -- export polished_aluminum.tact --target wav -o polished_aluminum.wav --duration 2.0 --velocity 0.15
```

Convertir un matériau `.tact` en motif Apple Core Haptics **AHAP v1.0** pour iOS/macOS :

```bash
cargo run -p opentact-cli -- export coarse_sandpaper.tact --target ahap -o coarse_sandpaper.ahap
```

Générer un aperçu interactif HTML5 autonome (à ouvrir directement via `file://` dans n'importe quel navigateur ; embarque `opentact-wasm` s'il est compilé pour `wasm32-unknown-unknown`) :

```bash
cargo run -p opentact-cli -- export coarse_sandpaper.tact --target preview -o coarse_sandpaper.html
```

### En-tête C99 bare-metal, AHAP de Timeline et trames embarquées (v0.4)

Intégrer n'importe quel matériau ou Timeline `.tact` directement dans la mémoire flash du firmware sans système de fichiers :

```bash
cargo run -p opentact-cli -- export desk_interaction.tact --target c-header -o desk_interaction.h
```

Exporter une scène Timeline multi-matériaux complète directement vers Apple Core Haptics **AHAP v1.0** :

```bash
cargo run -p opentact-cli -- export desk_interaction.tact --target ahap -o desk_interaction.ahap
```

Compiler le moteur WebAssembly optionnel de **23 KB** sans dépendances (lorsque `wasm32-unknown-unknown` est installé) pour `--target preview` :

```bash
cargo build -p opentact-wasm --target wasm32-unknown-unknown --release
```

---

## Tester la sortie tactile `.wav` sur du matériel réel

Parce qu'OpenTact synthétise l'énergie tactile strictement dans la bande des mécanorécepteurs humains (**10 Hz – 400 Hz**), les fichiers `.wav` exportés peuvent être ressentis physiquement sans équipement de laboratoire spécialisé :

1. **Membrane de haut-parleur / transducteur de casque circum-aural :** Lisez le `.wav` exporté à volume modéré (commencez vers 30–40%) tout en posant légèrement le bout du doigt sur le cache-noyau/suspension d'un woofer de bureau ou sur la coque d'un casque. Vous ressentirez l'impact transitoire net suivi du grain de surface modulé par la vitesse.
2. **PlayStation DualSense (Haptique audio USB) :** Branchez une manette DualSense en USB-C et sélectionnez **DualSense Wireless Controller Speaker** (canaux 3–4 en audio multicanal sous Linux/macOS/Windows ou routage mono/stéréo standard sur les paires de bobines mobiles) comme sortie de lecture pour comparer `coarse_sandpaper.wav` et `polished_aluminum.wav` directement dans vos mains via les actionneurs VCM internes.
3. **Aperçu navigateur (`--target preview`) :** Ouvrez directement le fichier `.html` généré dans Chrome/Safari/Firefox sur ordinateur ou mobile et faites glisser sur la surface virtuelle pour ressentir une vibration Web Audio couplée à la vitesse en temps réel (avec repli automatique `navigator.vibrate` sur Android).

---

## Exemple FFI en C / C++

Compilez les bibliothèques partagée et statique :

```bash
cargo build --release -p opentact-ffi
```

Incluez [`include/opentact.h`](../../include/opentact.h) dans votre firmware C/C++ ou plugin de moteur :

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

## Comparaison de taille multi-formats

| Ressource | Format | Taille mesurée | vs Binaire `.tact` |
| :--- | :--- | :---: | :---: |
| Matériau unique (`coarse_sandpaper`) | **OpenTact `.tact`** (binaire 20 B) | **20 B** | **1.0x** (1 paquet BLE 4.0) |
| Matériau unique (`coarse_sandpaper`) | OpenTact `.tact.json` | 417 B | 20.9x plus grand |
| Matériau unique (`polished_aluminum`) | glTF `EXT_opentact_material` JSON (Base64 28 car.) | 356 B | Fragment 3D en ligne |
| Matériau unique (`coarse_sandpaper`, 2.0 s) | Apple Core Haptics `.ahap` | 2,195 B | 109.8x plus grand |
| Matériau unique (`coarse_sandpaper`, 2.0 s) | PCM 16-bit 44.1 kHz `.wav` | 176,444 B | **8,822x plus grand** |
| **Scène multi-matériaux 4.0 s (`desk_interaction`)** | **OpenTact Timeline `.tact`** (4 matériaux, 14 événements) | **114 B** | **1.0x** |
| Scène multi-matériaux 4.0 s (`desk_interaction`) | OpenTact Timeline `.tact.json` | 2,703 B | 23.7x plus grand |
| Scène multi-matériaux 4.0 s (`desk_interaction`, 4.3 s) | PCM 16-bit 44.1 kHz `.wav` | 379,304 B | **3,327x plus grand** |
| Moteur DSP navigateur (`opentact-wasm`, release) | Binaire `.wasm` (`wasm32-unknown-unknown`) | **23 KB** | Zéro dép. externe, `#![no_std]` |

---

## Comparaison de taille des presets (JSON vs `.tact`)

Mesuré directement sur les 6 presets calibrés dans [`presets/`](../../presets) :

| Preset | Profil | Taille `.tact.json` | Taille binaire `.tact` | Taux de compression | Réduction | Tient dans 1 paquet BLE (`<= 20 B`) |
| :--- | :--- | :---: | :---: | :---: | :---: | :---: |
| [`coarse_sandpaper`](../../presets/coarse_sandpaper.tact.json) | Complet (Mécanique + Thermique) | 417 B | **20 B** | 20.85x | 95.2% | Oui |
| [`polished_aluminum`](../../presets/polished_aluminum.tact.json) | Complet (Mécanique + Thermique) | 423 B | **20 B** | 21.15x | 95.3% | Oui |
| [`oak_wood`](../../presets/oak_wood.tact.json) | Complet (Mécanique + Thermique) | 426 B | **20 B** | 21.30x | 95.3% | Oui |
| [`soft_rubber`](../../presets/soft_rubber.tact.json) | Complet (Mécanique + Thermique) | 421 B | **20 B** | 21.05x | 95.2% | Oui |
| [`mechanical_switch`](../../presets/mechanical_switch.tact.json) | Mécanique uniquement (Sans thermique) | 361 B | **16 B** | 22.56x | 95.6% | Oui (`4 B` libres) |
| [`denim_fabric`](../../presets/denim_fabric.tact.json) | Complet (Mécanique + Thermique) | 426 B | **20 B** | 21.30x | 95.3% | Oui |

---

## Firmware de référence C99 bare-metal (`examples/c_embedded`)

Compilez et exécutez le firmware de référence C99 sans `malloc` illustrant la mise en trame UART CRC-16 (`TactFrameDecoder`), le chargement d'asset `.h` en mémoire flash (`--target c-header`) et la synthèse temps réel de Timeline et de toucher en direct :

```bash
make -C examples/c_embedded run
```

---

## Gouvernance modulaire et contribution

OpenTact adopte un modèle de maintenance par sous-systèmes inspiré de Linux ([`.github/CODEOWNERS`](../../.github/CODEOWNERS)) :

| Secteur | Chemin | Mainteneur / Règles |
| :--- | :--- | :--- |
| RFC du protocole | [`docs/SPEC.md`](../SPEC.md) | `@opentact/spec-editors` (`CC-BY-4.0`) |
| Codec & trames de base | [`crates/opentact-core/`](../../crates/opentact-core) | `@opentact/core-maintainers` (`#![no_std]`, `#![forbid(unsafe_code)]`, 0 dép.) |
| Moteur DSP physique | [`crates/opentact-synth/`](../../crates/opentact-synth) | `@opentact/dsp-maintainers` (`#![no_std]`, `#![forbid(unsafe_code)]`, 0 dép. ext.) |
| ABI C99 & en-têtes | [`crates/opentact-ffi/`](../../crates/opentact-ffi), [`include/opentact.h`](../../include/opentact.h) | `@opentact/ffi-maintainers` |
| Runtime WebAssembly | [`crates/opentact-wasm/`](../../crates/opentact-wasm) | `@opentact/wasm-maintainers` |
| CLI & exportateurs | [`crates/opentact-cli/`](../../crates/opentact-cli) | `@opentact/cli-maintainers` |
| Presets & exemples | [`presets/`](../../presets), [`examples/`](../../examples) | `@opentact/presets-maintainers` |

Consultez [`CONTRIBUTING.md`](../../CONTRIBUTING.md) et [`SECURITY.md`](../../SECURITY.md) avant de soumettre une PR ou un signalement de sécurité.

---

## Licence

- **Code** (`crates/`, `include/`, `examples/`) : Double licence **MIT OR Apache-2.0** ([`LICENSE-MIT`](../../LICENSE-MIT), [`LICENSE-APACHE`](../../LICENSE-APACHE)).
- **Spécification du protocole** (`docs/SPEC.md`) : Sous licence **CC-BY-4.0** ([`docs/LICENSE-SPEC.md`](../LICENSE-SPEC.md)).
