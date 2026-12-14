use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use serde_json::Value;

fn presets_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("presets")
}

fn compile_preset_to_temp(name: &str, out_dir: &Path) -> PathBuf {
    let bin = env!("CARGO_BIN_EXE_opentact");
    let input = presets_dir().join(format!("{name}.tact.json"));
    let output = out_dir.join(format!("{name}.tact"));
    let res = Command::new(bin)
        .args(["compile", input.to_str().unwrap(), "-o", output.to_str().unwrap()])
        .output()
        .expect("failed to execute opentact compile");
    assert!(
        res.status.success(),
        "compile `{name}` failed: {}",
        String::from_utf8_lossy(&res.stderr)
    );
    output
}

fn read_wav_samples_and_verify_header(path: &Path, expected_sr: u32, expected_samples: usize) -> Vec<f32> {
    let bytes = fs::read(path).expect("wav output must exist");
    let expected_data_bytes = expected_samples * 2;
    assert_eq!(bytes.len(), 44 + expected_data_bytes, "unexpected WAV byte size");

    assert_eq!(&bytes[0..4], b"RIFF");
    assert_eq!(
        u32::from_le_bytes(bytes[4..8].try_into().unwrap()),
        (36 + expected_data_bytes) as u32
    );
    assert_eq!(&bytes[8..12], b"WAVE");
    assert_eq!(&bytes[12..16], b"fmt ");
    assert_eq!(u32::from_le_bytes(bytes[16..20].try_into().unwrap()), 16);
    assert_eq!(u16::from_le_bytes(bytes[20..22].try_into().unwrap()), 1); // PCM
    assert_eq!(u16::from_le_bytes(bytes[22..24].try_into().unwrap()), 1); // Mono
    assert_eq!(
        u32::from_le_bytes(bytes[24..28].try_into().unwrap()),
        expected_sr
    );
    assert_eq!(
        u32::from_le_bytes(bytes[28..32].try_into().unwrap()),
        expected_sr * 2
    );
    assert_eq!(u16::from_le_bytes(bytes[32..34].try_into().unwrap()), 2);
    assert_eq!(u16::from_le_bytes(bytes[34..36].try_into().unwrap()), 16);
    assert_eq!(&bytes[36..40], b"data");
    assert_eq!(
        u32::from_le_bytes(bytes[40..44].try_into().unwrap()),
        expected_data_bytes as u32
    );

    let mut samples = Vec::with_capacity(expected_samples);
    for chunk in bytes[44..].chunks_exact(2) {
        let pcm = i16::from_le_bytes([chunk[0], chunk[1]]);
        let f = (pcm as f32) / 32_767.0;
        assert!(f.is_finite(), "WAV sample must be finite");
        assert!(
            (-1.0001..=1.0001).contains(&f),
            "WAV sample {f} out of [-1.0, 1.0]"
        );
        samples.push(f.clamp(-1.0, 1.0));
    }
    samples
}

fn slice_rms(samples: &[f32]) -> f32 {
    let sum_sq: f64 = samples.iter().map(|&s| (s as f64) * (s as f64)).sum();
    (sum_sq / (samples.len().max(1) as f64)).sqrt() as f32
}

