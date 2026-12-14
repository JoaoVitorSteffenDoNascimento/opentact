use std::path::Path;

use opentact_capture::{capture_from_wav_file, CaptureConfig};
use opentact_core::{
    decode, decode_header, encode, encode_timeline, validate_timeline, Material, PaletteEntry,
    PaletteIter, ThermalProperties, TimelineEvent, TimelineEventKind, TimelineIter, CAP_TIMELINE,
    MAX_MATERIAL_BYTES,
};
use opentact_synth::{SynthConfig, TactileSynth as CoreSynth, TouchState};
use pyo3::{
    exceptions::PyValueError,
    prelude::*,
    types::{PyAny, PyBytes, PyDict, PyList},
};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct JsonThermal {
    temperature_c: f32,
    conductivity: f32,
}

#[derive(Debug, Deserialize)]
struct JsonMaterial {
    roughness: f32,
    grain_density: f32,
    friction: f32,
    stiffness: f32,
    damping: f32,
    transient_impact: f32,
    resonant_freq_hz: f32,
    #[serde(default)]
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

#[derive(Debug, Deserialize)]
struct JsonPaletteEntry {
    material_id: u8,
    roughness: f32,
    grain_density: f32,
    friction: f32,
    stiffness: f32,
    damping: f32,
    transient_impact: f32,
    resonant_freq_hz: f32,
    #[serde(default)]
    thermal: Option<JsonThermal>,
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

#[derive(Debug, Deserialize)]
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

#[derive(Debug, Deserialize)]
struct JsonTimeline {
    palette: Vec<JsonPaletteEntry>,
    events: Vec<JsonTimelineEvent>,
}

fn material_to_pydict<'py>(py: Python<'py>, m: Material) -> PyResult<Bound<'py, PyDict>> {
    let dict = PyDict::new(py);
    dict.set_item("roughness", m.roughness)?;
    dict.set_item("grain_density", m.grain_density)?;
    dict.set_item("friction", m.friction)?;
    dict.set_item("stiffness", m.stiffness)?;
    dict.set_item("damping", m.damping)?;
    dict.set_item("transient_impact", m.transient_impact)?;
    dict.set_item("resonant_freq_hz", m.resonant_freq_hz)?;
    match m.thermal {
        Some(t) => {
            let td = PyDict::new(py);
            td.set_item("temperature_c", t.temperature_c)?;
            td.set_item("conductivity", t.conductivity)?;
            dict.set_item("thermal", td)?;
        }
        None => {
            dict.set_item("thermal", py.None())?;
        }
    }
    Ok(dict)
}

fn required_f32(dict: &Bound<'_, PyDict>, key: &str) -> PyResult<f32> {
    let item = dict
        .get_item(key)?
        .ok_or_else(|| PyValueError::new_err(format!("missing required material field `{key}`")))?;
    item.extract::<f32>()
}

fn material_from_pydict(dict: &Bound<'_, PyDict>) -> PyResult<Material> {
    let thermal = match dict.get_item("thermal")? {
        Some(val) if !val.is_none() => {
            let td = val.downcast::<PyDict>()?;
            Some(ThermalProperties {
                temperature_c: required_f32(td, "temperature_c")?,
                conductivity: required_f32(td, "conductivity")?,
            })
        }
        _ => None,
    };

    Ok(Material {
        roughness: required_f32(dict, "roughness")?,
        grain_density: required_f32(dict, "grain_density")?,
        friction: required_f32(dict, "friction")?,
        stiffness: required_f32(dict, "stiffness")?,
        damping: required_f32(dict, "damping")?,
        transient_impact: required_f32(dict, "transient_impact")?,
        resonant_freq_hz: required_f32(dict, "resonant_freq_hz")?,
        thermal,
    })
}

/// Compile a `.tact.json` material or Timeline string into compact `.tact` binary bytes.
#[pyfunction]
fn compile_json<'py>(py: Python<'py>, json_str: &str) -> PyResult<Bound<'py, PyBytes>> {
    let val: serde_json::Value = serde_json::from_str(json_str)
        .map_err(|e| PyValueError::new_err(format!("invalid JSON: {e}")))?;

    if val.get("palette").is_some() && val.get("events").is_some() {
        let parsed: JsonTimeline = serde_json::from_value(val)
            .map_err(|e| PyValueError::new_err(format!("invalid Timeline JSON: {e}")))?;
        let palette: Vec<PaletteEntry> = parsed.palette.into_iter().map(Into::into).collect();
        let events: Vec<TimelineEvent> = parsed.events.into_iter().map(Into::into).collect();
        let cap = 16 + palette.len() * 14 + events.len() * 10;
        let mut buf = vec![0u8; cap];
        let written = encode_timeline(&palette, &events, &mut buf)
            .map_err(|e| PyValueError::new_err(format!("encode_timeline error: {e}")))?;
        Ok(PyBytes::new(py, &buf[..written]))
    } else {
        let parsed: JsonMaterial = serde_json::from_value(val)
            .map_err(|e| PyValueError::new_err(format!("invalid Material JSON: {e}")))?;
        let mat = Material::from(parsed);
        let mut buf = [0u8; MAX_MATERIAL_BYTES];
        let written = encode(&mat, &mut buf)
            .map_err(|e| PyValueError::new_err(format!("encode error: {e}")))?;
        Ok(PyBytes::new(py, &buf[..written]))
    }
}

