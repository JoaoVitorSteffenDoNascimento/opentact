# OpenTact Unity C# Integration

Zero-allocation P/Invoke bindings (`OpenTact.cs`) and reference 3D collision audio-haptics component (`OpenTactSurface.cs`) targeting the `opentact_ffi` C99 ABI.

## Setup

1. Build `opentact-ffi` or download `opentact-c-sdk-<tag>-<target>` from GitHub Releases:
   ```bash
   cargo build -p opentact-ffi --release
   ```
2. Copy `OpenTact.cs` and `OpenTactSurface.cs` into your Unity project under `Assets/OpenTact/`.
3. Copy the compiled native library into Unity's plugin folder:
   - Linux x86_64: `libopentact_ffi.so` → `Assets/Plugins/x86_64/`
   - macOS ARM64: `libopentact_ffi.dylib` → `Assets/Plugins/macOS/`
   - Windows x64: `opentact_ffi.dll` → `Assets/Plugins/x86_64/`
4. Rename any compiled `.tact` file to `<material>.tact.bytes` so Unity imports it as a `TextAsset`, then attach `OpenTactSurface` to a `GameObject` with a `Collider` and `AudioSource`.
