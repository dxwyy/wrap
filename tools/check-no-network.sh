#!/usr/bin/env bash
# Fails if Wrap gains a way to talk to the network:
#  1. an HTTP/TLS/WebSocket client crate in the app's dependency tree;
#  2. a URL, fetch() or XMLHttpRequest in the code that ships (ui/, src/).
# Run from the repository root. Used by CI before every build.
set -euo pipefail

TARGET="${1:-x86_64-pc-windows-msvc}"
FORBIDDEN='^(reqwest|hyper|hyper-util|ureq|isahc|curl|curl-sys|attohttpc|surf|h2|h3|quinn|native-tls|rustls|tungstenite|tokio-tungstenite|async-tungstenite|tauri-plugin-http|tauri-plugin-updater|tauri-plugin-websocket|tauri-plugin-upload|tauri-plugin-shell)$'

fail=0
crates=$(cargo tree -p wrap -e normal --target "$TARGET" --prefix none --format '{p}' | awk '{print $1}' | sort -u)
bad=$(echo "$crates" | grep -E "$FORBIDDEN" || true)
if [ -n "$bad" ]; then
  echo "Network crates found in the dependency tree:"; echo "$bad"; fail=1
fi

# URLs in shipped code. Allowed: Tauri's own IPC and local-asset origins in
# the CSP, and the
# SVG namespace identifier (a name, never fetched).
urls=$(grep -rnoE "https?://[^\"' )>;]*" ui src-tauri/src crates/wrap-core/src src-tauri/tauri.conf.json \
  | grep -vE "https?://(ipc\.localhost|asset\.localhost|www\.w3\.org/2000/svg)$" || true)
if [ -n "$urls" ]; then
  echo "URLs found in shipped code:"; echo "$urls"; fail=1
fi

# fetch()/XHR/WebSocket in the UI. The only fetch allowed is the browser-only
# mock loading the local items.json (never used inside the app).
calls=$(grep -rnE "fetch\(|XMLHttpRequest|WebSocket|EventSource|sendBeacon" ui \
  | grep -v "fetch('../src-tauri/resources/items.json')" || true)
if [ -n "$calls" ]; then
  echo "Network calls found in the UI:"; echo "$calls"; fail=1
fi

if [ "$fail" -eq 0 ]; then
  echo "OK: no network client, no URL, no network call."
fi
exit "$fail"
