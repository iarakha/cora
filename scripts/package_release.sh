#!/usr/bin/env bash
set -euo pipefail

# Build release binary and assemble Cora.app bundle (+ ad-hoc local sign or Developer ID signing/notarization).
# Set CORA_SIGN_IDENTITY="Developer ID Application: ..." and CORA_NOTARY_PROFILE="..." for notarized release distribution.
# Set CORA_BUILD_DMG=1 to assemble a DMG even without CORA_SIGN_IDENTITY.
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

echo "Building release binary (cora-app)..."
cargo build --release -p cora-app

OUT_DIR="$ROOT/target/release/bundle"
APP_DIR="$OUT_DIR/Cora.app"
rm -rf "$APP_DIR"
mkdir -p "$APP_DIR/Contents/MacOS" "$APP_DIR/Contents/Resources"

cp "$ROOT/target/release/cora-app" "$APP_DIR/Contents/MacOS/cora-app"

# Generate Cora.icns from cora-crescent-preview.png using built-in macOS sips + iconutil.
PREVIEW_PNG="$ROOT/cora-crescent/cora-crescent-preview.png"
if [[ -f "$PREVIEW_PNG" ]] && command -v sips >/dev/null && command -v iconutil >/dev/null; then
  ICONSET="$OUT_DIR/Cora.iconset"
  rm -rf "$ICONSET"
  mkdir -p "$ICONSET"
  sips -z 16 16     "$PREVIEW_PNG" --out "$ICONSET/icon_16x16.png"      >/dev/null
  sips -z 32 32     "$PREVIEW_PNG" --out "$ICONSET/icon_16x16@2x.png"   >/dev/null
  sips -z 32 32     "$PREVIEW_PNG" --out "$ICONSET/icon_32x32.png"      >/dev/null
  sips -z 64 64     "$PREVIEW_PNG" --out "$ICONSET/icon_32x32@2x.png"   >/dev/null
  sips -z 128 128   "$PREVIEW_PNG" --out "$ICONSET/icon_128x128.png"    >/dev/null
  sips -z 256 256   "$PREVIEW_PNG" --out "$ICONSET/icon_128x128@2x.png" >/dev/null
  sips -z 256 256   "$PREVIEW_PNG" --out "$ICONSET/icon_256x256.png"    >/dev/null
  sips -z 512 512   "$PREVIEW_PNG" --out "$ICONSET/icon_256x256@2x.png" >/dev/null
  sips -z 512 512   "$PREVIEW_PNG" --out "$ICONSET/icon_512x512.png"    >/dev/null
  iconutil -c icns "$ICONSET" -o "$APP_DIR/Contents/Resources/Cora.icns"
  rm -rf "$ICONSET"
fi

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
  <key>CFBundleIconFile</key><string>Cora</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>LSMinimumSystemVersion</key><string>14.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSCameraUsageDescription</key><string>Cora allows websites you authorize to access your camera.</string>
  <key>NSMicrophoneUsageDescription</key><string>Cora allows websites you authorize to access your microphone.</string>
  <key>NSLocationWhenInUseUsageDescription</key><string>Cora allows websites you authorize to access your location.</string>
  <key>CFBundleURLTypes</key>
  <array>
    <dict>
      <key>CFBundleURLName</key><string>Web site URL</string>
      <key>CFBundleURLSchemes</key>
      <array>
        <string>http</string>
        <string>https</string>
      </array>
    </dict>
  </array>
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
  echo "Ad-hoc codesigning local bundle (no CORA_SIGN_IDENTITY)..."
  codesign --force --deep --sign - "$APP_DIR"
  codesign --verify --deep --strict "$APP_DIR"
  if [[ "${CORA_BUILD_DMG:-0}" == "1" ]]; then
    DMG_PATH="$OUT_DIR/Cora-0.0.1-adhoc.dmg"
    rm -f "$DMG_PATH"
    hdiutil create -volname "Cora" -srcfolder "$APP_DIR" -ov -format UDZO "$DMG_PATH"
    echo "Ad-hoc DMG assembled: $DMG_PATH"
  fi
  echo "Ad-hoc signed bundle ready: $APP_DIR"
fi
