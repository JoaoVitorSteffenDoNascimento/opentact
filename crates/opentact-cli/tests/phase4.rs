use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use opentact_core::{
    encode_frame, FrameDecoder, TactError, FRAME_MAX_BYTES, FRAME_MAX_PAYLOAD, FRAME_OVERHEAD,
    MSG_TACT_ASSET,
};
use serde_json::Value;

fn presets_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("presets")
}

#[test]
fn wire_framing_round_trip_byte_by_byte_and_crc_detection() {
    let bin = env!("CARGO_BIN_EXE_opentact");
    let work_dir =
        std::env::temp_dir().join(format!("opentact_phase4_frame_{}", std::process::id()));
    fs::create_dir_all(&work_dir).unwrap();

    let src = presets_dir().join("polished_aluminum.tact.json");
    let tact_out = work_dir.join("polished_aluminum.tact");
    assert!(Command::new(bin)
        .args(["compile", src.to_str().unwrap(), "-o", tact_out.to_str().unwrap()])
        .status()
        .unwrap()
        .success());

    let asset = fs::read(&tact_out).unwrap();
    assert_eq!(asset.len(), 20);

    let mut frame = [0u8; FRAME_MAX_BYTES];
    let frame_len = encode_frame(MSG_TACT_ASSET, &asset, &mut frame).unwrap();
    assert_eq!(frame_len, FRAME_OVERHEAD + 20);

    // Feed noise + repeated 0xAA sync preamble, then frame bytes one by one
    let mut rx = FrameDecoder::new();
    for &noise in &[0x00u8, 0xFE, 0xAA, 0x10, 0x55, 0xAA] {
        assert!(rx.push_byte(noise).is_none());
    }

    let mut decoded_payload = Vec::new();
    let mut decoded_flags = 0u8;
    for &b in &frame[..frame_len] {
        if let Some(res) = rx.push_byte(b) {
            let view = res.expect("valid frame must decode cleanly");
            decoded_flags = view.flags;
            decoded_payload.extend_from_slice(view.payload);
        }
    }
    assert_eq!(decoded_flags, MSG_TACT_ASSET);
    assert_eq!(decoded_payload, asset);

    // Corrupt 1 bit inside payload and verify CrcMismatch
    frame[9] ^= 0x10;
    let mut crc_err = None;
    for &b in &frame[..frame_len] {
        if let Some(res) = rx.push_byte(b) {
            crc_err = Some(res.unwrap_err());
            break;
        }
    }
    assert!(matches!(crc_err, Some(TactError::CrcMismatch { .. })));

    // Verify > 1024-byte frame payload is rejected
    let oversized = vec![0x42u8; FRAME_MAX_PAYLOAD + 1];
    let mut big_out = vec![0u8; FRAME_MAX_BYTES + 16];
    assert_eq!(
        encode_frame(MSG_TACT_ASSET, &oversized, &mut big_out),
        Err(TactError::FramePayloadTooLarge {
            length: FRAME_MAX_PAYLOAD + 1,
            max: FRAME_MAX_PAYLOAD
        })
    );

    let _ = fs::remove_dir_all(&work_dir);
}

