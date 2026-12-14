# OpenTact Bare-Metal C99 Reference Firmware

This example demonstrates a complete **zero-`malloc` / zero-`free`** microcontroller pipeline (targeting ESP32, STM32, nRF52, or RTOS audio threads) using strict C99 (`-std=c99 -Wall -Wextra -pedantic`) linked statically against `opentact_ffi`:

1. **Flash-Resident Asset (`desk_interaction_asset.h`):** Generated directly with `opentact export --target c-header` (no filesystem required).
2. **UART / BLE Wire Framing (`TactFrameDecoder`):** Simulates noisy serial reception (`0xAA 0x55` sync recovery, CRC-16/CCITT-FALSE validation, and bit-flip rejection) for `TACT_MSG_TACT_ASSET` and `TACT_MSG_TOUCH_STATE` frames.
3. **Zero-Copy Timeline & Real-Time Synthesis (`TactTimelinePlayer` + `TactSynth`):** Synthesizes 8 kHz mono tactile PCM samples in 256-frame blocks using only static/stack storage.

## Build & Run

```bash
make run
```

To regenerate the embedded C99 asset header from any `.tact` binary:

```bash
cargo run -p opentact-cli -- compile ../../presets/timelines/desk_interaction.tact.json -o /tmp/desk_interaction.tact
cargo run -p opentact-cli -- export /tmp/desk_interaction.tact --target c-header -o desk_interaction_asset.h
```
