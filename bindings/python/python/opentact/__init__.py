"""OpenTact (`.tact`) Python bindings for codec, real-time DSP synthesis, and WAV capture."""

from ._opentact import (
    TactileSynth,
    __version__,
    capture_wav,
    compile_json,
    decode_bytes,
    encode_material,
)

__all__ = [
    "__version__",
    "compile_json",
    "encode_material",
    "decode_bytes",
    "capture_wav",
    "TactileSynth",
]
