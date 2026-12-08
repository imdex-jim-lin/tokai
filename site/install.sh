#!/bin/sh
# Install Tokai on macOS or Linux:
#
#   curl -fsSL https://rsaz.github.io/tokai/install.sh | sh
#
# macOS: copies Tokai.app into /Applications (or ~/Applications).
# Linux: the .deb through apt, the .rpm through dnf or zypper, otherwise the
# AppImage into ~/.local/bin with a menu entry.
#
# Options (environment variables):
#   TOKAI_VERSION=v1.2.3   install that release instead of the latest
#   TOKAI_DRY_RUN=1        print what would happen, change nothing
#   TOKAI_REPO=owner/name  install from a fork
#
# Source: https://github.com/rsaz/tokai/blob/main/site/install.sh

set -eu

REPO="${TOKAI_REPO:-rsaz/tokai}"
VERSION="${TOKAI_VERSION:-latest}"
# Only an explicit yes turns it on: TOKAI_DRY_RUN=0 or false installs.
case "${TOKAI_DRY_RUN:-}" in
  1 | true | yes) DRY_RUN=1 ;;
  *) DRY_RUN="" ;;
esac

say() { printf '%s\n' "$*"; }
fail() { printf 'tokai: %s\n' "$*" >&2; exit 1; }
run() {
  if [ -n "$DRY_RUN" ]; then say "would run: $*"; else "$@"; fi
}

command -v curl >/dev/null 2>&1 || fail "curl is required."

if [ "$VERSION" = "latest" ]; then
  api="https://api.github.com/repos/$REPO/releases/latest"
else
  api="https://api.github.com/repos/$REPO/releases/tags/$VERSION"
fi

release="$(curl -fsSL -H 'Accept: application/vnd.github+json' "$api" 2>/dev/null)" || release=""
# No stable release yet: GitHub's "latest" skips pre-releases, so take the
# newest release of any kind (one, so only its assets are read).
if [ -z "$release" ] && [ "$VERSION" = "latest" ]; then
  api="https://api.github.com/repos/$REPO/releases?per_page=1"
  release="$(curl -fsSL -H 'Accept: application/vnd.github+json' "$api" 2>/dev/null)" || release=""
  printf '%s' "$release" | grep -q '"tag_name"' || release=""
  [ -n "$release" ] && say "No stable release yet; installing the newest pre-release."
fi
[ -n "$release" ] || fail "no release found at $api. See https://github.com/$REPO/releases"

