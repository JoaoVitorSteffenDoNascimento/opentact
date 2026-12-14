//! Native CLI tool (`opentact`) for compiling, decoding, inspecting, and exporting `.tact` materials.

mod export_ahap;
mod export_cheader;
mod export_gltf;
mod export_preview;
mod export_wav;

use std::{
    env,
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
    process,
};

use opentact_capture::{capture_from_wav_file, CaptureConfig};
use opentact_core::{
    decode, decode_header, encode, encode_timeline,
    quantize::{dequantize_freq_hz, dequantize_temp_c, dequantize_unit},
    validate_timeline, ChunkIter, Material, PaletteEntry, PaletteIter, ThermalProperties,
    TimelineEvent, TimelineEventKind, TimelineIter, CAP_MECHANICAL, CAP_THERMAL, CAP_TIMELINE,
    CAP_TRANSIENT, CHUNK_MATERIAL_PALETTE, CHUNK_SURFACE_MECHANICS, CHUNK_THERMAL,
    CHUNK_TIMELINE_EVENTS, HEADER_SIZE, MAX_MATERIAL_BYTES, TLV_HEADER_SIZE,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
struct JsonThermal {
    temperature_c: f32,
    conductivity: f32,
}

#[derive(Debug, Serialize, Deserialize)]
struct JsonMaterial {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    roughness: f32,
    grain_density: f32,
    friction: f32,
    stiffness: f32,
    damping: f32,
    transient_impact: f32,
    resonant_freq_hz: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    thermal: Option<JsonThermal>,
}

impl From<JsonMaterial> for Material {
    fn from(j: JsonMaterial) -> Self {
        Self {
            roughness: j.roughness,
            grain_density: j.grain_density,
            friction: j.friction,
            stiffness: j.stiffness,
            damping: j.damping,
            transient_impact: j.transient_impact,
            resonant_freq_hz: j.resonant_freq_hz,
            thermal: j.thermal.map(|t| ThermalProperties {
                temperature_c: t.temperature_c,
                conductivity: t.conductivity,
            }),
        }
    }
}

impl From<Material> for JsonMaterial {
    fn from(m: Material) -> Self {
        Self {
            name: None,
            description: None,
            roughness: round_display(m.roughness, 4),
            grain_density: round_display(m.grain_density, 4),
            friction: round_display(m.friction, 4),
            stiffness: round_display(m.stiffness, 4),
            damping: round_display(m.damping, 4),
            transient_impact: round_display(m.transient_impact, 4),
            resonant_freq_hz: round_display(m.resonant_freq_hz, 2),
            thermal: m.thermal.map(|t| JsonThermal {
                temperature_c: round_display(t.temperature_c, 2),
                conductivity: round_display(t.conductivity, 4),
            }),
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct JsonPaletteEntry {
    material_id: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    roughness: f32,
    grain_density: f32,
    friction: f32,
    stiffness: f32,
    damping: f32,
    transient_impact: f32,
    resonant_freq_hz: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    thermal: Option<JsonThermal>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum JsonTimelineEvent {
    TouchStart {
        delta_ms: u32,
        material_id: u8,
        normal_force_n: f32,
    },
    Slide {
        delta_ms: u32,
        velocity_m_s: f32,
        normal_force_n: f32,
    },
    Impact {
        delta_ms: u32,
        material_id: u8,
        intensity: f32,
    },
    TouchEnd {
        delta_ms: u32,
    },
}

#[derive(Debug, Serialize, Deserialize)]
struct JsonTimeline {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    palette: Vec<JsonPaletteEntry>,
    events: Vec<JsonTimelineEvent>,
}

impl From<JsonPaletteEntry> for PaletteEntry {
    fn from(p: JsonPaletteEntry) -> Self {
        Self {
            material_id: p.material_id,
            material: Material {
                roughness: p.roughness,
                grain_density: p.grain_density,
                friction: p.friction,
                stiffness: p.stiffness,
                damping: p.damping,
                transient_impact: p.transient_impact,
                resonant_freq_hz: p.resonant_freq_hz,
                thermal: p.thermal.map(|t| ThermalProperties {
                    temperature_c: t.temperature_c,
                    conductivity: t.conductivity,
                }),
            },
        }
    }
}

impl From<PaletteEntry> for JsonPaletteEntry {
    fn from(p: PaletteEntry) -> Self {
        let m = p.material;
        Self {
            material_id: p.material_id,
            name: None,
            roughness: round_display(m.roughness, 4),
            grain_density: round_display(m.grain_density, 4),
            friction: round_display(m.friction, 4),
            stiffness: round_display(m.stiffness, 4),
            damping: round_display(m.damping, 4),
            transient_impact: round_display(m.transient_impact, 4),
            resonant_freq_hz: round_display(m.resonant_freq_hz, 2),
            thermal: m.thermal.map(|t| JsonThermal {
                temperature_c: round_display(t.temperature_c, 2),
                conductivity: round_display(t.conductivity, 4),
            }),
        }
    }
}

impl From<JsonTimelineEvent> for TimelineEvent {
    fn from(ev: JsonTimelineEvent) -> Self {
        match ev {
            JsonTimelineEvent::TouchStart {
                delta_ms,
                material_id,
                normal_force_n,
            } => Self {
                delta_ms,
                timestamp_ms: 0,
                kind: TimelineEventKind::TouchStart {
                    material_id,
                    normal_force_n,
                },
            },
            JsonTimelineEvent::Slide {
                delta_ms,
                velocity_m_s,
                normal_force_n,
            } => Self {
                delta_ms,
                timestamp_ms: 0,
                kind: TimelineEventKind::Slide {
                    velocity_m_s,
                    normal_force_n,
                },
            },
            JsonTimelineEvent::Impact {
                delta_ms,
                material_id,
                intensity,
            } => Self {
                delta_ms,
                timestamp_ms: 0,
                kind: TimelineEventKind::Impact {
                    material_id,
                    intensity,
                },
            },
            JsonTimelineEvent::TouchEnd { delta_ms } => Self {
                delta_ms,
                timestamp_ms: 0,
                kind: TimelineEventKind::TouchEnd,
            },
        }
    }
}

impl From<TimelineEvent> for JsonTimelineEvent {
    fn from(ev: TimelineEvent) -> Self {
        match ev.kind {
            TimelineEventKind::TouchStart {
                material_id,
                normal_force_n,
            } => Self::TouchStart {
                delta_ms: ev.delta_ms,
                material_id,
                normal_force_n: round_display(normal_force_n, 4),
            },
            TimelineEventKind::Slide {
                velocity_m_s,
                normal_force_n,
            } => Self::Slide {
                delta_ms: ev.delta_ms,
                velocity_m_s: round_display(velocity_m_s, 4),
                normal_force_n: round_display(normal_force_n, 4),
            },
            TimelineEventKind::Impact {
                material_id,
                intensity,
            } => Self::Impact {
                delta_ms: ev.delta_ms,
                material_id,
                intensity: round_display(intensity, 4),
            },
            TimelineEventKind::TouchEnd => Self::TouchEnd {
                delta_ms: ev.delta_ms,
            },
        }
    }
}

fn round_display(value: f32, decimals: u32) -> f32 {
    let factor = 10_f32.powi(decimals as i32);
    (value * factor).round() / factor
}

fn print_help() {
    println!(
        "\
opentact {} — OpenTact (.tact) tactile material compiler, inspector & synthesizer

USAGE:
    opentact compile <input.tact.json> -o <output.tact>
    opentact decode <input.tact>
    opentact inspect <input.tact>
    opentact export <input.tact|.tact.json> --target <wav|ahap|preview|gltf|c-header> -o <output> [OPTIONS]
    opentact capture <input.wav> -o <output.tact> [--json <output.tact.json>] [--material-name <name>] [--velocity <m/s>]

COMMANDS:
    compile    Compile a material or Timeline .tact.json into a compact .tact binary
    decode     Decode a single-material or Timeline .tact binary back into JSON
    inspect    Display an annotated section hex dump, palette, and Timeline events
    export     Synthesize or package tactile output to WAV, AHAP, HTML preview, glTF, or C99 header
    capture    Infer OpenTact physical material parameters from a WAV contact/slide recording

OPTIONS:
    -o, --output <PATH>        Output file path (`compile`, `export`, `capture`)
        --target <TARGET>      Export target: `wav`, `ahap`, `preview`, `gltf`, or `c-header`
        --duration <SECONDS>   Duration in seconds (default: 2.0 for material, auto for Timeline)
        --velocity <M_PER_S>   Peak sliding velocity in m/s for WAV export or capture (default: 0.15)
        --normal-force <N>     Estimated normal contact force in N for capture (default: 1.2)
        --sample-rate <HZ>     Sample rate in Hz for WAV (default: 44100)
        --gain <FACTOR>        Linear output gain multiplier for WAV (default: 1.0)
        --normalize            Normalize WAV peak amplitude to -1.0 dBFS (~0.8913)
        --uri <PATH>           External `.tact` URI for `gltf` instead of inline Base64 `data`
        --wasm <PATH>          Optional `opentact_wasm.wasm` path to embed in `preview`
        --json <PATH>          Optional `.tact.json` output path for `capture`
        --material-name <NAME> Optional material display name when writing `--json` in `capture`
    -h, --help                 Print this help message
    -V, --version              Print version information",
        env!("CARGO_PKG_VERSION")
    );
}

fn main() {
    if let Err(err) = run() {
        eprintln!("error: {err}");
        process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        print_help();
        return Err(
            "missing subcommand (expected `compile`, `decode`, `inspect`, `export`, or `capture`)"
                .to_string(),
        );
    }

    match args[0].as_str() {
        "-h" | "--help" => {
            print_help();
            Ok(())
        }
        "-V" | "--version" => {
            println!("opentact {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        "compile" => cmd_compile(&args[1..]),
        "decode" => cmd_decode(&args[1..]),
        "inspect" => cmd_inspect(&args[1..]),
        "export" => cmd_export(&args[1..]),
        "capture" => cmd_capture(&args[1..]),
        other => Err(format!(
            "unknown subcommand `{other}` (run `opentact --help` for usage)"
        )),
    }
}

fn compile_json_bytes(
    json_bytes: &[u8],
    input_path: &Path,
) -> Result<(Option<String>, Vec<u8>, bool), String> {
    let raw_val: serde_json::Value = serde_json::from_slice(json_bytes)
        .map_err(|e| format!("invalid JSON in `{}`: {e}", input_path.display()))?;

    let is_timeline = raw_val.get("palette").is_some() && raw_val.get("events").is_some();

    if is_timeline {
        let parsed: JsonTimeline = serde_json::from_value(raw_val)
            .map_err(|e| format!("invalid Timeline JSON in `{}`: {e}", input_path.display()))?;
        let name = parsed.name.clone();
        let palette: Vec<PaletteEntry> = parsed.palette.into_iter().map(Into::into).collect();
        let events: Vec<TimelineEvent> = parsed.events.into_iter().map(Into::into).collect();

        // Worst-case upper bound: header (7) + palette (13 B/entry w/ headers) + events (9 B/ev w/ headers)
        let cap = 16 + palette.len() * 14 + events.len() * 10;
        let mut buf = vec![0u8; cap];
        let written = encode_timeline(&palette, &events, &mut buf)
            .map_err(|e| format!("failed to encode Timeline `{}`: {e}", input_path.display()))?;
        buf.truncate(written);
        Ok((name, buf, false))
    } else {
        let parsed: JsonMaterial = serde_json::from_value(raw_val)
            .map_err(|e| format!("invalid Material JSON in `{}`: {e}", input_path.display()))?;
        let name = parsed.name.clone();
        let material = Material::from(parsed);
        let mut buf = [0u8; MAX_MATERIAL_BYTES];
        let written = encode(&material, &mut buf)
            .map_err(|e| format!("failed to encode `{}`: {e}", input_path.display()))?;
        Ok((name, buf[..written].to_vec(), true))
    }
}

fn cmd_compile(args: &[String]) -> Result<(), String> {
    let mut input_path: Option<PathBuf> = None;
    let mut output_path: Option<PathBuf> = None;

    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "-h" | "--help" => {
                print_help();
                return Ok(());
            }
            "-o" | "--output" => {
                i += 1;
                let Some(val) = args.get(i) else {
                    return Err(format!("option `{arg}` requires an output file path"));
                };
                output_path = Some(PathBuf::from(val));
            }
            _ if arg.starts_with("-o") && arg.len() > 2 => {
                output_path = Some(PathBuf::from(&arg[2..]));
            }
            _ if arg.starts_with("--output=") => {
                output_path = Some(PathBuf::from(&arg["--output=".len()..]));
            }
            _ if arg.starts_with('-') => {
                return Err(format!("unknown option `{arg}` for `compile`"));
            }
            _ => {
                if input_path.is_some() {
                    return Err(format!("unexpected positional argument `{arg}`"));
                }
                input_path = Some(PathBuf::from(arg));
            }
        }
        i += 1;
    }

    let input_path = input_path.ok_or("missing `<input.tact.json>` path")?;
    let output_path = output_path.ok_or("missing `-o <output.tact>` option")?;

    let json_bytes = fs::read(&input_path)
        .map_err(|e| format!("failed to read `{}`: {e}", input_path.display()))?;
    let json_size = json_bytes.len();
    let (title, out_bytes, is_single_ble) = compile_json_bytes(&json_bytes, &input_path)?;

    let binary_size = out_bytes.len();
    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| {
                format!(
                    "failed to create output directory `{}`: {e}",
                    parent.display()
                )
            })?;
        }
    }

    fs::write(&output_path, &out_bytes)
        .map_err(|e| format!("failed to write `{}`: {e}", output_path.display()))?;

    let ratio = (json_size as f64) / (binary_size as f64);
    let savings_pct = (1.0 - (binary_size as f64) / (json_size as f64)) * 100.0;

    if let Some(name) = title {
        println!("Compiled `{name}` -> {}", output_path.display());
    } else {
        println!("Compiled -> {}", output_path.display());
    }
    println!(
        "  JSON size   : {json_size} bytes\n  Binary size : {binary_size} bytes\n  Compression : {ratio:.2}x ({savings_pct:.1}% smaller)"
    );
    if is_single_ble {
        let ble_status = if binary_size <= MAX_MATERIAL_BYTES {
            "fits in 1 BLE 4.0 ATT packet (<= 20 B)"
        } else {
            "exceeds 20 B BLE 4.0 ATT packet limit"
        };
        println!("  BLE MTU     : {ble_status}");
    } else {
        let dur_ms = validate_timeline(&out_bytes).unwrap_or(0);
        println!("  Timeline    : {:.3} s duration", (dur_ms as f64) / 1000.0);
    }

    Ok(())
}

fn cmd_decode(args: &[String]) -> Result<(), String> {
    let path = parse_single_path(args, "decode")?;
    let bytes = fs::read(&path).map_err(|e| format!("failed to read `{}`: {e}", path.display()))?;
    let header =
        decode_header(&bytes).map_err(|e| format!("failed to decode `{}`: {e}", path.display()))?;

    let pretty = if (header.capabilities & CAP_TIMELINE) != 0 {
        let _ = validate_timeline(&bytes)
            .map_err(|e| format!("invalid timeline in `{}`: {e}", path.display()))?;
        let mut palette = Vec::new();
        for res in PaletteIter::from_payload(&bytes).map_err(|e| format!("{e}"))? {
            palette.push(JsonPaletteEntry::from(res.map_err(|e| format!("{e}"))?));
        }
        let mut events = Vec::new();
        for res in TimelineIter::from_payload(&bytes).map_err(|e| format!("{e}"))? {
            events.push(JsonTimelineEvent::from(res.map_err(|e| format!("{e}"))?));
        }
        let timeline = JsonTimeline {
            name: None,
            description: None,
            palette,
            events,
        };
        serde_json::to_string_pretty(&timeline)
            .map_err(|e| format!("failed to serialize Timeline JSON: {e}"))?
    } else {
        let material =
            decode(&bytes).map_err(|e| format!("failed to decode `{}`: {e}", path.display()))?;
        let json = JsonMaterial::from(material);
        serde_json::to_string_pretty(&json)
            .map_err(|e| format!("failed to serialize JSON: {e}"))?
    };

    println!("{pretty}");
    Ok(())
}

fn cmd_inspect(args: &[String]) -> Result<(), String> {
    let path = parse_single_path(args, "inspect")?;
    let bytes = fs::read(&path).map_err(|e| format!("failed to read `{}`: {e}", path.display()))?;
    let report = format_inspect_report(&path, &bytes)?;
    print!("{report}");
    Ok(())
}

fn parse_single_path(args: &[String], subcommand: &str) -> Result<PathBuf, String> {
    let mut path: Option<PathBuf> = None;
    for arg in args {
        match arg.as_str() {
            "-h" | "--help" => {
                print_help();
                process::exit(0);
            }
            a if a.starts_with('-') => {
                return Err(format!("unknown option `{a}` for `{subcommand}`"));
            }
            _ => {
                if path.is_some() {
                    return Err(format!("unexpected extra argument `{arg}`"));
                }
                path = Some(PathBuf::from(arg));
            }
        }
    }
    path.ok_or_else(|| format!("missing `<input.tact>` path for `{subcommand}`"))
}

fn format_hex_inline(bytes: &[u8]) -> String {
    let mut out = String::new();
    for (idx, b) in bytes.iter().enumerate() {
        if idx > 0 {
            out.push(' ');
        }
        let _ = write!(out, "{b:02X}");
    }
    out
}

fn format_capabilities(caps: u16) -> String {
    let mut flags = Vec::new();
    if caps & CAP_MECHANICAL != 0 {
        flags.push("CAP_MECHANICAL");
    }
    if caps & CAP_TRANSIENT != 0 {
        flags.push("CAP_TRANSIENT");
    }
    if caps & CAP_THERMAL != 0 {
        flags.push("CAP_THERMAL");
    }
    if caps & CAP_TIMELINE != 0 {
        flags.push("CAP_TIMELINE");
    }
    let reserved = caps & !(CAP_MECHANICAL | CAP_TRANSIENT | CAP_THERMAL | CAP_TIMELINE);
    if reserved != 0 {
        flags.push("RESERVED_BITS");
    }
    if flags.is_empty() {
        "NONE".to_string()
    } else {
        flags.join(" | ")
    }
}

fn format_inspect_report(path: &Path, bytes: &[u8]) -> Result<String, String> {
    let header =
        decode_header(bytes).map_err(|e| format!("invalid header in `{}`: {e}", path.display()))?;
    let is_timeline = (header.capabilities & CAP_TIMELINE) != 0;

    let mut out = String::new();
    let _ = writeln!(out, "OpenTact Binary Inspection: {}", path.display());
    if is_timeline {
        let duration_ms = validate_timeline(bytes)
            .map_err(|e| format!("invalid timeline in `{}`: {e}", path.display()))?;
        let _ = writeln!(
            out,
            "Type         : Timeline Stream ({} bytes, {:.3} s)",
            bytes.len(),
            (duration_ms as f64) / 1000.0
        );
    } else {
        let ble_note = if bytes.len() <= MAX_MATERIAL_BYTES {
            "OK (fits single 20 B BLE 4.0 ATT packet)"
        } else {
            "EXCEEDS 20 B BLE ATT limit"
        };
        let _ = writeln!(out, "Size         : {} bytes [{ble_note}]", bytes.len());
    }
    let _ = writeln!(
        out,
        "Version      : v{}.{}",
        header.version_major, header.version_minor
    );
    let _ = writeln!(
        out,
        "Capabilities : 0x{:04X} ({})",
        header.capabilities,
        format_capabilities(header.capabilities)
    );
    let _ = writeln!(out);
    let _ = writeln!(out, "Annotated Hex Dump:");
    let _ = writeln!(
        out,
        "  [0x00..0x{HEADER_SIZE:02X}] HEADER ({HEADER_SIZE} B): {}",
        format_hex_inline(&bytes[..HEADER_SIZE])
    );
    let _ = writeln!(
        out,
        "    0x00..0x04  {}  magic = \"TACT\"",
        format_hex_inline(&bytes[0..4])
    );
    let _ = writeln!(
        out,
        "    0x04        {:02X}           version = v{}.{}",
        bytes[4], header.version_major, header.version_minor
    );
    let _ = writeln!(
        out,
        "    0x05..0x07  {}        capabilities = 0x{:04X}",
        format_hex_inline(&bytes[5..7]),
        header.capabilities
    );

    let iter = ChunkIter::from_payload(bytes).map_err(|e| format!("TLV error: {e}"))?;
    for chunk_res in iter {
        let chunk = chunk_res.map_err(|e| format!("TLV error: {e}"))?;
        let chunk_end = chunk.offset + TLV_HEADER_SIZE + chunk.payload.len();
        let chunk_name = match chunk.chunk_type {
            CHUNK_SURFACE_MECHANICS => "SURFACE_MECHANICS",
            CHUNK_THERMAL => "THERMAL",
            CHUNK_MATERIAL_PALETTE => "MATERIAL_PALETTE",
            CHUNK_TIMELINE_EVENTS => "TIMELINE_EVENTS",
            _ => "UNKNOWN_EXTENSION (skipped by v0.3)",
        };

        let _ = writeln!(
            out,
            "  [0x{:02X}..0x{:02X}] CHUNK 0x{:02X} {chunk_name} ({} + {} = {} B): {}",
            chunk.offset,
            chunk_end,
            chunk.chunk_type,
            TLV_HEADER_SIZE,
            chunk.payload.len(),
            TLV_HEADER_SIZE + chunk.payload.len(),
            format_hex_inline(&bytes[chunk.offset..chunk_end])
        );
        let _ = writeln!(
            out,
            "    0x{:02X}..0x{:02X}  {:02X} {:02X}        tlv(type=0x{:02X}, len={})",
            chunk.offset,
            chunk.offset + TLV_HEADER_SIZE,
            chunk.chunk_type,
            chunk.payload.len(),
            chunk.chunk_type,
            chunk.payload.len()
        );

        let p_off = chunk.offset + TLV_HEADER_SIZE;
        match chunk.chunk_type {
            CHUNK_SURFACE_MECHANICS => {
                let labels = [
                    ("roughness", dequantize_unit(chunk.payload[0]), ""),
                    ("grain_density", dequantize_unit(chunk.payload[1]), ""),
                    ("friction", dequantize_unit(chunk.payload[2]), ""),
                    ("stiffness", dequantize_unit(chunk.payload[3]), ""),
                    ("damping", dequantize_unit(chunk.payload[4]), ""),
                    ("transient_impact", dequantize_unit(chunk.payload[5]), ""),
                    (
                        "resonant_freq_hz",
                        dequantize_freq_hz(chunk.payload[6]),
                        " Hz",
                    ),
                ];
                for (i, (name, val, unit)) in labels.iter().enumerate() {
                    let raw = chunk.payload[i];
                    let _ = writeln!(
                        out,
                        "    0x{:02X}        {raw:02X}           {name:<17} = {raw:>3} -> {val:.4}{unit}",
                        p_off + i
                    );
                }
            }
            CHUNK_THERMAL => {
                let t_raw = chunk.payload[0];
                let c_raw = chunk.payload[1];
                let _ = writeln!(
                    out,
                    "    0x{:02X}        {t_raw:02X}           {:<17} = {t_raw:>3} -> {:.2} C",
                    p_off,
                    "temperature_c",
                    dequantize_temp_c(t_raw)
                );
                let _ = writeln!(
                    out,
                    "    0x{:02X}        {c_raw:02X}           {:<17} = {c_raw:>3} -> {:.4}",
                    p_off + 1,
                    "conductivity",
                    dequantize_unit(c_raw)
                );
            }
            _ => {
                let _ = writeln!(
                    out,
                    "    0x{:02X}..0x{:02X}  {}  ({} bytes payload)",
                    p_off,
                    chunk_end,
                    format_hex_inline(chunk.payload),
                    chunk.payload.len()
                );
            }
        }
    }

    let _ = writeln!(out);
    if is_timeline {
        let _ = writeln!(out, "Material Palette:");
        for entry_res in PaletteIter::from_payload(bytes).map_err(|e| format!("{e}"))? {
            let e = entry_res.map_err(|err| format!("{err}"))?;
            let m = e.material;
            let thermal_str = match m.thermal {
                Some(t) => format!("{:.2}C/cond={:.2}", t.temperature_c, t.conductivity),
                None => "none".to_string(),
            };
            let _ = writeln!(
                out,
                "  id={:<3} rough={:.2} grain={:.2} fric={:.2} stiff={:.2} damp={:.2} imp={:.2} freq={:>6.1} Hz thermal={}",
                e.material_id,
                m.roughness,
                m.grain_density,
                m.friction,
                m.stiffness,
                m.damping,
                m.transient_impact,
                m.resonant_freq_hz,
                thermal_str
            );
        }

        let _ = writeln!(out);
        let _ = writeln!(out, "Timeline Events:");
        let _ = writeln!(out, "  Time (ms)     Delta  Event         MatID  Parameters");
        let _ = writeln!(
            out,
            "  ---------  --------  -----------  ------  ----------------------------------"
        );
        for ev_res in TimelineIter::from_payload(bytes).map_err(|e| format!("{e}"))? {
            let ev = ev_res.map_err(|e| format!("{e}"))?;
            let (kind_str, mat_col, params) = match ev.kind {
                TimelineEventKind::TouchStart {
                    material_id,
                    normal_force_n,
                } => (
                    "TOUCH_START",
                    format!("{material_id}"),
                    format!("normal_force = {normal_force_n:.3} N"),
                ),
                TimelineEventKind::Slide {
                    velocity_m_s,
                    normal_force_n,
                } => (
                    "SLIDE",
                    "-".to_string(),
                    format!("velocity = {velocity_m_s:.3} m/s, force = {normal_force_n:.3} N"),
                ),
                TimelineEventKind::Impact {
                    material_id,
                    intensity,
                } => (
                    "IMPACT",
                    format!("{material_id}"),
                    format!("intensity = {intensity:.3}"),
                ),
                TimelineEventKind::TouchEnd => ("TOUCH_END", "-".to_string(), "release".to_string()),
            };
            let _ = writeln!(
                out,
                "  {:>9}  +{:<7}  {:<11}  {:>6}  {}",
                ev.timestamp_ms, ev.delta_ms, kind_str, mat_col, params
            );
        }
    } else {
        let material =
            decode(bytes).map_err(|e| format!("failed to decode `{}`: {e}", path.display()))?;
        let _ = writeln!(out, "Decoded Physical Parameters:");
        let _ = writeln!(out, "  roughness        : {:.4}", material.roughness);
        let _ = writeln!(out, "  grain_density    : {:.4}", material.grain_density);
        let _ = writeln!(out, "  friction         : {:.4}", material.friction);
        let _ = writeln!(out, "  stiffness        : {:.4}", material.stiffness);
        let _ = writeln!(out, "  damping          : {:.4}", material.damping);
        let _ = writeln!(
            out,
            "  transient_impact : {:.4}",
            material.transient_impact
        );
        let _ = writeln!(
            out,
            "  resonant_freq_hz : {:.2} Hz",
            material.resonant_freq_hz
        );
        match material.thermal {
            Some(t) => {
                let _ = writeln!(out, "  thermal.temp     : {:.2} C", t.temperature_c);
                let _ = writeln!(out, "  thermal.cond     : {:.4}", t.conductivity);
            }
            None => {
                let _ = writeln!(out, "  thermal          : None (chunk 0x02 omitted)");
            }
        }
    }

    Ok(out)
}

#[derive(Clone, Copy)]
enum ExportTarget {
    Wav,
    Ahap,
    Preview,
    Gltf,
    CHeader,
}

impl ExportTarget {
    fn parse(raw: &str) -> Result<Self, String> {
        match raw.to_ascii_lowercase().as_str() {
            "wav" => Ok(Self::Wav),
            "ahap" => Ok(Self::Ahap),
            "preview" | "html" => Ok(Self::Preview),
            "gltf" => Ok(Self::Gltf),
            "c-header" | "cheader" | "h" => Ok(Self::CHeader),
            _ => Err(format!(
                "unsupported export target `{raw}` (expected `wav`, `ahap`, `preview`, `gltf`, or `c-header`)"
            )),
        }
    }
}

fn discover_wasm_bytes() -> Option<Vec<u8>> {
    let candidates = [
        Path::new("target/wasm32-unknown-unknown/release/opentact_wasm.wasm"),
        Path::new("target/wasm32-unknown-unknown/debug/opentact_wasm.wasm"),
    ];
    for c in candidates {
        if let Ok(bytes) = fs::read(c) {
            return Some(bytes);
        }
    }
    if let Ok(exe) = env::current_exe() {
        if let Some(target_dir) = exe.parent().and_then(|p| p.parent()) {
            for profile in ["release", "debug"] {
                let p = target_dir
                    .join("wasm32-unknown-unknown")
                    .join(profile)
                    .join("opentact_wasm.wasm");
                if let Ok(bytes) = fs::read(p) {
                    return Some(bytes);
                }
            }
        }
    }
    None
}

fn next_arg_value<'a>(args: &'a [String], i: &mut usize, flag: &str) -> Result<&'a str, String> {
    *i += 1;
    args.get(*i)
        .map(String::as_str)
        .ok_or_else(|| format!("option `{flag}` requires a value"))
}

