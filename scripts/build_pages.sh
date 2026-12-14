#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUT_DIR="${1:-$ROOT_DIR/dist/pages}"
TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT_DIR/target}"

PRESETS=(
  "coarse_sandpaper"
  "polished_aluminum"
  "oak_wood"
  "soft_rubber"
  "mechanical_switch"
  "denim_fabric"
)

SCENE_MATERIALS=(
  "oak_wood"
  "mechanical_switch"
  "polished_aluminum"
  "soft_rubber"
)

rm -rf "$OUT_DIR"
mkdir -p "$OUT_DIR/presets" "$OUT_DIR/assets"
touch "$OUT_DIR/.nojekyll"

WASM_BIN="${OPENTACT_WASM_BIN:-$TARGET_DIR/wasm32-unknown-unknown/release/opentact_wasm.wasm}"
if [[ -z "${OPENTACT_WASM_BIN:-}" || ! -f "$WASM_BIN" ]]; then
  echo "[1/5] Building opentact-wasm (wasm32-unknown-unknown --release)..."
  cargo build --manifest-path "$ROOT_DIR/Cargo.toml" -p opentact-wasm --target wasm32-unknown-unknown --release
else
  echo "[1/5] Using provided WASM binary: $WASM_BIN"
fi

CLI_BIN="${OPENTACT_CLI_BIN:-$TARGET_DIR/release/opentact}"
if [[ -z "${OPENTACT_CLI_BIN:-}" || ! -x "$CLI_BIN" ]]; then
  echo "[2/5] Building opentact-cli (--release)..."
  cargo build --manifest-path "$ROOT_DIR/Cargo.toml" -p opentact-cli --release
else
  echo "[2/5] Using provided CLI binary: $CLI_BIN"
fi

WASM_BYTES="$(wc -c < "$WASM_BIN" | tr -d '[:space:]')"
WASM_KB="$(( (WASM_BYTES + 512) / 1024 ))"

echo "[3/5] Exporting 6 calibrated presets with embedded WASM (${WASM_BYTES} bytes)..."
for preset in "${PRESETS[@]}"; do
  "$CLI_BIN" export "$ROOT_DIR/presets/${preset}.tact.json" \
    --target preview \
    --wasm "$WASM_BIN" \
    -o "$OUT_DIR/presets/${preset}.html" >/dev/null
done

echo "[4/5] Building multi-material glTF 2.0 desk scene (assets/desk_scene.gltf)..."
GLTF_TMP="$(mktemp -d)"
trap 'rm -rf "$GLTF_TMP"' EXIT
for mat in "${SCENE_MATERIALS[@]}"; do
  "$CLI_BIN" export "$ROOT_DIR/presets/${mat}.tact.json" \
    --target gltf \
    -o "$GLTF_TMP/${mat}.gltf.json" >/dev/null
done

WASM_B64="$(python3 -c 'import base64, sys; print(base64.b64encode(open(sys.argv[1], "rb").read()).decode("ascii"))' "$WASM_BIN")"

python3 - "$GLTF_TMP" "$OUT_DIR/assets/desk_scene.gltf" <<'PY'
import json
import os
import sys

tmp_dir = sys.argv[1]
out_gltf = sys.argv[2]

specs = [
    ("oak_wood", "Oak_Wood_Desktop", [0.46, 0.30, 0.17, 1.0], 0.0, 0.72),
    ("mechanical_switch", "Mechanical_Key_Switch", [0.22, 0.52, 0.88, 1.0], 0.15, 0.35),
    ("polished_aluminum", "Polished_Aluminum_Trackpad", [0.76, 0.80, 0.85, 1.0], 0.95, 0.18),
    ("soft_rubber", "Soft_Rubber_Wrist_Rest", [0.16, 0.18, 0.22, 1.0], 0.0, 0.88),
]

materials = []
nodes = []
for idx, (preset_key, node_name, base_color, metallic, rough) in enumerate(specs):
    frag_path = os.path.join(tmp_dir, f"{preset_key}.gltf.json")
    frag = json.load(open(frag_path, "r", encoding="utf-8"))
    ext_block = frag["materials"][0]["extensions"]["EXT_opentact_material"]
    materials.append(
        {
            "name": preset_key,
            "pbrMetallicRoughness": {
                "baseColorFactor": base_color,
                "metallicFactor": metallic,
                "roughnessFactor": rough,
            },
            "extensions": {
                "EXT_opentact_material": ext_block,
            },
        }
    )
    nodes.append(
        {
            "name": node_name,
            "extras": {
                "materialIndex": idx,
                "preset": preset_key,
            },
        }
    )

