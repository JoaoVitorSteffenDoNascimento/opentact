use std::{collections::BTreeSet, fs, path::Path, process::Command};

use opentact_core::{
    ble::{is_seq_newer, BleDeviceCaps, BleTouchPacket},
    decode, decode_vlq, encode,
    quantize::{FREQ_MAX_ERROR_HZ, NORM_MAX_ERROR, TEMP_MAX_ERROR_C},
    validate_timeline, FrameDecoder, TactError, TimelineEventKind, TimelineIter,
};

fn cli_bin() -> &'static str {
    env!("CARGO_BIN_EXE_opentact")
}

fn decode_hex(hex: &str) -> Vec<u8> {
    assert_eq!(hex.len() % 2, 0, "odd hex length");
    let bytes = hex.as_bytes();
    let mut out = Vec::with_capacity(hex.len() / 2);
    for i in (0..bytes.len()).step_by(2) {
        let s = std::str::from_utf8(&bytes[i..i + 2]).unwrap();
        out.push(u8::from_str_radix(s, 16).unwrap());
    }
    out
}

fn assert_close(actual: f64, expected: f64, tol: f64, label: &str) {
    assert!(
        (actual - expected).abs() <= tol,
        "{label}: actual={actual} vs expected={expected} (tol={tol})"
    );
}