fn cmd_export(args: &[String]) -> Result<(), String> {
    let mut input_path: Option<PathBuf> = None;
    let mut output_path: Option<PathBuf> = None;
    let mut target: Option<ExportTarget> = None;
    let mut duration_s: Option<f32> = None;
    let mut velocity_m_s: f32 = 0.15;
    let mut sample_rate_hz: u32 = 44_100;
    let mut gain: f32 = 1.0;
    let mut normalize = false;
    let mut gltf_uri: Option<String> = None;
    let mut wasm_path: Option<PathBuf> = None;

    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "-h" | "--help" => {
                print_help();
                return Ok(());
            }
            "-o" | "--output" => {
                output_path = Some(PathBuf::from(next_arg_value(args, &mut i, arg)?));
            }
            "--target" => {
                target = Some(ExportTarget::parse(next_arg_value(args, &mut i, arg)?)?);
            }
            "--duration" => {
                let val = next_arg_value(args, &mut i, arg)?;
                duration_s = Some(
                    val.parse::<f32>()
                        .map_err(|_| format!("invalid `--duration` value `{val}`"))?,
                );
            }
            "--velocity" => {
                let val = next_arg_value(args, &mut i, arg)?;
                velocity_m_s = val
                    .parse::<f32>()
                    .map_err(|_| format!("invalid `--velocity` value `{val}`"))?;
            }
            "--sample-rate" => {
                let val = next_arg_value(args, &mut i, arg)?;
                sample_rate_hz = val
                    .parse::<u32>()
                    .map_err(|_| format!("invalid `--sample-rate` value `{val}`"))?;
            }
            "--gain" => {
                let val = next_arg_value(args, &mut i, arg)?;
                gain = val
                    .parse::<f32>()
                    .map_err(|_| format!("invalid `--gain` value `{val}`"))?;
            }
            "--normalize" => {
                normalize = true;
            }
            "--uri" => {
                gltf_uri = Some(next_arg_value(args, &mut i, arg)?.to_string());
            }
            "--wasm" => {
                wasm_path = Some(PathBuf::from(next_arg_value(args, &mut i, arg)?));
            }
            _ if arg.starts_with("-o") && arg.len() > 2 => {
                output_path = Some(PathBuf::from(&arg[2..]));
            }
            _ if arg.starts_with("--output=") => {
                output_path = Some(PathBuf::from(&arg["--output=".len()..]));
            }
            _ if arg.starts_with("--target=") => {
                target = Some(ExportTarget::parse(&arg["--target=".len()..])?);
            }
            _ if arg.starts_with("--duration=") => {
                let val = &arg["--duration=".len()..];
                duration_s = Some(
                    val.parse::<f32>()
                        .map_err(|_| format!("invalid `--duration` value `{val}`"))?,
                );
            }
            _ if arg.starts_with("--velocity=") => {
                let val = &arg["--velocity=".len()..];
                velocity_m_s = val
                    .parse::<f32>()
                    .map_err(|_| format!("invalid `--velocity` value `{val}`"))?;
            }
            _ if arg.starts_with("--sample-rate=") => {
                let val = &arg["--sample-rate=".len()..];
                sample_rate_hz = val
                    .parse::<u32>()
                    .map_err(|_| format!("invalid `--sample-rate` value `{val}`"))?;
            }
            _ if arg.starts_with("--gain=") => {
                let val = &arg["--gain=".len()..];
                gain = val
                    .parse::<f32>()
                    .map_err(|_| format!("invalid `--gain` value `{val}`"))?;
            }
            _ if arg.starts_with("--uri=") => {
                gltf_uri = Some(arg["--uri=".len()..].to_string());
            }
            _ if arg.starts_with("--wasm=") => {
                wasm_path = Some(PathBuf::from(&arg["--wasm=".len()..]));
            }
            _ if arg.starts_with('-') => {
                return Err(format!("unknown option `{arg}` for `export`"));
            }
            _ => {
                if input_path.is_some() {
                    return Err(format!("unexpected positional argument `{arg}`"));
                }
                input_path = Some(PathBuf::from(arg));
            }
        }
        i += 1;
    }

    let input_path = input_path.ok_or("missing `<input.tact|.tact.json>` path for `export`")?;
    let target = target.ok_or("missing `--target <wav|ahap|preview|gltf|c-header>` option")?;
    let output_path = output_path.ok_or("missing `-o <output>` option")?;

    let file_bytes = fs::read(&input_path)
        .map_err(|e| format!("failed to read `{}`: {e}", input_path.display()))?;
    let is_json_input = input_path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("json"));
    let raw_bytes = if is_json_input {
        compile_json_bytes(&file_bytes, &input_path)?.1
    } else {
        file_bytes
    };
    let header = decode_header(&raw_bytes)
        .map_err(|e| format!("failed to decode `{}`: {e}", input_path.display()))?;
    let is_timeline = (header.capabilities & CAP_TIMELINE) != 0;

    let stem = input_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("material");
    let label = stem.strip_suffix(".tact").unwrap_or(stem);

    match target {
        ExportTarget::Wav => {
            let stats = if is_timeline {
                export_wav::export_wav_timeline(
                    &raw_bytes,
                    &output_path,
                    duration_s,
                    sample_rate_hz,
                    gain,
                    normalize,
                )?
            } else {
                let material = decode(&raw_bytes)
                    .map_err(|e| format!("failed to decode `{}`: {e}", input_path.display()))?;
                export_wav::export_wav_material(
                    &material,
                    &output_path,
                    duration_s.unwrap_or(2.0),
                    velocity_m_s,
                    sample_rate_hz,
                    gain,
                    normalize,
                )?
            };
            let norm_note = if normalize { " (normalized -1.0 dBFS)" } else { "" };
            println!(
                "Exported WAV -> {}\n  Source      : {} bytes ({})\n  Sample rate : {} Hz (PCM 16-bit mono)\n  Duration    : {:.2} s ({} samples)\n  File size   : {} bytes\n  Peak / RMS  : {:.4} / {:.4}{norm_note}",
                output_path.display(),
                raw_bytes.len(),
                if is_timeline { "Timeline" } else { "Single Material" },
                stats.sample_rate_hz,
                stats.duration_s,
                stats.sample_count,
                stats.file_bytes,
                stats.peak_amplitude,
                stats.rms
            );
        }
        ExportTarget::Ahap => {
            if is_timeline {
                let bytes = export_ahap::export_ahap_timeline(&raw_bytes, label, &output_path)?;
                println!(
                    "Exported Apple AHAP v1.0 (Timeline) -> {}\n  File size   : {bytes} bytes",
                    output_path.display()
                );
            } else {
                let material = decode(&raw_bytes)
                    .map_err(|e| format!("failed to decode `{}`: {e}", input_path.display()))?;
                let dur = duration_s.unwrap_or(2.0);
                let bytes = export_ahap::export_ahap(&material, label, &output_path, dur)?;
                println!(
                    "Exported Apple AHAP v1.0 -> {}\n  Duration    : {:.2} s\n  File size   : {bytes} bytes",
                    output_path.display(),
                    dur
                );
            }
        }
        ExportTarget::Preview => {
            let wasm_bytes = match wasm_path {
                Some(ref p) => Some(
                    fs::read(p)
                        .map_err(|e| format!("failed to read `--wasm` `{}`: {e}", p.display()))?,
                ),
                None => discover_wasm_bytes(),
            };
            let engine_note = if wasm_bytes.is_some() {
                "embedded opentact-wasm"
            } else {
                "WebAudio DSP fallback"
            };
            let bytes = export_preview::export_preview(
                &raw_bytes,
                label,
                &output_path,
                wasm_bytes.as_deref(),
            )?;
            println!(
                "Exported Interactive Preview -> {}\n  Source size : {} bytes (.tact)\n  Engine      : {engine_note}\n  HTML size   : {bytes} bytes (self-contained, file:// ready)",
                output_path.display(),
                raw_bytes.len()
            );
        }
        ExportTarget::Gltf => {
            if is_timeline {
                return Err(
                    "`--target gltf` (`EXT_opentact_material`) supports single-material `.tact` files only; Timeline payloads (`CAP_TIMELINE`) cannot be attached as material-level glTF extensions"
                        .to_string(),
                );
            }
            let bytes =
                export_gltf::export_gltf(&raw_bytes, label, &output_path, gltf_uri.as_deref())?;
            let mode = match gltf_uri {
                Some(ref u) => format!("external URI (`{u}`)"),
                None => format!(
                    "inline Base64 (`{}`, {} ASCII chars)",
                    raw_bytes.len(),
                    raw_bytes.len().div_ceil(3) * 4
                ),
            };
            println!(
                "Exported glTF 2.0 (EXT_opentact_material) -> {}\n  Payload     : {mode}\n  JSON size   : {bytes} bytes",
                output_path.display()
            );
        }
        ExportTarget::CHeader => {
            let bytes = export_cheader::export_cheader(&raw_bytes, label, &output_path)?;
            println!(
                "Exported C99 Header -> {}\n  Source size : {} bytes (.tact)\n  Header size : {bytes} bytes",
                output_path.display(),
                raw_bytes.len()
            );
        }
    }

    Ok(())
}