doc = {
    "asset": {
        "version": "2.0",
        "generator": "OpenTact v0.7.0",
    },
    "extensionsUsed": ["EXT_opentact_material"],
    "scene": 0,
    "scenes": [
        {
            "name": "OpenTact Desk Interaction Scene",
            "nodes": [0, 1, 2, 3],
        }
    ],
    "nodes": nodes,
    "materials": materials,
}

with open(out_gltf, "w", encoding="utf-8") as f:
    json.dump(doc, f, indent=2)
    f.write("\n")
PY

DESK_GLTF_JSON="$(cat "$OUT_DIR/assets/desk_scene.gltf")"

echo "[5/5] Generating index.html and validating playground + glTF + WASM artifacts..."
cat > "$OUT_DIR/index.html" <<EOF
<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1.0">
<title>OpenTact v0.7.0 — Interactive glTF &amp; WASM Tactile Playground</title>
<style>
  :root {
    --bg: #0b0e14;
    --panel: #131822;
    --panel-alt: #0f141d;
    --border: #232c3d;
    --text: #e6edf7;
    --muted: #8b98b1;
    --accent: #38bdf8;
    --ok: #22c55e;
    --warn: #f59e0b;
  }
  * { box-sizing: border-box; }
  body {
    margin: 0;
    padding: 24px;
    font-family: ui-sans-serif, system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;
    background: radial-gradient(circle at top, #121826, var(--bg) 60%);
    color: var(--text);
    line-height: 1.5;
  }
  a { color: var(--accent); text-decoration: none; }
  a:hover { text-decoration: underline; }
  .wrap { max-width: 1140px; margin: 0 auto; display: grid; gap: 16px; }
  .card {
    background: var(--panel);
    border: 1px solid var(--border);
    border-radius: 12px;
    padding: 18px 20px;
  }
  header {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
  }
  h1 { margin: 0; font-size: 1.35rem; }
  h2 { margin: 0 0 10px 0; font-size: 1.05rem; }
  .sub { margin: 4px 0 0 0; color: var(--muted); font-size: 0.92rem; }
  .pills { display: flex; flex-wrap: wrap; gap: 8px; }
  .pill {
    font-size: 0.78rem;
    padding: 4px 10px;
    border-radius: 999px;
    background: rgba(56, 189, 248, 0.12);
    border: 1px solid rgba(56, 189, 248, 0.35);
    color: var(--accent);
    white-space: nowrap;
  }
  .pill.ok {
    background: rgba(34, 197, 94, 0.12);
    border-color: rgba(34, 197, 94, 0.35);
    color: var(--ok);
  }
  .tab-bar {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: center;
    justify-content: space-between;
  }
  .tab-buttons { display: flex; flex-wrap: wrap; gap: 8px; }
  .tab-btn {
    cursor: pointer;
    border: 1px solid var(--border);
    background: var(--panel-alt);
    color: var(--muted);
    padding: 8px 14px;
    border-radius: 8px;
    font-size: 0.9rem;
    font-weight: 600;
  }
  .tab-btn.active {
    color: var(--text);
    border-color: var(--accent);
    background: rgba(56, 189, 248, 0.14);
  }
  .hidden { display: none !important; }
  .scene-layout {
    display: grid;
    grid-template-columns: 1.35fr 1fr;
    gap: 16px;
  }
  @media (max-width: 880px) {
    .scene-layout { grid-template-columns: 1fr; }
  }
  canvas {
    width: 100%;
    display: block;
    border-radius: 10px;
    border: 1px solid var(--border);
    background: #090c11;
    touch-action: none;
  }
  #desk-canvas { height: 360px; cursor: crosshair; }
  #scope-canvas { height: 110px; margin-top: 10px; }
  .zone-pills { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 10px; }
  .zone-btn {
    cursor: pointer;
    border: 1px solid var(--border);
    background: var(--panel-alt);
    color: var(--text);
    padding: 6px 10px;
    border-radius: 8px;
    font-size: 0.82rem;
  }
  .zone-btn.active {
    border-color: var(--accent);
    background: rgba(56, 189, 248, 0.14);
  }
  .kv {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 6px 12px;
    font-size: 0.84rem;
    margin-top: 10px;
  }
  .kv dt { color: var(--muted); }
  .kv dd { margin: 0; font-family: ui-monospace, SFMono-Regular, Menlo, monospace; word-break: break-all; }
  .selector-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(170px, 1fr));
    gap: 10px;
  }
  .preset-card {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 10px 12px;
    border-radius: 10px;
    border: 1px solid var(--border);
    background: var(--panel-alt);
  }
  .preset-card.active {
    border-color: var(--accent);
    background: rgba(56, 189, 248, 0.08);
  }
  .preset-btn {
    all: unset;
    cursor: pointer;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .preset-btn strong { font-size: 0.92rem; color: var(--text); }
  .preset-meta { font-size: 0.76rem; color: var(--muted); }
  .preset-link { font-size: 0.74rem; color: var(--accent); }
  .stage-bar {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    align-items: center;
    gap: 8px;
    margin-bottom: 10px;
  }
  .stage-host {
    width: 100%;
    height: 760px;
    border: 1px solid var(--border);
    border-radius: 10px;
    overflow: hidden;
    background: #090c11;
  }
  .stage-host iframe { width: 100%; height: 100%; border: 0; display: block; }
  .two-col {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(300px, 1fr));
    gap: 16px;
  }
  ul { margin: 8px 0 0 18px; padding: 0; color: var(--muted); font-size: 0.9rem; }
  li + li { margin-top: 6px; }
  table { width: 100%; border-collapse: collapse; font-size: 0.85rem; }
  th, td { text-align: left; padding: 7px 8px; border-bottom: 1px solid var(--border); }
  th { color: var(--muted); font-weight: 600; }
  code { font-family: ui-monospace, SFMono-Regular, Menlo, monospace; font-size: 0.84em; }