#[test]
fn c_header_export_compiles_cleanly_under_strict_c99() {
    let bin = env!("CARGO_BIN_EXE_opentact");
    let work_dir =
        std::env::temp_dir().join(format!("opentact_phase4_cheader_{}", std::process::id()));
    fs::create_dir_all(&work_dir).unwrap();

    let mat_src = presets_dir().join("polished_aluminum.tact.json");
    let mat_tact = work_dir.join("polished_aluminum.tact");
    let mat_hdr = work_dir.join("polished_aluminum.h");

    let tl_src = presets_dir()
        .join("timelines")
        .join("desk_interaction.tact.json");
    let tl_tact = work_dir.join("desk_interaction.tact");
    let tl_hdr = work_dir.join("desk_interaction.h");

    for (src, tact, hdr) in [(&mat_src, &mat_tact, &mat_hdr), (&tl_src, &tl_tact, &tl_hdr)] {
        assert!(Command::new(bin)
            .args(["compile", src.to_str().unwrap(), "-o", tact.to_str().unwrap()])
            .status()
            .unwrap()
            .success());

        let exp = Command::new(bin)
            .args([
                "export",
                tact.to_str().unwrap(),
                "--target",
                "c-header",
                "-o",
                hdr.to_str().unwrap(),
            ])
            .output()
            .expect("failed to execute c-header export");
        assert!(
            exp.status.success(),
            "c-header export failed: {}",
            String::from_utf8_lossy(&exp.stderr)
        );
    }

    let mat_h_src = fs::read_to_string(&mat_hdr).unwrap();
    assert!(mat_h_src.contains("OPENTACT_POLISHED_ALUMINUM_SIZE 20u"));
    assert!(mat_h_src.contains("OPENTACT_POLISHED_ALUMINUM_IS_TIMELINE 0u"));
    assert!(mat_h_src.contains("OPENTACT_POLISHED_ALUMINUM_MATERIAL_COUNT 1u"));
    assert!(mat_h_src.contains("OPENTACT_POLISHED_ALUMINUM_DATA[OPENTACT_POLISHED_ALUMINUM_SIZE]"));

    let tl_h_src = fs::read_to_string(&tl_hdr).unwrap();
    assert!(tl_h_src.contains("OPENTACT_DESK_INTERACTION_IS_TIMELINE 1u"));
    assert!(tl_h_src.contains("OPENTACT_DESK_INTERACTION_MATERIAL_COUNT 4u"));
    assert!(tl_h_src.contains("OPENTACT_DESK_INTERACTION_DURATION_MS 4000UL"));

    for hdr in [&mat_hdr, &tl_hdr] {
        let cc_res = Command::new("cc")
            .args([
                "-fsyntax-only",
                "-std=c99",
                "-Wall",
                "-Wextra",
                "-pedantic",
                hdr.to_str().unwrap(),
            ])
            .output()
            .expect("cc compiler must be available for C99 validation");
        assert!(
            cc_res.status.success(),
            "C99 check failed for `{}`: {}",
            hdr.display(),
            String::from_utf8_lossy(&cc_res.stderr)
        );
    }

    let _ = fs::remove_dir_all(&work_dir);
}

#[test]
fn ahap_export_supports_desk_interaction_timeline() {
    let bin = env!("CARGO_BIN_EXE_opentact");
    let work_dir =
        std::env::temp_dir().join(format!("opentact_phase4_ahap_tl_{}", std::process::id()));
    fs::create_dir_all(&work_dir).unwrap();

    let src = presets_dir()
        .join("timelines")
        .join("desk_interaction.tact.json");
    let tact_out = work_dir.join("desk_interaction.tact");
    let ahap_out = work_dir.join("desk_interaction.ahap");

    assert!(Command::new(bin)
        .args(["compile", src.to_str().unwrap(), "-o", tact_out.to_str().unwrap()])
        .status()
        .unwrap()
        .success());

    let res = Command::new(bin)
        .args([
            "export",
            tact_out.to_str().unwrap(),
            "--target",
            "ahap",
            "-o",
            ahap_out.to_str().unwrap(),
        ])
        .output()
        .expect("failed to export timeline AHAP");
    assert!(
        res.status.success(),
        "timeline AHAP export failed: {}",
        String::from_utf8_lossy(&res.stderr)
    );

    let doc: Value = serde_json::from_slice(&fs::read(&ahap_out).unwrap()).unwrap();
    assert_eq!(doc["Version"].as_f64(), Some(1.0));
    let pattern = doc["Pattern"].as_array().unwrap();

    let mut transients = 0usize;
    let mut continuous = 0usize;
    let mut curves = 0usize;
    for entry in pattern {
        if let Some(ev) = entry.get("Event") {
            match ev["EventType"].as_str() {
                Some("HapticTransient") => transients += 1,
                Some("HapticContinuous") => {
                    continuous += 1;
                    assert!(ev["EventDuration"].as_f64().unwrap() >= 0.05);
                }
                _ => {}
            }
            for param in ev["EventParameters"].as_array().unwrap() {
                let val = param["ParameterValue"].as_f64().unwrap();
                assert!((0.0..=1.0).contains(&val));
            }
        }
        if let Some(curve) = entry.get("ParameterCurve") {
            curves += 1;
            for pt in curve["ParameterCurveControlPoints"].as_array().unwrap() {
                let val = pt["ParameterValue"].as_f64().unwrap();
                assert!((0.0..=1.0).contains(&val));
            }
        }
    }

    assert!(transients >= 3, "expected >= 3 HapticTransient events, got {transients}");
    assert_eq!(continuous, 3, "expected 3 HapticContinuous touch segments");
    assert_eq!(curves, 6, "expected intensity + sharpness curves per segment");

    let _ = fs::remove_dir_all(&work_dir);
}