fn cmd_capture(args: &[String]) -> Result<(), String> {
    let mut input_path: Option<PathBuf> = None;
    let mut output_path: Option<PathBuf> = None;
    let mut json_path: Option<PathBuf> = None;
    let mut material_name: Option<String> = None;
    let mut config = CaptureConfig::default();

    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "-h" | "--help" => {
                print_help();
                return Ok(());
            }
            "-o" | "--output" => {
                output_path = Some(PathBuf::from(next_arg_value(args, &mut i, arg)?));
            }
            "--json" => {
                json_path = Some(PathBuf::from(next_arg_value(args, &mut i, arg)?));
            }
            "--material-name" => {
                material_name = Some(next_arg_value(args, &mut i, arg)?.to_string());
            }
            "--velocity" => {
                let val = next_arg_value(args, &mut i, arg)?;
                config.slide_velocity_m_s = val
                    .parse::<f32>()
                    .map_err(|_| format!("invalid `--velocity` value `{val}`"))?;
            }
            "--normal-force" => {
                let val = next_arg_value(args, &mut i, arg)?;
                config.normal_force_n = val
                    .parse::<f32>()
                    .map_err(|_| format!("invalid `--normal-force` value `{val}`"))?;
            }
            _ if arg.starts_with("-o") && arg.len() > 2 => {
                output_path = Some(PathBuf::from(&arg[2..]));
            }
            _ if arg.starts_with("--output=") => {
                output_path = Some(PathBuf::from(&arg["--output=".len()..]));
            }
            _ if arg.starts_with("--json=") => {
                json_path = Some(PathBuf::from(&arg["--json=".len()..]));
            }
            _ if arg.starts_with("--material-name=") => {
                material_name = Some(arg["--material-name=".len()..].to_string());
            }
            _ if arg.starts_with("--velocity=") => {
                let val = &arg["--velocity=".len()..];
                config.slide_velocity_m_s = val
                    .parse::<f32>()
                    .map_err(|_| format!("invalid `--velocity` value `{val}`"))?;
            }
            _ if arg.starts_with("--normal-force=") => {
                let val = &arg["--normal-force=".len()..];
                config.normal_force_n = val
                    .parse::<f32>()
                    .map_err(|_| format!("invalid `--normal-force` value `{val}`"))?;
            }
            _ if arg.starts_with('-') => {
                return Err(format!("unknown option `{arg}` for `capture`"));
            }
            _ => {
                if input_path.is_some() {
                    return Err(format!("unexpected positional argument `{arg}`"));
                }
                input_path = Some(PathBuf::from(arg));
            }
        }
        i += 1;
    }

    let input_path = input_path.ok_or("missing `<input.wav>` path for `capture`")?;
    let output_path = output_path.ok_or("missing `-o <output.tact>` option for `capture`")?;

    let report = capture_from_wav_file(&input_path, config)
        .map_err(|e| format!("capture failed for `{}`: {e}", input_path.display()))?;

    let mut out_buf = [0u8; MAX_MATERIAL_BYTES];
    let written = encode(&report.material, &mut out_buf)
        .map_err(|e| format!("failed to encode captured material: {e}"))?;

    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| {
                format!(
                    "failed to create output directory `{}`: {e}",
                    parent.display()
                )
            })?;
        }
    }
    fs::write(&output_path, &out_buf[..written])
        .map_err(|e| format!("failed to write `{}`: {e}", output_path.display()))?;

    let quantized = decode(&out_buf[..written])
        .map_err(|e| format!("failed to re-decode captured binary: {e}"))?;

    if let Some(ref jp) = json_path {
        if let Some(parent) = jp.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|e| {
                    format!(
                        "failed to create JSON output directory `{}`: {e}",
                        parent.display()
                    )
                })?;
            }
        }
        let mut jm = JsonMaterial::from(quantized);
        jm.name = material_name.clone();
        jm.description = Some(format!(
            "Captured from `{}` (fit_score={:.3}, dominant_freq={:.1} Hz)",
            input_path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("recording.wav"),
            report.fit_score,
            report.dominant_freq_hz
        ));
        let json_str = serde_json::to_string_pretty(&jm)
            .map_err(|e| format!("failed to serialize captured JSON: {e}"))?;
        fs::write(jp, format!("{json_str}\n"))
            .map_err(|e| format!("failed to write `{}`: {e}", jp.display()))?;
    }

    let ble_note = if written <= MAX_MATERIAL_BYTES {
        "fits 1 BLE 4.0 ATT packet"
    } else {
        "exceeds BLE 4.0 ATT packet"
    };
    println!(
        "Captured Material -> {} ({written} bytes, {ble_note})",
        output_path.display()
    );
    if let Some(ref jp) = json_path {
        println!("  JSON output     : {}", jp.display());
    }
    println!(
        "  Input stats     : {} Hz, {:.2} s, peak/rms = {:.4} / {:.4}",
        report.sample_rate_hz, report.duration_s, report.peak_amplitude, report.rms
    );
    println!(
        "  Fit metrics     : dominant_freq = {:.2} Hz, spectral_err = {:.4}, env_err = {:.4}, fit_score = {:.4}",
        report.dominant_freq_hz, report.spectral_error, report.envelope_error, report.fit_score
    );
    println!("  Inferred Params (quantized `.tact`):");
    println!("    roughness        : {:.4}", quantized.roughness);
    println!("    grain_density    : {:.4}", quantized.grain_density);
    println!("    friction         : {:.4}", quantized.friction);
    println!("    stiffness        : {:.4}", quantized.stiffness);
    println!("    damping          : {:.4}", quantized.damping);
    println!("    transient_impact : {:.4}", quantized.transient_impact);
    println!("    resonant_freq_hz : {:.2} Hz", quantized.resonant_freq_hz);

    Ok(())
}
