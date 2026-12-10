#!/bin/sh
# Same gates as CI (docs/03 7.3).
set -eu
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
python3 scripts/third_party_licenses.py --check
