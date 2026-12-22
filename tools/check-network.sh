#!/usr/bin/env bash
# Wrap may talk to the network for one thing only: its own signed updates.
# Fails if
#  1. a network crate is pulled in by anything but tauri-plugin-updater;
#  2. shipped code holds a URL other than Wrap's own GitHub releases and
#     Discord invitations;
#  3. the page makes network calls or may use the updater itself.
# Run from the repository root. Used by CI before every build.
set -euo pipefail

TARGET="${1:-x86_64-pc-windows-msvc}"
FORBIDDEN='^(reqwest|hyper|hyper-util|ureq|isahc|curl|curl-sys|attohttpc|surf|h2|h3|quinn|native-tls|rustls|tungstenite|tokio-tungstenite|async-tungstenite|tauri-plugin-http|tauri-plugin-websocket|tauri-plugin-upload|tauri-plugin-shell)$'

fail=0
crates=$(cargo tree -p wrap -e normal --target "$TARGET" --prune tauri-plugin-updater --prefix none --format '{p}' | awk '{print $1}' | sort -u)
bad=$(echo "$crates" | grep -E "$FORBIDDEN" || true)
if [ -n "$bad" ]; then
  echo "Network crates outside the updater:"; echo "$bad"; fail=1
fi

# Allowed: Wrap's releases, its Discord invitations (opened in the browser),
# Tauri's local IPC and asset origins, and the SVG namespace identifier (a
# name, never fetched).
urls=$(grep -rnoE "https?://[^\"' )>;]*" ui src-tauri/src crates/wrap-core/src src-tauri/*.json \
  | grep -vE "https?://(github\.com/dxwyy/wrap/releases/latest(/download/latest\.json)?|discord\.gg/[A-Za-z0-9]+|ipc\.localhost|asset\.localhost|www\.w3\.org/2000/svg|adobe\.com/AS3/2006/builtin)$" || true)
if [ -n "$urls" ]; then
  echo "Unexpected URLs in shipped code:"; echo "$urls"; fail=1
fi

# The only fetch allowed is the browser-only mock loading local items.json.
calls=$(grep -rnE "fetch\(|XMLHttpRequest|WebSocket|EventSource|sendBeacon" ui \
  | grep -v "fetch('../src-tauri/resources/items.json')" || true)
if [ -n "$calls" ]; then
  echo "Network calls found in the UI:"; echo "$calls"; fail=1
fi
if grep -q "updater:" src-tauri/capabilities/*.json; then
  echo "The page must not control the updater."; fail=1
fi

if [ "$fail" -eq 0 ]; then
  echo "OK: the only network access is Wrap's own signed updates."
fi
exit "$fail"
