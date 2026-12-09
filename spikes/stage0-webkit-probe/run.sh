#!/bin/sh
# Stage 0 spikes T-006, T-007, T-008 (docs/03 §9.2). Runs a WKWebView probe against local fixtures.
# Writes nothing to the Keychain. Usage: spikes/stage0-webkit-probe/run.sh
set -eu
HERE="$(cd "$(dirname "$0")" && pwd)"
TMP="$(mktemp -d)"; trap 'kill $H $T 2>/dev/null || true; rm -rf "$TMP"' EXIT
cp "$HERE/page.html" "$TMP/"
openssl req -x509 -newkey rsa:2048 -nodes -keyout "$TMP/key.pem" -out "$TMP/cert.pem" -days 1 -subj "/CN=127.0.0.1" 2>/dev/null
(cd "$TMP" && exec python3 -I -m http.server 18731 --bind 127.0.0.1 >/dev/null 2>&1) & H=$!
python3 -I "$HERE/tls_serve.py" 18732 "$TMP/cert.pem" "$TMP/key.pem" >/dev/null 2>&1 & T=$!
xcrun swiftc -O -o "$TMP/probe" "$HERE/probe.swift" 2>/dev/null
sleep 1
"$TMP/probe" 18731 18732 | grep PROBE