</style>
</head>
<body>
<div class="wrap">
  <section class="card">
    <header>
      <div>
        <h1>OpenTact v0.7.0 — Interactive glTF &amp; WASM Tactile Playground</h1>
        <p class="sub">
          Zero-dependency <code>#![no_std]</code> physical tactile synthesizer compiled to WebAssembly
          (<a href="https://github.com/JoaoVitorSteffenDoNascimento/opentact" target="_blank" rel="noopener">GitHub</a> &middot;
          <a href="https://github.com/JoaoVitorSteffenDoNascimento/opentact/blob/main/docs/SPEC.md" target="_blank" rel="noopener">Protocol RFC v0.7</a> &middot;
          <a href="assets/desk_scene.gltf" download="desk_scene.gltf">Download desk_scene.gltf</a>)
        </p>
      </div>
      <div class="pills">
        <span class="pill ok" id="wasm-status-pill">WASM Runtime: ${WASM_BYTES} B (~${WASM_KB} KB)</span>
        <span class="pill">Material Packet: 16-20 B</span>
        <span class="pill">BLE GATT Touch: 8 B</span>
      </div>
    </header>
  </section>

  <section class="card">
    <div class="tab-bar">
      <div class="tab-buttons">
        <button type="button" class="tab-btn active" id="tab-btn-scene">3D / Multi-Material glTF Scene Demo</button>
        <button type="button" class="tab-btn" id="tab-btn-presets">Single-Material Presets (6)</button>
      </div>
      <span class="preset-meta" id="audio-status">Click or drag on any desk surface to initialize audio + WASM</span>
    </div>
  </section>

  <section class="card" id="panel-scene">
    <div class="scene-layout">
      <div>
        <h2>Interactive Multi-Material glTF 2.0 Desk Scene</h2>
        <canvas id="desk-canvas" width="680" height="360"></canvas>
        <div class="zone-pills" id="zone-pills">
          <button type="button" class="zone-btn active" data-zone="0">Oak Wood Desktop</button>
          <button type="button" class="zone-btn" data-zone="1">Mechanical Switch</button>
          <button type="button" class="zone-btn" data-zone="2">Polished Aluminum</button>
          <button type="button" class="zone-btn" data-zone="3">Soft Rubber Rest</button>
        </div>
      </div>
      <div>
        <h2>Active <code>EXT_opentact_material</code> State</h2>
        <dl class="kv">
          <dt>Surface</dt><dd id="scene-surface">oak_wood (Oak_Wood_Desktop)</dd>
          <dt>Payload</dt><dd id="scene-size">20 bytes (BLE 4.0 single packet)</dd>
          <dt>Base64</dt><dd id="scene-b64">-</dd>
          <dt>Hex</dt><dd id="scene-hex">-</dd>
          <dt>Velocity</dt><dd id="scene-vel">0.000 m/s</dd>
        </dl>
        <canvas id="scope-canvas" width="420" height="110"></canvas>
      </div>
    </div>
  </section>

  <div id="panel-presets" class="hidden" style="display: grid; gap: 16px;">
    <section class="card">
      <h2>Select a Calibrated Tactile Material</h2>
      <div class="selector-grid" id="selector-grid">
        <div class="preset-card active" data-preset="coarse_sandpaper">
          <button type="button" class="preset-btn" data-select="coarse_sandpaper">
            <strong>Coarse Sandpaper</strong>
            <span class="preset-meta">20 B binary &middot; 218 Hz &middot; High grain</span>
          </button>
          <a class="preset-link" href="presets/coarse_sandpaper.html" target="_blank" rel="noopener">Open standalone &nearr;</a>
        </div>
        <div class="preset-card" data-preset="polished_aluminum">
          <button type="button" class="preset-btn" data-select="polished_aluminum">
            <strong>Polished Aluminum</strong>
            <span class="preset-meta">20 B binary &middot; 340 Hz &middot; Cold metallic</span>
          </button>
          <a class="preset-link" href="presets/polished_aluminum.html" target="_blank" rel="noopener">Open standalone &nearr;</a>
        </div>
        <div class="preset-card" data-preset="oak_wood">
          <button type="button" class="preset-btn" data-select="oak_wood">
            <strong>Oak Wood</strong>
            <span class="preset-meta">20 B binary &middot; 190 Hz &middot; Directional grain</span>
          </button>
          <a class="preset-link" href="presets/oak_wood.html" target="_blank" rel="noopener">Open standalone &nearr;</a>
        </div>
        <div class="preset-card" data-preset="soft_rubber">
          <button type="button" class="preset-btn" data-select="soft_rubber">
            <strong>Soft Rubber</strong>
            <span class="preset-meta">20 B binary &middot; 75 Hz &middot; High friction</span>
          </button>
          <a class="preset-link" href="presets/soft_rubber.html" target="_blank" rel="noopener">Open standalone &nearr;</a>
        </div>
        <div class="preset-card" data-preset="mechanical_switch">
          <button type="button" class="preset-btn" data-select="mechanical_switch">
            <strong>Mechanical Switch</strong>
            <span class="preset-meta">16 B binary &middot; 285 Hz &middot; Sharp snap</span>
          </button>
          <a class="preset-link" href="presets/mechanical_switch.html" target="_blank" rel="noopener">Open standalone &nearr;</a>
        </div>
        <div class="preset-card" data-preset="denim_fabric">
          <button type="button" class="preset-btn" data-select="denim_fabric">
            <strong>Denim Fabric</strong>
            <span class="preset-meta">20 B binary &middot; 155 Hz &middot; Fine weave</span>
          </button>
          <a class="preset-link" href="presets/denim_fabric.html" target="_blank" rel="noopener">Open standalone &nearr;</a>
        </div>
      </div>
    </section>

    <section class="card">
      <div class="stage-bar">
        <strong id="active-label">Active Material: Coarse Sandpaper (presets/coarse_sandpaper.html)</strong>
        <a id="standalone-link" href="presets/coarse_sandpaper.html" target="_blank" rel="noopener">Open standalone view &nearr;</a>
      </div>
      <div class="stage-host" id="stage-host"></div>
    </section>
  </div>

  <section class="two-col">
    <div class="card">
      <h2>How to Test Physically</h2>
      <ul>
        <li><strong>Mouse / Touch Surface:</strong> Move or drag across the 4 zones of the glTF desk canvas to trigger transient clicks at material boundaries and continuous grain modulation from sliding speed.</li>
        <li><strong>Desktop Speaker / Over-Ear Headphones:</strong> Start at 30-40% volume and lightly rest a fingertip against a speaker dust cap or headphone cup to feel the <code>10-400 Hz</code> tactile signal directly.</li>
        <li><strong>Mobile / DualSense:</strong> On Android, dragging triggers <code>navigator.vibrate</code>; over USB-C, routing browser audio to a PlayStation DualSense speaker drives its internal VCM actuators.</li>
      </ul>
    </div>

    <div class="card">
      <h2>Measured Payload Size Comparison</h2>
      <table>
        <thead>
          <tr><th>Asset / Format</th><th>Size</th><th>vs <code>.tact</code></th></tr>
        </thead>
        <tbody>
          <tr><td><code>coarse_sandpaper.tact</code> (single BLE packet)</td><td><strong>20 B</strong></td><td><strong>1.0x</strong></td></tr>
          <tr><td><code>mechanical_switch.tact</code> (no thermal)</td><td><strong>16 B</strong></td><td><strong>0.8x</strong></td></tr>
          <tr><td><code>Touch Control</code> BLE GATT stream packet</td><td><strong>8 B</strong></td><td>Real-time control</td></tr>
          <tr><td><code>coarse_sandpaper.ahap</code> (Apple Core Haptics)</td><td>2,195 B</td><td>109.8x</td></tr>
          <tr><td><code>coarse_sandpaper.wav</code> (2.0 s @ 44.1 kHz)</td><td>176,444 B</td><td><strong>8,822x</strong></td></tr>
          <tr><td><code>desk_interaction.tact</code> (4 mats, 4.0 s Timeline)</td><td><strong>114 B</strong></td><td><strong>1.0x</strong></td></tr>
          <tr><td><code>opentact_wasm.wasm</code> (<code>--release</code> engine)</td><td><strong>${WASM_BYTES} B</strong></td><td>~${WASM_KB} KB</td></tr>
        </tbody>
      </table>
    </div>
  </section>