tag="$(printf '%s' "$release" | grep -m1 '"tag_name"' | sed 's/.*"tag_name": *"\([^"]*\)".*/\1/')"
assets="$(printf '%s' "$release" | grep '"browser_download_url"' | sed 's/.*"\(https[^"]*\)".*/\1/')"

# The first asset URL ending in $1.
pick() { printf '%s\n' "$assets" | grep -m1 -- "$1\$" || true; }

need_sudo() {
  if [ "$(id -u)" -eq 0 ]; then
    SUDO=""
  elif command -v sudo >/dev/null 2>&1; then
    SUDO="sudo"
  else
    fail "this step needs root and sudo is not available."
  fi
}

tmp="$(mktemp -d)"
mounted=""
staged=""
# Detach first: a mounted disk image inside $tmp cannot be removed. Ctrl-C
# exits here too, rather than going on with the next step.
cleanup() {
  if [ -n "$mounted" ]; then hdiutil detach -quiet "$mounted" 2>/dev/null || true; fi
  if [ -n "$staged" ]; then rm -rf "$staged" 2>/dev/null || true; fi
  rm -rf "$tmp" 2>/dev/null || true
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

# Put the staged app $1 in place of $2. The old one is kept aside until the new
# one is in, and comes back if the move fails, so a failed install never
# leaves the user without an app.
replace() {
  if [ -n "$DRY_RUN" ]; then say "would replace $2 with $1"; return; fi
  rm -rf "$2.old"
  if [ -e "$2" ]; then mv "$2" "$2.old"; fi
  if mv "$1" "$2"; then
    rm -rf "$2.old"
  else
    rm -rf "$1"
    if [ -e "$2.old" ]; then mv "$2.old" "$2"; fi
    fail "could not put the new version in place; the installed one is unchanged."
  fi
}

download() {
  say "Downloading $(basename "$1")"
  run curl -fL --progress-bar -o "$2" "$1"
}

install_macos() {
  url="$(pick '_universal.dmg')"
  [ -n "$url" ] || url="$(pick '.dmg')"
  [ -n "$url" ] || fail "release $tag has no macOS build."
  dmg="$tmp/tokai.dmg"
  download "$url" "$dmg"

  dest="/Applications"
  [ -w "$dest" ] || dest="$HOME/Applications"
  run mkdir -p "$dest"

  mount="$tmp/mount"
  run mkdir -p "$mount"
  run hdiutil attach -nobrowse -quiet -mountpoint "$mount" "$dmg"
  if [ -z "$DRY_RUN" ]; then mounted="$mount"; fi
  # Copy beside the installed app (same disk), then swap it in.
  new="$dest/.Tokai.app.new"
  run rm -rf "$new"
  if [ -z "$DRY_RUN" ]; then staged="$new"; fi
  if ! run cp -R "$mount/Tokai.app" "$new" || { [ -z "$DRY_RUN" ] && [ ! -d "$new/Contents" ]; }; then
    fail "could not copy Tokai.app into $dest; the installed one is unchanged."
  fi
  run hdiutil detach -quiet "$mount"
  mounted=""
  staged=""
  replace "$new" "$dest/Tokai.app"
  # The build is not notarised yet. Files fetched with curl carry no quarantine
  # flag, but clear it in case the copy picked one up.
  run xattr -dr com.apple.quarantine "$dest/Tokai.app" 2>/dev/null || true
  say "Tokai $tag is in $dest. Open it from Launchpad or Spotlight."
}

install_linux() {
  case "$(uname -m)" in
    x86_64 | amd64) ;;
    *) fail "Linux builds are x86_64 only for now (this machine is $(uname -m))." ;;
  esac

  if command -v apt-get >/dev/null 2>&1 && [ -n "$(pick '_amd64.deb')" ]; then
    need_sudo
    file="$tmp/tokai.deb"
    download "$(pick '_amd64.deb')" "$file"
    run $SUDO apt-get install -y "$file"
    say "Tokai $tag installed. Find it in your applications menu."
    return
  fi

  if { command -v dnf >/dev/null 2>&1 || command -v zypper >/dev/null 2>&1; } && [ -n "$(pick '.x86_64.rpm')" ]; then
    need_sudo
    file="$tmp/tokai.rpm"
    download "$(pick '.x86_64.rpm')" "$file"
    if command -v dnf >/dev/null 2>&1; then
      run $SUDO dnf install -y "$file"
    else
      run $SUDO zypper --non-interactive install --allow-unsigned-rpm "$file"
    fi
    say "Tokai $tag installed. Find it in your applications menu."
    return
  fi

  # Everything else (Arch, NixOS, Void, ...): the AppImage, per user, no root.
  # It is unpacked rather than mounted, so it needs no FUSE.
  url="$(pick '_amd64.AppImage')"
  [ -n "$url" ] || fail "release $tag has no Linux build."
  bin="$HOME/.local/bin"
  home="$HOME/.local/share/tokai"
  apps="$HOME/.local/share/applications"
  icons="$HOME/.local/share/icons/hicolor/256x256/apps"
  run mkdir -p "$bin" "$home" "$apps" "$icons"
  download "$url" "$tmp/tokai.AppImage"
  run chmod +x "$tmp/tokai.AppImage"
  say "Unpacking"
  if [ -z "$DRY_RUN" ]; then
    # Quiet: AppImageLauncher, when installed, wraps the run and prints Qt noise.
    (cd "$tmp" && ./tokai.AppImage --appimage-extract >/dev/null 2>&1) ||
      fail "could not unpack the AppImage."
  fi
  # Stage beside the installed app (same disk), check it, then swap it in.
  run rm -rf "$home/app.new"
  if ! run mv "$tmp/squashfs-root" "$home/app.new" || { [ -z "$DRY_RUN" ] && [ ! -x "$home/app.new/AppRun" ]; }; then
    rm -rf "$home/app.new"
    fail "could not stage the new version in $home; the installed one is unchanged."
  fi
  replace "$home/app.new" "$home/app"
  if [ -n "$DRY_RUN" ]; then
    say "would write: $bin/tokai (starts $home/app/AppRun)"
  else
    rm -f "$bin/tokai"
    printf '#!/bin/sh\nexec "%s/app/AppRun" "$@"\n' "$home" >"$bin/tokai"
    chmod +x "$bin/tokai"
  fi
  run curl -fsSL -o "$icons/tokai.png" "https://rsaz.github.io/tokai/icon.png" || true
  # A stale icon index hides a new icon: refresh one if it is there.
  if [ -z "$DRY_RUN" ] && [ -f "$HOME/.local/share/icons/hicolor/icon-theme.cache" ]; then
    gtk-update-icon-cache -f -t -q "$HOME/.local/share/icons/hicolor" 2>/dev/null || true
  fi
  if [ -n "$DRY_RUN" ]; then
    say "would write: $apps/tokai.desktop"
  else
    cat >"$apps/tokai.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Tokai
Comment=Claude Code, Codex and Cursor usage limits
Exec=$bin/tokai
Icon=$icons/tokai.png
# GNOME finds a window's icon through this launcher, by window class.
StartupWMClass=tokai
Categories=Development;Utility;
Terminal=false
DESKTOP
  fi
  say "Tokai $tag installed to $home and added to your applications menu."
  case ":$PATH:" in
    *":$bin:"*) ;;
    *) say "Add $bin to your PATH to start it as 'tokai' from a terminal." ;;
  esac
  say "To remove it: rm -rf $home $bin/tokai $apps/tokai.desktop $icons/tokai.png"
}

case "$(uname -s)" in
  Darwin) install_macos ;;
  Linux) install_linux ;;
  *) fail "unsupported system $(uname -s). On Windows use: irm https://rsaz.github.io/tokai/install.ps1 | iex" ;;
esac
