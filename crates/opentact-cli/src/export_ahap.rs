//! Apple AHAP v1.0 (Core Haptics) JSON exporter for OpenTact `.tact` materials.

use std::{collections::BTreeMap, fs, path::Path};

use opentact_core::{
    validate_timeline, Material, PaletteIter, TimelineEventKind, TimelineIter,
};
use serde::Serialize;

#[derive(Serialize)]
struct AhapRoot {
    #[serde(rename = "Version")]
    version: f32,
    #[serde(rename = "Metadata")]
    metadata: AhapMetadata,
    #[serde(rename = "Pattern")]
    pattern: Vec<AhapPatternEntry>,
}

#[derive(Serialize)]
struct AhapMetadata {
    #[serde(rename = "Project")]
    project: String,
    #[serde(rename = "Created")]
    created: String,
    #[serde(rename = "Description")]
    description: String,
}

#[derive(Serialize)]
#[serde(untagged)]
enum AhapPatternEntry {
    Event {
        #[serde(rename = "Event")]
        event: AhapEvent,
    },
    ParameterCurve {
        #[serde(rename = "ParameterCurve")]
        parameter_curve: AhapParameterCurve,
    },
}

#[derive(Serialize)]
struct AhapEvent {
    #[serde(rename = "Time")]
    time: f32,
    #[serde(rename = "EventType")]
    event_type: &'static str,
    #[serde(rename = "EventDuration", skip_serializing_if = "Option::is_none")]
    event_duration: Option<f32>,
    #[serde(rename = "EventParameters")]
    event_parameters: Vec<AhapEventParameter>,
}

#[derive(Serialize)]
struct AhapEventParameter {
    #[serde(rename = "ParameterID")]
    parameter_id: &'static str,
    #[serde(rename = "ParameterValue")]
    parameter_value: f32,
}

#[derive(Serialize)]
struct AhapParameterCurve {
    #[serde(rename = "ParameterID")]
    parameter_id: &'static str,
    #[serde(rename = "Time")]
    time: f32,
    #[serde(rename = "ParameterCurveControlPoints")]
    control_points: Vec<AhapControlPoint>,
}

#[derive(Serialize)]
struct AhapControlPoint {
    #[serde(rename = "Time")]
    time: f32,
    #[serde(rename = "ParameterValue")]
    parameter_value: f32,
}

fn round3(v: f32) -> f32 {
    (v.clamp(0.0, 1.0) * 1000.0).round() / 1000.0
}

fn round_time(v: f32) -> f32 {
    (v.max(0.0) * 1000.0).round() / 1000.0
}

