use std::{fs, path::Path, process::Command};

fn cli_bin() -> &'static str {
    env!("CARGO_BIN_EXE_opentact")
}

#[test]
fn c99_embedded_reference_firmware_compiles_and_passes() {
    let ws_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..");
    let work_dir =
        std::env::temp_dir().join(format!("opentact_phase5_c99_{}", std::process::id()));
    let ffi_target_dir = work_dir.join("ffi_target");
    fs::create_dir_all(&ffi_target_dir).unwrap();

    // Build `libopentact_ffi.a` in an isolated target directory to avoid Cargo lock contention.
    let cargo_bin = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let build_res = Command::new(&cargo_bin)
        .current_dir(&ws_root)
        .env("CARGO_TARGET_DIR", &ffi_target_dir)
        .args(["build", "-p", "opentact-ffi"])
        .output()
        .expect("failed to build opentact-ffi staticlib");
    assert!(
        build_res.status.success(),
        "cargo build -p opentact-ffi failed:\n{}",
        String::from_utf8_lossy(&build_res.stderr)
    );

    let archive = ffi_target_dir.join("debug").join("libopentact_ffi.a");
    assert!(
        archive.exists(),
        "expected static library at {}",
        archive.display()
    );

    let bin_out = work_dir.join("opentact_c_embedded");
    let include_dir = ws_root.join("include");
    let example_dir = ws_root.join("examples").join("c_embedded");
    let main_c = example_dir.join("main.c");

    let mut cc_cmd = Command::new("cc");
    cc_cmd.args([
        "-std=c99",
        "-Wall",
        "-Wextra",
        "-pedantic",
        "-Werror",
        "-I",
        include_dir.to_str().unwrap(),
        "-I",
        example_dir.to_str().unwrap(),
        main_c.to_str().unwrap(),
        archive.to_str().unwrap(),
        "-lm",
        "-lpthread",
    ]);
    #[cfg(not(target_os = "macos"))]
    cc_cmd.arg("-ldl");
    cc_cmd.args(["-o", bin_out.to_str().unwrap()]);

    let cc_res = cc_cmd.output().expect("failed to invoke C99 compiler");
    assert!(
        cc_res.status.success(),
        "cc failed:\n{}",
        String::from_utf8_lossy(&cc_res.stderr)
    );

    let run_res = Command::new(&bin_out)
        .output()
        .expect("failed to execute compiled C99 firmware");
    assert!(
        run_res.status.success(),
        "C99 binary failed ({}):\n{}",
        run_res.status,
        String::from_utf8_lossy(&run_res.stderr)
    );

    let stdout = String::from_utf8_lossy(&run_res.stdout);
    assert!(stdout.contains("UART CRC-16 check    : OK"));
    assert!(stdout.contains("Timeline rendered    :"));
    assert!(stdout.contains("Status               : PASS (zero malloc/free)"));

    let _ = fs::remove_dir_all(&work_dir);
}

#[test]
fn c_embedded_header_matches_cli_export_exactly() {
    let ws_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..");
    let work_dir =
        std::env::temp_dir().join(format!("opentact_phase5_cheader_{}", std::process::id()));
    fs::create_dir_all(&work_dir).unwrap();

    let json_src = ws_root
        .join("presets")
        .join("timelines")
        .join("desk_interaction.tact.json");
    let tact_out = work_dir.join("desk_interaction.tact");
    let header_out = work_dir.join("desk_interaction_asset.h");

    let compile = Command::new(cli_bin())
        .args(["compile", json_src.to_str().unwrap(), "-o", tact_out.to_str().unwrap()])
        .output()
        .expect("failed to run opentact compile");
    assert!(
        compile.status.success(),
        "compile failed: {}",
        String::from_utf8_lossy(&compile.stderr)
    );

    let export = Command::new(cli_bin())
        .args([
            "export",
            tact_out.to_str().unwrap(),
            "--target",
            "c-header",
            "-o",
            header_out.to_str().unwrap(),
        ])
        .output()
        .expect("failed to run opentact export --target c-header");
    assert!(
        export.status.success(),
        "export --target c-header failed: {}",
        String::from_utf8_lossy(&export.stderr)
    );

    let generated = fs::read_to_string(&header_out).unwrap();
    let committed = fs::read_to_string(
        ws_root
            .join("examples")
            .join("c_embedded")
            .join("desk_interaction_asset.h"),
    )
    .unwrap();

    assert_eq!(
        generated, committed,
        "examples/c_embedded/desk_interaction_asset.h is out of sync with `opentact export --target c-header`"
    );

    let _ = fs::remove_dir_all(&work_dir);
}

fn extract_markdown_links(content: &str) -> Vec<(usize, String)> {
    let mut links = Vec::new();
    let mut in_fence = false;

    for (line_idx, line) in content.lines().enumerate() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }

        let mut search_from = 0usize;
        while let Some(rel) = line[search_from..].find("](") {
            let start = search_from + rel + 2;
            let rest = &line[start..];
            if let Some(end_paren) = rest.find(')') {
                let raw_target = rest[..end_paren].trim();
                let target = raw_target.split_whitespace().next().unwrap_or("");
                if !target.is_empty() {
                    links.push((line_idx + 1, target.to_string()));
                }
                search_from = start + end_paren + 1;
            } else {
                break;
            }
        }
    }

    links
}

