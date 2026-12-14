import base64
import json
import os
from pathlib import Path
import subprocess
import sys
import types

import pytest

REPO_ROOT = Path(__file__).resolve().parents[3]
BLENDER_DIR = Path(__file__).resolve().parents[1]
if str(BLENDER_DIR) not in sys.path:
    sys.path.insert(0, str(BLENDER_DIR))

import opentact_blender  # noqa: E402


PRESET_NAMES = [
    "coarse_sandpaper",
    "polished_aluminum",
    "oak_wood",
    "soft_rubber",
    "mechanical_switch",
    "denim_fabric",
]


def _resolve_cli_cmd() -> list[str]:
    env_bin = os.environ.get("OPENTACT_CLI_BIN")
    if env_bin and Path(env_bin).exists():
        return [env_bin]
    for profile in ("release", "debug"):
        cand = REPO_ROOT / "target" / profile / "opentact"
        if cand.exists():
            return [str(cand)]
    return ["cargo", "run", "--quiet", "-p", "opentact-cli", "--"]


def test_python_encoder_matches_rust_cli_byte_for_byte(tmp_path: Path) -> None:
    cli = _resolve_cli_cmd()
    for name in PRESET_NAMES:
        json_path = REPO_ROOT / "presets" / f"{name}.tact.json"
        rust_tact_path = tmp_path / f"{name}.tact"
        subprocess.run(
            [*cli, "compile", str(json_path), "-o", str(rust_tact_path)],
            cwd=REPO_ROOT,
            check=True,
            capture_output=True,
            text=True,
        )
        rust_bytes = rust_tact_path.read_bytes()
        params = opentact_blender.load_tact_or_json(json_path)
        py_bytes = opentact_blender.encode_material_tact(params)

        assert py_bytes == rust_bytes, (
            f"Byte mismatch on preset `{name}`: py={py_bytes.hex()} rust={rust_bytes.hex()}"
        )
        assert len(py_bytes) <= 20


def test_decode_round_trip_and_forward_compatibility() -> None:
    params = opentact_blender.load_tact_or_json(
        REPO_ROOT / "presets" / "polished_aluminum.tact.json"
    )
    encoded = opentact_blender.encode_material_tact(params)
    unknown_chunk = bytes([0x7F, 3, 0xAA, 0xBB, 0xCC])
    decoded = opentact_blender.decode_material_tact(encoded + unknown_chunk)

    assert abs(decoded["roughness"] - params["roughness"]) <= 0.01
    assert abs(decoded["resonant_freq_hz"] - params["resonant_freq_hz"]) <= 2.0
    assert decoded["thermal"] is not None


def test_gltf_hook_fallback_and_mocked_blender_extension() -> None:
    class MockSettings:
        enabled = True
        roughness = 0.04
        grain_density = 0.08
        friction = 0.18
        stiffness = 0.98
        damping = 0.12
        transient_impact = 0.72
        resonant_freq_hz = 340.0
        has_thermal = True
        temperature_c = 19.5
        thermal_conductivity = 0.95

    class MockBlenderMaterial:
        opentact = MockSettings()

    class MockGltf2Material:
        def __init__(self) -> None:
            self.extensions = None

    # 1. Outside Blender fallback (`dict`)
    hook = opentact_blender.glTF2ExportUserExtension()
    gltf_mat = MockGltf2Material()
    hook.gather_material_hook(gltf_mat, MockBlenderMaterial(), {})
    assert isinstance(gltf_mat.extensions, dict)
    ext_payload = gltf_mat.extensions["EXT_opentact_material"]
    assert ext_payload["version"] == "0.3"
    decoded_raw = base64.b64decode(ext_payload["data"])
    assert len(decoded_raw) == 20
    assert decoded_raw[:4] == b"TACT"

    # 2. Inside Blender mocked `io_scene_gltf2.io.com.gltf2_io_extensions.Extension`
    class FakeExtension:
        def __init__(self, name: str, extension: dict, required: bool = False) -> None:
            self.name = name
            self.extension = extension
            self.required = required

    mod_root = types.ModuleType("io_scene_gltf2")
    mod_io = types.ModuleType("io_scene_gltf2.io")
    mod_com = types.ModuleType("io_scene_gltf2.io.com")
    mod_ext = types.ModuleType("io_scene_gltf2.io.com.gltf2_io_extensions")
    mod_ext.Extension = FakeExtension
    saved = {
        k: sys.modules.get(k)
        for k in (
            "io_scene_gltf2",
            "io_scene_gltf2.io",
            "io_scene_gltf2.io.com",
            "io_scene_gltf2.io.com.gltf2_io_extensions",
        )
    }
    try:
        sys.modules["io_scene_gltf2"] = mod_root
        sys.modules["io_scene_gltf2.io"] = mod_io
        sys.modules["io_scene_gltf2.io.com"] = mod_com
        sys.modules["io_scene_gltf2.io.com.gltf2_io_extensions"] = mod_ext

        blender_hook = opentact_blender.glTF2ExportUserExtension()
        gltf_mat2 = MockGltf2Material()
        blender_hook.gather_material_hook(gltf_mat2, MockBlenderMaterial(), {})
        wrapped = gltf_mat2.extensions["EXT_opentact_material"]
        assert isinstance(wrapped, FakeExtension)
        assert wrapped.name == "EXT_opentact_material"
        assert wrapped.required is False
        assert wrapped.extension["data"] == ext_payload["data"]
    finally:
        for k, prev in saved.items():
            if prev is None:
                sys.modules.pop(k, None)
            else:
                sys.modules[k] = prev


def test_conformance_vectors_v0_8_material_and_forward_compat() -> None:
    vectors = json.loads(
        (REPO_ROOT / "vectors" / "conformance_v0.8.json").read_text(encoding="utf-8")
    )
    for item in vectors["materials"]:
        raw = bytes.fromhex(item["hex"])
        assert len(raw) == item["byte_length"]
        decoded = opentact_blender.decode_material_tact(raw)
        assert abs(decoded["roughness"] - item["expected"]["roughness"]) < 0.01
        assert abs(decoded["resonant_freq_hz"] - item["expected"]["resonant_freq_hz"]) < 1.0
        assert opentact_blender.encode_material_tact(decoded) == raw

    for fc in vectors["forward_compat_cases"]:
        decoded = opentact_blender.decode_material_tact(bytes.fromhex(fc["hex"]))
        assert abs(decoded["roughness"] - fc["expected"]["roughness"]) < 0.01
        assert decoded["thermal"] is None

    for neg in vectors["negative_cases"]:
        if neg["target"] == "material":
            with pytest.raises(ValueError):
                opentact_blender.decode_material_tact(bytes.fromhex(neg["hex"]))
