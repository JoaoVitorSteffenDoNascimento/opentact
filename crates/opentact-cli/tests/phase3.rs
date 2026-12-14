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

fn decode_base64(input: &str) -> Vec<u8> {
    fn val(b: u8) -> u8 {
        match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => panic!("invalid base64 byte {b}"),
        }
    }

    let bytes = input.as_bytes();
    assert_eq!(bytes.len() % 4, 0, "base64 length must be divisible by 4");
    let mut out = Vec::with_capacity((bytes.len() / 4) * 3);
    for chunk in bytes.chunks_exact(4) {
        let a = val(chunk[0]) as u32;
        let b = val(chunk[1]) as u32;
        let c = if chunk[2] == b'=' { 0 } else { val(chunk[2]) as u32 };
        let d = if chunk[3] == b'=' { 0 } else { val(chunk[3]) as u32 };
        let triple = (a << 18) | (b << 12) | (c << 6) | d;
        out.push(((triple >> 16) & 0xFF) as u8);
        if chunk[2] != b'=' {
            out.push(((triple >> 8) & 0xFF) as u8);
        }
        if chunk[3] != b'=' {
            out.push((triple & 0xFF) as u8);
        }
    }
    out
}

#[test]
fn desk_interaction_timeline_compile_inspect_decode_round_trip() {
    let bin = env!("CARGO_BIN_EXE_opentact");
    let work_dir =
        std::env::temp_dir().join(format!("opentact_phase3_tl_{}", std::process::id()));
    fs::create_dir_all(&work_dir).unwrap();

    let src = presets_dir()
        .join("timelines")
        .join("desk_interaction.tact.json");
    let tact_out = work_dir.join("desk_interaction.tact");

    let compile_res = Command::new(bin)
        .args(["compile", src.to_str().unwrap(), "-o", tact_out.to_str().unwrap()])
        .output()
        .expect("failed to execute compile");
    assert!(
        compile_res.status.success(),
        "compile failed: {}",
        String::from_utf8_lossy(&compile_res.stderr)
    );

    let bin_bytes = fs::read(&tact_out).unwrap();
    assert!(
        bin_bytes.len() < 150,
        "expected ultra-compact timeline binary (< 150 B), got {} B",
        bin_bytes.len()
    );

    let inspect_res = Command::new(bin)
        .args(["inspect", tact_out.to_str().unwrap()])
        .output()
        .expect("failed to execute inspect");
    assert!(inspect_res.status.success());
    let inspect_str = String::from_utf8_lossy(&inspect_res.stdout);
    assert!(inspect_str.contains("MATERIAL_PALETTE"));
    assert!(inspect_str.contains("TIMELINE_EVENTS"));
    assert!(inspect_str.contains("TOUCH_START"));
    assert!(inspect_str.contains("IMPACT"));
    assert!(inspect_str.contains("4000"));

    let decode_res = Command::new(bin)
        .args(["decode", tact_out.to_str().unwrap()])
        .output()
        .expect("failed to execute decode");
    assert!(decode_res.status.success());
    let decoded: Value = serde_json::from_slice(&decode_res.stdout).unwrap();
    assert_eq!(decoded["palette"].as_array().unwrap().len(), 4);
    assert_eq!(decoded["events"].as_array().unwrap().len(), 14);

    let _ = fs::remove_dir_all(&work_dir);
}

#[test]
fn timeline_wav_export_with_normalize_hits_minus_1_dbfs() {
    let bin = env!("CARGO_BIN_EXE_opentact");
    let work_dir =
        std::env::temp_dir().join(format!("opentact_phase3_wav_{}", std::process::id()));
    fs::create_dir_all(&work_dir).unwrap();

    let src = presets_dir()
        .join("timelines")
        .join("desk_interaction.tact.json");
    let tact_out = work_dir.join("desk_interaction.tact");
    let wav_out = work_dir.join("desk_interaction.wav");

    assert!(Command::new(bin)
        .args(["compile", src.to_str().unwrap(), "-o", tact_out.to_str().unwrap()])
        .status()
        .unwrap()
        .success());

    let wav_res = Command::new(bin)
        .args([
            "export",
            tact_out.to_str().unwrap(),
            "--target",
            "wav",
            "--normalize",
            "--gain",
            "1.25",
            "-o",
            wav_out.to_str().unwrap(),
        ])
        .output()
        .expect("failed to run export wav");
    assert!(
        wav_res.status.success(),
        "export wav failed: {}",
        String::from_utf8_lossy(&wav_res.stderr)
    );

    let wav_bytes = fs::read(&wav_out).unwrap();
    assert_eq!(&wav_bytes[0..4], b"RIFF");
    assert_eq!(&wav_bytes[8..12], b"WAVE");
    assert_eq!(&wav_bytes[36..40], b"data");

    let mut peak = 0.0f32;
    let mut sum_sq = 0.0f64;
    let mut count = 0usize;
    for chunk in wav_bytes[44..].chunks_exact(2) {
        let s = (i16::from_le_bytes([chunk[0], chunk[1]]) as f32) / 32_767.0;
        assert!(s.is_finite());
        peak = peak.max(s.abs());
        sum_sq += (s as f64) * (s as f64);
        count += 1;
    }

    let rms = (sum_sq / (count as f64)).sqrt() as f32;
    // -1.0 dBFS target is ~0.89125
    assert!(
        (peak - 0.891_25).abs() < 0.005,
        "expected normalized peak near 0.89125 (-1.0 dBFS), got {peak}"
    );
    assert!(rms > 0.02, "expected non-zero timeline RMS energy, got {rms}");

    let _ = fs::remove_dir_all(&work_dir);
}

