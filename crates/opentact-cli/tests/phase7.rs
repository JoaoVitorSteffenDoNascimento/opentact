use std::{fs, path::Path, process::Command};

use opentact_core::decode;

fn cli_bin() -> &'static str {
    env!("CARGO_BIN_EXE_opentact")
}

fn decode_b64_bytes(b64: &str) -> Vec<u8> {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut lut = [255u8; 256];
    for (idx, &ch) in TABLE.iter().enumerate() {
        lut[ch as usize] = idx as u8;
    }

    let clean: Vec<u8> = b64
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    assert_eq!(clean.len() % 4, 0, "invalid Base64 length");

    let mut out = Vec::with_capacity((clean.len() / 4) * 3);
    for chunk in clean.chunks_exact(4) {
        let a = lut[chunk[0] as usize];
        let b = lut[chunk[1] as usize];
        let c = if chunk[2] == b'=' { 0 } else { lut[chunk[2] as usize] };
        let d = if chunk[3] == b'=' { 0 } else { lut[chunk[3] as usize] };
        assert!(a < 64 && b < 64 && c < 64 && d < 64, "invalid Base64 char");
        let v = ((a as u32) << 18) | ((b as u32) << 12) | ((c as u32) << 6) | (d as u32);
        out.push(((v >> 16) & 0xFF) as u8);
        if chunk[2] != b'=' {
            out.push(((v >> 8) & 0xFF) as u8);
        }
        if chunk[3] != b'=' {
            out.push((v & 0xFF) as u8);
        }
    }
    out
}

#[test]
fn esp32_ble_host_sim_compiles_and_passes() {
    let ws_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..");
    let work_dir =
        std::env::temp_dir().join(format!("opentact_phase7_ble_{}", std::process::id()));
    let ffi_target_dir = work_dir.join("ffi_target");
    fs::create_dir_all(&ffi_target_dir).unwrap();

    let cargo_bin = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let build_res = Command::new(&cargo_bin)
        .current_dir(&ws_root)
        .env("CARGO_TARGET_DIR", &ffi_target_dir)
        .args(["build", "-p", "opentact-ffi"])
        .output()
        .expect("failed to build opentact-ffi");
    assert!(
        build_res.status.success(),
        "cargo build -p opentact-ffi failed:\n{}",
        String::from_utf8_lossy(&build_res.stderr)
    );

    let archive = ffi_target_dir.join("debug").join("libopentact_ffi.a");
    assert!(archive.exists(), "missing {}", archive.display());

    let bin_out = work_dir.join("opentact_ble_host_sim");
    let include_dir = ws_root.join("include");
    let host_c = ws_root
        .join("examples")
        .join("esp32_ble_lra")
        .join("host_sim.c");

    let mut cc_cmd = Command::new("cc");
    cc_cmd.args([
        "-std=c99",
        "-Wall",
        "-Wextra",
        "-pedantic",
        "-Werror",
        "-I",
        include_dir.to_str().unwrap(),
        host_c.to_str().unwrap(),
        archive.to_str().unwrap(),
        "-lm",
        "-lpthread",
    ]);
    #[cfg(not(target_os = "macos"))]
    cc_cmd.arg("-ldl");
    cc_cmd.args(["-o", bin_out.to_str().unwrap()]);

    let cc_res = cc_cmd.output().expect("failed to invoke C99 compiler");
    assert!(
        cc_res.status.success(),
        "cc failed:\n{}",
        String::from_utf8_lossy(&cc_res.stderr)
    );

    let run_res = Command::new(&bin_out)
        .output()
        .expect("failed to run ESP32 BLE host simulator");
    assert!(
        run_res.status.success(),
        "host_sim failed:\n{}",
        String::from_utf8_lossy(&run_res.stderr)
    );

    let stdout = String::from_utf8_lossy(&run_res.stdout);
    assert!(stdout.contains("54414354-0001-4000-8000-4f50454e5441"));
    assert!(stdout.contains("RFC 1982 Seq     : stale seq rejected, wrap 65535 -> 0 accepted"));
    assert!(stdout.contains("Status           : PASS (zero malloc/free)"));

    let _ = fs::remove_dir_all(&work_dir);
}

#[test]
fn pages_gltf_multimaterial_scene_and_wasm_validation() {
    let installed_targets = Command::new("rustup")
        .args(["target", "list", "--installed"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
        .unwrap_or_default();
    if !installed_targets
        .lines()
        .any(|line| line.trim() == "wasm32-unknown-unknown")
    {
        eprintln!("skipping pages glTF test: `wasm32-unknown-unknown` target not installed");
        return;
    }

    let ws_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..");
    let work_dir =
        std::env::temp_dir().join(format!("opentact_phase7_pages_{}", std::process::id()));
    let wasm_target_dir = work_dir.join("wasm_target");
    let pages_out = work_dir.join("pages_out");
    fs::create_dir_all(&wasm_target_dir).unwrap();

    let cargo_bin = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let wasm_build = Command::new(&cargo_bin)
        .current_dir(&ws_root)
        .env("CARGO_TARGET_DIR", &wasm_target_dir)
        .args([
            "build",
            "-p",
            "opentact-wasm",
            "--target",
            "wasm32-unknown-unknown",
            "--release",
        ])
        .output()
        .expect("failed to build opentact-wasm");
    assert!(
        wasm_build.status.success(),
        "opentact-wasm build failed:\n{}",
        String::from_utf8_lossy(&wasm_build.stderr)
    );

    let wasm_bin = wasm_target_dir
        .join("wasm32-unknown-unknown")
        .join("release")
        .join("opentact_wasm.wasm");
    let script = ws_root.join("scripts").join("build_pages.sh");
    let pages_res = Command::new("bash")
        .current_dir(&ws_root)
        .env("OPENTACT_WASM_BIN", &wasm_bin)
        .env("OPENTACT_CLI_BIN", cli_bin())
        .args([script.to_str().unwrap(), pages_out.to_str().unwrap()])
        .output()
        .expect("failed to run scripts/build_pages.sh");
    assert!(
        pages_res.status.success(),
        "build_pages.sh failed:\n{}\n{}",
        String::from_utf8_lossy(&pages_res.stdout),
        String::from_utf8_lossy(&pages_res.stderr)
    );

    let gltf_path = pages_out.join("assets").join("desk_scene.gltf");
    assert!(gltf_path.exists(), "missing assets/desk_scene.gltf");
    let gltf_val: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&gltf_path).unwrap()).unwrap();
    let mats = gltf_val["materials"].as_array().unwrap();
    assert_eq!(mats.len(), 4);

    let expected = [
        "oak_wood",
        "mechanical_switch",
        "polished_aluminum",
        "soft_rubber",
    ];
    for (mat_val, exp_name) in mats.iter().zip(expected.iter()) {
        assert_eq!(mat_val["name"].as_str(), Some(*exp_name));
        let b64 = mat_val["extensions"]["EXT_opentact_material"]["data"]
            .as_str()
            .unwrap();
        let raw = decode_b64_bytes(b64);
        assert!(raw.len() <= 20);
        assert!(decode(&raw).is_ok());
    }

    let index_html = fs::read_to_string(pages_out.join("index.html")).unwrap();
    assert!(index_html.contains("DESK_SCENE_GLTF"));
    assert!(index_html.contains("const WASM_B64 = \"AGFzb"));
    assert!(index_html.contains("assets/desk_scene.gltf"));

    let _ = fs::remove_dir_all(&work_dir);
}