/// Converts an OpenTact [`Material`] into a formatted Apple AHAP v1.0 JSON string.
pub fn build_ahap_json(
    material: &Material,
    source_label: &str,
    duration_s: f32,
) -> Result<String, String> {
    if !duration_s.is_finite() || duration_s <= 0.1 || duration_s > 30.0 {
        return Err(format!(
            "invalid `--duration` {duration_s}: expected a finite value in (0.1, 30.0] seconds"
        ));
    }

    let freq_norm = ((material.resonant_freq_hz - 10.0) / 390.0).clamp(0.0, 1.0);
    let transient_intensity = round3(material.transient_impact * (0.4 + 0.6 * material.stiffness));
    let transient_sharpness = round3(0.35 * material.stiffness + 0.65 * freq_norm);

    let cont_start = 0.05_f32;
    let cont_duration = (duration_s - cont_start).max(0.15);

    let base_intensity = round3(0.20 + 0.60 * material.roughness + 0.20 * material.friction);
    let base_sharpness =
        round3(0.55 * freq_norm + 0.25 * material.grain_density + 0.20 * (1.0 - material.damping));

    // Dynamic intensity envelope modeling slide acceleration, grain texture ripples, and deceleration
    let plateau_low = round3((0.75 - 0.25 * material.grain_density) * base_intensity);
    let plateau_high = round3(1.0);
    let sharpness_peak = round3((base_sharpness + 0.20 * material.grain_density).min(1.0));
    let sharpness_mid = round3((base_sharpness * 0.85).max(0.05));

    let intensity_curve = AhapParameterCurve {
        parameter_id: "HapticIntensityControl",
        time: cont_start,
        control_points: vec![
            AhapControlPoint {
                time: 0.0,
                parameter_value: 0.0,
            },
            AhapControlPoint {
                time: round_time(cont_duration * 0.15),
                parameter_value: round3(0.85 * base_intensity),
            },
            AhapControlPoint {
                time: round_time(cont_duration * 0.35),
                parameter_value: plateau_high,
            },
            AhapControlPoint {
                time: round_time(cont_duration * 0.55),
                parameter_value: plateau_low.max(0.15),
            },
            AhapControlPoint {
                time: round_time(cont_duration * 0.75),
                parameter_value: plateau_high,
            },
            AhapControlPoint {
                time: round_time(cont_duration),
                parameter_value: 0.0,
            },
        ],
    };

    let sharpness_curve = AhapParameterCurve {
        parameter_id: "HapticSharpnessControl",
        time: cont_start,
        control_points: vec![
            AhapControlPoint {
                time: 0.0,
                parameter_value: base_sharpness,
            },
            AhapControlPoint {
                time: round_time(cont_duration * 0.35),
                parameter_value: sharpness_peak,
            },
            AhapControlPoint {
                time: round_time(cont_duration * 0.65),
                parameter_value: sharpness_mid,
            },
            AhapControlPoint {
                time: round_time(cont_duration),
                parameter_value: base_sharpness,
            },
        ],
    };

    let root = AhapRoot {
        version: 1.0,
        metadata: AhapMetadata {
            project: "OpenTact".to_string(),
            created: "OpenTact v0.2".to_string(),
            description: format!(
                "Core Haptics AHAP v1.0 pattern synthesized from `{source_label}` (resonant={:.1} Hz, roughness={:.2}, friction={:.2})",
                material.resonant_freq_hz, material.roughness, material.friction
            ),
        },
        pattern: vec![
            AhapPatternEntry::Event {
                event: AhapEvent {
                    time: 0.0,
                    event_type: "HapticTransient",
                    event_duration: None,
                    event_parameters: vec![
                        AhapEventParameter {
                            parameter_id: "HapticIntensity",
                            parameter_value: transient_intensity,
                        },
                        AhapEventParameter {
                            parameter_id: "HapticSharpness",
                            parameter_value: transient_sharpness,
                        },
                    ],
                },
            },
            AhapPatternEntry::Event {
                event: AhapEvent {
                    time: cont_start,
                    event_type: "HapticContinuous",
                    event_duration: Some(round_time(cont_duration)),
                    event_parameters: vec![
                        AhapEventParameter {
                            parameter_id: "HapticIntensity",
                            parameter_value: base_intensity,
                        },
                        AhapEventParameter {
                            parameter_id: "HapticSharpness",
                            parameter_value: base_sharpness,
                        },
                    ],
                },
            },
            AhapPatternEntry::ParameterCurve {
                parameter_curve: intensity_curve,
            },
            AhapPatternEntry::ParameterCurve {
                parameter_curve: sharpness_curve,
            },
        ],
    };

    serde_json::to_string_pretty(&root).map_err(|e| format!("failed to serialize AHAP JSON: {e}"))
}

/// Writes an Apple AHAP v1.0 file derived from `material`.
pub fn export_ahap(
    material: &Material,
    source_label: &str,
    output_path: &Path,
    duration_s: f32,
) -> Result<usize, String> {
    let json = build_ahap_json(material, source_label, duration_s)?;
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
    fs::write(output_path, json.as_bytes())
        .map_err(|e| format!("failed to write `{}`: {e}", output_path.display()))?;
    Ok(json.len())
}