#[test]
fn wav_export_valid_header_normalized_and_material_energy_diff() {
    let bin = env!("CARGO_BIN_EXE_opentact");
    let work_dir = std::env::temp_dir().join(format!("opentact_wav_test_{}", std::process::id()));
    fs::create_dir_all(&work_dir).unwrap();

    let sand_tact = compile_preset_to_temp("coarse_sandpaper", &work_dir);
    let alum_tact = compile_preset_to_temp("polished_aluminum", &work_dir);

    let sand_wav = work_dir.join("sand.wav");
    let alum_wav = work_dir.join("alum.wav");

    for (tact, wav) in [(&sand_tact, &sand_wav), (&alum_tact, &alum_wav)] {
        let out = Command::new(bin)
            .args([
                "export",
                tact.to_str().unwrap(),
                "--target",
                "wav",
                "-o",
                wav.to_str().unwrap(),
                "--duration",
                "1.0",
                "--velocity",
                "0.18",
            ])
            .output()
            .expect("failed to run opentact export wav");
        assert!(
            out.status.success(),
            "export wav failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    let sand_samples = read_wav_samples_and_verify_header(&sand_wav, 44_100, 44_100);
    let alum_samples = read_wav_samples_and_verify_header(&alum_wav, 44_100, 44_100);

    // Steady sliding window (35%..75%)
    let start = (44_100 * 35) / 100;
    let end = (44_100 * 75) / 100;
    let sand_slide_rms = slice_rms(&sand_samples[start..end]);
    let alum_slide_rms = slice_rms(&alum_samples[start..end]);

    assert!(
        sand_slide_rms > alum_slide_rms * 4.0,
        "coarse_sandpaper slide RMS ({sand_slide_rms}) must exceed 4x polished_aluminum ({alum_slide_rms})"
    );

    // Initial impact transient window (2.5%..15%)
    let imp_start = 44_100 / 40;
    let imp_end = (44_100 * 15) / 100;
    let alum_impact_peak = alum_samples[imp_start..imp_end]
        .iter()
        .map(|s| s.abs())
        .fold(0.0f32, f32::max);
    assert!(
        alum_impact_peak > 0.20,
        "polished_aluminum impact peak should be > 0.20, got {alum_impact_peak}"
    );

    let _ = fs::remove_dir_all(&work_dir);
}

#[test]
fn ahap_export_valid_apple_v1_schema() {
    let bin = env!("CARGO_BIN_EXE_opentact");
    let work_dir = std::env::temp_dir().join(format!("opentact_ahap_test_{}", std::process::id()));
    fs::create_dir_all(&work_dir).unwrap();

    let sand_tact = compile_preset_to_temp("coarse_sandpaper", &work_dir);
    let ahap_path = work_dir.join("coarse_sandpaper.ahap");

    let out = Command::new(bin)
        .args([
            "export",
            sand_tact.to_str().unwrap(),
            "--target",
            "ahap",
            "-o",
            ahap_path.to_str().unwrap(),
            "--duration",
            "1.5",
        ])
        .output()
        .expect("failed to run opentact export ahap");
    assert!(
        out.status.success(),
        "export ahap failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let json_raw = fs::read_to_string(&ahap_path).expect("ahap file must exist");
    let doc: Value = serde_json::from_str(&json_raw).expect("ahap must be valid JSON");

    assert_eq!(doc["Version"].as_f64(), Some(1.0));
    let pattern = doc["Pattern"]
        .as_array()
        .expect("AHAP Pattern must be an array");
    assert!(pattern.len() >= 4);

    let mut has_transient = false;
    let mut has_continuous = false;
    let mut has_intensity_curve = false;
    let mut has_sharpness_curve = false;

    for entry in pattern {
        if let Some(ev) = entry.get("Event") {
            match ev["EventType"].as_str() {
                Some("HapticTransient") => has_transient = true,
                Some("HapticContinuous") => {
                    has_continuous = true;
                    assert!(ev["EventDuration"].as_f64().unwrap_or(0.0) > 0.1);
                }
                _ => {}
            }
            for param in ev["EventParameters"].as_array().unwrap() {
                let val = param["ParameterValue"].as_f64().unwrap();
                assert!(
                    (0.0..=1.0).contains(&val),
                    "AHAP parameter value {val} out of [0.0, 1.0]"
                );
            }
        }
        if let Some(curve) = entry.get("ParameterCurve") {
            match curve["ParameterID"].as_str() {
                Some("HapticIntensityControl") => has_intensity_curve = true,
                Some("HapticSharpnessControl") => has_sharpness_curve = true,
                _ => {}
            }
            let pts = curve["ParameterCurveControlPoints"].as_array().unwrap();
            assert!(!pts.is_empty());
            for pt in pts {
                let val = pt["ParameterValue"].as_f64().unwrap();
                assert!(
                    (0.0..=1.0).contains(&val),
                    "AHAP curve value {val} out of [0.0, 1.0]"
                );
            }
        }
    }

    assert!(has_transient, "AHAP must include HapticTransient");
    assert!(has_continuous, "AHAP must include HapticContinuous");
    assert!(has_intensity_curve, "AHAP must include HapticIntensityControl");
    assert!(has_sharpness_curve, "AHAP must include HapticSharpnessControl");

    let _ = fs::remove_dir_all(&work_dir);
}

#[test]
fn preview_export_is_self_contained_html() {
    let bin = env!("CARGO_BIN_EXE_opentact");
    let work_dir =
        std::env::temp_dir().join(format!("opentact_preview_test_{}", std::process::id()));
    fs::create_dir_all(&work_dir).unwrap();

    let switch_tact = compile_preset_to_temp("mechanical_switch", &work_dir);
    let html_path = work_dir.join("mechanical_switch.html");

    let out = Command::new(bin)
        .args([
            "export",
            switch_tact.to_str().unwrap(),
            "--target",
            "preview",
            "-o",
            html_path.to_str().unwrap(),
        ])
        .output()
        .expect("failed to run opentact export preview");
    assert!(
        out.status.success(),
        "export preview failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let html = fs::read_to_string(&html_path).expect("preview html must exist");
    assert!(html.contains("<!DOCTYPE html>"));
    assert!(html.contains("<canvas id=\"surfacePad\""));
    assert!(html.contains("AudioContext"));
    assert!(html.contains("createBiquadFilter"));
    assert!(html.contains("navigator.vibrate"));
    assert!(
        !html.contains("http://") && !html.contains("https://"),
        "preview HTML must be 100% self-contained without external URLs"
    );

    let _ = fs::remove_dir_all(&work_dir);
}
