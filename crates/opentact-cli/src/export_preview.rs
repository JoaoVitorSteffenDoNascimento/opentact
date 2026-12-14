//! Self-contained interactive HTML5 tactile preview generator.
//!
//! Embeds optional compiled `opentact_wasm.wasm` (Base64) for authentic `opentact-synth`
//! WebAssembly execution in the browser, with automatic Web Audio API fallback when `.wasm`
//! is unavailable, plus Web Vibration API fallback on mobile touchscreens.

use std::{fmt::Write as _, fs, path::Path};

use opentact_core::{decode, decode_header, validate_timeline, PaletteIter, CAP_TIMELINE};

use crate::export_gltf::encode_base64;

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Generates a single-file, dependency-free HTML5/JS tactile preview for single-material or Timeline `.tact`.
pub fn build_preview_html(
    raw_bytes: &[u8],
    label: &str,
    wasm_bytes: Option<&[u8]>,
) -> Result<String, String> {
    let header = decode_header(raw_bytes)
        .map_err(|e| format!("invalid `.tact` header for preview export: {e}"))?;
    let is_timeline = (header.capabilities & CAP_TIMELINE) != 0;

    let (material, duration_ms, material_count) = if is_timeline {
        let dur = validate_timeline(raw_bytes)
            .map_err(|e| format!("invalid timeline for preview export: {e}"))?;
        let mut iter = PaletteIter::from_payload(raw_bytes).map_err(|e| format!("{e}"))?;
        let first = iter
            .next()
            .transpose()
            .map_err(|e| format!("{e}"))?
            .ok_or_else(|| "timeline has empty palette".to_string())?;
        let count = 1 + iter.count();
        (first.material, dur, count)
    } else {
        let mat = decode(raw_bytes)
            .map_err(|e| format!("invalid material for preview export: {e}"))?;
        (mat, 0u64, 1usize)
    };

    let mut hex_str = String::new();
    for (i, b) in raw_bytes.iter().take(48).enumerate() {
        if i > 0 {
            hex_str.push(' ');
        }
        let _ = write!(hex_str, "{b:02X}");
    }
    if raw_bytes.len() > 48 {
        hex_str.push_str(" ...");
    }

    let tact_b64 = encode_base64(raw_bytes);
    let wasm_b64 = wasm_bytes.map(encode_base64).unwrap_or_default();
    let has_wasm = !wasm_b64.is_empty();

    let (has_thermal, temp_c, conductivity) = match material.thermal {
        Some(t) => (true, t.temperature_c, t.conductivity),
        None => (false, 22.0, 0.0),
    };

    let safe_label = escape_html(label);
    let safe_hex = escape_html(&hex_str);
    let badge_text = if is_timeline {
        format!(
            "Timeline v0.3 ({} B, {material_count} mats, {:.2} s)",
            raw_bytes.len(),
            (duration_ms as f64) / 1000.0
        )
    } else {
        format!("BLE 4.0 ATT Ready ({} B &le; 20 B)", raw_bytes.len())
    };
    let engine_badge = if has_wasm {
        "WASM Runtime: opentact-synth embedded"
    } else {
        "WebAudio DSP Fallback (compile opentact-wasm for native WASM)"
    };

    Ok(format!(
        r##"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1.0">
<title>OpenTact Preview — {safe_label}</title>
<style>
  :root {{
    --bg: #0b0e14;
    --panel: #131822;
    --border: #232c3d;
    --text: #e6edf7;
    --muted: #8b98b1;
    --accent: #38bdf8;
    --warm: #f59e0b;
    --ok: #22c55e;
  }}
  * {{ box-sizing: border-box; }}
  body {{
    margin: 0;
    padding: 24px;
    font-family: ui-sans-serif, system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;
    background: radial-gradient(circle at top, #121826, var(--bg) 60%);
    color: var(--text);
    min-height: 100vh;
  }}
  .wrap {{ max-width: 980px; margin: 0 auto; display: grid; gap: 16px; }}
  .card {{
    background: var(--panel);
    border: 1px solid var(--border);
    border-radius: 12px;
    padding: 16px 20px;
  }}
  header {{
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }}
  h1 {{ margin: 0; font-size: 1.25rem; letter-spacing: -0.01em; }}
  .subtitle {{ color: var(--muted); font-size: 0.84rem; margin-top: 4px; font-family: ui-monospace, SFMono-Regular, Menlo, monospace; }}
  .badges {{ display: flex; flex-wrap: wrap; gap: 8px; }}
  .badge {{
    display: inline-block;
    padding: 4px 10px;
    border-radius: 999px;
    font-size: 0.76rem;
    font-weight: 600;
    background: rgba(34, 197, 94, 0.14);
    color: var(--ok);
    border: 1px solid rgba(34, 197, 94, 0.35);
  }}
  .badge.info {{
    background: rgba(56, 189, 248, 0.12);
    color: #bae6fd;
    border-color: rgba(56, 189, 248, 0.35);
  }}
  .grid {{
    display: grid;
    grid-template-columns: 1.45fr 1fr;
    gap: 16px;
  }}
  @media (max-width: 780px) {{ .grid {{ grid-template-columns: 1fr; }} }}
  .pad-box {{ display: flex; flex-direction: column; gap: 10px; }}
  canvas {{
    width: 100%;
    border-radius: 10px;
    border: 1px solid var(--border);
    background: #090c11;
    display: block;
    touch-action: none;
  }}
  #surfacePad {{ height: 270px; cursor: crosshair; }}
  #scope {{ height: 96px; }}
  .controls {{
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: center;
  }}
  button {{
    background: #1d2638;
    color: var(--text);
    border: 1px solid var(--border);
    border-radius: 8px;
    padding: 8px 14px;
    font-size: 0.84rem;
    font-weight: 600;
    cursor: pointer;
  }}
  button:hover {{ border-color: var(--accent); }}
  button.primary {{ background: rgba(56, 189, 248, 0.16); border-color: rgba(56, 189, 248, 0.5); color: #bae6fd; }}
  .slider-row {{
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: 0.84rem;
    font-family: ui-monospace, monospace;
    color: var(--muted);
  }}
  .slider-row input[type="range"] {{ flex: 1; accent-color: var(--accent); }}
  .telemetry {{
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 8px;
  }}
  .metric {{
    background: #0d1119;
    border: 1px solid var(--border);
    border-radius: 8px;
    padding: 8px 10px;
  }}
  .metric .k {{ font-size: 0.70rem; color: var(--muted); text-transform: uppercase; }}
  .metric .v {{ font-size: 0.96rem; font-weight: 700; font-family: ui-monospace, monospace; margin-top: 2px; }}
  .param-list {{ display: grid; gap: 8px; }}
  .param-row {{ display: grid; gap: 3px; font-size: 0.82rem; }}
  .param-head {{ display: flex; justify-content: space-between; font-family: ui-monospace, monospace; }}
  .bar {{ height: 6px; background: #0d1119; border-radius: 999px; overflow: hidden; border: 1px solid var(--border); }}
  .fill {{ height: 100%; background: linear-gradient(90deg, var(--accent), #818cf8); }}
  .fill.warm {{ background: linear-gradient(90deg, #38bdf8, var(--warm)); }}
  .hint {{ color: var(--muted); font-size: 0.82rem; line-height: 1.45; }}
</style>
</head>
<body>
<div class="wrap">
  <div class="card">
    <header>
      <div>
        <h1>OpenTact Interactive Tactile Preview — {safe_label}</h1>
        <div class="subtitle">Size: {byte_len} bytes &bull; Hex: {safe_hex}</div>
      </div>
      <div class="badges">
        <span class="badge">{badge_text}</span>
        <span class="badge info" id="engineBadge">{engine_badge}</span>
      </div>
    </header>
  </div>

  <div class="grid">
    <div class="card pad-box">
      <div class="controls">
        <button id="btnImpact" class="primary">Trigger Impact</button>
        <button id="btnGesture">{gesture_btn_label}</button>
        <button id="btnMute">Audio: Active on Touch</button>
      </div>
      <div class="slider-row">
        <label for="forceSlider">Normal Force</label>
        <input id="forceSlider" type="range" min="0.2" max="5.0" step="0.1" value="1.5">
        <span id="forceVal">1.5 N</span>
      </div>
      <canvas id="surfacePad" width="640" height="320"></canvas>
      <canvas id="scope" width="640" height="110"></canvas>
      <div class="telemetry">
        <div class="metric"><div class="k">Cursor Speed</div><div class="v" id="velReadout">0.000 m/s</div></div>
        <div class="metric"><div class="k">Normal Force</div><div class="v" id="forceReadout">1.50 N</div></div>
        <div class="metric"><div class="k">Synth RMS</div><div class="v" id="rmsReadout">0.000</div></div>
        <div class="metric"><div class="k">Resonance</div><div class="v" id="freqReadout">{freq:.1} Hz</div></div>
      </div>
      <p class="hint">
        Click/tap and drag across the virtual surface above. Faster pointer movement excites grain density and stick-slip friction in the 10&ndash;400 Hz tactile band via Web Audio API (or embedded <code>opentact-wasm</code> when present, plus mobile <code>navigator.vibrate</code> fallback). Rest a fingertip gently on a speaker cone or over-ear headphone driver to feel the synthesized texture.
      </p>
    </div>

    <div class="card">
      <h2 style="margin:0 0 12px 0;font-size:1rem;">Decoded Physical Parameters{mat_title_suffix}</h2>
      <div id="params" class="param-list"></div>
    </div>
  </div>
</div>

<script>
(() => {{
  const TACT_B64 = "{tact_b64}";
  const WASM_B64 = "{wasm_b64}";
  const IS_TIMELINE = {is_timeline};

  const MATERIAL = {{
    roughness: {roughness:.4},
    grain_density: {grain_density:.4},
    friction: {friction:.4},
    stiffness: {stiffness:.4},
    damping: {damping:.4},
    transient_impact: {transient_impact:.4},
    resonant_freq_hz: {freq:.2},
    has_thermal: {has_thermal},
    temperature_c: {temp_c:.2},
    conductivity: {conductivity:.4}
  }};

  function b64ToBytes(b64) {{
    if (!b64) return new Uint8Array(0);
    const bin = atob(b64);
    const arr = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) arr[i] = bin.charCodeAt(i);
    return arr;
  }}

  const paramDefs = [
    ["roughness", MATERIAL.roughness, 1.0, MATERIAL.roughness.toFixed(3)],
    ["grain_density", MATERIAL.grain_density, 1.0, MATERIAL.grain_density.toFixed(3)],
    ["friction", MATERIAL.friction, 1.0, MATERIAL.friction.toFixed(3)],
    ["stiffness", MATERIAL.stiffness, 1.0, MATERIAL.stiffness.toFixed(3)],
    ["damping", MATERIAL.damping, 1.0, MATERIAL.damping.toFixed(3)],
    ["transient_impact", MATERIAL.transient_impact, 1.0, MATERIAL.transient_impact.toFixed(3)],
    ["resonant_freq_hz", (MATERIAL.resonant_freq_hz - 10) / 390, 1.0, MATERIAL.resonant_freq_hz.toFixed(1) + " Hz"],
  ];
  if (MATERIAL.has_thermal) {{
    paramDefs.push(["temperature_c", MATERIAL.temperature_c / 63.75, 1.0, MATERIAL.temperature_c.toFixed(2) + " C"]);
    paramDefs.push(["conductivity", MATERIAL.conductivity, 1.0, MATERIAL.conductivity.toFixed(3)]);
  }}

  const paramsEl = document.getElementById("params");
  for (const [label, norm, max, display] of paramDefs) {{
    const pct = Math.max(0, Math.min(100, (norm / max) * 100));
    const row = document.createElement("div");
    row.className = "param-row";
    const warmClass = label.startsWith("temp") || label.startsWith("cond") ? " warm" : "";
    row.innerHTML = `<div class="param-head"><span>${{label}}</span><span>${{display}}</span></div><div class="bar"><div class="fill${{warmClass}}" style="width:${{pct.toFixed(1)}}%"></div></div>`;
    paramsEl.appendChild(row);
  }}

  let ctx = null;
  let slideGain = null;
  let lfoGain = null;
  let analyser = null;
  let muted = false;
  let targetVelocity = 0;
  let normalForceN = 1.5;

  // Embedded WASM runtime state (active when WASM_B64 is present)
  let wasmApi = null;
  let wasmTimelinePlaying = false;
  let wasmInitStarted = false;

  async function initWasmIfAvailable(sampleRate) {{
    if (!WASM_B64 || wasmApi || wasmInitStarted) return;
    wasmInitStarted = true;
    try {{
      const wasmBytes = b64ToBytes(WASM_B64);
      const res = await WebAssembly.instantiate(wasmBytes, {{}});
      const ex = res.instance.exports;
      const tactBytes = b64ToBytes(TACT_B64);
      for (let i = 0; i < tactBytes.length; i++) {{
        ex.opentact_wasm_input_write(i, tactBytes[i]);
      }}
      const rc = IS_TIMELINE
        ? ex.opentact_wasm_init_timeline(tactBytes.length, sampleRate, 0)
        : ex.opentact_wasm_init_material(tactBytes.length, sampleRate, 0);
      if (rc === 0) {{
        wasmApi = ex;
        document.getElementById("engineBadge").textContent = "WASM Active: opentact-synth";
      }}
    }} catch (err) {{
      console.warn("WASM initialization failed, using WebAudio fallback:", err);
    }}
  }}

  function ensureAudio() {{
    if (!ctx) {{
      const AC = window.AudioContext || window.webkitAudioContext;
      ctx = new AC();
      analyser = ctx.createAnalyser();
      analyser.fftSize = 512;

      const master = ctx.createGain();
      master.gain.value = 0.85;
      master.connect(analyser);
      analyser.connect(ctx.destination);

      if (WASM_B64) {{
        initWasmIfAvailable(ctx.sampleRate);
        const proc = ctx.createScriptProcessor(512, 0, 1);
        proc.onaudioprocess = (ev) => {{
          const out = ev.outputBuffer.getChannelData(0);
          if (muted || !wasmApi) {{
            out.fill(0);
            return;
          }}
          if (IS_TIMELINE && !wasmTimelinePlaying) {{
            out.fill(0);
            return;
          }}
          if (!IS_TIMELINE) {{
            wasmApi.opentact_wasm_set_touch(targetVelocity, normalForceN, 0);
          }}
          const rendered = wasmApi.opentact_wasm_render(out.length);
          if (rendered > 0) {{
            const ptr = wasmApi.opentact_wasm_output_ptr();
            const view = new Float32Array(wasmApi.memory.buffer, ptr, rendered);
            out.set(view);
          }} else {{
            out.fill(0);
          }}
          if (IS_TIMELINE && wasmApi.opentact_wasm_is_finished() === 1) {{
            wasmTimelinePlaying = false;
          }}
        }};
        proc.connect(master);
      }}

      // Fallback WebAudio DSP graph (used when WASM_B64 is absent or still loading)
      const len = ctx.sampleRate * 2;
      const buf = ctx.createBuffer(1, len, ctx.sampleRate);
      const ch = buf.getChannelData(0);
      let seed = 0x54414354;
      const grainProb = (0.02 + 0.98 * MATERIAL.grain_density) * (400 / ctx.sampleRate) * 3.0;
      for (let i = 0; i < len; i++) {{
        seed ^= seed << 13; seed >>>= 0;
        seed ^= seed >> 17; seed >>>= 0;
        seed ^= seed << 5;  seed >>>= 0;
        const u = (seed >>> 8) / 16777216.0;
        const noise = u * 2.0 - 1.0;
        seed ^= seed << 13; seed >>>= 0;
        seed ^= seed >> 17; seed >>>= 0;
        seed ^= seed << 5;  seed >>>= 0;
        const hitCheck = (seed >>> 8) / 16777216.0;
        const hit = hitCheck < grainProb ? noise * 1.8 : 0.0;
        ch[i] = (0.35 * noise + 0.65 * hit) * MATERIAL.roughness * (0.3 + 0.7 * MATERIAL.grain_density);
      }}

      const src = ctx.createBufferSource();
      src.buffer = buf;
      src.loop = true;

      const bp = ctx.createBiquadFilter();
      bp.type = "bandpass";
      bp.frequency.value = MATERIAL.resonant_freq_hz;
      bp.Q.value = 0.8 + (1.0 - MATERIAL.damping) * 3.2;

      const lp = ctx.createBiquadFilter();
      lp.type = "lowpass";
      lp.frequency.value = 400.0;
      lp.Q.value = 0.7071;

      slideGain = ctx.createGain();
      slideGain.gain.value = 0.0;

      const lfo = ctx.createOscillator();
      lfo.type = "sine";
      lfo.frequency.value = 18.0 + 40.0 * MATERIAL.friction;
      lfoGain = ctx.createGain();
      lfoGain.gain.value = 0.0;
      lfo.connect(lfoGain);
      lfoGain.connect(lp);

      src.connect(bp);
      bp.connect(slideGain);
      slideGain.connect(lp);
      lp.connect(master);

      src.start();
      lfo.start();
    }}
    if (ctx.state === "suspended") {{
      ctx.resume();
    }}
  }}

  function triggerImpact(forceN = normalForceN) {{
    if (muted) return;
    ensureAudio();
    if (wasmApi && !IS_TIMELINE) {{
      wasmApi.opentact_wasm_trigger_impact(forceN);
    }} else {{
      const now = ctx.currentTime;
      const forceScale = Math.min(2.0, Math.max(0.15, forceN / 1.5));
      const amp = MATERIAL.transient_impact * (0.35 + 0.65 * MATERIAL.stiffness) * forceScale;
      if (amp > 0.005) {{
        const decay = 0.02 + (1.0 - MATERIAL.damping) * 0.14;
        const osc = ctx.createOscillator();
        osc.type = "sine";
        osc.frequency.setValueAtTime(MATERIAL.resonant_freq_hz, now);

        const g = ctx.createGain();
        g.gain.setValueAtTime(0.0001, now);
        g.gain.linearRampToValueAtTime(Math.min(0.95, amp), now + 0.002);
        g.gain.exponentialRampToValueAtTime(0.0001, now + decay);

        osc.connect(g);
        g.connect(analyser);
        osc.start(now);
        osc.stop(now + decay + 0.01);
      }}
    }}

    if (navigator.vibrate) {{
      navigator.vibrate(Math.max(8, Math.round(12 + 25 * MATERIAL.transient_impact)));
    }}
  }}

  function updateVelocityAudio(velMs) {{
    if (muted || !ctx || !slideGain) return;
    if (wasmApi) {{
      slideGain.gain.setTargetAtTime(0, ctx.currentTime, 0.01);
      lfoGain.gain.setTargetAtTime(0, ctx.currentTime, 0.01);
      return;
    }}
    const velNorm = Math.min(2.0, Math.max(0.0, velMs / 0.18));
    const forceNorm = Math.min(2.0, Math.max(0.2, normalForceN));
    const g = velNorm * (0.35 + 0.65 * forceNorm);
    const slip = velNorm * MATERIAL.friction * (0.15 + 0.45 * MATERIAL.roughness) * 0.25;
    slideGain.gain.setTargetAtTime(g, ctx.currentTime, 0.025);
    lfoGain.gain.setTargetAtTime(slip, ctx.currentTime, 0.025);
  }}

  const forceSlider = document.getElementById("forceSlider");
  const forceVal = document.getElementById("forceVal");
  const forceReadout = document.getElementById("forceReadout");
  forceSlider.addEventListener("input", () => {{
    normalForceN = parseFloat(forceSlider.value);
    forceVal.textContent = normalForceN.toFixed(1) + " N";
    forceReadout.textContent = normalForceN.toFixed(2) + " N";
  }});

  const pad = document.getElementById("surfacePad");
  const pctx = pad.getContext("2d");
  const scope = document.getElementById("scope");
  const sctx = scope.getContext("2d");
  const velReadout = document.getElementById("velReadout");
  const rmsReadout = document.getElementById("rmsReadout");

  const texCanvas = document.createElement("canvas");
  texCanvas.width = pad.width;
  texCanvas.height = pad.height;
  const tctx = texCanvas.getContext("2d");
  (function paintSurfaceTexture() {{
    const bgTint = MATERIAL.has_thermal
      ? (MATERIAL.conductivity > 0.6 ? "rgba(56, 189, 248, 0.09)" : "rgba(245, 158, 11, 0.08)")
      : "rgba(148, 163, 184, 0.05)";
    tctx.fillStyle = "#090c11";
    tctx.fillRect(0, 0, texCanvas.width, texCanvas.height);
    tctx.fillStyle = bgTint;
    tctx.fillRect(0, 0, texCanvas.width, texCanvas.height);

    const grainCount = Math.round(250 + 4500 * MATERIAL.grain_density);
    let s = 0x12345678;
    for (let i = 0; i < grainCount; i++) {{
      s = (s * 1664525 + 1013904223) >>> 0;
      const x = (s % texCanvas.width);
      s = (s * 1664525 + 1013904223) >>> 0;
      const y = (s % texCanvas.height);
      const r = 0.6 + MATERIAL.roughness * 2.2;
      const alpha = 0.04 + MATERIAL.roughness * 0.28;
      tctx.fillStyle = `rgba(226, 232, 240, ${{alpha.toFixed(3)}})`;
      tctx.fillRect(x, y, r, r);
    }}
  }})();

  let activePointer = false;
  let lastX = 0, lastY = 0, lastT = 0;
  let trail = [];
  let lastVibeAt = 0;

  pad.addEventListener("pointerdown", (e) => {{
    pad.setPointerCapture(e.pointerId);
    activePointer = true;
    const rect = pad.getBoundingClientRect();
    lastX = e.clientX - rect.left;
    lastY = e.clientY - rect.top;
    lastT = performance.now();
    if (e.pressure && e.pressure > 0 && e.pressure !== 0.5) {{
      normalForceN = Math.min(5.0, Math.max(0.2, e.pressure * 3.5));
      forceSlider.value = normalForceN.toFixed(1);
      forceVal.textContent = normalForceN.toFixed(1) + " N";
      forceReadout.textContent = normalForceN.toFixed(2) + " N";
    }}
    trail.push({{ x: lastX * (pad.width / rect.width), y: lastY * (pad.height / rect.height), life: 1.0 }});
    triggerImpact(normalForceN);
  }});

  pad.addEventListener("pointermove", (e) => {{
    if (!activePointer) return;
    const rect = pad.getBoundingClientRect();
    const x = e.clientX - rect.left;
    const y = e.clientY - rect.top;
    const now = performance.now();
    const dt = Math.max(0.004, (now - lastT) / 1000.0);
    const dx = x - lastX;
    const dy = y - lastY;
    const distPx = Math.hypot(dx, dy);
    const velMs = Math.min(2.0, (distPx / 3800.0) / dt);
    targetVelocity = velMs;
    updateVelocityAudio(velMs);

    trail.push({{ x: x * (pad.width / rect.width), y: y * (pad.height / rect.height), life: 1.0 }});
    if (trail.length > 40) trail.shift();

    if (navigator.vibrate && velMs > 0.04 && now - lastVibeAt > 65) {{
      const pulse = Math.round(8 + 18 * MATERIAL.roughness * Math.min(1.0, velMs / 0.2));
      navigator.vibrate(pulse);
      lastVibeAt = now;
    }}

    lastX = x; lastY = y; lastT = now;
  }});

  function stopPointer() {{
    activePointer = false;
    targetVelocity = 0;
    updateVelocityAudio(0);
  }}
  pad.addEventListener("pointerup", stopPointer);
  pad.addEventListener("pointercancel", stopPointer);
  pad.addEventListener("pointerleave", stopPointer);

  document.getElementById("btnImpact").addEventListener("click", () => triggerImpact(normalForceN));
  document.getElementById("btnGesture").addEventListener("click", () => {{
    ensureAudio();
    if (IS_TIMELINE && wasmApi) {{
      wasmApi.opentact_wasm_reset();
      wasmTimelinePlaying = true;
      return;
    }}
    triggerImpact(normalForceN);
    const start = performance.now();
    function step() {{
      const elapsed = (performance.now() - start) / 1000.0;
      if (elapsed > 2.0) {{
        targetVelocity = 0;
        updateVelocityAudio(0);
        return;
      }}
      let v = 0;
      if (elapsed > 0.3 && elapsed < 0.6) v = 0.18 * ((elapsed - 0.3) / 0.3);
      else if (elapsed >= 0.6 && elapsed < 1.6) v = 0.18;
      else if (elapsed >= 1.6 && elapsed < 1.9) v = 0.18 * (1.0 - (elapsed - 1.6) / 0.3);
      targetVelocity = v;
      updateVelocityAudio(v);
      requestAnimationFrame(step);
    }}
    requestAnimationFrame(step);
  }});

  const btnMute = document.getElementById("btnMute");
  btnMute.addEventListener("click", () => {{
    muted = !muted;
    btnMute.textContent = muted ? "Audio: Muted" : "Audio: Active on Touch";
    if (muted && slideGain && ctx) {{
      slideGain.gain.setTargetAtTime(0, ctx.currentTime, 0.01);
      lfoGain.gain.setTargetAtTime(0, ctx.currentTime, 0.01);
    }}
  }});

  const waveBuf = new Float32Array(512);
  function drawFrame() {{
    if (activePointer && performance.now() - lastT > 40) {{
      targetVelocity *= 0.85;
      updateVelocityAudio(targetVelocity);
    }}
    velReadout.textContent = targetVelocity.toFixed(3) + " m/s";

    pctx.drawImage(texCanvas, 0, 0);
    for (let i = trail.length - 1; i >= 0; i--) {{
      const pt = trail[i];
      pt.life -= 0.04;
      if (pt.life <= 0) {{ trail.splice(i, 1); continue; }}
      pctx.beginPath();
      pctx.arc(pt.x, pt.y, 8 + 14 * (1 - pt.life), 0, Math.PI * 2);
      pctx.fillStyle = `rgba(56, 189, 248, ${{(pt.life * 0.45).toFixed(3)}})`;
      pctx.fill();
    }}

    sctx.fillStyle = "#090c11";
    sctx.fillRect(0, 0, scope.width, scope.height);
    sctx.strokeStyle = "#1e293b";
    sctx.beginPath();
    sctx.moveTo(0, scope.height / 2);
    sctx.lineTo(scope.width, scope.height / 2);
    sctx.stroke();

    let rms = 0;
    if (analyser) {{
      analyser.getFloatTimeDomainData(waveBuf);
      sctx.strokeStyle = "#38bdf8";
      sctx.lineWidth = 2;
      sctx.beginPath();
      for (let i = 0; i < waveBuf.length; i++) {{
        const s = waveBuf[i];
        rms += s * s;
        const x = (i / (waveBuf.length - 1)) * scope.width;
        const y = scope.height / 2 - s * (scope.height * 0.44);
        if (i === 0) sctx.moveTo(x, y);
        else sctx.lineTo(x, y);
      }}
      sctx.stroke();
      rms = Math.sqrt(rms / waveBuf.length);
    }}
    rmsReadout.textContent = rms.toFixed(3);
    requestAnimationFrame(drawFrame);
  }}
  requestAnimationFrame(drawFrame);
}})();
</script>
</body>
</html>
"##,
        byte_len = raw_bytes.len(),
        gesture_btn_label = if is_timeline {
            "Play Timeline"
        } else {
            "Play 2s Gesture"
        },
        mat_title_suffix = if is_timeline {
            " (Palette #0)"
        } else {
            ""
        },
        roughness = material.roughness,
        grain_density = material.grain_density,
        friction = material.friction,
        stiffness = material.stiffness,
        damping = material.damping,
        transient_impact = material.transient_impact,
        freq = material.resonant_freq_hz,
    ))
}

/// Writes a self-contained HTML5 interactive preview for `raw_bytes` and optional `wasm_bytes`.
pub fn export_preview(
    raw_bytes: &[u8],
    label: &str,
    output_path: &Path,
    wasm_bytes: Option<&[u8]>,
) -> Result<usize, String> {
    let html = build_preview_html(raw_bytes, label, wasm_bytes)?;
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
    fs::write(output_path, html.as_bytes())
        .map_err(|e| format!("failed to write `{}`: {e}", output_path.display()))?;
    Ok(html.len())
}
