//! Bare-metal C99 header exporter (`--target c-header`) for firmware without filesystems.

use std::{fmt::Write as _, fs, path::Path};

use opentact_core::{decode_header, validate_timeline, PaletteIter, CAP_TIMELINE};

fn sanitize_c_symbol(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_uppercase());
        } else if !out.ends_with('_') {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches('_');
    let mut final_sym = if trimmed.is_empty() {
        "ASSET".to_string()
    } else {
        trimmed.to_string()
    };
    if final_sym.as_bytes()[0].is_ascii_digit() {
        final_sym.insert_str(0, "TACT_");
    }
    final_sym
}

/// Generates a self-contained C99 header embedding `raw_bytes` and asset metadata.
pub fn build_c_header(raw_bytes: &[u8], symbol_seed: &str) -> Result<String, String> {
    if raw_bytes.is_empty() {
        return Err("cannot export empty `.tact` payload to C header".to_string());
    }

    let header = decode_header(raw_bytes)
        .map_err(|e| format!("invalid `.tact` header for C-header export: {e}"))?;
    let is_timeline = (header.capabilities & CAP_TIMELINE) != 0;

    let (material_count, duration_ms) = if is_timeline {
        let dur = validate_timeline(raw_bytes)
            .map_err(|e| format!("invalid timeline for C-header export: {e}"))?;
        let count = PaletteIter::from_payload(raw_bytes)
            .map_err(|e| format!("invalid palette: {e}"))?
            .count();
        (count, dur)
    } else {
        (1usize, 0u64)
    };

    let sym = sanitize_c_symbol(symbol_seed);
    let guard = format!("OPENTACT_ASSET_{sym}_H");

    let mut out = String::new();
    let _ = writeln!(out, "/**");
    let _ = writeln!(out, " * @file {symbol_seed}.h");
    let _ = writeln!(
        out,
        " * @brief Generated bare-metal OpenTact (.tact) asset header for embedded firmware."
    );
    let _ = writeln!(out, " */");
    let _ = writeln!(out);
    let _ = writeln!(out, "#ifndef {guard}");
    let _ = writeln!(out, "#define {guard}");
    let _ = writeln!(out);
    let _ = writeln!(out, "#include <stddef.h>");
    let _ = writeln!(out, "#include <stdint.h>");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "#define OPENTACT_{sym}_SIZE {}u",
        raw_bytes.len()
    );
    let _ = writeln!(
        out,
        "#define OPENTACT_{sym}_IS_TIMELINE {}u",
        u8::from(is_timeline)
    );
    let _ = writeln!(
        out,
        "#define OPENTACT_{sym}_MATERIAL_COUNT {material_count}u"
    );
    let _ = writeln!(
        out,
        "#define OPENTACT_{sym}_DURATION_MS {duration_ms}UL"
    );
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "static const uint8_t OPENTACT_{sym}_DATA[OPENTACT_{sym}_SIZE] = {{"
    );

    for (chunk_idx, chunk) in raw_bytes.chunks(12).enumerate() {
        let _ = write!(out, "    ");
        for (i, b) in chunk.iter().enumerate() {
            let global_idx = chunk_idx * 12 + i;
            let _ = write!(out, "0x{b:02X}");
            if global_idx + 1 < raw_bytes.len() {
                out.push_str(", ");
            }
        }
        out.push('\n');
    }

    let _ = writeln!(out, "}};");
    let _ = writeln!(out);
    let _ = writeln!(out, "#endif /* {guard} */");

    Ok(out)
}

/// Writes a self-contained C99 header file embedding `raw_bytes` to `output_path`.
pub fn export_cheader(
    raw_bytes: &[u8],
    symbol_seed: &str,
    output_path: &Path,
) -> Result<usize, String> {
    let header_src = build_c_header(raw_bytes, symbol_seed)?;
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
    fs::write(output_path, header_src.as_bytes())
        .map_err(|e| format!("failed to write `{}`: {e}", output_path.display()))?;
    Ok(header_src.len())
}
