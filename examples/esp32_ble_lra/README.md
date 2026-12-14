# OpenTact ESP32 BLE GATT + LRA Reference Firmware

Zero-`malloc` Arduino/ESP32 BLE GATT server (`opentact_ble_lra.ino`) paired with a strict C99 host simulator (`host_sim.c`).

## GATT Profile UUIDs

| Entity | UUID | Access | Payload |
| :--- | :--- | :--- | :--- |
| OpenTact Service | `54414354-0001-4000-8000-4f50454e5441` | Primary Service | — |
| Material Load | `54414354-0002-4000-8000-4f50454e5441` | Write / Write No Response | `16–20 B` `.tact` |
| Touch Control | `54414354-0003-4000-8000-4f50454e5441` | Write No Response | `8 B` `BleTouchPacket` |
| Device Capabilities | `54414354-0004-4000-8000-4f50454e5441` | Read | `8 B` `BleDeviceCaps` |

## Wiring (ESP32 + I2S LRA Driver, e.g. MAX98357A)

- `BCLK` -> GPIO 26, `LRCLK` -> GPIO 25, `DIN` -> GPIO 22
- Static library: compile `libopentact_ffi.a` for Xtensa/RISC-V ESP32 or copy `crates/opentact-core` + `crates/opentact-synth` (`#![no_std]`) directly into your ESP-IDF/PlatformIO project.

## Running the Host Simulator (no hardware required)

```bash
make -C examples/esp32_ble_lra test
```