fn material_continuous_metrics(material: &Material, velocity_m_s: f32, force_n: f32) -> (f32, f32) {
    let freq_norm = ((material.resonant_freq_hz - 10.0) / 390.0).clamp(0.0, 1.0);
    let vel_scale = (velocity_m_s / 0.25).clamp(0.20, 1.25);
    let force_scale = (force_n / 1.5).clamp(0.35, 1.25);
    let base_intensity =
        (0.20 + 0.60 * material.roughness + 0.20 * material.friction) * vel_scale * force_scale;
    let base_sharpness =
        0.55 * freq_norm + 0.25 * material.grain_density + 0.20 * (1.0 - material.damping);
    (round3(base_intensity), round3(base_sharpness))
}

/// Converts a `.tact` v0.3 Timeline payload into an Apple AHAP v1.0 pattern JSON string.
pub fn build_ahap_timeline_json(tact_bytes: &[u8], source_label: &str) -> Result<String, String> {
    let duration_ms = validate_timeline(tact_bytes)
        .map_err(|e| format!("invalid timeline for AHAP export: {e}"))?;

    let mut palette = BTreeMap::<u8, Material>::new();
    for entry_res in PaletteIter::from_payload(tact_bytes).map_err(|e| format!("{e}"))? {
        let entry = entry_res.map_err(|e| format!("{e}"))?;
        palette.insert(entry.material_id, entry.material);
    }

    let mut pattern = Vec::<AhapPatternEntry>::new();

    struct ActiveSegment {
        start_s: f32,
        material: Material,
        intensity_points: Vec<(f32, f32)>, // (abs_time_s, value)
        sharpness_points: Vec<(f32, f32)>,
    }

    let mut active: Option<ActiveSegment> = None;

    let flush_segment = |seg_opt: &mut Option<ActiveSegment>, out: &mut Vec<AhapPatternEntry>, end_s: f32| {
        if let Some(mut seg) = seg_opt.take() {
            let dur_s = (end_s - seg.start_s).max(0.05);
            let last_i = seg.intensity_points.last().map(|p| p.1).unwrap_or(0.35);
            let last_s = seg.sharpness_points.last().map(|p| p.1).unwrap_or(0.5);
            seg.intensity_points.push((end_s, 0.0));
            seg.sharpness_points.push((end_s, last_s));

            let (base_int, base_sharp) = material_continuous_metrics(&seg.material, 0.15, 1.2);
            out.push(AhapPatternEntry::Event {
                event: AhapEvent {
                    time: round_time(seg.start_s),
                    event_type: "HapticContinuous",
                    event_duration: Some(round_time(dur_s)),
                    event_parameters: vec![
                        AhapEventParameter {
                            parameter_id: "HapticIntensity",
                            parameter_value: base_int.max(last_i).clamp(0.05, 1.0),
                        },
                        AhapEventParameter {
                            parameter_id: "HapticSharpness",
                            parameter_value: base_sharp,
                        },
                    ],
                },
            });

            out.push(AhapPatternEntry::ParameterCurve {
                parameter_curve: AhapParameterCurve {
                    parameter_id: "HapticIntensityControl",
                    time: round_time(seg.start_s),
                    control_points: seg
                        .intensity_points
                        .into_iter()
                        .map(|(t, v)| AhapControlPoint {
                            time: round_time((t - seg.start_s).max(0.0)),
                            parameter_value: round3(v),
                        })
                        .collect(),
                },
            });
            out.push(AhapPatternEntry::ParameterCurve {
                parameter_curve: AhapParameterCurve {
                    parameter_id: "HapticSharpnessControl",
                    time: round_time(seg.start_s),
                    control_points: seg
                        .sharpness_points
                        .into_iter()
                        .map(|(t, v)| AhapControlPoint {
                            time: round_time((t - seg.start_s).max(0.0)),
                            parameter_value: round3(v),
                        })
                        .collect(),
                },
            });
        }
    };

    for ev_res in TimelineIter::from_payload(tact_bytes).map_err(|e| format!("{e}"))? {
        let ev = ev_res.map_err(|e| format!("{e}"))?;
        let t_s = (ev.timestamp_ms as f32) / 1000.0;

        match ev.kind {
            TimelineEventKind::TouchStart {
                material_id,
                normal_force_n,
            } => {
                flush_segment(&mut active, &mut pattern, t_s);
                let mat = *palette
                    .get(&material_id)
                    .ok_or_else(|| format!("unknown material_id {material_id}"))?;
                let (init_int, init_sharp) =
                    material_continuous_metrics(&mat, 0.02, normal_force_n);
                if mat.transient_impact > 0.05 {
                    let freq_norm = ((mat.resonant_freq_hz - 10.0) / 390.0).clamp(0.0, 1.0);
                    pattern.push(AhapPatternEntry::Event {
                        event: AhapEvent {
                            time: round_time(t_s),
                            event_type: "HapticTransient",
                            event_duration: None,
                            event_parameters: vec![
                                AhapEventParameter {
                                    parameter_id: "HapticIntensity",
                                    parameter_value: round3(mat.transient_impact * 0.55),
                                },
                                AhapEventParameter {
                                    parameter_id: "HapticSharpness",
                                    parameter_value: round3(0.35 * mat.stiffness + 0.65 * freq_norm),
                                },
                            ],
                        },
                    });
                }
                active = Some(ActiveSegment {
                    start_s: t_s,
                    material: mat,
                    intensity_points: vec![(t_s, init_int)],
                    sharpness_points: vec![(t_s, init_sharp)],
                });
            }
            TimelineEventKind::Slide {
                velocity_m_s,
                normal_force_n,
            } => {
                if let Some(ref mut seg) = active {
                    let (i_val, s_val) =
                        material_continuous_metrics(&seg.material, velocity_m_s, normal_force_n);
                    seg.intensity_points.push((t_s, i_val));
                    seg.sharpness_points.push((t_s, s_val));
                }
            }
            TimelineEventKind::Impact {
                material_id,
                intensity,
            } => {
                let mat = *palette
                    .get(&material_id)
                    .ok_or_else(|| format!("unknown material_id {material_id}"))?;
                let freq_norm = ((mat.resonant_freq_hz - 10.0) / 390.0).clamp(0.0, 1.0);
                let t_int = round3(intensity * (0.4 + 0.6 * mat.stiffness));
                let t_sharp = round3(0.35 * mat.stiffness + 0.65 * freq_norm);
                pattern.push(AhapPatternEntry::Event {
                    event: AhapEvent {
                        time: round_time(t_s),
                        event_type: "HapticTransient",
                        event_duration: None,
                        event_parameters: vec![
                            AhapEventParameter {
                                parameter_id: "HapticIntensity",
                                parameter_value: t_int,
                            },
                            AhapEventParameter {
                                parameter_id: "HapticSharpness",
                                parameter_value: t_sharp,
                            },
                        ],
                    },
                });
            }
            TimelineEventKind::TouchEnd => {
                flush_segment(&mut active, &mut pattern, t_s);
            }
        }
    }

    // Flush any unclosed contact segment at timeline end
    flush_segment(&mut active, &mut pattern, (duration_ms as f32) / 1000.0 + 0.1);

    let root = AhapRoot {
        version: 1.0,
        metadata: AhapMetadata {
            project: "OpenTact".to_string(),
            created: "OpenTact v0.4".to_string(),
            description: format!(
                "Core Haptics AHAP v1.0 Timeline synthesized from `{source_label}` ({} materials, {:.3} s)",
                palette.len(),
                (duration_ms as f32) / 1000.0
            ),
        },
        pattern,
    };

    serde_json::to_string_pretty(&root).map_err(|e| format!("failed to serialize AHAP JSON: {e}"))
}

/// Writes an Apple AHAP v1.0 file derived from a `.tact` v0.3 Timeline payload.
pub fn export_ahap_timeline(
    tact_bytes: &[u8],
    source_label: &str,
    output_path: &Path,
) -> Result<usize, String> {
    let json = build_ahap_timeline_json(tact_bytes, source_label)?;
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
    fs::write(output_path, json.as_bytes())
        .map_err(|e| format!("failed to write `{}`: {e}", output_path.display()))?;
    Ok(json.len())
}
