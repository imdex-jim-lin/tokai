#!/usr/bin/env bash
# Self-check: a rejected version leaves every file untouched.
# Run: bash scripts/set-version.check.sh
set -u
root=$(cd "$(dirname "$0")/.." && pwd)
fail=0
check() { # <version> <what> [cargo-content]
  tmp=$(mktemp -d)
  mkdir -p "$tmp/src-tauri"
  cp "$root/package.json" "$root/package-lock.json" "$tmp/"
  cp "$root/src-tauri/tauri.conf.json" "$tmp/src-tauri/"
  if [ -n "${3:-}" ]; then printf '%s\n' "$3" > "$tmp/src-tauri/Cargo.toml"; else cp "$root/src-tauri/Cargo.toml" "$tmp/src-tauri/"; fi
  (cd "$tmp" && git init -q && git add -A && git -c user.name=c -c user.email=c@c commit -qm base)
  (cd "$tmp" && node "$root/scripts/set-version.mjs" "$1" >/dev/null 2>&1) && { echo "FAIL $2: accepted"; fail=1; }
  changed=$(cd "$tmp" && git status --porcelain)
  [ -n "$changed" ] && { echo "FAIL $2: files changed: $(echo $changed | tr '\n' ' ')"; fail=1; }
  rm -rf "$tmp"
}
check 1.2.3-rc.65536 "MSI pre-release number over 65535"
check 1.2.3 "Cargo.toml with no [package] version" '[workspace]'
[ $fail = 0 ] && echo "set-version checks passed"
exit $fail
