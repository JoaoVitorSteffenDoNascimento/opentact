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

rm -rf "$OUT_DIR"
mkdir -p "$OUT_DIR/presets"
touch "$OUT_DIR/.nojekyll"

WASM_BIN="${OPENTACT_WASM_BIN:-$TARGET_DIR/wasm32-unknown-unknown/release/opentact_wasm.wasm}"
if [[ -z "${OPENTACT_WASM_BIN:-}" || ! -f "$WASM_BIN" ]]; then
  echo "[1/4] Building opentact-wasm (wasm32-unknown-unknown --release)..."
  cargo build --manifest-path "$ROOT_DIR/Cargo.toml" -p opentact-wasm --target wasm32-unknown-unknown --release
else
  echo "[1/4] Using provided WASM binary: $WASM_BIN"
fi

CLI_BIN="${OPENTACT_CLI_BIN:-$TARGET_DIR/release/opentact}"
if [[ -z "${OPENTACT_CLI_BIN:-}" || ! -x "$CLI_BIN" ]]; then
  echo "[2/4] Building opentact-cli (--release)..."
  cargo build --manifest-path "$ROOT_DIR/Cargo.toml" -p opentact-cli --release
else
  echo "[2/4] Using provided CLI binary: $CLI_BIN"
fi

WASM_BYTES="$(wc -c < "$WASM_BIN" | tr -d '[:space:]')"
WASM_KB="$(( (WASM_BYTES + 512) / 1024 ))"

echo "[3/4] Exporting 6 calibrated presets with embedded WASM (${WASM_BYTES} bytes)..."
for preset in "${PRESETS[@]}"; do
  "$CLI_BIN" export "$ROOT_DIR/presets/${preset}.tact.json" \
    --target preview \
    --wasm "$WASM_BIN" \
    -o "$OUT_DIR/presets/${preset}.html" >/dev/null
done

echo "[4/4] Generating index.html and validating playground artifacts..."
cat > "$OUT_DIR/index.html" <<EOF
<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1.0">
<title>OpenTact v0.6.0 — Interactive WASM Tactile Playground</title>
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
  .wrap { max-width: 1120px; margin: 0 auto; display: grid; gap: 16px; }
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
    transition: border-color 0.15s ease, background 0.15s ease;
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
  .stage-host iframe {
    width: 100%;
    height: 100%;
    border: 0;
    display: block;
  }
  .two-col {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(300px, 1fr));
    gap: 16px;
  }
  ul { margin: 8px 0 0 18px; padding: 0; color: var(--muted); font-size: 0.9rem; }
  li + li { margin-top: 6px; }
  table { width: 100%; border-collapse: collapse; font-size: 0.85rem; }
  th, td {
    text-align: left;
    padding: 7px 8px;
    border-bottom: 1px solid var(--border);
  }
  th { color: var(--muted); font-weight: 600; }
  code { font-family: ui-monospace, SFMono-Regular, Menlo, monospace; font-size: 0.84em; }
