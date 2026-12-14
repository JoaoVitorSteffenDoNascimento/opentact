#!/usr/bin/env python3
"""Batch-capture `.wav` contact recordings into an ML-ready OpenTact CSV/JSON dataset."""

from __future__ import annotations

import argparse
import base64
import csv
import json
from pathlib import Path

import opentact


def main() -> None:
    parser = argparse.ArgumentParser(
        description="Extract physical OpenTact (.tact) features from a folder of .wav recordings."
    )
    parser.add_argument("input_dir", type=Path, help="Directory containing .wav recordings")
    parser.add_argument(
        "-o",
        "--output-prefix",
        type=Path,
        default=Path("opentact_dataset"),
        help="Output prefix for `<prefix>.csv` and `<prefix>.json`",
    )
    parser.add_argument("--velocity", type=float, default=0.15, help="Slide velocity in m/s")
    parser.add_argument("--normal-force", type=float, default=1.2, help="Normal contact force in N")
    args = parser.parse_args()

    wav_files = sorted(args.input_dir.rglob("*.wav"))
    if not wav_files:
        raise SystemExit(f"No .wav files found in {args.input_dir}")

    rows = []
    for wav_path in wav_files:
        report = opentact.capture_wav(
            str(wav_path),
            velocity_m_s=args.velocity,
            normal_force_n=args.normal_force,
        )
        mat = report["material"]
        tact_b64 = base64.b64encode(report["tact_bytes"]).decode("ascii")
        rows.append(
            {
                "file": str(wav_path.relative_to(args.input_dir)),
                "sample_rate_hz": report["sample_rate_hz"],
                "duration_s": round(report["duration_s"], 4),
                "roughness": round(mat["roughness"], 4),
                "grain_density": round(mat["grain_density"], 4),
                "friction": round(mat["friction"], 4),
                "stiffness": round(mat["stiffness"], 4),
                "damping": round(mat["damping"], 4),
                "transient_impact": round(mat["transient_impact"], 4),
                "resonant_freq_hz": round(mat["resonant_freq_hz"], 2),
                "fit_score": round(report["fit_score"], 4),
                "tact_bytes_len": len(report["tact_bytes"]),
                "tact_b64": tact_b64,
            }
        )

    csv_path = args.output_prefix.with_suffix(".csv")
    json_path = args.output_prefix.with_suffix(".json")
    csv_path.parent.mkdir(parents=True, exist_ok=True)

    with csv_path.open("w", newline="", encoding="utf-8") as f:
        writer = csv.DictWriter(f, fieldnames=list(rows[0].keys()))
        writer.writeheader()
        writer.writerows(rows)

    json_path.write_text(json.dumps(rows, indent=2) + "\n", encoding="utf-8")
    print(f"Captured {len(rows)} recordings -> {csv_path} & {json_path}")


if __name__ == "__main__":
    main()