#[test]
fn conformance_vectors_v0_8_all_pass() {
    let ws_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..");
    let raw_json =
        fs::read_to_string(ws_root.join("vectors").join("conformance_v0.8.json")).unwrap();
    let doc: serde_json::Value = serde_json::from_str(&raw_json).unwrap();

    let norm_tol = doc["tolerances"]["normalized_max_error"].as_f64().unwrap();
    let freq_tol = doc["tolerances"]["resonant_freq_hz_max_error"]
        .as_f64()
        .unwrap();
    let temp_tol = doc["tolerances"]["temperature_c_max_error"]
        .as_f64()
        .unwrap();
    let vel_tol = doc["tolerances"]["velocity_m_s_max_error"].as_f64().unwrap();
    let force_tol = doc["tolerances"]["normal_force_n_max_error"]
        .as_f64()
        .unwrap();

    // 1. Materials
    for item in doc["materials"].as_array().unwrap() {
        let name = item["name"].as_str().unwrap();
        let bytes = decode_hex(item["hex"].as_str().unwrap());
        assert_eq!(bytes.len(), item["byte_length"].as_u64().unwrap() as usize);
        let mat = decode(&bytes).unwrap_or_else(|e| panic!("failed material {name}: {e}"));
        let exp = &item["expected"];
        assert_close(mat.roughness as f64, exp["roughness"].as_f64().unwrap(), norm_tol, name);
        assert_close(
            mat.grain_density as f64,
            exp["grain_density"].as_f64().unwrap(),
            norm_tol,
            name,
        );
        assert_close(mat.friction as f64, exp["friction"].as_f64().unwrap(), norm_tol, name);
        assert_close(mat.stiffness as f64, exp["stiffness"].as_f64().unwrap(), norm_tol, name);
        assert_close(mat.damping as f64, exp["damping"].as_f64().unwrap(), norm_tol, name);
        assert_close(
            mat.transient_impact as f64,
            exp["transient_impact"].as_f64().unwrap(),
            norm_tol,
            name,
        );
        assert_close(
            mat.resonant_freq_hz as f64,
            exp["resonant_freq_hz"].as_f64().unwrap(),
            freq_tol.max(FREQ_MAX_ERROR_HZ as f64),
            name,
        );
        if exp["thermal"].is_null() {
            assert!(mat.thermal.is_none());
        } else {
            let t = mat.thermal.unwrap();
            assert_close(
                t.temperature_c as f64,
                exp["thermal"]["temperature_c"].as_f64().unwrap(),
                temp_tol.max(TEMP_MAX_ERROR_C as f64),
                name,
            );
            assert_close(
                t.conductivity as f64,
                exp["thermal"]["conductivity"].as_f64().unwrap(),
                norm_tol.max(NORM_MAX_ERROR as f64),
                name,
            );
        }
        let mut reenc = [0u8; 20];
        let written = encode(&mat, &mut reenc).unwrap();
        assert_eq!(&reenc[..written], bytes.as_slice(), "re-encode mismatch for {name}");
    }

    // 2. Timelines
    for tl in doc["timelines"].as_array().unwrap() {
        let bytes = decode_hex(tl["hex"].as_str().unwrap());
        assert_eq!(bytes.len(), tl["byte_length"].as_u64().unwrap() as usize);
        let dur = validate_timeline(&bytes).unwrap();
        assert_eq!(dur, tl["duration_ms"].as_u64().unwrap());

        let events: Vec<_> = TimelineIter::from_payload(&bytes)
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        let exp_events = tl["events"].as_array().unwrap();
        assert_eq!(events.len(), exp_events.len());
        for (actual, exp) in events.iter().zip(exp_events.iter()) {
            assert_eq!(actual.timestamp_ms, exp["timestamp_ms"].as_u64().unwrap());
            assert_eq!(actual.delta_ms, exp["delta_ms"].as_u64().unwrap() as u32);
            match (&actual.kind, exp["type"].as_str().unwrap()) {
                (TimelineEventKind::TouchStart { material_id, normal_force_n }, "touch_start") => {
                    assert_eq!(*material_id as u64, exp["material_id"].as_u64().unwrap());
                    assert_close(*normal_force_n as f64, exp["normal_force_n"].as_f64().unwrap(), force_tol, "tl_touch_start");
                }
                (TimelineEventKind::Slide { velocity_m_s, normal_force_n }, "slide") => {
                    assert_close(*velocity_m_s as f64, exp["velocity_m_s"].as_f64().unwrap(), vel_tol, "tl_slide_vel");
                    assert_close(*normal_force_n as f64, exp["normal_force_n"].as_f64().unwrap(), force_tol, "tl_slide_force");
                }
                (TimelineEventKind::Impact { material_id, intensity }, "impact") => {
                    assert_eq!(*material_id as u64, exp["material_id"].as_u64().unwrap());
                    assert_close(*intensity as f64, exp["intensity"].as_f64().unwrap(), norm_tol, "tl_impact");
                }
                (TimelineEventKind::TouchEnd, "touch_end") => {}
                _ => panic!("event type mismatch: {:?}", actual.kind),
            }
        }
    }

    // 3. BLE GATT packets, caps, and RFC 1982 seq cases
    for tp in doc["ble_touch_packets"].as_array().unwrap() {
        let bytes = decode_hex(tp["hex"].as_str().unwrap());
        let pkt = BleTouchPacket::decode(&bytes).unwrap();
        let exp = &tp["expected"];
        assert_eq!(pkt.material_id as u64, exp["material_id"].as_u64().unwrap());
        assert_eq!(pkt.flags as u64, exp["flags"].as_u64().unwrap());
        assert_eq!(pkt.seq as u64, exp["seq"].as_u64().unwrap());
        assert_close(pkt.slide_velocity_m_s as f64, exp["slide_velocity_m_s"].as_f64().unwrap(), vel_tol, "ble_vel");
        assert_close(pkt.normal_force_n as f64, exp["normal_force_n"].as_f64().unwrap(), force_tol, "ble_force");
    }

    for dc in doc["ble_device_caps"].as_array().unwrap() {
        let bytes = decode_hex(dc["hex"].as_str().unwrap());
        let caps = BleDeviceCaps::decode(&bytes).unwrap();
        let exp = &dc["expected"];
        assert_eq!(caps.capability_bitmask as u64, exp["capability_bitmask"].as_u64().unwrap());
        assert_eq!(caps.sample_rate_hz as u64, exp["sample_rate_hz"].as_u64().unwrap());
        assert_eq!(caps.actuator_type as u64, exp["actuator_type"].as_u64().unwrap());
        assert_eq!(caps.max_material_slots as u64, exp["max_material_slots"].as_u64().unwrap());
        assert_eq!(caps.fw_major as u64, exp["fw_major"].as_u64().unwrap());
        assert_eq!(caps.fw_minor as u64, exp["fw_minor"].as_u64().unwrap());
    }

    for sc in doc["ble_seq_cases"].as_array().unwrap() {
        let newer = sc["new_seq"].as_u64().unwrap() as u16;
        let last = sc["last_seq"].as_u64().unwrap() as u16;
        assert_eq!(is_seq_newer(newer, last), sc["expected_newer"].as_bool().unwrap());
    }

    // 4. Wire frames
    for wf in doc["wire_frames"].as_array().unwrap() {
        let bytes = decode_hex(wf["hex"].as_str().unwrap());
        let mut dec = FrameDecoder::new();
        let mut last = None;
        for &b in &bytes {
            if let Some(res) = dec.push_byte(b) {
                last = Some(res.map(|v| (v.flags, v.payload.to_vec())));
            }
        }
        if wf["expect_ok"].as_bool().unwrap() {
            let (flags, payload) = last.unwrap().unwrap();
            assert_eq!(flags as u64, wf["expected_flags"].as_u64().unwrap());
            assert_eq!(payload, decode_hex(wf["expected_payload_hex"].as_str().unwrap()));
        } else {
            assert!(matches!(last, Some(Err(TactError::CrcMismatch { .. }))));
        }
    }

    // 5. Negative cases & forward compat
    for neg in doc["negative_cases"].as_array().unwrap() {
        let bytes = decode_hex(neg["hex"].as_str().unwrap());
        let target = neg["target"].as_str().unwrap();
        let err_kind = neg["expected_error"].as_str().unwrap();
        match (target, err_kind) {
            ("material", "invalid_magic") => assert!(matches!(decode(&bytes), Err(TactError::InvalidMagic(_)))),
            ("material", "unexpected_eof") => assert_eq!(decode(&bytes), Err(TactError::UnexpectedEof)),
            ("vlq", "invalid_vlq") => assert_eq!(decode_vlq(&bytes), Err(TactError::InvalidVlq)),
            ("timeline", "duplicate_material_id") => assert!(matches!(validate_timeline(&bytes), Err(TactError::DuplicateMaterialId(_)))),
            ("ble_device_caps", "out_of_range") => assert!(matches!(BleDeviceCaps::decode(&bytes), Err(TactError::OutOfRange { .. }))),
            other => panic!("unhandled negative case: {other:?}"),
        }
    }

    for fc in doc["forward_compat_cases"].as_array().unwrap() {
        let bytes = decode_hex(fc["hex"].as_str().unwrap());
        let mat = decode(&bytes).unwrap();
        assert_close(mat.roughness as f64, fc["expected"]["roughness"].as_f64().unwrap(), norm_tol, "fc_roughness");
    }
}

