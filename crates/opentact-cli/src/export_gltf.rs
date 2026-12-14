//! glTF 2.0 `EXT_opentact_material` extension exporter with pure-Rust RFC 4648 Base64 encoding.

use std::{fs, path::Path};

use serde::Serialize;

const B64_TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Encodes `bytes` into standard RFC 4648 Base64 ASCII with `=` padding.
pub fn encode_base64(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let triple = (b0 << 16) | (b1 << 8) | b2;

        out.push(B64_TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(B64_TABLE[((triple >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(B64_TABLE[((triple >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(B64_TABLE[(triple & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

#[derive(Serialize)]
struct GltfRoot {
    #[serde(rename = "extensionsUsed")]
    extensions_used: Vec<&'static str>,
    materials: Vec<GltfMaterial>,
}

#[derive(Serialize)]
struct GltfMaterial {
    name: String,
    extensions: GltfMaterialExtensions,
}

#[derive(Serialize)]
struct GltfMaterialExtensions {
    #[serde(rename = "EXT_opentact_material")]
    opentact: ExtOpenTactMaterial,
}

#[derive(Serialize)]
struct ExtOpenTactMaterial {
    version: &'static str,
    #[serde(rename = "mimeType")]
    mime_type: &'static str,
    #[serde(rename = "byteLength")]
    byte_length: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    data: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    uri: Option<String>,
}

/// Builds a glTF 2.0 material extension JSON fragment (`EXT_opentact_material`).
pub fn build_gltf_json(
    raw_bytes: &[u8],
    material_name: &str,
    uri: Option<&str>,
) -> Result<String, String> {
    let (data, ext_uri) = match uri {
        Some(u) => (None, Some(u.to_string())),
        None => (Some(encode_base64(raw_bytes)), None),
    };

    let root = GltfRoot {
        extensions_used: vec!["EXT_opentact_material"],
        materials: vec![GltfMaterial {
            name: material_name.to_string(),
            extensions: GltfMaterialExtensions {
                opentact: ExtOpenTactMaterial {
                    version: "0.3",
                    mime_type: "application/vnd.opentact",
                    byte_length: raw_bytes.len(),
                    data,
                    uri: ext_uri,
                },
            },
        }],
    };

    serde_json::to_string_pretty(&root).map_err(|e| format!("failed to serialize glTF JSON: {e}"))
}

/// Writes a glTF 2.0 `EXT_opentact_material` JSON fragment to `output_path`.
pub fn export_gltf(
    raw_bytes: &[u8],
    material_name: &str,
    output_path: &Path,
    uri: Option<&str>,
) -> Result<usize, String> {
    let json = build_gltf_json(raw_bytes, material_name, uri)?;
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
