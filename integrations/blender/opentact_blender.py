"""Official OpenTact (.tact) Material & glTF 2.0 Add-on for Blender 4.x.

Can be installed directly as a single-file add-on in Blender 4.0+, and its pure-Python
encoding/glTF-hook logic can be imported and tested directly under pytest without `bpy`.
"""

from __future__ import annotations

import base64
import json
import math
from pathlib import Path
import struct
from typing import Any

bl_info = {
    "name": "OpenTact Tactile Materials (.tact)",
    "author": "OpenTact Contributors",
    "version": (0, 6, 0),
    "blender": (4, 0, 0),
    "location": "Properties > Material > OpenTact Tactile Material",
    "description": "Attach physics-based OpenTact (.tact) tactile parameters and export EXT_opentact_material in glTF 2.0",
    "category": "Material",
    "doc_url": "https://github.com/JoaoVitorSteffenDoNascimento/opentact/blob/main/docs/SPEC.md",
}

MAGIC = b"TACT"
VERSION_BYTE = 0x01
CAP_MECHANICAL = 0x0001
CAP_TRANSIENT = 0x0002
CAP_THERMAL = 0x0004
CHUNK_SURFACE_MECHANICS = 0x01
CHUNK_THERMAL = 0x02

FREQ_MIN_HZ = 10.0
FREQ_MAX_HZ = 400.0
FREQ_SPAN_HZ = 390.0
TEMP_MIN_C = 0.0
TEMP_MAX_C = 63.75


def _f32(value: float) -> float:
    return struct.unpack("<f", struct.pack("<f", float(value)))[0]


def _check_range(name: str, value: float, low: float, high: float) -> float:
    v = _f32(value)
    if not math.isfinite(v) or v < _f32(low) or v > _f32(high):
        raise ValueError(f"{name} ({v}) out of range [{low}, {high}]")
    return v


def _round_to_u8(scaled_f32: float) -> int:
    s = _f32(scaled_f32)
    clamped = min(255.0, max(0.0, s))
    return int(_f32(clamped + 0.5))


def quantize_unit(name: str, value: float) -> int:
    v = _check_range(name, value, 0.0, 1.0)
    return _round_to_u8(_f32(v * 255.0))


def dequantize_unit(raw: int) -> float:
    return _f32(float(raw) / 255.0)


def quantize_freq_hz(hz: float) -> int:
    v = _check_range("resonant_freq_hz", hz, FREQ_MIN_HZ, FREQ_MAX_HZ)
    normalized = _f32(_f32(v - FREQ_MIN_HZ) / FREQ_SPAN_HZ)
    return _round_to_u8(_f32(normalized * 255.0))


def dequantize_freq_hz(raw: int) -> float:
    return _f32(FREQ_MIN_HZ + _f32(_f32(float(raw) / 255.0) * FREQ_SPAN_HZ))


def quantize_temp_c(temp_c: float) -> int:
    v = _check_range("temperature_c", temp_c, TEMP_MIN_C, TEMP_MAX_C)
    return _round_to_u8(_f32(v * 4.0))


def dequantize_temp_c(raw: int) -> float:
    return _f32(float(raw) * 0.25)


def encode_material_tact(params: dict[str, Any]) -> bytes:
    """Encode a tactile parameter dictionary into a canonical OpenTact v0.1 binary (<= 20 B)."""
    mech = bytes(
        [
            quantize_unit("roughness", params["roughness"]),
            quantize_unit("grain_density", params["grain_density"]),
            quantize_unit("friction", params["friction"]),
            quantize_unit("stiffness", params["stiffness"]),
            quantize_unit("damping", params["damping"]),
            quantize_unit("transient_impact", params["transient_impact"]),
            quantize_freq_hz(params["resonant_freq_hz"]),
        ]
    )

    thermal = params.get("thermal")
    caps = CAP_MECHANICAL
    if _f32(params["transient_impact"]) > 0.0:
        caps |= CAP_TRANSIENT
    chunks = bytearray([CHUNK_SURFACE_MECHANICS, 7])
    chunks.extend(mech)

    if thermal is not None:
        caps |= CAP_THERMAL
        t_q = quantize_temp_c(thermal["temperature_c"])
        c_q = quantize_unit("conductivity", thermal["conductivity"])
        chunks.extend([CHUNK_THERMAL, 2, t_q, c_q])

    header = struct.pack(">4sBH", MAGIC, VERSION_BYTE, caps)
    return header + bytes(chunks)