fn extract_symbols(text: &str, prefix: &str) -> BTreeSet<String> {
    let mut set = BTreeSet::new();
    let bytes = text.as_bytes();
    let needle = prefix.as_bytes();
    let mut i = 0;
    while i + needle.len() <= bytes.len() {
        if &bytes[i..i + needle.len()] == needle {
            let mut end = i + needle.len();
            while end < bytes.len() && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_') {
                end += 1;
            }
            if end < bytes.len() && bytes[end] == b'(' {
                set.insert(text[i..end].to_string());
            }
            i = end;
        } else {
            i += 1;
        }
    }
    set
}

#[test]
fn unity_csharp_abi_symbols_and_struct_sizes_match_c_header_and_ffi() {
    let ws_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..");
    let cs_src = fs::read_to_string(ws_root.join("integrations").join("unity").join("OpenTact.cs")).unwrap();
    let h_src = fs::read_to_string(ws_root.join("include").join("opentact.h")).unwrap();
    let ffi_src = fs::read_to_string(
        ws_root.join("crates").join("opentact-ffi").join("src").join("lib.rs"),
    )
    .unwrap();

    // 1. Exact bidirectional equality of all 21 `opentact_*(` symbol names across C#, C99 header, and Rust FFI.
    let cs_syms = extract_symbols(&cs_src, "opentact_");
    let h_syms = extract_symbols(&h_src, "opentact_");
    let ffi_syms: BTreeSet<String> = ffi_src
        .lines()
        .filter(|l| l.contains("extern \"C\" fn opentact_"))
        .flat_map(|l| extract_symbols(l, "opentact_"))
        .collect();

    assert_eq!(cs_syms.len(), 21, "expected 21 DllImport symbols in OpenTact.cs, got {cs_syms:?}");
    assert_eq!(cs_syms, h_syms, "OpenTact.cs symbols drifted from include/opentact.h");
    assert_eq!(cs_syms, ffi_syms, "OpenTact.cs symbols drifted from opentact-ffi/src/lib.rs");

    // 2. Opaque struct sizes match `uint64_t _opaque[N]` * 8 bytes in `include/opentact.h`.
    for (name, expected_cs_size, c_u64_count) in [
        ("TactSynth", 256usize, 32usize),
        ("TactTimelinePlayer", 384usize, 48usize),
        ("TactFrameDecoder", 1088usize, 136usize),
    ] {
        let cs_attr = format!("Size = {expected_cs_size})]\n    public struct {name}");
        assert!(
            cs_src.contains(&cs_attr),
            "missing exact `[StructLayout(LayoutKind.Explicit, Size = {expected_cs_size})]` on {name} in OpenTact.cs"
        );
        let c_decl = format!("uint64_t _opaque[{c_u64_count}];");
        assert!(
            h_src.contains(&c_decl),
            "expected `{c_decl}` for {name} in include/opentact.h"
        );
        assert_eq!(expected_cs_size, c_u64_count * 8);
    }

    // 3. No non-blittable `bool` fields in C# P/Invoke structs.
    assert!(
        !cs_src.contains("public bool "),
        "OpenTact.cs must use `byte`, never `bool`, inside P/Invoke structs"
    );
}