/// Encode a Python material dictionary directly into compact `.tact` binary bytes (<= 20 B).
#[pyfunction]
fn encode_material<'py>(
    py: Python<'py>,
    params: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyBytes>> {
    let mat = material_from_pydict(params)?;
    let mut buf = [0u8; MAX_MATERIAL_BYTES];
    let written =
        encode(&mat, &mut buf).map_err(|e| PyValueError::new_err(format!("encode error: {e}")))?;
    Ok(PyBytes::new(py, &buf[..written]))
}

/// Decode a single-material or Timeline `.tact` binary payload into a Python dict.
#[pyfunction]
fn decode_bytes<'py>(py: Python<'py>, data: &[u8]) -> PyResult<PyObject> {
    let header = decode_header(data)
        .map_err(|e| PyValueError::new_err(format!("invalid .tact header: {e}")))?;

    if (header.capabilities & CAP_TIMELINE) != 0 {
        let duration_ms = validate_timeline(data)
            .map_err(|e| PyValueError::new_err(format!("invalid Timeline payload: {e}")))?;

        let pal_iter = PaletteIter::from_payload(data)
            .map_err(|e| PyValueError::new_err(format!("palette error: {e}")))?;
        let pal_list = PyList::empty(py);
        for item in pal_iter {
            let entry = item.map_err(|e| PyValueError::new_err(format!("palette error: {e}")))?;
            let entry_dict = material_to_pydict(py, entry.material)?;
            entry_dict.set_item("material_id", entry.material_id)?;
            pal_list.append(entry_dict)?;
        }

        let ev_iter = TimelineIter::from_payload(data)
            .map_err(|e| PyValueError::new_err(format!("timeline error: {e}")))?;
        let ev_list = PyList::empty(py);
        for item in ev_iter {
            let ev = item.map_err(|e| PyValueError::new_err(format!("timeline error: {e}")))?;
            let d = PyDict::new(py);
            d.set_item("delta_ms", ev.delta_ms)?;
            d.set_item("timestamp_ms", ev.timestamp_ms)?;
            match ev.kind {
                TimelineEventKind::TouchStart {
                    material_id,
                    normal_force_n,
                } => {
                    d.set_item("type", "touch_start")?;
                    d.set_item("material_id", material_id)?;
                    d.set_item("normal_force_n", normal_force_n)?;
                }
                TimelineEventKind::Slide {
                    velocity_m_s,
                    normal_force_n,
                } => {
                    d.set_item("type", "slide")?;
                    d.set_item("velocity_m_s", velocity_m_s)?;
                    d.set_item("normal_force_n", normal_force_n)?;
                }
                TimelineEventKind::Impact {
                    material_id,
                    intensity,
                } => {
                    d.set_item("type", "impact")?;
                    d.set_item("material_id", material_id)?;
                    d.set_item("intensity", intensity)?;
                }
                TimelineEventKind::TouchEnd => {
                    d.set_item("type", "touch_end")?;
                }
            }
            ev_list.append(d)?;
        }

        let root = PyDict::new(py);
        root.set_item("is_timeline", true)?;
        root.set_item("duration_ms", duration_ms)?;
        root.set_item("palette", pal_list)?;
        root.set_item("events", ev_list)?;
        Ok(root.into_any().unbind())
    } else {
        let mat = decode(data).map_err(|e| PyValueError::new_err(format!("decode error: {e}")))?;
        Ok(material_to_pydict(py, mat)?.into_any().unbind())
    }
}

