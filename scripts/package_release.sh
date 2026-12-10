#!/usr/bin/env bash
set -euo pipefail

# Assemble Lethe.app (ad-hoc local sign or Developer ID signing/notarization).
# Set LETHE_DEBUG_BUILD=1 for a local debug bundle and LETHE_BUNDLE_DIR for separate output.
# Set LETHE_SIGN_IDENTITY="Developer ID Application: ..." and LETHE_NOTARY_PROFILE="..." for notarized release distribution.
# Set LETHE_BUILD_DMG=1 to assemble a DMG even without LETHE_SIGN_IDENTITY.
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

# One version for the crates and the bundle: the workspace version in Cargo.toml.
VERSION="$(sed -n '/^\[workspace\.package\]/,/^\[workspace\.dependencies\]/s/^version = "\(.*\)"$/\1/p' Cargo.toml)"
[[ -n "$VERSION" ]] || { echo "No workspace version in Cargo.toml" >&2; exit 1; }

BUILD_PROFILE=release
BIN_PROFILE=release
if [[ "${LETHE_DEBUG_BUILD:-0}" == "1" ]]; then
  if [[ -n "${LETHE_SIGN_IDENTITY:-}${LETHE_NOTARY_PROFILE:-}" || "${LETHE_BUILD_DMG:-0}" == "1" ]]; then
    echo "Debug bundles do not support release signing, notarization, or DMG output." >&2
    exit 1
  fi
  BUILD_PROFILE=dev
  BIN_PROFILE=debug
fi
BIN_DIR="${CARGO_TARGET_DIR:-$ROOT/target}/$BIN_PROFILE"
echo "Building $BUILD_PROFILE binary (lethe-app)..."
cargo build --locked --profile "$BUILD_PROFILE" -p lethe-app

OUT_DIR="${LETHE_BUNDLE_DIR:-$BIN_DIR/bundle}"
APP_DIR="$OUT_DIR/Lethe.app"
if [[ -e "$APP_DIR" || -L "$APP_DIR" ]]; then
  echo "Bundle already exists: $APP_DIR (choose a fresh LETHE_BUNDLE_DIR)" >&2
  exit 1
fi
mkdir -p "$APP_DIR/Contents/MacOS" "$APP_DIR/Contents/Resources"

cp "$BIN_DIR/lethe-app" "$APP_DIR/Contents/MacOS/lethe-app"
cp "$ROOT/LICENSE" "$ROOT/THIRD_PARTY_LICENSES.txt" "$APP_DIR/Contents/Resources/"

# Rasterize original SVG; center its ~824 px icon body on macOS 1024 px grid.
ICON_TMP="$(mktemp -d "$OUT_DIR/.icon.XXXXXX")"
ICONSET="$ICON_TMP/Lethe.iconset"
mkdir "$ICONSET"
trap 'rm -f "$ICONSET"/*.png "$ICON_TMP/body.png" "$ICON_TMP/app.png"; rmdir "$ICONSET" "$ICON_TMP"' EXIT
sips -s format png -z 837 837 "$ROOT/assets/brand/lethe-app-icon.svg" --out "$ICON_TMP/body.png" >/dev/null
sips -p 1024 1024 "$ICON_TMP/body.png" --out "$ICON_TMP/app.png" >/dev/null
for size in 16 32 128 256 512; do
  sips -z "$size" "$size" "$ICON_TMP/app.png" --out "$ICONSET/icon_${size}x${size}.png" >/dev/null
  sips -z "$((size * 2))" "$((size * 2))" "$ICON_TMP/app.png" --out "$ICONSET/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$APP_DIR/Contents/Resources/Lethe.icns"

# Preserve existing Launch Services and WebKit profile identity.
cat > "$APP_DIR/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Lethe</string>
  <key>CFBundleDisplayName</key><string>Lethe</string>
  <key>CFBundleIdentifier</key><string>app.lethebrowser.Lethe</string>
  <key>CFBundleVersion</key><string>__VERSION__</string>
  <key>CFBundleShortVersionString</key><string>__VERSION__</string>
  <key>CFBundleExecutable</key><string>lethe-app</string>
  <key>CFBundleIconFile</key><string>Lethe</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>LSMinimumSystemVersion</key><string>14.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSCameraUsageDescription</key><string>Lethe allows websites you authorize to access your camera.</string>
  <key>NSMicrophoneUsageDescription</key><string>Lethe allows websites you authorize to access your microphone.</string>
  <key>NSLocationWhenInUseUsageDescription</key><string>Lethe allows websites you authorize to access your location.</string>
  <key>CFBundleDocumentTypes</key>
  <array>
    <dict>
      <key>CFBundleTypeName</key><string>HTML document</string>
      <key>CFBundleTypeRole</key><string>Viewer</string>
      <key>LSItemContentTypes</key>
      <array>
        <string>public.html</string>
        <string>public.xhtml</string>
      </array>
    </dict>
  </array>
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
sed -i '' "s/__VERSION__/$VERSION/g" "$APP_DIR/Contents/Info.plist"

if [[ -n "${LETHE_SIGN_IDENTITY:-}" ]]; then
  echo "Codesigning with hardened runtime..."
  # Hardened runtime blocks the camera, microphone and location unless the app asks for them.
  ENTITLEMENTS="$(mktemp -d)/lethe.entitlements"
  cat > "$ENTITLEMENTS" <<'ENT'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>com.apple.security.device.camera</key><true/>
  <key>com.apple.security.device.audio-input</key><true/>
  <key>com.apple.security.personal-information.location</key><true/>
</dict>
</plist>
ENT
  codesign --force --deep --options runtime --entitlements "$ENTITLEMENTS" --sign "$LETHE_SIGN_IDENTITY" "$APP_DIR"
  codesign --verify --deep --strict "$APP_DIR"
  DMG_PATH="$OUT_DIR/Lethe-$VERSION.dmg"
  rm -f "$DMG_PATH"
  hdiutil create -volname "Lethe" -srcfolder "$APP_DIR" -ov -format UDZO "$DMG_PATH"
  codesign --force --sign "$LETHE_SIGN_IDENTITY" "$DMG_PATH"
  if [[ -n "${LETHE_NOTARY_PROFILE:-}" ]]; then
    xcrun notarytool submit "$DMG_PATH" --keychain-profile "$LETHE_NOTARY_PROFILE" --wait
    xcrun stapler staple "$DMG_PATH"
  fi
  echo "Signed release artifact ready: $DMG_PATH"
else
  echo "Ad-hoc codesigning local bundle (no LETHE_SIGN_IDENTITY)..."
  codesign --force --deep --sign - "$APP_DIR"
  codesign --verify --deep --strict "$APP_DIR"
  if [[ "${LETHE_BUILD_DMG:-0}" == "1" ]]; then
    DMG_PATH="$OUT_DIR/Lethe-$VERSION-adhoc.dmg"
    rm -f "$DMG_PATH"
    hdiutil create -volname "Lethe" -srcfolder "$APP_DIR" -ov -format UDZO "$DMG_PATH"
    echo "Ad-hoc DMG assembled: $DMG_PATH"
  fi
  echo "Ad-hoc signed bundle ready: $APP_DIR"
fi
