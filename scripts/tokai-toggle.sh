#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
export GDK_BACKEND=x11
export WEBKIT_DISABLE_DMABUF_RENDERER=1
export WEBKIT_DISABLE_COMPOSITING_MODE=1
BIN="$ROOT/src-tauri/target/debug/tokai"
if [[ ! -x "$BIN" ]]; then
  BIN="$ROOT/src-tauri/target/release/tokai"
fi
exec "$BIN" --toggle
