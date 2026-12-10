# Contributing to Lethe

Thank you for helping. Lethe is a macOS browser written in Rust, using Wry and WKWebView.

## Before you start
- You need an Apple Silicon Mac with macOS 14 or later, and the toolchain named in `rust-toolchain.toml` (rustup installs it for you).
- For anything larger than a small fix, open an issue first so the approach can be agreed.
- Requirements are in [docs/02-PRD.md](docs/02-PRD.md); the design of the code is in [docs/03-TECH-ARCHITECTURE.md](docs/03-TECH-ARCHITECTURE.md).

## Build and check
```bash
cargo run -p lethe-app
```
```bash
sh scripts/check.sh
```
`check.sh` runs formatting, Clippy with warnings as errors, the tests, and checks that `THIRD_PARTY_LICENSES.txt` is current; a change must pass it. After adding or updating a dependency, run `python3 scripts/third_party_licenses.py`.

Behaviour that needs a real web view has live checks that open a window for a few seconds:

```bash
cargo run -p lethe-platform-macos --example m3_m4_verify
```
The others are `m1_verify`, `m1_ui_verify`, `m2_verify` and `password_verify`.

## Code
- Rules that do not need macOS go in `lethe-core`, with unit tests. It forbids `unsafe`.
- Platform code goes in `lethe-platform-macos`. Every `unsafe` block needs a `// SAFETY:` comment.
- Keep one self-contained change per commit.

## Security and privacy
- Lethe has no telemetry. A new network request that the user did not ask for must be opt-in and listed in [PRIVACY.md](PRIVACY.md).
- Never log page content, form data or passwords.
- Do not commit keys, tokens, real accounts or personal data. Test values must be obviously fake.
- Do not post the details of a security problem in a public issue. Open an issue that only asks for a private contact.

## License
By contributing you agree that your work is released under the [Mozilla Public License 2.0](LICENSE).
