# OpenTact Python Bindings (`opentact`)

Native Rust-backed Python package (via PyO3 + Maturin) providing `.tact` binary compilation/decoding, deterministic real-time `TactileSynth` synthesis (`list[float]` or `array.array('f')` compatible with NumPy/PyTorch), and WAV contact capture (`capture_wav`).

## Development Install

```bash
python -m venv .venv
source .venv/bin/activate
pip install maturin pytest
maturin develop --manifest-path bindings/python/Cargo.toml --release
pytest bindings/python/tests -v
```

*(Note: on Python 3.14+ before PyO3 adds an explicit stable tag, export `PYO3_USE_ABI3_FORWARD_COMPATIBILITY=1`.)*

## Quick Example

```python
import opentact

report = opentact.capture_wav("recording.wav", velocity_m_s=0.15)
print("Binary size:", len(report["tact_bytes"]), "bytes")
print("Fit score:", report["fit_score"], "Params:", report["material"])

synth = opentact.TactileSynth(report["tact_bytes"], sample_rate_hz=44100)
pcm = synth.render_array(2048, slide_velocity_m_s=0.18, normal_force_n=1.2, trigger_impact=True)
```
