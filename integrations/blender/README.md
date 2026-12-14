# OpenTact Add-on for Blender 4.x

Single-file Blender add-on (`opentact_blender.py`) adding tactile material properties (`roughness`, `grain_density`, `friction`, `stiffness`, `damping`, `transient_impact`, `resonant_freq_hz`, `thermal`) and automatic `EXT_opentact_material` injection during glTF 2.0 export.

## Installation in Blender 4.0+

1. Open **Edit → Preferences → Add-ons → Install...**
2. Select `integrations/blender/opentact_blender.py`.
3. Enable **Material: OpenTact Tactile Materials (.tact)**.
4. In **Material Properties → OpenTact Tactile Material**, enable tactile metadata, adjust sliders or import a `.tact` / `.tact.json` file, then export via **File → Export → glTF 2.0 (.glb/.gltf)**.

## Running Pure-Python Parity Tests (without Blender)

```bash
cargo build -p opentact-cli
pytest integrations/blender/tests -v
```