/// Infer physical `.tact` parameters and metrics from a real `.wav` contact recording.
#[pyfunction]
#[pyo3(signature = (path, velocity_m_s=0.15, normal_force_n=1.2))]
fn capture_wav(
    py: Python<'_>,
    path: &str,
    velocity_m_s: f32,
    normal_force_n: f32,
) -> PyResult<PyObject> {
    let config = CaptureConfig {
        slide_velocity_m_s: velocity_m_s,
        normal_force_n,
        refine_iterations: 3,
    };
    let report = capture_from_wav_file(Path::new(path), config)
        .map_err(|e| PyValueError::new_err(format!("capture_wav error: {e}")))?;

    let mut tact_buf = [0u8; MAX_MATERIAL_BYTES];
    let written = encode(&report.material, &mut tact_buf)
        .map_err(|e| PyValueError::new_err(format!("encode error: {e}")))?;
    let quantized = decode(&tact_buf[..written])
        .map_err(|e| PyValueError::new_err(format!("decode error: {e}")))?;

    let out = PyDict::new(py);
    out.set_item("material", material_to_pydict(py, quantized)?)?;
    out.set_item("tact_bytes", PyBytes::new(py, &tact_buf[..written]))?;
    out.set_item("fit_score", report.fit_score)?;
    out.set_item("spectral_error", report.spectral_error)?;
    out.set_item("envelope_error", report.envelope_error)?;
    out.set_item("dominant_freq_hz", report.dominant_freq_hz)?;
    out.set_item("peak_amplitude", report.peak_amplitude)?;
    out.set_item("rms", report.rms)?;
    out.set_item("sample_rate_hz", report.sample_rate_hz)?;
    out.set_item("duration_s", report.duration_s)?;
    Ok(out.into_any().unbind())
}

/// Real-time deterministic tactile synthesizer backed by `opentact-synth`.
#[pyclass]
struct TactileSynth {
    inner: CoreSynth,
}

#[pymethods]
impl TactileSynth {
    #[new]
    #[pyo3(signature = (material, sample_rate_hz=44100, seed=0x5441_4354))]
    fn new(material: &Bound<'_, PyAny>, sample_rate_hz: u32, seed: u32) -> PyResult<Self> {
        let mat = if let Ok(raw) = material.extract::<&[u8]>() {
            decode(raw).map_err(|e| PyValueError::new_err(format!("decode error: {e}")))?
        } else if let Ok(dict) = material.downcast::<PyDict>() {
            let m = material_from_pydict(dict)?;
            // Validate parameter bounds via core encoder.
            let mut tmp = [0u8; MAX_MATERIAL_BYTES];
            encode(&m, &mut tmp)
                .map_err(|e| PyValueError::new_err(format!("invalid material params: {e}")))?;
            m
        } else {
            return Err(PyValueError::new_err(
                "expected `.tact` bytes or material parameter dict",
            ));
        };

        let mut cfg = SynthConfig::new(sample_rate_hz);
        cfg.seed = seed;
        Ok(Self {
            inner: CoreSynth::new(mat, cfg),
        })
    }

    #[pyo3(signature = (frames, slide_velocity_m_s=0.0, normal_force_n=1.0, trigger_impact=false))]
    fn render(
        &mut self,
        frames: usize,
        slide_velocity_m_s: f32,
        normal_force_n: f32,
        trigger_impact: bool,
    ) -> Vec<f32> {
        let mut buf = vec![0.0f32; frames];
        let touch = TouchState {
            slide_velocity_m_s,
            normal_force_n,
            trigger_impact,
        };
        self.inner.render(&touch, &mut buf);
        buf
    }

    /// Render directly into a Python `array.array('f')` compatible with NumPy/memoryview.
    #[pyo3(signature = (frames, slide_velocity_m_s=0.0, normal_force_n=1.0, trigger_impact=false))]
    fn render_array<'py>(
        &mut self,
        py: Python<'py>,
        frames: usize,
        slide_velocity_m_s: f32,
        normal_force_n: f32,
        trigger_impact: bool,
    ) -> PyResult<Bound<'py, PyAny>> {
        let buf = self.render(frames, slide_velocity_m_s, normal_force_n, trigger_impact);
        let mut raw_bytes = Vec::with_capacity(buf.len() * 4);
        for sample in buf {
            raw_bytes.extend_from_slice(&sample.to_ne_bytes());
        }
        let array_mod = py.import("array")?;
        let arr_ctor = array_mod.getattr("array")?;
        arr_ctor.call1(("f", PyBytes::new(py, &raw_bytes)))
    }

    #[pyo3(signature = (frames, peak_velocity_m_s=0.15, normal_force_n=1.2))]
    fn render_gesture(
        &mut self,
        frames: usize,
        peak_velocity_m_s: f32,
        normal_force_n: f32,
    ) -> Vec<f32> {
        let mut buf = vec![0.0f32; frames];
        self.inner
            .render_gesture(peak_velocity_m_s, normal_force_n, &mut buf);
        buf
    }

    fn reset(&mut self) {
        self.inner.reset();
    }

    fn material_dict<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        material_to_pydict(py, *self.inner.material())
    }
}

#[pymodule]
fn _opentact(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add("__version__", env!("CARGO_PKG_VERSION"))?;
    m.add_function(wrap_pyfunction!(compile_json, m)?)?;
    m.add_function(wrap_pyfunction!(encode_material, m)?)?;
    m.add_function(wrap_pyfunction!(decode_bytes, m)?)?;
    m.add_function(wrap_pyfunction!(capture_wav, m)?)?;
    m.add_class::<TactileSynth>()?;
    Ok(())
}
