<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/brand/lethe-horizontal-dark.svg">
  <img src="assets/brand/lethe-horizontal-light.svg" alt="Lethe" width="320">
</picture>

A dark-only macOS browser built with Rust, Wry and WKWebView.

Requires Apple Silicon, macOS 14 or later, and the Rust toolchain specified in `rust-toolchain.toml`.

- Run locally: `cargo run -p lethe-app`
- Check formatting, Clippy and tests: `sh scripts/check.sh`
- Build a local ad-hoc signed bundle: `LETHE_DEBUG_BUILD=1 bash scripts/package_release.sh`

See the [documentation index](docs/README.md).