#[test]
fn multilingual_readmes_exist_have_language_bar_and_valid_local_links() {
    let ws_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..");

    let readme_files = [
        "README.md",
        "docs/i18n/README.zh-CN.md",
        "docs/i18n/README.es.md",
        "docs/i18n/README.pt-BR.md",
        "docs/i18n/README.ja.md",
        "docs/i18n/README.de.md",
        "docs/i18n/README.fr.md",
        "docs/i18n/README.ko.md",
        "docs/i18n/README.ru.md",
        "docs/i18n/README.hi.md",
    ];

    let language_labels = [
        "English",
        "简体中文",
        "Español",
        "Português",
        "日本語",
        "Deutsch",
        "Français",
        "한국어",
        "Русский",
        "हिन्दी",
    ];

    for rel_file in readme_files {
        let abs_path = ws_root.join(rel_file);
        assert!(
            abs_path.exists(),
            "missing multilingual documentation file `{rel_file}`"
        );
        let content = fs::read_to_string(&abs_path)
            .unwrap_or_else(|e| panic!("failed to read `{rel_file}`: {e}"));
        assert!(
            !content.trim().is_empty(),
            "`{rel_file}` should not be empty"
        );

        let header_slice: String = content.lines().take(25).collect::<Vec<_>>().join("\n");
        for lang in language_labels {
            assert!(
                header_slice.contains(lang),
                "`{rel_file}` top language bar is missing `{lang}`"
            );
        }

        let parent_dir = abs_path.parent().unwrap();
        let links = extract_markdown_links(&content);
        assert!(
            !links.is_empty(),
            "`{rel_file}` unexpectedly yielded zero Markdown links"
        );

        for (line_no, target) in links {
            if target.starts_with("http://")
                || target.starts_with("https://")
                || target.starts_with("mailto:")
                || target.starts_with('#')
            {
                continue;
            }
            let path_part = target.split('#').next().unwrap_or("");
            if path_part.is_empty() {
                continue;
            }
            let resolved = parent_dir.join(path_part);
            assert!(
                resolved.exists(),
                "broken local Markdown link in `{rel_file}` at line {line_no}: `{target}` (resolved to `{}`)",
                resolved.display()
            );
        }
    }
}

#[test]
fn pages_playground_script_builds_valid_index_and_wasm_previews() {
    let installed_targets = Command::new("rustup")
        .args(["target", "list", "--installed"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
        .unwrap_or_default();
    if !installed_targets
        .lines()
        .any(|line| line.trim() == "wasm32-unknown-unknown")
    {
        eprintln!("skipping playground test: `wasm32-unknown-unknown` target not installed");
        return;
    }

    let ws_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..");
    let work_dir =
        std::env::temp_dir().join(format!("opentact_phase5_pages_{}", std::process::id()));
    let wasm_target_dir = work_dir.join("wasm_target");
    let pages_out = work_dir.join("pages_out");
    fs::create_dir_all(&wasm_target_dir).unwrap();

    let cargo_bin = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let wasm_build = Command::new(&cargo_bin)
        .current_dir(&ws_root)
        .env("CARGO_TARGET_DIR", &wasm_target_dir)
        .args([
            "build",
            "-p",
            "opentact-wasm",
            "--target",
            "wasm32-unknown-unknown",
            "--release",
        ])
        .output()
        .expect("failed to invoke cargo build for opentact-wasm");
    assert!(
        wasm_build.status.success(),
        "opentact-wasm release build failed:\n{}",
        String::from_utf8_lossy(&wasm_build.stderr)
    );

    let wasm_bin = wasm_target_dir
        .join("wasm32-unknown-unknown")
        .join("release")
        .join("opentact_wasm.wasm");
    assert!(wasm_bin.exists(), "missing {}", wasm_bin.display());

    let script = ws_root.join("scripts").join("build_pages.sh");
    let pages_res = Command::new("bash")
        .current_dir(&ws_root)
        .env("OPENTACT_WASM_BIN", &wasm_bin)
        .env("OPENTACT_CLI_BIN", cli_bin())
        .args([script.to_str().unwrap(), pages_out.to_str().unwrap()])
        .output()
        .expect("failed to execute scripts/build_pages.sh");
    assert!(
        pages_res.status.success(),
        "scripts/build_pages.sh failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&pages_res.stdout),
        String::from_utf8_lossy(&pages_res.stderr)
    );

    assert!(pages_out.join(".nojekyll").exists(), "missing .nojekyll");
    let index_html = fs::read_to_string(pages_out.join("index.html")).unwrap();
    assert!(index_html.contains("existing.src = \"about:blank\""));
    assert!(index_html.contains("existing.remove()"));

    let presets = [
        "coarse_sandpaper",
        "polished_aluminum",
        "oak_wood",
        "soft_rubber",
        "mechanical_switch",
        "denim_fabric",
    ];
    for preset in presets {
        let rel = format!("presets/{preset}.html");
        assert!(index_html.contains(&rel), "index.html missing `{rel}`");
        let html = fs::read_to_string(pages_out.join(&rel)).unwrap();
        assert!(
            html.contains("const WASM_B64 = \"AGFzb"),
            "{rel} does not embed Base64-encoded `\\0asm` WASM header"
        );
    }

    let _ = fs::remove_dir_all(&work_dir);
}
