from array import array
from typing import Any, TypedDict

__version__: str

class ThermalDict(TypedDict):
    temperature_c: float
    conductivity: float

class MaterialDict(TypedDict):
    roughness: float
    grain_density: float
    friction: float
    stiffness: float
    damping: float
    transient_impact: float
    resonant_freq_hz: float
    thermal: ThermalDict | None

class CaptureReportDict(TypedDict):
    material: MaterialDict
    tact_bytes: bytes
    fit_score: float
    spectral_error: float
    envelope_error: float
    dominant_freq_hz: float
    peak_amplitude: float
    rms: float
    sample_rate_hz: int
    duration_s: float

def compile_json(json_str: str) -> bytes: ...
def encode_material(params: MaterialDict | dict[str, Any]) -> bytes: ...
def decode_bytes(data: bytes) -> dict[str, Any]: ...
def capture_wav(
    path: str,
    velocity_m_s: float = 0.15,
    normal_force_n: float = 1.2,
) -> CaptureReportDict: ...

class TactileSynth:
    def __init__(
        self,
        material: bytes | MaterialDict | dict[str, Any],
        sample_rate_hz: int = 44100,
        seed: int = 0x54414354,
    ) -> None: ...
    def render(
        self,
        frames: int,
        slide_velocity_m_s: float = 0.0,
        normal_force_n: float = 1.0,
        trigger_impact: bool = False,
    ) -> list[float]: ...
    def render_array(
        self,
        frames: int,
        slide_velocity_m_s: float = 0.0,
        normal_force_n: float = 1.0,
        trigger_impact: bool = False,
    ) -> array[float]: ...
    def render_gesture(
        self,
        frames: int,
        peak_velocity_m_s: float = 0.15,
        normal_force_n: float = 1.2,
    ) -> list[float]: ...
    def reset(self) -> None: ...
    def material_dict(self) -> MaterialDict: ...