def decode_material_tact(data: bytes) -> dict[str, Any]:
    """Decode a single-material `.tact` binary payload with forward-compatible TLV skipping."""
    if len(data) < 7:
        raise ValueError("unexpected EOF reading OpenTact header")
    magic, version, _caps = struct.unpack(">4sBH", data[:7])
    if magic != MAGIC:
        raise ValueError("invalid OpenTact magic header")
    if (version >> 4) != 0:
        raise ValueError(f"unsupported OpenTact major version {version >> 4}")

    mech_chunk: bytes | None = None
    thermal_chunk: bytes | None = None
    cursor = 7
    while cursor < len(data):
        if cursor + 2 > len(data):
            raise ValueError("truncated TLV chunk header")
        ctype = data[cursor]
        clen = data[cursor + 1]
        cursor += 2
        if cursor + clen > len(data):
            raise ValueError("truncated TLV chunk payload")
        payload = data[cursor : cursor + clen]
        cursor += clen

        if ctype == CHUNK_SURFACE_MECHANICS:
            if clen != 7:
                raise ValueError("invalid SURFACE_MECHANICS chunk length")
            mech_chunk = payload
        elif ctype == CHUNK_THERMAL:
            if clen != 2:
                raise ValueError("invalid THERMAL chunk length")
            thermal_chunk = payload
        # Unknown TLV chunks (>= 0x03 or future extensions) are skipped safely.

    if mech_chunk is None:
        raise ValueError("missing required SURFACE_MECHANICS chunk (0x01)")

    thermal = None
    if thermal_chunk is not None:
        thermal = {
            "temperature_c": dequantize_temp_c(thermal_chunk[0]),
            "conductivity": dequantize_unit(thermal_chunk[1]),
        }

    return {
        "roughness": dequantize_unit(mech_chunk[0]),
        "grain_density": dequantize_unit(mech_chunk[1]),
        "friction": dequantize_unit(mech_chunk[2]),
        "stiffness": dequantize_unit(mech_chunk[3]),
        "damping": dequantize_unit(mech_chunk[4]),
        "transient_impact": dequantize_unit(mech_chunk[5]),
        "resonant_freq_hz": dequantize_freq_hz(mech_chunk[6]),
        "thermal": thermal,
    }


def build_gltf_extension(params: dict[str, Any], uri: str | None = None) -> dict[str, Any]:
    """Build the glTF 2.0 `EXT_opentact_material` extension payload."""
    if uri:
        return {"version": "0.3", "uri": uri}
    tact_bytes = encode_material_tact(params)
    return {
        "version": "0.3",
        "data": base64.b64encode(tact_bytes).decode("ascii"),
    }


def wrap_gltf_extension(ext_dict: dict[str, Any]) -> Any:
    """Wrap extension dictionary in Blender's `gltf2_io_extensions.Extension` when running inside Blender."""
    try:
        from io_scene_gltf2.io.com.gltf2_io_extensions import Extension  # type: ignore

        return Extension(name="EXT_opentact_material", extension=ext_dict, required=False)
    except ImportError:
        return ext_dict


def load_tact_or_json(path: str | Path) -> dict[str, Any]:
    """Load tactile material parameters from either `.tact` binary or `.tact.json`."""
    raw = Path(path).read_bytes()
    if raw[:4] == MAGIC:
        return decode_material_tact(raw)
    parsed = json.loads(raw.decode("utf-8"))
    return {
        "roughness": float(parsed["roughness"]),
        "grain_density": float(parsed["grain_density"]),
        "friction": float(parsed["friction"]),
        "stiffness": float(parsed["stiffness"]),
        "damping": float(parsed["damping"]),
        "transient_impact": float(parsed["transient_impact"]),
        "resonant_freq_hz": float(parsed["resonant_freq_hz"]),
        "thermal": parsed.get("thermal"),
    }