#[test]
fn wasm_target_and_preview_html_validation() {
    let bin = env!("CARGO_BIN_EXE_opentact");
    let work_dir =
        std::env::temp_dir().join(format!("opentact_phase4_wasm_{}", std::process::id()));
    fs::create_dir_all(&work_dir).unwrap();

    // If wasm32-unknown-unknown is installed in rustup, compile opentact-wasm and test embedding it.
    let installed = Command::new("rustup")
        .args(["target", "list", "--installed"])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).contains("wasm32-unknown-unknown"))
        .unwrap_or(false);

    let mut built_wasm: Option<PathBuf> = None;
    if installed {
        let ws_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
        let status = Command::new("cargo")
            .current_dir(&ws_root)
            .args([
                "build",
                "-p",
                "opentact-wasm",
                "--target",
                "wasm32-unknown-unknown",
                "--release",
            ])
            .status()
            .expect("failed to build opentact-wasm");
        assert!(status.success(), "wasm32-unknown-unknown build failed");
        let wasm_file = ws_root
            .join("target")
            .join("wasm32-unknown-unknown")
            .join("release")
            .join("opentact_wasm.wasm");
        assert!(wasm_file.exists());
        built_wasm = Some(wasm_file);
    }

    // Test preview export for both single-material and Timeline .tact payloads
    let mat_src = presets_dir().join("polished_aluminum.tact.json");
    let mat_tact = work_dir.join("polished_aluminum.tact");
    let mat_html = work_dir.join("polished_aluminum.html");

    let tl_src = presets_dir()
        .join("timelines")
        .join("desk_interaction.tact.json");
    let tl_tact = work_dir.join("desk_interaction.tact");
    let tl_html = work_dir.join("desk_interaction.html");

    for (src, tact, html) in [(&mat_src, &mat_tact, &mat_html), (&tl_src, &tl_tact, &tl_html)] {
        assert!(Command::new(bin)
            .args(["compile", src.to_str().unwrap(), "-o", tact.to_str().unwrap()])
            .status()
            .unwrap()
            .success());

        let mut args = vec![
            "export",
            tact.to_str().unwrap(),
            "--target",
            "preview",
            "-o",
            html.to_str().unwrap(),
        ];
        if let Some(ref w) = built_wasm {
            args.push("--wasm");
            args.push(w.to_str().unwrap());
        }
        let res = Command::new(bin).args(&args).output().unwrap();
        assert!(
            res.status.success(),
            "preview export failed: {}",
            String::from_utf8_lossy(&res.stderr)
        );

        let html_src = fs::read_to_string(html).unwrap();
        assert!(html_src.contains("<!DOCTYPE html>"));
        assert!(html_src.contains("WebAssembly.instantiate"));
        assert!(html_src.contains("AudioContext"));
        assert!(html_src.contains("forceSlider"));
        assert!(html_src.contains("<canvas id=\"surfacePad\""));
        assert!(html_src.contains("navigator.vibrate"));
        assert!(!html_src.contains("http://") && !html_src.contains("https://"));
    }

    let _ = fs::remove_dir_all(&work_dir);
}