</style>
</head>
<body>
<div class="wrap">
  <section class="card">
    <header>
      <div>
        <h1>OpenTact v0.6.0 — Interactive WASM Tactile Playground</h1>
        <p class="sub">
          Zero-dependency <code>#![no_std]</code> physical tactile synthesizer compiled to WebAssembly
          (<a href="https://github.com/JoaoVitorSteffenDoNascimento/opentact" target="_blank" rel="noopener">GitHub</a> &middot;
          <a href="https://github.com/JoaoVitorSteffenDoNascimento/opentact/blob/main/docs/SPEC.md" target="_blank" rel="noopener">Protocol RFC v0.6</a>)
        </p>
      </div>
      <div class="pills">
        <span class="pill ok">WASM Runtime: ${WASM_BYTES} B (~${WASM_KB} KB)</span>
        <span class="pill">Material Packet: 16-20 B</span>
        <span class="pill">Timeline Scene: 114 B</span>
      </div>
    </header>
  </section>

  <section class="card">
    <h2>1. Select a Calibrated Tactile Material</h2>
    <div class="selector-grid" id="selector-grid">
      <div class="preset-card active" data-preset="coarse_sandpaper">
        <button type="button" class="preset-btn" data-select="coarse_sandpaper">
          <strong>Coarse Sandpaper</strong>
          <span class="preset-meta">20 B binary &middot; 135 Hz &middot; High grain</span>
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
          <span class="preset-meta">16 B binary &middot; 260 Hz &middot; Sharp snap</span>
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
    <div class="stage-host" id="stage-host">
      <iframe id="preview-frame" title="OpenTact Material Preview" src="presets/coarse_sandpaper.html"></iframe>
    </div>
  </section>

  <section class="two-col">
    <div class="card">
      <h2>2. How to Test Physically</h2>
      <ul>
        <li><strong>Mouse / Touch Surface:</strong> Click and drag across the canvas inside the preview to vary sliding speed (<code>m/s</code>) and trigger sharp transient taps. Audio unlocks on your first pointer gesture.</li>
        <li><strong>Desktop Speaker / Over-Ear Headphones:</strong> Start at 30-40% volume and lightly rest a fingertip against a speaker dust cap or headphone cup to feel the <code>10-400 Hz</code> tactile signal directly.</li>
        <li><strong>Mobile / DualSense:</strong> On Android browsers, dragging triggers <code>navigator.vibrate</code> fallback; over USB-C, routing browser audio to a PlayStation DualSense speaker drives its internal VCM actuators.</li>
      </ul>
    </div>

    <div class="card">
      <h2>3. Measured Payload Size Comparison</h2>
      <table>
        <thead>
          <tr><th>Asset / Format</th><th>Size</th><th>vs <code>.tact</code></th></tr>
        </thead>
        <tbody>
          <tr><td><code>coarse_sandpaper.tact</code> (single BLE packet)</td><td><strong>20 B</strong></td><td><strong>1.0x</strong></td></tr>
          <tr><td><code>mechanical_switch.tact</code> (no thermal)</td><td><strong>16 B</strong></td><td><strong>0.8x</strong></td></tr>
          <tr><td><code>coarse_sandpaper.tact.json</code></td><td>417 B</td><td>20.9x</td></tr>
          <tr><td><code>coarse_sandpaper.ahap</code> (Apple Core Haptics)</td><td>2,195 B</td><td>109.8x</td></tr>
          <tr><td><code>coarse_sandpaper.wav</code> (2.0 s @ 44.1 kHz)</td><td>176,444 B</td><td><strong>8,822x</strong></td></tr>
          <tr><td><code>desk_interaction.tact</code> (4 mats, 4.0 s Timeline)</td><td><strong>114 B</strong></td><td><strong>1.0x</strong></td></tr>
          <tr><td><code>desk_interaction.wav</code> (4.3 s @ 44.1 kHz)</td><td>379,304 B</td><td><strong>3,327x</strong></td></tr>
          <tr><td><code>opentact_wasm.wasm</code> (<code>--release</code> engine)</td><td><strong>${WASM_BYTES} B</strong></td><td>~${WASM_KB} KB</td></tr>
        </tbody>
      </table>
    </div>
  </section>
</div>

<script>
(function () {
  const LABELS = {
    coarse_sandpaper: "Coarse Sandpaper",
    polished_aluminum: "Polished Aluminum",
    oak_wood: "Oak Wood",
    soft_rubber: "Soft Rubber",
    mechanical_switch: "Mechanical Switch",
    denim_fabric: "Denim Fabric"
  };

  const stageHost = document.getElementById("stage-host");
  const activeLabel = document.getElementById("active-label");
  const standaloneLink = document.getElementById("standalone-link");
  const cards = document.querySelectorAll(".preset-card");
  const buttons = document.querySelectorAll("[data-select]");

  function loadPreset(preset) {
    const url = "presets/" + preset + ".html";
    // Tear down any existing iframe document (and its AudioContext) before mounting the next one.
    const existing = stageHost.querySelector("iframe");
    if (existing) {
      existing.src = "about:blank";
      existing.remove();
    }
    const nextFrame = document.createElement("iframe");
    nextFrame.id = "preview-frame";
    nextFrame.title = "OpenTact Material Preview - " + (LABELS[preset] || preset);
    nextFrame.src = url;
    stageHost.appendChild(nextFrame);

    cards.forEach((card) => {
      card.classList.toggle("active", card.getAttribute("data-preset") === preset);
    });
    activeLabel.textContent = "Active Material: " + (LABELS[preset] || preset) + " (" + url + ")";
    standaloneLink.href = url;
  }

  buttons.forEach((btn) => {
    btn.addEventListener("click", () => {
      const preset = btn.getAttribute("data-select");
      if (preset) {
        loadPreset(preset);
      }
    });
  });
})();
</script>
</body>
</html>
EOF

python3 - "$OUT_DIR" "$WASM_BYTES" "${PRESETS[@]}" <<'PY'
import base64
import os
import re
import sys

out_dir = sys.argv[1]
expected_wasm_bytes = int(sys.argv[2])
presets = sys.argv[3:]

assert os.path.isfile(os.path.join(out_dir, ".nojekyll")), "Missing .nojekyll"
index_path = os.path.join(out_dir, "index.html")
assert os.path.isfile(index_path), "Missing index.html"

index_html = open(index_path, "r", encoding="utf-8").read()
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
    assert len(raw) == expected_wasm_bytes, (
        f"Embedded WASM size mismatch in {html_path}: {len(raw)} != {expected_wasm_bytes}"
    )

print(
    f"Pages validation OK: index.html + {len(presets)} WASM previews verified "
    f"({expected_wasm_bytes} B WASM, magic=b'\\x00asm')"
)
PY
