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

echo "[4/5] Building multi-material glTF scene (assets/desk_scene.gltf) & Timeline (assets/desk_interaction.tact)..."
GLTF_TMP="$(mktemp -d)"
trap 'rm -rf "$GLTF_TMP"' EXIT
for mat in "${SCENE_MATERIALS[@]}"; do
  "$CLI_BIN" export "$ROOT_DIR/presets/${mat}.tact.json" \
    --target gltf \
    -o "$GLTF_TMP/${mat}.gltf.json" >/dev/null
done

"$CLI_BIN" compile "$ROOT_DIR/presets/timelines/desk_interaction.tact.json" \
  -o "$OUT_DIR/assets/desk_interaction.tact" >/dev/null
TIMELINE_DECODED_JSON="$("$CLI_BIN" decode "$OUT_DIR/assets/desk_interaction.tact")"
TIMELINE_TACT_B64="$(python3 -c 'import base64, sys; print(base64.b64encode(open(sys.argv[1], "rb").read()).decode("ascii"))' "$OUT_DIR/assets/desk_interaction.tact")"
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
        "generator": "OpenTact v0.8.0",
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

echo "[5/5] Generating index.html and validating playground + glTF + Timeline + WebBLE + WASM..."
cat > "$OUT_DIR/index.html" <<EOF
<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1.0">
<title>OpenTact v0.8.0 — Interactive glTF, Timeline &amp; Hardware Bridge Playground</title>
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
  .wrap { max-width: 1160px; margin: 0 auto; display: grid; gap: 16px; }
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
  .tab-btn, .action-btn {
    cursor: pointer;
    border: 1px solid var(--border);
    background: var(--panel-alt);
    color: var(--text);
    padding: 8px 14px;
    border-radius: 8px;
    font-size: 0.88rem;
    font-weight: 600;
  }
  .tab-btn { color: var(--muted); }
  .tab-btn.active, .action-btn.primary {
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
  #desk-canvas { height: 350px; cursor: crosshair; }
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
  .tl-controls {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
    margin-bottom: 12px;
  }
  .tl-scrub { flex: 1; min-width: 180px; }
  .tl-table-wrap { max-height: 290px; overflow-y: auto; border: 1px solid var(--border); border-radius: 8px; }
  tr.ev-active { background: rgba(56, 189, 248, 0.16); }
  .bridge-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(310px, 1fr));
    gap: 14px;
  }
  .bridge-box {
    background: var(--panel-alt);
    border: 1px solid var(--border);
    border-radius: 10px;
    padding: 12px 14px;
    display: grid;
    gap: 8px;
  }
  ul { margin: 8px 0 0 18px; padding: 0; color: var(--muted); font-size: 0.9rem; }
  li + li { margin-top: 6px; }
  table { width: 100%; border-collapse: collapse; font-size: 0.85rem; }
  th, td { text-align: left; padding: 7px 8px; border-bottom: 1px solid var(--border); }
  th { color: var(--muted); font-weight: 600; }
  code { font-family: ui-monospace, SFMono-Regular, Menlo, monospace; font-size: 0.84em; }
  pre.dump {
    margin: 8px 0 0 0;
    padding: 10px;
    border-radius: 8px;
    background: #090c11;
    border: 1px solid var(--border);
    font-size: 0.78rem;
    max-height: 150px;
    overflow: auto;
  }