</div>

<script>
(function () {
  const WASM_B64 = "${WASM_B64}";
  const DESK_SCENE_GLTF = ${DESK_GLTF_JSON};

  const PRESET_LABELS = {
    coarse_sandpaper: "Coarse Sandpaper",
    polished_aluminum: "Polished Aluminum",
    oak_wood: "Oak Wood",
    soft_rubber: "Soft Rubber",
    mechanical_switch: "Mechanical Switch",
    denim_fabric: "Denim Fabric"
  };

  function b64ToBytes(b64) {
    const bin = atob(b64);
    const arr = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) arr[i] = bin.charCodeAt(i);
    return arr;
  }

  function bytesToHex(bytes) {
    return Array.from(bytes, (b) => b.toString(16).padStart(2, "0").toUpperCase()).join(" ");
  }

  // --- Tabs & Audio Exclusivity ---
  const tabBtnScene = document.getElementById("tab-btn-scene");
  const tabBtnPresets = document.getElementById("tab-btn-presets");
  const panelScene = document.getElementById("panel-scene");
  const panelPresets = document.getElementById("panel-presets");
  const stageHost = document.getElementById("stage-host");
  const activeLabel = document.getElementById("active-label");
  const standaloneLink = document.getElementById("standalone-link");
  const cards = document.querySelectorAll(".preset-card");
  const presetBtns = document.querySelectorAll("[data-select]");
  let currentPreset = "coarse_sandpaper";

  function destroyPresetIframe() {
    const existing = stageHost.querySelector("iframe");
    if (existing) {
      existing.src = "about:blank";
      existing.remove();
    }
  }

  function loadPreset(preset) {
    currentPreset = preset;
    const url = "presets/" + preset + ".html";
    destroyPresetIframe();
    const nextFrame = document.createElement("iframe");
    nextFrame.id = "preview-frame";
    nextFrame.title = "OpenTact Material Preview - " + (PRESET_LABELS[preset] || preset);
    nextFrame.src = url;
    stageHost.appendChild(nextFrame);
    cards.forEach((c) => c.classList.toggle("active", c.getAttribute("data-preset") === preset));
    activeLabel.textContent = "Active Material: " + (PRESET_LABELS[preset] || preset) + " (" + url + ")";
    standaloneLink.href = url;
  }

  presetBtns.forEach((btn) => {
    btn.addEventListener("click", () => {
      const preset = btn.getAttribute("data-select");
      if (preset) loadPreset(preset);
    });
  });

  // --- Multi-Material glTF Scene + WASM Engine ---
  const deskCanvas = document.getElementById("desk-canvas");
  const deskCtx = deskCanvas.getContext("2d");
  const scopeCanvas = document.getElementById("scope-canvas");
  const scopeCtx = scopeCanvas.getContext("2d");
  const sceneSurfaceEl = document.getElementById("scene-surface");
  const sceneSizeEl = document.getElementById("scene-size");
  const sceneB64El = document.getElementById("scene-b64");
  const sceneHexEl = document.getElementById("scene-hex");
  const sceneVelEl = document.getElementById("scene-vel");
  const audioStatusEl = document.getElementById("audio-status");
  const zoneButtons = document.querySelectorAll(".zone-btn");

  const ZONES = [
    { idx: 0, title: "Oak Wood Desktop", fill: "#5a3b24", stroke: "#9c6b42", poly: [[40, 290], [160, 70], [630, 70], [650, 290]] },
    { idx: 1, title: "Mechanical Switch", fill: "#1f4f88", stroke: "#5ca4ff", poly: [[140, 120], [270, 120], [260, 200], [125, 200]] },
    { idx: 2, title: "Polished Aluminum", fill: "#697789", stroke: "#b8c7da", poly: [[350, 115], [560, 115], [575, 210], [345, 210]] },
    { idx: 3, title: "Soft Rubber Rest", fill: "#20252f", stroke: "#687387", poly: [[110, 222], [580, 222], [590, 272], [95, 272]] }
  ];

  let activeZoneIdx = 0;
  let wasmApi = null;
  let wasmInitStarted = false;
  let audioCtx = null;
  let scriptNode = null;
  let slideVelocity = 0.0;
  let pointerDown = false;
  let lastPos = null;
  let lastScope = new Float32Array(256);

  async function ensureWasm(sampleRate) {
    if (wasmApi || wasmInitStarted || !WASM_B64) return;
    wasmInitStarted = true;
    try {
      const wasmBytes = b64ToBytes(WASM_B64);
      const { instance } = await WebAssembly.instantiate(wasmBytes, {});
      wasmApi = instance.exports;
      loadZoneIntoWasm(activeZoneIdx, sampleRate, false);
      audioStatusEl.textContent = "WASM + WebAudio active (" + sampleRate + " Hz)";
    } catch (err) {
      audioStatusEl.textContent = "WASM init error: " + err;
    }
  }

  function loadZoneIntoWasm(zoneIdx, sampleRate, triggerImpact) {
    activeZoneIdx = zoneIdx;
    const mat = DESK_SCENE_GLTF.materials[zoneIdx];
    const node = DESK_SCENE_GLTF.nodes[zoneIdx];
    const ext = mat.extensions.EXT_opentact_material;
    const bytes = b64ToBytes(ext.data);

    sceneSurfaceEl.textContent = mat.name + " (" + node.name + ")";
    sceneSizeEl.textContent = bytes.length + " bytes (BLE 4.0 single packet)";
    sceneB64El.textContent = ext.data;
    sceneHexEl.textContent = bytesToHex(bytes);
    zoneButtons.forEach((b) => b.classList.toggle("active", Number(b.getAttribute("data-zone")) === zoneIdx));

    if (wasmApi) {
      for (let i = 0; i < bytes.length; i++) {
        wasmApi.opentact_wasm_input_write(i, bytes[i]);
      }
      wasmApi.opentact_wasm_init_material(bytes.length, sampleRate || 44100, 0);
      wasmApi.opentact_wasm_set_touch(slideVelocity, 1.4, triggerImpact ? 1 : 0);
    }
    drawDesk();
  }

  async function startSceneAudio() {
    if (!audioCtx) {
      const Ctor = window.AudioContext || window.webkitAudioContext;
      if (!Ctor) return;
      audioCtx = new Ctor();
      await ensureWasm(audioCtx.sampleRate);
      scriptNode = audioCtx.createScriptProcessor(512, 0, 1);
      scriptNode.onaudioprocess = (ev) => {
        const out = ev.outputBuffer.getChannelData(0);
        if (wasmApi) {
          wasmApi.opentact_wasm_set_touch(slideVelocity, slideVelocity > 0.01 ? 1.4 : 0.8, 0);
          const n = wasmApi.opentact_wasm_render(out.length);
          for (let i = 0; i < n; i++) {
            const s = wasmApi.opentact_wasm_read_pcm(i);
            out[i] = s;
            if (i < lastScope.length) lastScope[i] = s;
          }
          slideVelocity *= 0.88;
          if (slideVelocity < 0.002) slideVelocity = 0.0;
          sceneVelEl.textContent = slideVelocity.toFixed(3) + " m/s";
        } else {
          out.fill(0);
        }
      };
      scriptNode.connect(audioCtx.destination);
    }
    if (audioCtx.state === "suspended") {
      await audioCtx.resume();
    }
  }

  function stopSceneAudio() {
    if (audioCtx && audioCtx.state === "running") {
      audioCtx.suspend();
    }
  }

  function pointInPoly(x, y, poly) {
    let inside = false;
    for (let i = 0, j = poly.length - 1; i < poly.length; j = i++) {
      const xi = poly[i][0], yi = poly[i][1];
      const xj = poly[j][0], yj = poly[j][1];
      const intersect = ((yi > y) !== (yj > y)) && (x < (xj - xi) * (y - yi) / ((yj - yi) || 1e-6) + xi);
      if (intersect) inside = !inside;
    }
    return inside;
  }

  function hitTestZone(x, y) {
    // Check smaller surface overlays first (3, 2, 1), then desktop (0).
    for (let idx = 3; idx >= 0; idx--) {
      if (pointInPoly(x, y, ZONES[idx].poly)) return idx;
    }
    return activeZoneIdx;
  }

  function canvasPoint(ev) {
    const r = deskCanvas.getBoundingClientRect();
    return {
      x: ((ev.clientX - r.left) / r.width) * deskCanvas.width,
      y: ((ev.clientY - r.top) / r.height) * deskCanvas.height,
    };
  }

  deskCanvas.addEventListener("pointerdown", (ev) => {
    pointerDown = true;
    const p = canvasPoint(ev);
    lastPos = p;
    const z = hitTestZone(p.x, p.y);
    slideVelocity = 0.14;
    startSceneAudio().then(() => loadZoneIntoWasm(z, audioCtx ? audioCtx.sampleRate : 44100, true));
  });

  deskCanvas.addEventListener("pointermove", (ev) => {
    const p = canvasPoint(ev);
    const z = hitTestZone(p.x, p.y);
    if (z !== activeZoneIdx && (pointerDown || audioCtx)) {
      loadZoneIntoWasm(z, audioCtx ? audioCtx.sampleRate : 44100, true);
    }
    if (lastPos) {
      const dist = Math.hypot(p.x - lastPos.x, p.y - lastPos.y);
      if (pointerDown || dist > 1.5) {
        slideVelocity = Math.min(0.65, dist * 0.018);
        sceneVelEl.textContent = slideVelocity.toFixed(3) + " m/s";
        if (wasmApi && pointerDown) {
          wasmApi.opentact_wasm_set_touch(slideVelocity, 1.4, 0);
        }
      }
    }
    lastPos = p;
  });

  window.addEventListener("pointerup", () => { pointerDown = false; });

  zoneButtons.forEach((btn) => {
    btn.addEventListener("click", () => {
      const z = Number(btn.getAttribute("data-zone"));
      slideVelocity = 0.20;
      startSceneAudio().then(() => loadZoneIntoWasm(z, audioCtx ? audioCtx.sampleRate : 44100, true));
    });
  });

  tabBtnScene.addEventListener("click", () => {
    tabBtnScene.classList.add("active");
    tabBtnPresets.classList.remove("active");
    panelScene.classList.remove("hidden");
    panelPresets.classList.add("hidden");
    destroyPresetIframe();
  });

  tabBtnPresets.addEventListener("click", () => {
    tabBtnPresets.classList.add("active");
    tabBtnScene.classList.remove("active");
    panelPresets.classList.remove("hidden");
    panelScene.classList.add("hidden");
    stopSceneAudio();
    loadPreset(currentPreset);
  });

  function drawDesk() {
    const w = deskCanvas.width;
    const h = deskCanvas.height;
    deskCtx.clearRect(0, 0, w, h);
    deskCtx.fillStyle = "#090c11";
    deskCtx.fillRect(0, 0, w, h);

    ZONES.forEach((z) => {
      deskCtx.beginPath();
      z.poly.forEach((pt, idx) => (idx === 0 ? deskCtx.moveTo(pt[0], pt[1]) : deskCtx.lineTo(pt[0], pt[1])));
      deskCtx.closePath();
      deskCtx.fillStyle = z.fill;
      deskCtx.fill();
      deskCtx.lineWidth = z.idx === activeZoneIdx ? 3 : 1.5;
      deskCtx.strokeStyle = z.idx === activeZoneIdx ? "#38bdf8" : z.stroke;
      deskCtx.stroke();

      const cx = z.poly.reduce((s, p) => s + p[0], 0) / z.poly.length;
      const cy = z.idx === 0 ? 96 : z.poly.reduce((s, p) => s + p[1], 0) / z.poly.length;
      deskCtx.fillStyle = "#e6edf7";
      deskCtx.font = "600 13px ui-sans-serif, system-ui, sans-serif";
      deskCtx.textAlign = "center";
      deskCtx.fillText(z.title, cx, cy);
    });
  }

  function drawScope() {
    const w = scopeCanvas.width;
    const h = scopeCanvas.height;
    scopeCtx.fillStyle = "#090c11";
    scopeCtx.fillRect(0, 0, w, h);
    scopeCtx.strokeStyle = "#1f2937";
    scopeCtx.beginPath();
    scopeCtx.moveTo(0, h / 2);
    scopeCtx.lineTo(w, h / 2);
    scopeCtx.stroke();

    scopeCtx.strokeStyle = "#38bdf8";
    scopeCtx.lineWidth = 1.6;
    scopeCtx.beginPath();
    for (let i = 0; i < lastScope.length; i++) {
      const x = (i / (lastScope.length - 1)) * w;
      const y = h / 2 - lastScope[i] * (h * 0.42);
      if (i === 0) scopeCtx.moveTo(x, y);
      else scopeCtx.lineTo(x, y);
    }
    scopeCtx.stroke();
    requestAnimationFrame(drawScope);
  }

  loadZoneIntoWasm(0, 44100, false);
  drawDesk();
  drawScope();
})();
</script>
</body>
</html>
EOF

