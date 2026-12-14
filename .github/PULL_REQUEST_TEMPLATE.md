## Summary

Describe the change and link any related issue.

## Affected Sectors (`area:*`)

Check all subsystems touched by this PR:

- [ ] `area:spec` (`docs/SPEC.md`)
- [ ] `area:core` (`crates/opentact-core` — `#![no_std]`, `#![forbid(unsafe_code)]`, 0 external deps)
- [ ] `area:synth` (`crates/opentact-synth` — `#![no_std]`, `#![forbid(unsafe_code)]`, 0 external deps)
- [ ] `area:ffi` (`crates/opentact-ffi`, `include/opentact.h`)
- [ ] `area:wasm` (`crates/opentact-wasm`)
- [ ] `area:cli` (`crates/opentact-cli`)
- [ ] `area:examples` (`examples/`, `presets/`)

## Verification Checklist

- [ ] `cargo check -p opentact-core -p opentact-synth --no-default-features` passes
- [ ] `cargo test --workspace` passes
- [ ] `cargo clippy --workspace --all-targets -- -D warnings` passes
- [ ] `cc -fsyntax-only -std=c99 -Wall -Wextra -pedantic include/opentact.h` passes (if FFI changed)
- [ ] All code, comments, presets, and documentation are in international English
- [ ] Contributions are licensed under `MIT OR Apache-2.0` (`CC-BY-4.0` for `docs/SPEC.md`)
