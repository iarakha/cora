#!/usr/bin/env bash
set -euo pipefail

# Build release binary and assemble Cora.app bundle (+ optional signing/notarization).
# Set CORA_SIGN_IDENTITY="Developer ID Application: ..." and CORA_NOTARY_PROFILE="..." for release distribution.
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

echo "Building release binary (cora-app)..."
cargo build --release -p cora-app

OUT_DIR="$ROOT/target/release/bundle"
APP_DIR="$OUT_DIR/Cora.app"
rm -rf "$APP_DIR"
mkdir -p "$APP_DIR/Contents/MacOS" "$APP_DIR/Contents/Resources"

cp "$ROOT/target/release/cora-app" "$APP_DIR/Contents/MacOS/cora-app"

cat > "$APP_DIR/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Cora</string>
  <key>CFBundleDisplayName</key><string>Cora</string>
  <key>CFBundleIdentifier</key><string>app.corabrowser.Cora</string>
  <key>CFBundleVersion</key><string>0.0.1</string>
  <key>CFBundleShortVersionString</key><string>0.0.1</string>
  <key>CFBundleExecutable</key><string>cora-app</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>LSMinimumSystemVersion</key><string>14.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST

if [[ -n "${CORA_SIGN_IDENTITY:-}" ]]; then
  echo "Codesigning with hardened runtime..."
  codesign --force --deep --options runtime --sign "$CORA_SIGN_IDENTITY" "$APP_DIR"
  codesign --verify --deep --strict "$APP_DIR"
  DMG_PATH="$OUT_DIR/Cora-0.0.1.dmg"
  rm -f "$DMG_PATH"
  hdiutil create -volname "Cora" -srcfolder "$APP_DIR" -ov -format UDZO "$DMG_PATH"
  codesign --force --sign "$CORA_SIGN_IDENTITY" "$DMG_PATH"
  if [[ -n "${CORA_NOTARY_PROFILE:-}" ]]; then
    xcrun notarytool submit "$DMG_PATH" --keychain-profile "$CORA_NOTARY_PROFILE" --wait
    xcrun stapler staple "$DMG_PATH"
  fi
  echo "Signed release artifact ready: $DMG_PATH"
else
  echo "Unsigned dry-run bundle assembled: $APP_DIR (set CORA_SIGN_IDENTITY to sign/notarize)"
fi
