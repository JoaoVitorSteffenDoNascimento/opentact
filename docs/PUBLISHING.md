# Publishing OpenTact (crates.io & PyPI)

This checklist documents manual publication steps once repository API tokens are configured.

## 1. Publishing Rust Crates to `crates.io`

Internal workspace crates must be published in strict topological dependency order (wait ~30 seconds between steps so the crates.io index updates):

1. Verify clean packaging locally:
   ```bash
   cargo test --workspace
   cargo clippy --workspace --all-targets -- -D warnings
   cargo package --list -p opentact-core
   cargo package --list -p opentact-synth
   cargo package --list -p opentact-capture
   cargo package --list -p opentact-cli
   ```
2. Authenticate once with `cargo login <CRATES_IO_TOKEN>`.
3. Dry-run and publish in dependency order:
   ```bash
   cargo publish -p opentact-core --dry-run
   cargo publish -p opentact-core

   cargo publish -p opentact-synth
   cargo publish -p opentact-capture
   cargo publish -p opentact-cli
   ```

## 2. Publishing Python Package (`opentact`) to `PyPI`

Native `abi3-py39` wheels and source distributions are built automatically on `v*` tags by `.github/workflows/release.yml` (`build-python-wheels`).

To publish manually from a local environment or downloaded release wheels:

```bash
pip install maturin twine
maturin build --manifest-path bindings/python/Cargo.toml --release --out dist/pypi
maturin sdist --manifest-path bindings/python/Cargo.toml --out dist/pypi
twine upload dist/pypi/*
```