python3 - "$OUT_DIR" "$WASM_BYTES" "${PRESETS[@]}" <<'PY'
import base64
import json
import os
import re
import sys

out_dir = sys.argv[1]
expected_wasm_bytes = int(sys.argv[2])
presets = sys.argv[3:]

assert os.path.isfile(os.path.join(out_dir, ".nojekyll")), "Missing .nojekyll"
index_path = os.path.join(out_dir, "index.html")
assert os.path.isfile(index_path), "Missing index.html"

gltf_path = os.path.join(out_dir, "assets", "desk_scene.gltf")
assert os.path.isfile(gltf_path), "Missing assets/desk_scene.gltf"
gltf_doc = json.load(open(gltf_path, "r", encoding="utf-8"))
assert "EXT_opentact_material" in gltf_doc.get("extensionsUsed", []), "Missing EXT_opentact_material in extensionsUsed"
mats = gltf_doc.get("materials", [])
expected_mats = ["oak_wood", "mechanical_switch", "polished_aluminum", "soft_rubber"]
assert [m["name"] for m in mats] == expected_mats, f"Unexpected glTF materials: {mats}"
for m in mats:
    ext = m["extensions"]["EXT_opentact_material"]
    raw = base64.b64decode(ext["data"])
    assert raw[:4] == b"TACT", f"Invalid magic inside glTF {m['name']}"
    assert len(raw) <= 20, f"Oversized .tact in glTF {m['name']}: {len(raw)}"