</style>
</head>
<body>
<div class="wrap">
  <section class="card">
    <header>
      <div>
        <h1>OpenTact v0.8.0 — Interactive glTF, Timeline &amp; Hardware Bridge Playground</h1>
        <p class="sub">
          Zero-dependency <code>#![no_std]</code> physical tactile synthesizer compiled to WebAssembly
          (<a href="https://github.com/JoaoVitorSteffenDoNascimento/opentact" target="_blank" rel="noopener">GitHub</a> &middot;
          <a href="https://github.com/JoaoVitorSteffenDoNascimento/opentact/blob/main/docs/SPEC.md" target="_blank" rel="noopener">Protocol RFC v0.8</a> &middot;
          <a href="assets/desk_scene.gltf" download="desk_scene.gltf">desk_scene.gltf</a> &middot;
          <a href="assets/desk_interaction.tact" download="desk_interaction.tact">desk_interaction.tact (114 B)</a>)
        </p>
      </div>
      <div class="pills">
        <span class="pill ok" id="wasm-status-pill">WASM Runtime: ${WASM_BYTES} B (~${WASM_KB} KB)</span>
        <span class="pill">Material Packet: 16-20 B</span>
        <span class="pill">Timeline: 114 B</span>
      </div>
    </header>
  </section>

  <section class="card">
    <div class="tab-bar">
      <div class="tab-buttons">
        <button type="button" class="tab-btn active" id="tab-btn-scene">3D / Multi-Material glTF Scene Demo</button>
        <button type="button" class="tab-btn" id="tab-btn-timeline">Timeline / Video-Sync Player</button>
        <button type="button" class="tab-btn" id="tab-btn-presets">Single-Material Presets (6)</button>
      </div>
      <span class="preset-meta" id="audio-status">Click or drag on any desk surface to initialize audio + WASM</span>
    </div>
  </section>

  <section class="card" id="panel-scene">
    <div class="scene-layout">
      <div>
        <h2>Interactive Multi-Material glTF 2.0 Desk Scene</h2>
        <canvas id="desk-canvas" width="680" height="350"></canvas>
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

  <section class="card hidden" id="panel-timeline">
    <h2>Timeline / Video-Sync Player (<code>desk_interaction.tact</code> &mdash; 114 bytes, 4.00 s)</h2>
    <div class="tl-controls">
      <button type="button" class="action-btn primary" id="tl-play-btn">Play Timeline</button>
      <button type="button" class="action-btn" id="tl-reset-btn">Reset</button>
      <input type="range" class="tl-scrub" id="tl-scrub" min="0" max="4000" value="0" step="10">
      <code id="tl-time-label">0 / 4000 ms</code>
      <button type="button" class="action-btn" id="tl-copy-hex-btn">Copy Hex</button>
      <button type="button" class="action-btn" id="tl-toggle-json-btn">Show JSON</button>
    </div>
    <div class="tl-table-wrap">
      <table>
        <thead>
          <tr><th>#</th><th>Time (ms)</th><th>Delta</th><th>Event</th><th>Details</th></tr>
        </thead>
        <tbody id="tl-events-body"></tbody>
      </table>
    </div>
    <pre class="dump hidden" id="tl-export-box"></pre>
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

  <section class="card">
    <h2>Live Hardware Bridge (WebBLE &amp; Gamepad API)</h2>
    <div class="bridge-grid">
      <div class="bridge-box">
        <div class="stage-bar" style="margin-bottom:0;">
          <strong>ESP32 BLE GATT (Web Bluetooth)</strong>
          <button type="button" class="action-btn primary" id="ble-connect-btn">Connect ESP32 (WebBLE)</button>
        </div>
        <span class="preset-meta" id="ble-status">Checking Web Bluetooth support...</span>
        <span class="preset-meta" id="ble-caps">Service UUID: <code>54414354-0001-4000-8000-4f50454e5441</code></span>
      </div>
      <div class="bridge-box">
        <div class="stage-bar" style="margin-bottom:0;">
          <strong>Xbox / DualSense Dual-Rumble (Gamepad API)</strong>
          <span class="pill" id="gamepad-pill">No Gamepad</span>
        </div>
        <span class="preset-meta" id="gamepad-status">Connect a controller and press any button or move canvas to mirror tactile energy.</span>
      </div>
    </div>
  </section>

  <section class="two-col">
    <div class="card">
      <h2>How to Test Physically</h2>
      <ul>
        <li><strong>Mouse / Touch Surface:</strong> Move or drag across the 4 zones of the glTF desk canvas to trigger transient clicks at material boundaries and continuous grain modulation from sliding speed.</li>
        <li><strong>Desktop Speaker / Over-Ear Headphones:</strong> Start at 30-40% volume and lightly rest a fingertip against a speaker dust cap or headphone cup to feel the <code>10-400 Hz</code> tactile signal directly.</li>
        <li><strong>WebBLE ESP32 &amp; Gamepad:</strong> Connect an ESP32 running <code>examples/esp32_ble_lra</code> over Chrome Web Bluetooth or pair a USB/BT controller for synchronized dual-rumble vibration.</li>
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
  const TIMELINE_TACT_B64 = "${TIMELINE_TACT_B64}";
  const TIMELINE_DECODED = ${TIMELINE_DECODED_JSON};

  const OPENTACT_BLE_SERVICE_UUID = "54414354-0001-4000-8000-4f50454e5441";
  const OPENTACT_BLE_CHAR_MATERIAL_LOAD_UUID = "54414354-0002-4000-8000-4f50454e5441";
  const OPENTACT_BLE_CHAR_TOUCH_CONTROL_UUID = "54414354-0003-4000-8000-4f50454e5441";
  const OPENTACT_BLE_CHAR_DEVICE_CAPS_UUID = "54414354-0004-4000-8000-4f50454e5441";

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

  // --- Shared Audio + WASM Runtime State (mutually exclusive across tabs) ---
  let activeTab = "scene";
  let wasmApi = null;
  let wasmInitPromise = null;
  let audioCtx = null;
  let scriptNode = null;
  let slideVelocity = 0.0;
  let pointerDown = false;
  let lastPos = null;
  let lastScope = new Float32Array(256);

  let tlPlaying = false;
  let tlPlayheadMs = 0.0;
  let tlTotalMs = 4000.0;

  const audioStatusEl = document.getElementById("audio-status");

  async function ensureWasm() {
    if (wasmApi) return wasmApi;
    if (!wasmInitPromise) {
      wasmInitPromise = (async () => {
        const wasmBytes = b64ToBytes(WASM_B64);
        const { instance } = await WebAssembly.instantiate(wasmBytes, {});
        wasmApi = instance.exports;
        return wasmApi;
      })();
    }
    return wasmInitPromise;
  }

  async function ensureAudioGraph() {
    await ensureWasm();
    if (!audioCtx) {
      const Ctor = window.AudioContext || window.webkitAudioContext;
      if (!Ctor) return null;
      audioCtx = new Ctor();
      scriptNode = audioCtx.createScriptProcessor(512, 0, 1);
      scriptNode.onaudioprocess = (ev) => {
        const out = ev.outputBuffer.getChannelData(0);
        if (!wasmApi) {
          out.fill(0);
          return;
        }
        let sumSq = 0.0;
        let peak = 0.0;
        if (activeTab === "scene") {
          wasmApi.opentact_wasm_set_touch(slideVelocity, slideVelocity > 0.01 ? 1.4 : 0.8, 0);
          const n = wasmApi.opentact_wasm_render(out.length);
          for (let i = 0; i < n; i++) {
            const s = wasmApi.opentact_wasm_read_pcm(i);
            out[i] = s;
            sumSq += s * s;
            peak = Math.max(peak, Math.abs(s));
            if (i < lastScope.length) lastScope[i] = s;
          }
          slideVelocity *= 0.88;
          if (slideVelocity < 0.002) slideVelocity = 0.0;
          sceneVelEl.textContent = slideVelocity.toFixed(3) + " m/s";
        } else if (activeTab === "timeline" && tlPlaying) {
          const n = wasmApi.opentact_wasm_render(out.length);
          for (let i = 0; i < n; i++) {
            const s = wasmApi.opentact_wasm_read_pcm(i);
            out[i] = s;
            sumSq += s * s;
            peak = Math.max(peak, Math.abs(s));
          }
          tlPlayheadMs = Math.min(tlTotalMs, tlPlayheadMs + (n * 1000.0) / audioCtx.sampleRate);
          updateTimelineUi();
          if (wasmApi.opentact_wasm_is_finished() === 1 || tlPlayheadMs >= tlTotalMs) {
            tlPlaying = false;
            tlPlayBtn.textContent = "Play Timeline";
          }
        } else {
          out.fill(0);
        }
        if (activeTab === "scene" || (activeTab === "timeline" && tlPlaying)) {
          const rms = Math.sqrt(sumSq / Math.max(1, out.length));
          maybePulseGamepad(rms, peak);
        }
      };
      scriptNode.connect(audioCtx.destination);
      audioStatusEl.textContent = "WASM + WebAudio active (" + audioCtx.sampleRate + " Hz)";
    }
    if (audioCtx.state === "suspended") {
      await audioCtx.resume();
    }
    return audioCtx;
  }

  function suspendAudio() {
    tlPlaying = false;
    if (tlPlayBtn) tlPlayBtn.textContent = "Play Timeline";
    if (audioCtx && audioCtx.state === "running") {
      audioCtx.suspend();
    }
  }

  // --- Tabs ---
  const tabBtnScene = document.getElementById("tab-btn-scene");
  const tabBtnTimeline = document.getElementById("tab-btn-timeline");
  const tabBtnPresets = document.getElementById("tab-btn-presets");
  const panelScene = document.getElementById("panel-scene");
  const panelTimeline = document.getElementById("panel-timeline");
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

  function switchTab(next) {
    activeTab = next;
    tabBtnScene.classList.toggle("active", next === "scene");
    tabBtnTimeline.classList.toggle("active", next === "timeline");
    tabBtnPresets.classList.toggle("active", next === "presets");
    panelScene.classList.toggle("hidden", next !== "scene");
    panelTimeline.classList.toggle("hidden", next !== "timeline");
    panelPresets.classList.toggle("hidden", next !== "presets");

    if (next === "presets") {
      suspendAudio();
      loadPreset(currentPreset);
    } else {
      destroyPresetIframe();
      if (next === "scene") {
        tlPlaying = false;
        tlPlayBtn.textContent = "Play Timeline";
        loadZoneIntoWasm(activeZoneIdx, audioCtx ? audioCtx.sampleRate : 44100, false);
      } else if (next === "timeline") {
        initTimelineInWasm(audioCtx ? audioCtx.sampleRate : 44100, tlPlayheadMs);
      }
    }
  }

  tabBtnScene.addEventListener("click", () => switchTab("scene"));
  tabBtnTimeline.addEventListener("click", () => switchTab("timeline"));
  tabBtnPresets.addEventListener("click", () => switchTab("presets"));

  // --- Multi-Material glTF Scene ---
  const deskCanvas = document.getElementById("desk-canvas");
  const deskCtx = deskCanvas.getContext("2d");
  const scopeCanvas = document.getElementById("scope-canvas");
  const scopeCtx = scopeCanvas.getContext("2d");
  const sceneSurfaceEl = document.getElementById("scene-surface");
  const sceneSizeEl = document.getElementById("scene-size");
  const sceneB64El = document.getElementById("scene-b64");
  const sceneHexEl = document.getElementById("scene-hex");
  const sceneVelEl = document.getElementById("scene-vel");
  const zoneButtons = document.querySelectorAll(".zone-btn");

  const ZONES = [
    { idx: 0, title: "Oak Wood Desktop", fill: "#5a3b24", stroke: "#9c6b42", poly: [[40, 290], [160, 70], [630, 70], [650, 290]] },
    { idx: 1, title: "Mechanical Switch", fill: "#1f4f88", stroke: "#5ca4ff", poly: [[140, 120], [270, 120], [260, 200], [125, 200]] },
    { idx: 2, title: "Polished Aluminum", fill: "#697789", stroke: "#b8c7da", poly: [[350, 115], [560, 115], [575, 210], [345, 210]] },
    { idx: 3, title: "Soft Rubber Rest", fill: "#20252f", stroke: "#687387", poly: [[110, 222], [580, 222], [590, 272], [95, 272]] }
  ];

  let activeZoneIdx = 0;

  function activeSceneBytes() {
    const mat = DESK_SCENE_GLTF.materials[activeZoneIdx];
    return b64ToBytes(mat.extensions.EXT_opentact_material.data);
  }

  function loadZoneIntoWasm(zoneIdx, sampleRate, triggerImpact) {
    const changed = zoneIdx !== activeZoneIdx;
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

    if (wasmApi && activeTab === "scene") {
      for (let i = 0; i < bytes.length; i++) {
        wasmApi.opentact_wasm_input_write(i, bytes[i]);
      }
      wasmApi.opentact_wasm_init_material(bytes.length, sampleRate || 44100, 0);
      wasmApi.opentact_wasm_set_touch(slideVelocity, 1.4, triggerImpact ? 1 : 0);
    }
    if (changed) {
      blePushMaterial(bytes);
    }
    drawDesk();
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
    slideVelocity = 0.16;
    ensureAudioGraph().then((ctx) => {
      loadZoneIntoWasm(z, ctx ? ctx.sampleRate : 44100, true);
      bleStreamTouch(slideVelocity, 1.4, true, true);
    });
  });

  deskCanvas.addEventListener("pointermove", (ev) => {
    const p = canvasPoint(ev);
    const z = hitTestZone(p.x, p.y);
    const crossed = z !== activeZoneIdx && (pointerDown || audioCtx);
    if (crossed) {
      loadZoneIntoWasm(z, audioCtx ? audioCtx.sampleRate : 44100, true);
    }
    if (lastPos) {
      const dist = Math.hypot(p.x - lastPos.x, p.y - lastPos.y);
      if (pointerDown || dist > 1.5) {
        slideVelocity = Math.min(0.65, dist * 0.018);
        sceneVelEl.textContent = slideVelocity.toFixed(3) + " m/s";
        if (wasmApi && pointerDown && activeTab === "scene") {
          wasmApi.opentact_wasm_set_touch(slideVelocity, 1.4, 0);
        }
        if (pointerDown) {
          bleStreamTouch(slideVelocity, 1.4, true, crossed);
        }
      }
    }
    lastPos = p;
  });

  window.addEventListener("pointerup", () => {
    if (pointerDown) {
      pointerDown = false;
      bleStreamTouch(0.0, 0.0, false, false);
    }
  });

  zoneButtons.forEach((btn) => {
    btn.addEventListener("click", () => {
      const z = Number(btn.getAttribute("data-zone"));
      slideVelocity = 0.20;
      ensureAudioGraph().then((ctx) => {
        loadZoneIntoWasm(z, ctx ? ctx.sampleRate : 44100, true);
        bleStreamTouch(slideVelocity, 1.4, true, true);
      });
    });
  });

  // --- Timeline / Video-Sync Player ---
  const tlPlayBtn = document.getElementById("tl-play-btn");
  const tlResetBtn = document.getElementById("tl-reset-btn");
  const tlScrubEl = document.getElementById("tl-scrub");
  const tlTimeLabel = document.getElementById("tl-time-label");
  const tlEventsBody = document.getElementById("tl-events-body");
  const tlCopyHexBtn = document.getElementById("tl-copy-hex-btn");
  const tlToggleJsonBtn = document.getElementById("tl-toggle-json-btn");
  const tlExportBox = document.getElementById("tl-export-box");

  const timelineBytes = b64ToBytes(TIMELINE_TACT_B64);
  const timelineRows = [];
  let accMs = 0;
  TIMELINE_DECODED.events.forEach((ev, idx) => {
    accMs += ev.delta_ms || 0;
    let detail = "";
    if (ev.type === "touch_start") detail = "material_id=" + ev.material_id + ", force=" + ev.normal_force_n.toFixed(2) + " N";
    else if (ev.type === "slide") detail = "vel=" + ev.velocity_m_s.toFixed(2) + " m/s, force=" + ev.normal_force_n.toFixed(2) + " N";
    else if (ev.type === "impact") detail = "material_id=" + ev.material_id + ", intensity=" + ev.intensity.toFixed(2);
    else detail = "release";
    timelineRows.push({ idx, ts: accMs, delta: ev.delta_ms || 0, type: ev.type.toUpperCase(), detail });
  });
  tlTotalMs = Math.max(100, accMs);
  tlScrubEl.max = String(tlTotalMs);

  tlEventsBody.innerHTML = timelineRows.map((r) =>
    "<tr data-tl-idx='" + r.idx + "'><td>" + r.idx + "</td><td>" + r.ts + "</td><td>+" + r.delta + " ms</td><td><code>" + r.type + "</code></td><td>" + r.detail + "</td></tr>"
  ).join("");

  function updateTimelineUi() {
    const ms = Math.round(tlPlayheadMs);
    tlScrubEl.value = String(ms);
    tlTimeLabel.textContent = ms + " / " + tlTotalMs + " ms";
    let activeIdx = 0;
    for (let i = 0; i < timelineRows.length; i++) {
      if (timelineRows[i].ts <= ms) activeIdx = i;
    }
    const trs = tlEventsBody.querySelectorAll("tr");
    trs.forEach((tr) => tr.classList.toggle("ev-active", Number(tr.getAttribute("data-tl-idx")) === activeIdx));
  }

  function initTimelineInWasm(sampleRate, seekMs) {
    if (!wasmApi) return;
    for (let i = 0; i < timelineBytes.length; i++) {
      wasmApi.opentact_wasm_input_write(i, timelineBytes[i]);
    }
    const sr = sampleRate || 44100;
    wasmApi.opentact_wasm_init_timeline(timelineBytes.length, sr, 0);
    // Cleanly fast-forward WASM timeline cursor on scrub/seek so audio & active VLQ event stay synced.
    let remaining = Math.max(0, Math.round((seekMs * sr) / 1000.0));
    while (remaining > 0) {
      const chunk = Math.min(512, remaining);
      wasmApi.opentact_wasm_render(chunk);
      remaining -= chunk;
    }
    tlPlayheadMs = seekMs;
    updateTimelineUi();
  }

  tlPlayBtn.addEventListener("click", () => {
    ensureAudioGraph().then((ctx) => {
      const sr = ctx ? ctx.sampleRate : 44100;
      if (tlPlayheadMs >= tlTotalMs) tlPlayheadMs = 0;
      if (!tlPlaying) {
        initTimelineInWasm(sr, tlPlayheadMs);
        tlPlaying = true;
        tlPlayBtn.textContent = "Pause Timeline";
      } else {
        tlPlaying = false;
        tlPlayBtn.textContent = "Play Timeline";
      }
    });
  });

  tlResetBtn.addEventListener("click", () => {
    tlPlaying = false;
    tlPlayBtn.textContent = "Play Timeline";
    tlPlayheadMs = 0;
    if (wasmApi) initTimelineInWasm(audioCtx ? audioCtx.sampleRate : 44100, 0);
    updateTimelineUi();
  });

  tlScrubEl.addEventListener("input", () => {
    const targetMs = Number(tlScrubEl.value);
    tlPlayheadMs = targetMs;
    if (wasmApi) {
      initTimelineInWasm(audioCtx ? audioCtx.sampleRate : 44100, targetMs);
    } else {
      updateTimelineUi();
    }
  });

  tlCopyHexBtn.addEventListener("click", () => {
    const hex = bytesToHex(timelineBytes);
    tlExportBox.classList.remove("hidden");
    tlExportBox.textContent = "Hex (" + timelineBytes.length + " B):\n" + hex;
    if (navigator.clipboard && navigator.clipboard.writeText) {
      navigator.clipboard.writeText(hex).catch(() => {});
    }
  });

  tlToggleJsonBtn.addEventListener("click", () => {
    tlExportBox.classList.toggle("hidden");
    tlExportBox.textContent = JSON.stringify(TIMELINE_DECODED, null, 2);
  });

  updateTimelineUi();

  // --- Web Bluetooth (WebBLE) Bridge ---
  const bleConnectBtn = document.getElementById("ble-connect-btn");
  const bleStatusEl = document.getElementById("ble-status");
  const bleCapsEl = document.getElementById("ble-caps");

  let bleMatChar = null;
  let bleTouchChar = null;
  let bleWriteInFlight = false;
  let bleLastSendMs = 0;
  let bleSeq = 0;

  if (!navigator.bluetooth) {
    bleStatusEl.textContent = "Web Bluetooth is unavailable in this browser (use Chrome/Edge desktop or Android over HTTPS/localhost).";
    bleConnectBtn.disabled = true;
  } else {
    bleStatusEl.textContent = "Ready to scan for OpenTact ESP32 BLE peripherals.";
  }

  async function blePushMaterial(bytes) {
    if (!bleMatChar || bleWriteInFlight) return;
    bleWriteInFlight = true;
    try {
      await bleMatChar.writeValueWithoutResponse(bytes);
    } catch (_e) {
      try { await bleMatChar.writeValue(bytes); } catch (_ignored) {}
    } finally {
      bleWriteInFlight = false;
    }
  }

  function bleStreamTouch(velMs, forceN, active, triggerImpact) {
    if (!bleTouchChar || bleWriteInFlight) return;
    const now = performance.now();
    if (!triggerImpact && now - bleLastSendMs < 20) return; // ~50 Hz throttle
    bleLastSendMs = now;
    bleSeq = (bleSeq + 1) & 0xFFFF;

    const velQ = Math.min(255, Math.max(0, Math.round((velMs / 2.0) * 255.0)));
    const forceQ = Math.min(255, Math.max(0, Math.round((forceN / 10.0) * 255.0)));
    const flags = (active ? 0x01 : 0) | (triggerImpact ? 0x02 : 0);
    const pkt = new Uint8Array([
      0,
      velQ,
      forceQ,
      flags,
      (bleSeq >> 8) & 0xFF,
      bleSeq & 0xFF,
      0,
      0,
    ]);

    bleWriteInFlight = true;
    bleTouchChar.writeValueWithoutResponse(pkt).catch(() => {}).finally(() => {
      bleWriteInFlight = false;
    });
  }

  bleConnectBtn.addEventListener("click", async () => {
    if (!navigator.bluetooth) return;
    try {
      bleStatusEl.textContent = "Requesting BLE device...";
      const device = await navigator.bluetooth.requestDevice({
        filters: [{ services: [OPENTACT_BLE_SERVICE_UUID] }],
      });
      const server = await device.gatt.connect();
      const service = await server.getPrimaryService(OPENTACT_BLE_SERVICE_UUID);
      bleMatChar = await service.getCharacteristic(OPENTACT_BLE_CHAR_MATERIAL_LOAD_UUID);
      bleTouchChar = await service.getCharacteristic(OPENTACT_BLE_CHAR_TOUCH_CONTROL_UUID);
      const capsChar = await service.getCharacteristic(OPENTACT_BLE_CHAR_DEVICE_CAPS_UUID);
      const capsView = await capsChar.readValue();
      if (capsView.byteLength >= 8) {
        const sr = capsView.getUint16(2, false);
        const slots = capsView.getUint8(5);
        const fw = capsView.getUint8(6) + "." + capsView.getUint8(7);
        bleCapsEl.textContent = "Caps: " + sr + " Hz, " + slots + " slots, fw v" + fw;
      }
      bleStatusEl.textContent = "Connected: " + (device.name || "OpenTact BLE");
      await blePushMaterial(activeSceneBytes());
    } catch (err) {
      bleStatusEl.textContent = "WebBLE connection cancelled/failed: " + err;
    }
  });

  // --- Gamepad API Dual-Rumble Bridge ---
  const gamepadPillEl = document.getElementById("gamepad-pill");
  const gamepadStatusEl = document.getElementById("gamepad-status");
  let lastGamepadMs = 0;

  function pollGamepadStatus() {
    if (!navigator.getGamepads) return null;
    const pads = navigator.getGamepads();
    for (let i = 0; i < pads.length; i++) {
      if (pads[i] && pads[i].connected) return pads[i];
    }
    return null;
  }

  function refreshGamepadBanner() {
    const gp = pollGamepadStatus();
    if (gp) {
      gamepadPillEl.textContent = "Connected";
      gamepadPillEl.classList.add("ok");
      gamepadStatusEl.textContent = gp.id;
    } else {
      gamepadPillEl.textContent = "No Gamepad";
      gamepadPillEl.classList.remove("ok");
    }
  }

  function maybePulseGamepad(rms, peak) {
    const gp = pollGamepadStatus();
    if (!gp || !gp.vibrationActuator || typeof gp.vibrationActuator.playEffect !== "function") return;
    const now = performance.now();
    if (now - lastGamepadMs < 25) return; // ~40 Hz throttle
    lastGamepadMs = now;
    const weak = Math.min(1.0, rms * 2.2);
    const strong = Math.min(1.0, peak > 0.35 ? peak * 0.9 : rms * 0.8);
    if (weak > 0.02 || strong > 0.02) {
      gp.vibrationActuator.playEffect("dual-rumble", {
        startDelay: 0,
        duration: 35,
        weakMagnitude: weak,
        strongMagnitude: strong,
      }).catch(() => {});
    }
  }

  window.addEventListener("gamepadconnected", refreshGamepadBanner);
  window.addEventListener("gamepaddisconnected", refreshGamepadBanner);
  refreshGamepadBanner();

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
assert "EXT_opentact_material" in gltf_doc.get("extensionsUsed", []), "Missing EXT_opentact_material"
mats = gltf_doc.get("materials", [])
expected_mats = ["oak_wood", "mechanical_switch", "polished_aluminum", "soft_rubber"]
assert [m["name"] for m in mats] == expected_mats, f"Unexpected glTF materials: {mats}"
for m in mats:
    raw = base64.b64decode(m["extensions"]["EXT_opentact_material"]["data"])
    assert raw[:4] == b"TACT" and len(raw) <= 20

