<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/brand/lethe-horizontal-dark.svg">
  <img src="assets/brand/lethe-horizontal-light.svg" alt="Lethe" width="320">
</picture>

A dark-only macOS browser built with Rust, Wry and WKWebView.

Requires Apple Silicon, macOS 14 or later, and the Rust toolchain specified in `rust-toolchain.toml`.

- Run locally: `cargo run -p lethe-app`
- Check formatting, Clippy and tests: `sh scripts/check.sh`
- Build a local ad-hoc signed bundle: `LETHE_DEBUG_BUILD=1 bash scripts/package_release.sh`
- Build one local release app and delete every older local bundle (so only the newest `Lethe.app` stays): `LETHE_OPEN=1 bash scripts/build_local.sh` (output in `target/release-bundles/`)

See the [documentation index](docs/README.md), [how to contribute](CONTRIBUTING.md) and the [privacy policy](PRIVACY.md).

## License
Lethe is released under the [Mozilla Public License 2.0](LICENSE).
