use std::{fs, path::Path, process::Command};

use opentact_core::{decode, MAX_MATERIAL_BYTES};

fn cli_bin() -> &'static str {
    env!("CARGO_BIN_EXE_opentact")
}

#[test]
fn closed_loop_cli_capture_preserves_material_signatures_and_json_output() {
    let ws_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..");
    let work_dir =
        std::env::temp_dir().join(format!("opentact_phase6_capture_{}", std::process::id()));
    fs::create_dir_all(&work_dir).unwrap();

    let presets = ["coarse_sandpaper", "polished_aluminum", "mechanical_switch"];
    let mut decoded_mats = Vec::new();

    for name in presets {
        let json_in = ws_root.join("presets").join(format!("{name}.tact.json"));
        let wav_path = work_dir.join(format!("{name}.wav"));
        let tact_out = work_dir.join(format!("{name}_captured.tact"));
        let json_out = work_dir.join(format!("{name}_captured.tact.json"));

        let exp = Command::new(cli_bin())
            .args([
                "export",
                json_in.to_str().unwrap(),
                "--target",
                "wav",
                "--normalize",
                "-o",
                wav_path.to_str().unwrap(),
            ])
            .output()
            .expect("failed to export wav");
        assert!(
            exp.status.success(),
            "export wav failed for {name}: {}",
            String::from_utf8_lossy(&exp.stderr)
        );

        let cap = Command::new(cli_bin())
            .args([
                "capture",
                wav_path.to_str().unwrap(),
                "-o",
                tact_out.to_str().unwrap(),
                "--json",
                json_out.to_str().unwrap(),
                "--material-name",
                &format!("Captured {name}"),
                "--velocity",
                "0.15",
            ])
            .output()
            .expect("failed to run opentact capture");
        assert!(
            cap.status.success(),
            "capture failed for {name}: {}",
            String::from_utf8_lossy(&cap.stderr)
        );

        let stdout = String::from_utf8_lossy(&cap.stdout);
        assert!(stdout.contains("Captured Material"));
        assert!(stdout.contains("fit_score"));

        let bytes = fs::read(&tact_out).unwrap();
        assert!(
            bytes.len() <= MAX_MATERIAL_BYTES,
            "{name} captured binary exceeded 20 bytes: {}",
            bytes.len()
        );

        let mat = decode(&bytes).unwrap();
        let json_val: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&json_out).unwrap()).unwrap();
        assert_eq!(
            json_val["name"].as_str(),
            Some(format!("Captured {name}").as_str())
        );

        decoded_mats.push((name, mat));
    }

    let sandpaper = decoded_mats[0].1;
    let aluminum = decoded_mats[1].1;
    let mech_switch = decoded_mats[2].1;

    assert!(
        sandpaper.roughness > aluminum.roughness + 0.35,
        "expected sandpaper.roughness ({:.3}) >> aluminum.roughness ({:.3})",
        sandpaper.roughness,
        aluminum.roughness
    );
    assert!(
        mech_switch.transient_impact > 0.65,
        "expected mechanical_switch.transient_impact > 0.65, got {:.3}",
        mech_switch.transient_impact
    );
    assert!(
        (sandpaper.resonant_freq_hz - 218.0).abs() <= 25.0,
        "expected sandpaper resonant freq near 218 Hz, got {:.1}",
        sandpaper.resonant_freq_hz
    );
    assert!(
        (aluminum.resonant_freq_hz - 340.0).abs() <= 25.0,
        "expected aluminum resonant freq near 340 Hz, got {:.1}",
        aluminum.resonant_freq_hz
    );
    assert!(
        (mech_switch.resonant_freq_hz - 285.0).abs() <= 25.0,
        "expected switch resonant freq near 285 Hz, got {:.1}",
        mech_switch.resonant_freq_hz
    );

    let _ = fs::remove_dir_all(&work_dir);
}