def settings_to_params(settings: Any) -> dict[str, Any]:
    """Convert an `OpenTactMaterialSettings` object (or mock) to a canonical params dict."""
    thermal = None
    if getattr(settings, "has_thermal", False):
        thermal = {
            "temperature_c": float(settings.temperature_c),
            "conductivity": float(settings.thermal_conductivity),
        }
    return {
        "roughness": float(settings.roughness),
        "grain_density": float(settings.grain_density),
        "friction": float(settings.friction),
        "stiffness": float(settings.stiffness),
        "damping": float(settings.damping),
        "transient_impact": float(settings.transient_impact),
        "resonant_freq_hz": float(settings.resonant_freq_hz),
        "thermal": thermal,
    }


class glTF2ExportUserExtension:
    """Official hook discovered by Blender's glTF 2.0 exporter (`io_scene_gltf2`)."""

    def __init__(self) -> None:
        self.Extension = None
        try:
            from io_scene_gltf2.io.com.gltf2_io_extensions import Extension  # type: ignore

            self.Extension = Extension
        except ImportError:
            pass

    def gather_material_hook(
        self, gltf2_material: Any, blender_material: Any, export_settings: Any
    ) -> None:
        del export_settings
        if blender_material is None:
            return
        settings = getattr(blender_material, "opentact", None)
        if settings is None or not getattr(settings, "enabled", False):
            return

        params = settings_to_params(settings)
        ext_dict = build_gltf_extension(params)
        if gltf2_material.extensions is None:
            gltf2_material.extensions = {}
        if self.Extension is not None:
            gltf2_material.extensions["EXT_opentact_material"] = self.Extension(
                name="EXT_opentact_material",
                extension=ext_dict,
                required=False,
            )
        else:
            gltf2_material.extensions["EXT_opentact_material"] = wrap_gltf_extension(ext_dict)


try:
    import bpy  # type: ignore
    from bpy.props import BoolProperty, FloatProperty, PointerProperty, StringProperty  # type: ignore
    from bpy.types import Operator, Panel, PropertyGroup  # type: ignore
    from bpy_extras.io_utils import ExportHelper, ImportHelper  # type: ignore
except ImportError:
    bpy = None