tl_path = os.path.join(out_dir, "assets", "desk_interaction.tact")
assert os.path.isfile(tl_path), "Missing assets/desk_interaction.tact"
tl_raw = open(tl_path, "rb").read()
assert tl_raw[:4] == b"TACT" and len(tl_raw) == 114, f"Unexpected desk_interaction.tact len={len(tl_raw)}"

index_html = open(index_path, "r", encoding="utf-8").read()
assert "DESK_SCENE_GLTF" in index_html, "Missing inline DESK_SCENE_GLTF"
m_tl = re.search(r'const TIMELINE_TACT_B64 = "([A-Za-z0-9+/=]+)";', index_html)
assert m_tl and base64.b64decode(m_tl.group(1)) == tl_raw, "TIMELINE_TACT_B64 mismatch"

for uuid in [
    "54414354-0001-4000-8000-4f50454e5441",
    "54414354-0002-4000-8000-4f50454e5441",
    "54414354-0003-4000-8000-4f50454e5441",
    "54414354-0004-4000-8000-4f50454e5441",
]:
    assert uuid in index_html, f"Missing official BLE UUID {uuid}"
assert "bleWriteInFlight" in index_html, "Missing WebBLE Promise lock"
assert "vibrationActuator" in index_html, "Missing Gamepad API bridge"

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
    html = open(html_path, "r", encoding="utf-8").read()
    m = re.search(r'const WASM_B64 = "([A-Za-z0-9+/=]+)";', html)
    assert m, f"WASM_B64 missing in {html_path}"
    raw = base64.b64decode(m.group(1))
    assert raw[:4] == b"\x00asm" and len(raw) == expected_wasm_bytes

print(
    f"Pages validation OK: index.html + desk_scene.gltf + desk_interaction.tact (114 B) + "
    f"4 BLE UUIDs + {len(presets)} WASM previews verified ({expected_wasm_bytes} B WASM, magic=b'\\x00asm')"
)
PY