#[test]
fn gltf_export_base64_round_trips_exact_bytes_and_uri_mode() {
    let bin = env!("CARGO_BIN_EXE_opentact");
    let work_dir =
        std::env::temp_dir().join(format!("opentact_phase3_gltf_{}", std::process::id()));
    fs::create_dir_all(&work_dir).unwrap();

    let src = presets_dir().join("polished_aluminum.tact.json");
    let tact_out = work_dir.join("polished_aluminum.tact");
    let gltf_inline = work_dir.join("polished_aluminum.gltf.json");
    let gltf_uri = work_dir.join("polished_aluminum_uri.gltf.json");

    assert!(Command::new(bin)
        .args(["compile", src.to_str().unwrap(), "-o", tact_out.to_str().unwrap()])
        .status()
        .unwrap()
        .success());
    let original_bytes = fs::read(&tact_out).unwrap();
    assert_eq!(original_bytes.len(), 20);

    let inline_res = Command::new(bin)
        .args([
            "export",
            tact_out.to_str().unwrap(),
            "--target",
            "gltf",
            "-o",
            gltf_inline.to_str().unwrap(),
        ])
        .output()
        .expect("failed to export inline gltf");
    assert!(inline_res.status.success());

    let doc: Value = serde_json::from_slice(&fs::read(&gltf_inline).unwrap()).unwrap();
    assert_eq!(doc["extensionsUsed"][0], "EXT_opentact_material");
    let ext = &doc["materials"][0]["extensions"]["EXT_opentact_material"];
    assert_eq!(ext["version"], "0.3");
    assert_eq!(ext["mimeType"], "application/vnd.opentact");
    assert_eq!(ext["byteLength"], 20);
    assert!(ext.get("uri").is_none());

    let b64 = ext["data"].as_str().unwrap();
    assert_eq!(b64.len(), 28);
    let round_tripped = decode_base64(b64);
    assert_eq!(
        round_tripped, original_bytes,
        "decoded glTF Base64 must match .tact binary bit-for-bit"
    );

    let uri_res = Command::new(bin)
        .args([
            "export",
            tact_out.to_str().unwrap(),
            "--target",
            "gltf",
            "--uri",
            "materials/polished_aluminum.tact",
            "-o",
            gltf_uri.to_str().unwrap(),
        ])
        .output()
        .expect("failed to export uri gltf");
    assert!(uri_res.status.success());

    let uri_doc: Value = serde_json::from_slice(&fs::read(&gltf_uri).unwrap()).unwrap();
    let uri_ext = &uri_doc["materials"][0]["extensions"]["EXT_opentact_material"];
    assert_eq!(uri_ext["uri"], "materials/polished_aluminum.tact");
    assert!(uri_ext.get("data").is_none());

    let _ = fs::remove_dir_all(&work_dir);
}