index_html = open(index_path, "r", encoding="utf-8").read()
assert "DESK_SCENE_GLTF" in index_html, "Missing inline DESK_SCENE_GLTF in index.html"
m_idx = re.search(r'const WASM_B64 = "([A-Za-z0-9+/=]+)";', index_html)
assert m_idx, "Missing WASM_B64 in index.html"
idx_wasm = base64.b64decode(m_idx.group(1))
assert idx_wasm[:4] == b"\x00asm" and len(idx_wasm) == expected_wasm_bytes

for attr in re.findall(r'(?:href|src)="([^"]+)"', index_html):
    if attr.startswith(("http://", "https://", "#", "about:")):
        continue
    target = os.path.normpath(os.path.join(out_dir, attr.split("#", 1)[0]))
    assert os.path.exists(target), f"Broken relative link in index.html: {attr}"

for preset in presets:
    rel = os.path.join("presets", f"{preset}.html")
    assert rel in index_html, f"index.html missing link to {rel}"
    html_path = os.path.join(out_dir, rel)
    assert os.path.isfile(html_path), f"Missing preset HTML: {html_path}"
    html = open(html_path, "r", encoding="utf-8").read()
    m = re.search(r'const WASM_B64 = "([A-Za-z0-9+/=]+)";', html)
    assert m, f"WASM_B64 constant missing or empty in {html_path}"
    raw = base64.b64decode(m.group(1))
    assert raw[:4] == b"\x00asm", f"Invalid WASM magic in {html_path}: {raw[:4]!r}"
    assert len(raw) == expected_wasm_bytes

print(
    f"Pages validation OK: index.html + desk_scene.gltf (4 EXT_opentact_material) + {len(presets)} WASM previews verified "
    f"({expected_wasm_bytes} B WASM, magic=b'\\x00asm')"
)
PY
