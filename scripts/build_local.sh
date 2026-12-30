#!/usr/bin/env bash
set -euo pipefail

# Build one local Lethe.app (release, ad-hoc signed) and remove every older local bundle, so only the newest
# build is left on disk and there is no doubt which one to open.
# Output: target/release-bundles/lethe-<git sha>-<HHMMSS>/Lethe.app
# Set LETHE_OPEN=1 to open the new app when the build is done.
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

OUT_ROOT="${CARGO_TARGET_DIR:-$ROOT/target}/release-bundles"
NEW="$OUT_ROOT/lethe-$(git rev-parse --short HEAD 2>/dev/null || echo nogit)-$(date +%H%M%S)"
mkdir -p "$NEW"

if ! LETHE_BUNDLE_DIR="$NEW" scripts/package_release.sh; then
  echo "Build failed; older bundles are kept." >&2
  rmdir "$NEW" 2>/dev/null || true
  exit 1
fi

# Only after a successful build: delete older bundles (release-bundles, plus the debug ones earlier scripts left).
removed=0
for old in "$OUT_ROOT"/*/ "$ROOT"/target/debug/bundle/ "$ROOT"/target/debug/bundle-*/; do
  old="${old%/}"
  [[ -d "$old" && "$old" != "$NEW" && -e "$old/Lethe.app" ]] || continue
  rm -rf "$old"
  removed=$((removed + 1))
done
echo "Removed $removed older bundle(s)."
echo "BUNDLE=$NEW/Lethe.app"

if [[ "${LETHE_OPEN:-0}" == "1" ]]; then
  open "$NEW/Lethe.app"
fi