#[test]
fn stress_multichunk_timeline_end_to_end_with_player() {
    use opentact_core::{
        encode_timeline, validate_timeline, ChunkIter, Material, PaletteEntry, PaletteIter,
        ThermalProperties, TimelineEvent, TimelineEventKind, TimelineIter, CHUNK_MATERIAL_PALETTE,
        CHUNK_TIMELINE_EVENTS,
    };
    use opentact_synth::{SynthConfig, TimelinePlayer};

    // >= 16 materials (> 255 B -> >= 2 chained 0x03 chunks)
    let mut palette = Vec::with_capacity(24);
    for i in 0..24u8 {
        palette.push(PaletteEntry {
            material_id: i,
            material: Material {
                roughness: 0.1 + (i as f32) * 0.035,
                grain_density: 0.2 + (i as f32) * 0.03,
                friction: 0.3 + (i as f32) * 0.025,
                stiffness: 0.75,
                damping: 0.35,
                transient_impact: 0.80,
                resonant_freq_hz: 40.0 + (i as f32) * 14.0,
                thermal: Some(ThermalProperties {
                    temperature_c: 20.0 + (i as f32) * 0.5,
                    conductivity: 0.4,
                }),
            },
        });
    }

    // >= 80 events (> 255 B -> >= 2 chained 0x04 chunks)
    let mut events = Vec::with_capacity(90);
    let mut expected_ts = Vec::with_capacity(90);
    let mut running_ts = 0u64;
    for i in 0..90usize {
        let delta_ms: u32 = if i == 0 {
            0
        } else if i % 3 == 0 {
            160 // 2-byte VLQ
        } else {
            40 // 1-byte VLQ
        };
        running_ts += u64::from(delta_ms);
        expected_ts.push(running_ts);

        let mat_id = (i % 24) as u8;
        let kind = match i % 4 {
            0 => TimelineEventKind::TouchStart {
                material_id: mat_id,
                normal_force_n: 1.4,
            },
            1 => TimelineEventKind::Slide {
                velocity_m_s: 0.22,
                normal_force_n: 1.6,
            },
            2 => TimelineEventKind::Impact {
                material_id: mat_id,
                intensity: 0.90,
            },
            _ => TimelineEventKind::TouchEnd,
        };
        events.push(TimelineEvent {
            delta_ms,
            timestamp_ms: running_ts,
            kind,
        });
    }

    let mut bin = vec![0u8; 1024];
    let len = encode_timeline(&palette, &events, &mut bin).unwrap();
    bin.truncate(len);

    let mut p_chunks = 0usize;
    let mut e_chunks = 0usize;
    for c in ChunkIter::from_payload(&bin).unwrap() {
        let chunk = c.unwrap();
        assert!(chunk.payload.len() <= 255);
        if chunk.chunk_type == CHUNK_MATERIAL_PALETTE {
            p_chunks += 1;
        } else if chunk.chunk_type == CHUNK_TIMELINE_EVENTS {
            e_chunks += 1;
        }
    }
    assert!(p_chunks >= 2);
    assert!(e_chunks >= 2);
    assert_eq!(validate_timeline(&bin).unwrap(), running_ts);
    assert_eq!(PaletteIter::from_payload(&bin).unwrap().count(), 24);

    let decoded_ts: Vec<u64> = TimelineIter::from_payload(&bin)
        .unwrap()
        .map(|r| r.unwrap().timestamp_ms)
        .collect();
    assert_eq!(decoded_ts, expected_ts);

    let sample_rate = 8_000u32;
    let total_frames = ((running_ts + 200) * u64::from(sample_rate) / 1000) as usize;
    let mut pcm = vec![0.0f32; total_frames];
    let mut player = TimelinePlayer::new(&bin, SynthConfig::new(sample_rate)).unwrap();
    player.render(&mut pcm).unwrap();
    assert!(player.is_finished());

    let mut peak = 0.0f32;
    for &s in &pcm {
        assert!(s.is_finite());
        assert!((-1.0..=1.0).contains(&s));
        peak = peak.max(s.abs());
    }
    assert!(peak > 0.20, "expected audible synthesis across multichunk timeline");
}

#[test]
fn exporters_handle_timeline_inputs_deterministically_without_panic() {
    let bin = env!("CARGO_BIN_EXE_opentact");
    let work_dir =
        std::env::temp_dir().join(format!("opentact_phase3_exp_tl_{}", std::process::id()));
    fs::create_dir_all(&work_dir).unwrap();

    let src = presets_dir()
        .join("timelines")
        .join("desk_interaction.tact.json");
    let tact_out = work_dir.join("desk_interaction.tact");
    assert!(Command::new(bin)
        .args(["compile", src.to_str().unwrap(), "-o", tact_out.to_str().unwrap()])
        .status()
        .unwrap()
        .success());

    let (target, out_name) = ("gltf", "out.gltf.json");
    let out_file = work_dir.join(out_name);
    let res = Command::new(bin)
        .args([
            "export",
            tact_out.to_str().unwrap(),
            "--target",
            target,
            "-o",
            out_file.to_str().unwrap(),
        ])
        .output()
        .expect("failed to execute export");

    assert!(
        !res.status.success(),
        "expected deterministic non-zero error for `{target}` on Timeline input"
    );
    let stderr = String::from_utf8_lossy(&res.stderr);
    assert!(stderr.contains("error:"), "missing error prefix: {stderr}");
    assert!(
        stderr.contains("single-material"),
        "missing descriptive single-material explanation: {stderr}"
    );
    assert!(
        !stderr.contains("panicked"),
        "CLI must never panic on Timeline input: {stderr}"
    );
    assert!(!out_file.exists(), "no partial file should be created");

    let _ = fs::remove_dir_all(&work_dir);
}
