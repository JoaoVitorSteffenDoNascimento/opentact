import array
import json
import math
from pathlib import Path
import struct
import wave

import opentact
import pytest


REPO_ROOT = Path(__file__).resolve().parents[3]


def _write_pcm16_wav(path: Path, samples: list[float], sample_rate_hz: int = 44100) -> None:
    with wave.open(str(path), "wb") as wf:
        wf.setnchannels(1)
        wf.setsampwidth(2)
        wf.setframerate(sample_rate_hz)
        pcm_bytes = b"".join(
            struct.pack("<h", max(-32767, min(32767, int(round(s * 32767.0)))))
            for s in samples
        )
        wf.writeframes(pcm_bytes)


def test_compile_decode_and_encode_round_trip() -> None:
    assert opentact.__version__ == "0.8.0"
    preset_json = (REPO_ROOT / "presets" / "coarse_sandpaper.tact.json").read_text(
        encoding="utf-8"
    )
    tact_bytes = opentact.compile_json(preset_json)
    assert isinstance(tact_bytes, bytes)
    assert len(tact_bytes) == 20

    decoded = opentact.decode_bytes(tact_bytes)
    assert decoded["roughness"] > 0.90
    assert abs(decoded["resonant_freq_hz"] - 218.0) < 2.0
    assert decoded["thermal"] is not None

    reencoded = opentact.encode_material(decoded)
    assert reencoded == tact_bytes


def test_timeline_compile_and_decode() -> None:
    timeline_json = (
        REPO_ROOT / "presets" / "timelines" / "desk_interaction.tact.json"
    ).read_text(encoding="utf-8")
    tact_bytes = opentact.compile_json(timeline_json)
    assert isinstance(tact_bytes, bytes)
    assert len(tact_bytes) == 114

    decoded = opentact.decode_bytes(tact_bytes)
    assert decoded["is_timeline"] is True
    assert decoded["duration_ms"] == 4000
    assert len(decoded["palette"]) == 4
    assert len(decoded["events"]) == 14


def test_synth_and_capture_wav_closed_loop(tmp_path: Path) -> None:
    sp_bytes = opentact.compile_json(
        (REPO_ROOT / "presets" / "coarse_sandpaper.tact.json").read_text(encoding="utf-8")
    )
    al_bytes = opentact.compile_json(
        (REPO_ROOT / "presets" / "polished_aluminum.tact.json").read_text(encoding="utf-8")
    )

    synth_sp = opentact.TactileSynth(sp_bytes, sample_rate_hz=44100)
    sp_samples = synth_sp.render_gesture(88200, peak_velocity_m_s=0.15, normal_force_n=1.2)
    assert len(sp_samples) == 88200
    assert all(math.isfinite(s) and -1.0 <= s <= 1.0 for s in sp_samples)

    arr = synth_sp.render_array(512, slide_velocity_m_s=0.15, normal_force_n=1.2)
    assert isinstance(arr, array.array)
    assert arr.typecode == "f"
    assert len(arr) == 512

    synth_al = opentact.TactileSynth(al_bytes, sample_rate_hz=44100)
    al_samples = synth_al.render_gesture(88200, peak_velocity_m_s=0.15, normal_force_n=1.2)

    sp_wav = tmp_path / "sandpaper.wav"
    al_wav = tmp_path / "aluminum.wav"
    _write_pcm16_wav(sp_wav, sp_samples, 44100)
    _write_pcm16_wav(al_wav, al_samples, 44100)

    rep_sp = opentact.capture_wav(str(sp_wav), velocity_m_s=0.15)
    rep_al = opentact.capture_wav(str(al_wav), velocity_m_s=0.15)

    assert isinstance(rep_sp["tact_bytes"], bytes)
    assert len(rep_sp["tact_bytes"]) <= 20
    assert rep_sp["material"]["roughness"] > rep_al["material"]["roughness"] + 0.35
    assert abs(rep_sp["dominant_freq_hz"] - 218.0) <= 25.0
    assert abs(rep_al["dominant_freq_hz"] - 340.0) <= 25.0
    assert rep_sp["fit_score"] > 0.40


def test_conformance_vectors_v0_8_round_trip_and_negative() -> None:
    vectors = json.loads(
        (REPO_ROOT / "vectors" / "conformance_v0.8.json").read_text(encoding="utf-8")
    )
    for item in vectors["materials"]:
        raw = bytes.fromhex(item["hex"])
        dec = opentact.decode_bytes(raw)
        assert abs(dec["roughness"] - item["expected"]["roughness"]) < 0.01
        assert abs(dec["resonant_freq_hz"] - item["expected"]["resonant_freq_hz"]) < 1.0
        assert opentact.encode_material(dec) == raw

    for tl in vectors["timelines"]:
        dec = opentact.decode_bytes(bytes.fromhex(tl["hex"]))
        assert dec["is_timeline"] is True
        assert dec["duration_ms"] == tl["duration_ms"]
        assert len(dec["palette"]) == tl["material_count"]
        assert len(dec["events"]) == len(tl["events"])

    for fc in vectors["forward_compat_cases"]:
        dec = opentact.decode_bytes(bytes.fromhex(fc["hex"]))
        assert abs(dec["roughness"] - fc["expected"]["roughness"]) < 0.01

    for neg in vectors["negative_cases"]:
        if neg["target"] in ("material", "timeline"):
            with pytest.raises(ValueError):
                opentact.decode_bytes(bytes.fromhex(neg["hex"]))