if bpy is not None:

    class OpenTactMaterialSettings(PropertyGroup):
        enabled: BoolProperty(
            name="Enable OpenTact",
            description="Attach OpenTact (.tact) tactile physics parameters to this material",
            default=False,
        )
        roughness: FloatProperty(
            name="Roughness",
            min=0.0,
            max=1.0,
            default=0.35,
            description="Macro/micro surface asperity amplitude [0.0..1.0]",
        )
        grain_density: FloatProperty(
            name="Grain Density",
            min=0.0,
            max=1.0,
            default=0.40,
            description="Spatial frequency of micro-texture ridges [0.0..1.0]",
        )
        friction: FloatProperty(
            name="Friction",
            min=0.0,
            max=1.0,
            default=0.35,
            description="Sliding stick-slip lateral drag [0.0..1.0]",
        )
        stiffness: FloatProperty(
            name="Stiffness",
            min=0.0,
            max=1.0,
            default=0.65,
            description="Normal surface compliance/rigidity [0.0..1.0]",
        )
        damping: FloatProperty(
            name="Damping",
            min=0.0,
            max=1.0,
            default=0.30,
            description="Energy dissipation rate after impact [0.0..1.0]",
        )
        transient_impact: FloatProperty(
            name="Transient Impact",
            min=0.0,
            max=1.0,
            default=0.55,
            description="Initial contact click/tap crispness [0.0..1.0]",
        )
        resonant_freq_hz: FloatProperty(
            name="Resonant Freq (Hz)",
            min=10.0,
            max=400.0,
            default=185.0,
            description="Primary modal vibration frequency in 10..400 Hz tactile band",
        )
        has_thermal: BoolProperty(
            name="Include Thermal Chunk",
            description="Include optional 4-byte THERMAL TLV chunk (0x02)",
            default=True,
        )
        temperature_c: FloatProperty(
            name="Temperature (C)",
            min=0.0,
            max=63.75,
            default=22.0,
            description="Target resting temperature in Celsius (0.25 C step)",
        )
        thermal_conductivity: FloatProperty(
            name="Conductivity",
            min=0.0,
            max=1.0,
            default=0.30,
            description="Perceived thermal draw rate [0.0..1.0]",
        )

    class OPENTACT_OT_import_material(Operator, ImportHelper):
        bl_idname = "opentact.import_material"
        bl_label = "Import .tact / .tact.json"
        filename_ext = ".tact"
        filter_glob: StringProperty(default="*.tact;*.json", options={"HIDDEN"})

        def execute(self, context: Any) -> set[str]:
            mat = getattr(context, "material", None)
            if mat is None:
                self.report({"ERROR"}, "No active material")
                return {"CANCELLED"}
            try:
                params = load_tact_or_json(self.filepath)
            except Exception as exc:
                self.report({"ERROR"}, f"Failed to import OpenTact asset: {exc}")
                return {"CANCELLED"}

            ot = mat.opentact
            ot.enabled = True
            ot.roughness = params["roughness"]
            ot.grain_density = params["grain_density"]
            ot.friction = params["friction"]
            ot.stiffness = params["stiffness"]
            ot.damping = params["damping"]
            ot.transient_impact = params["transient_impact"]
            ot.resonant_freq_hz = params["resonant_freq_hz"]
            if params["thermal"] is not None:
                ot.has_thermal = True
                ot.temperature_c = params["thermal"]["temperature_c"]
                ot.thermal_conductivity = params["thermal"]["conductivity"]
            else:
                ot.has_thermal = False
            return {"FINISHED"}

    class OPENTACT_OT_export_tact(Operator, ExportHelper):
        bl_idname = "opentact.export_tact"
        bl_label = "Export .tact Binary"
        filename_ext = ".tact"
        filter_glob: StringProperty(default="*.tact", options={"HIDDEN"})

        def execute(self, context: Any) -> set[str]:
            mat = getattr(context, "material", None)
            if mat is None:
                self.report({"ERROR"}, "No active material")
                return {"CANCELLED"}
            raw = encode_material_tact(settings_to_params(mat.opentact))
            Path(self.filepath).write_bytes(raw)
            self.report({"INFO"}, f"Exported {len(raw)} bytes -> {self.filepath}")
            return {"FINISHED"}

    class MATERIAL_PT_opentact(Panel):
        bl_label = "OpenTact Tactile Material"
        bl_idname = "MATERIAL_PT_opentact"
        bl_space_type = "PROPERTIES"
        bl_region_type = "WINDOW"
        bl_context = "material"

        @classmethod
        def poll(cls, context: Any) -> bool:
            return getattr(context, "material", None) is not None

        def draw(self, context: Any) -> None:
            layout = self.layout
            ot = context.material.opentact
            layout.prop(ot, "enabled")

            row = layout.row(align=True)
            row.operator("opentact.import_material", icon="IMPORT")
            row.operator("opentact.export_tact", icon="EXPORT")

            if not ot.enabled:
                return

            col = layout.column(align=True)
            col.prop(ot, "roughness", slider=True)
            col.prop(ot, "grain_density", slider=True)
            col.prop(ot, "friction", slider=True)
            col.prop(ot, "stiffness", slider=True)
            col.prop(ot, "damping", slider=True)
            col.prop(ot, "transient_impact", slider=True)
            col.prop(ot, "resonant_freq_hz")

            box = layout.box()
            box.prop(ot, "has_thermal")
            if ot.has_thermal:
                box.prop(ot, "temperature_c")
                box.prop(ot, "thermal_conductivity", slider=True)

            raw = encode_material_tact(settings_to_params(ot))
            b64 = base64.b64encode(raw).decode("ascii")
            info = layout.box()
            info.label(text=f"Payload Size: {len(raw)} bytes (BLE MTU <= 20 B)", icon="INFO")
            info.label(text=f"Base64: {b64}")

    _CLASSES = (
        OpenTactMaterialSettings,
        OPENTACT_OT_import_material,
        OPENTACT_OT_export_tact,
        MATERIAL_PT_opentact,
    )

    def register() -> None:
        for cls in _CLASSES:
            bpy.utils.register_class(cls)
        bpy.types.Material.opentact = PointerProperty(type=OpenTactMaterialSettings)

    def unregister() -> None:
        if hasattr(bpy.types.Material, "opentact"):
            del bpy.types.Material.opentact
        for cls in reversed(_CLASSES):
            bpy.utils.unregister_class(cls)
else:

    def register() -> None:
        return None

    def unregister() -> None:
        return None