#[test]
fn pages_v0_8_timeline_webble_and_wasm_validation() {
    let installed_targets = Command::new("rustup")
        .args(["target", "list", "--installed"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
        .unwrap_or_default();
    if !installed_targets
        .lines()
        .any(|line| line.trim() == "wasm32-unknown-unknown")
    {
        eprintln!("skipping pages v0.8 test: `wasm32-unknown-unknown` target not installed");
        return;
    }

    let ws_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..");
    let work_dir =
        std::env::temp_dir().join(format!("opentact_phase8_pages_{}", std::process::id()));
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
    assert!(wasm_build.status.success());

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
        .expect("failed to run build_pages.sh");
    assert!(
        pages_res.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&pages_res.stdout),
        String::from_utf8_lossy(&pages_res.stderr)
    );

    let tl_bytes = fs::read(pages_out.join("assets").join("desk_interaction.tact")).unwrap();
    assert_eq!(tl_bytes.len(), 114);
    assert_eq!(validate_timeline(&tl_bytes).unwrap(), 4000);

    let index_html = fs::read_to_string(pages_out.join("index.html")).unwrap();
    for uuid in [
        "54414354-0001-4000-8000-4f50454e5441",
        "54414354-0002-4000-8000-4f50454e5441",
        "54414354-0003-4000-8000-4f50454e5441",
        "54414354-0004-4000-8000-4f50454e5441",
    ] {
        assert!(index_html.contains(uuid), "index.html missing BLE UUID {uuid}");
    }
    assert!(index_html.contains("TIMELINE_TACT_B64"));
    assert!(index_html.contains("bleWriteInFlight"));
    assert!(index_html.contains("vibrationActuator"));
    assert!(index_html.contains("const WASM_B64 = \"AGFzb"));

    let _ = fs::remove_dir_all(&work_dir);
}
