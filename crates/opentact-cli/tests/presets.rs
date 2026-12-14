use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use opentact_core::{
    decode, encode,
    quantize::{FREQ_MAX_ERROR_HZ, NORM_MAX_ERROR, TEMP_MAX_ERROR_C},
    Material, ThermalProperties, MAX_MATERIAL_BYTES,
};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct PresetThermal {
    temperature_c: f32,
    conductivity: f32,
}

#[derive(Debug, Deserialize)]
struct PresetJson {
    roughness: f32,
    grain_density: f32,
    friction: f32,
    stiffness: f32,
    damping: f32,
    transient_impact: f32,
    resonant_freq_hz: f32,
    thermal: Option<PresetThermal>,
}

const PRESET_NAMES: &[&str] = &[
    "coarse_sandpaper",
    "polished_aluminum",
    "oak_wood",
    "soft_rubber",
    "mechanical_switch",
    "denim_fabric",
];

fn presets_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("presets")
}

fn assert_within(actual: f32, expected: f32, tol: f32, field: &str, preset: &str) {
    let diff = (actual - expected).abs();
    assert!(
        diff <= tol + 1e-6,
        "preset `{preset}` field `{field}` exceeded tolerance: actual={actual}, expected={expected}, diff={diff}, tol={tol}"
    );
}

#[test]
fn all_presets_compile_under_20_bytes_and_round_trip() {
    let dir = presets_dir();
    for name in PRESET_NAMES {
        let path = dir.join(format!("{name}.tact.json"));
        let raw = fs::read_to_string(&path).expect("preset file must exist");
        let parsed: PresetJson = serde_json::from_str(&raw).expect("preset must be valid JSON");

        let mat = Material {
            roughness: parsed.roughness,
            grain_density: parsed.grain_density,
            friction: parsed.friction,
            stiffness: parsed.stiffness,
            damping: parsed.damping,
            transient_impact: parsed.transient_impact,
            resonant_freq_hz: parsed.resonant_freq_hz,
            thermal: parsed.thermal.as_ref().map(|t| ThermalProperties {
                temperature_c: t.temperature_c,
                conductivity: t.conductivity,
            }),
        };

        let mut buf = [0u8; 64];
        let len = encode(&mat, &mut buf).expect("preset must encode cleanly");
        assert!(
            len <= MAX_MATERIAL_BYTES && len <= 20,
            "preset `{name}` encoded to {len} bytes (> 20-byte BLE limit)"
        );

        let decoded = decode(&buf[..len]).expect("encoded preset must decode");
        assert_within(
            decoded.roughness,
            mat.roughness,
            NORM_MAX_ERROR,
            "roughness",
            name,
        );
        assert_within(
            decoded.grain_density,
            mat.grain_density,
            NORM_MAX_ERROR,
            "grain_density",
            name,
        );
        assert_within(
            decoded.friction,
            mat.friction,
            NORM_MAX_ERROR,
            "friction",
            name,
        );
        assert_within(
            decoded.stiffness,
            mat.stiffness,
            NORM_MAX_ERROR,
            "stiffness",
            name,
        );
        assert_within(decoded.damping, mat.damping, NORM_MAX_ERROR, "damping", name);
        assert_within(
            decoded.transient_impact,
            mat.transient_impact,
            NORM_MAX_ERROR,
            "transient_impact",
            name,
        );
        assert_within(
            decoded.resonant_freq_hz,
            mat.resonant_freq_hz,
            FREQ_MAX_ERROR_HZ,
            "resonant_freq_hz",
            name,
        );

        match (&decoded.thermal, &mat.thermal) {
            (Some(dt), Some(mt)) => {
                assert_within(
                    dt.temperature_c,
                    mt.temperature_c,
                    TEMP_MAX_ERROR_C,
                    "temperature_c",
                    name,
                );
                assert_within(
                    dt.conductivity,
                    mt.conductivity,
                    NORM_MAX_ERROR,
                    "conductivity",
                    name,
                );
            }
            (None, None) => {}
            _ => panic!("preset `{name}` thermal presence mismatch after round-trip"),
        }
    }
}

#[test]
fn cli_compile_decode_inspect_end_to_end() {
    let bin = env!("CARGO_BIN_EXE_opentact");
    let preset = presets_dir().join("coarse_sandpaper.tact.json");
    let temp_out = std::env::temp_dir().join(format!(
        "opentact_cli_test_{}.tact",
        std::process::id()
    ));

    let compile_out = Command::new(bin)
        .args(["compile", preset.to_str().unwrap(), "-o", temp_out.to_str().unwrap()])
        .output()
        .expect("failed to execute opentact compile");
    assert!(
        compile_out.status.success(),
        "compile failed: {}",
        String::from_utf8_lossy(&compile_out.stderr)
    );
    let compiled_bytes = fs::read(&temp_out).expect("compiled .tact output must exist");
    assert_eq!(compiled_bytes.len(), 20);

    let decode_out = Command::new(bin)
        .args(["decode", temp_out.to_str().unwrap()])
        .output()
        .expect("failed to execute opentact decode");
    assert!(decode_out.status.success());
    let decoded_json: PresetJson = serde_json::from_slice(&decode_out.stdout)
        .expect("opentact decode must emit valid JSON");
    assert_within(
        decoded_json.roughness,
        0.92,
        NORM_MAX_ERROR,
        "roughness",
        "cli",
    );

    let inspect_out = Command::new(bin)
        .args(["inspect", temp_out.to_str().unwrap()])
        .output()
        .expect("failed to execute opentact inspect");
    assert!(inspect_out.status.success());
    let inspect_stdout = String::from_utf8_lossy(&inspect_out.stdout);
    assert!(inspect_stdout.contains("SURFACE_MECHANICS"));
    assert!(inspect_stdout.contains("THERMAL"));
    assert!(inspect_stdout.contains("54 41 43 54"));

    let _ = fs::remove_file(&temp_out);
}
