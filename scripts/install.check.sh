#!/usr/bin/env bash
# Self-check for site/install.sh: when putting the new app in place fails, the
# installed app survives and the disk image is detached. Commands that touch
# the network or the OS (curl, uname, hdiutil) are faked; cp and mv fail once
# when their target matches $TOKAI_FAIL_AT. Run: bash scripts/install.check.sh
set -u
root=$(cd "$(dirname "$0")/.." && pwd)
fail=0

setup() { # <os>
  t=$(mktemp -d)
  mkdir -p "$t/home" "$t/shims" "$t/tmp"
  cat >"$t/shims/curl" <<'SH'
#!/bin/sh
out=""; url=""
while [ $# -gt 0 ]; do case "$1" in -o) out="$2"; shift 2 ;; -*) shift ;; *) url="$1"; shift ;; esac; done
case "$url" in
  *api.github.com*)
    printf '{\n"tag_name": "v9.9.9",\n"browser_download_url": "https://x/Tokai_9.9.9_amd64.AppImage",\n"browser_download_url": "https://x/Tokai_9.9.9_universal.dmg"\n}\n' ;;
  *.AppImage) printf '#!/bin/sh\nmkdir -p squashfs-root && printf "#!/bin/sh\\necho new\\n" > squashfs-root/AppRun && chmod +x squashfs-root/AppRun\n' >"$out" ;;
  *) [ -n "$out" ] && : >"$out" ;;
esac
SH
  printf '#!/bin/sh\n[ "$1" = "-s" ] && echo %s || echo x86_64\n' "$1" >"$t/shims/uname"
  cat >"$t/shims/hdiutil" <<'SH'
#!/bin/sh
echo "$1" >>"$TOKAI_CHECK/hdiutil.log"
if [ "$1" = attach ]; then
  for a; do m="$a"; done   # last arg is the dmg; mountpoint follows -mountpoint
  while [ $# -gt 0 ]; do [ "$1" = -mountpoint ] && m="$2"; shift; done
  mkdir -p "$m/Tokai.app/Contents" && echo new >"$m/Tokai.app/Contents/marker"
  chmod a-w "$m"   # a mounted image is read-only: rm -rf cannot clear it
fi
if [ "$1" = detach ]; then
  for a; do m="$a"; done
  [ -d "$m" ] || { echo "detach of a missing mount" >>"$TOKAI_CHECK/hdiutil.log"; exit 1; }
  chmod u+w "$m"
fi
SH
  # cp and mv fail once when their target matches $TOKAI_FAIL_AT.
  for c in cp mv; do
    cat >"$t/shims/$c" <<SH
#!/bin/sh
for a; do last="\$a"; done
case "\$last" in
  \${TOKAI_KILL_AT:-/nothing}) kill -TERM \$PPID; sleep 1; exit 143 ;;
esac
case "\$last" in
  \$TOKAI_FAIL_AT)
    if [ ! -e "\$TOKAI_CHECK/$c.failed" ]; then : >"\$TOKAI_CHECK/$c.failed"; echo "$c: injected failure" >&2; exit 74; fi ;;
esac
exec /usr/bin/$c "\$@"
SH
  done
  chmod +x "$t/shims/"*
}
# Whether the injected failure happened (a target the installer does not use never fails).
fired() { [ -e "$t/cp.failed" ] || [ -e "$t/mv.failed" ]; }
run_install() { # [glob of the target to fail]
  TOKAI_FAIL_AT="${1:-/nothing}" TOKAI_KILL_AT="${TOKAI_KILL_AT:-/nothing}" TOKAI_CHECK="$t" TMPDIR="$t/tmp" HOME="$t/home" PATH="$t/shims:/usr/bin:/bin" sh "$root/site/install.sh" >"$t/out.log" 2>&1
}

# Linux AppImage: an installed app, then a failed stage or a failed swap.
for at in '*/tokai/app.new' '*/tokai/app'; do
  setup Linux
  app="$t/home/.local/share/tokai/app"
  mkdir -p "$app" && echo old >"$app/AppRun"
  run_install "$at"
  if ! fired; then
    grep -q new "$app/AppRun" || { echo "FAIL linux ($at): no failure and no new app"; fail=1; }
  else
    grep -q old "$app/AppRun" 2>/dev/null || { echo "FAIL linux ($at): the installed app is gone after a failed replace"; fail=1; }
  fi
  rm -rf "$t"
done

# macOS: an installed app, then a failed copy from the disk image or a failed swap.
for at in '*/.Tokai.app.new' '*/Applications/' '*/Applications/Tokai.app'; do
  setup Darwin
  app="$t/home/Applications/Tokai.app"
  mkdir -p "$app/Contents" && echo old >"$app/Contents/marker"
  run_install "$at"
  if ! fired; then
    grep -q new "$app/Contents/marker" || { echo "FAIL macos ($at): no failure and no new app"; fail=1; }
  else
    grep -q old "$app/Contents/marker" 2>/dev/null || { echo "FAIL macos ($at): the installed app is gone after a failed copy"; fail=1; }
  fi
  grep -qx detach "$t/hdiutil.log" 2>/dev/null || { echo "FAIL macos ($at): the disk image stays attached"; fail=1; }
  chmod -R u+w "$t"; rm -rf "$t"
done

# macOS: Ctrl-C (TERM) during the copy from the disk image still detaches it.
setup Darwin
TOKAI_KILL_AT='*/.Tokai.app.new' run_install
grep -qx detach "$t/hdiutil.log" 2>/dev/null || { echo "FAIL macos interrupted copy: the disk image stays attached"; fail=1; }
[ -z "$(ls -A "$t/tmp")" ] || { echo "FAIL macos interrupted copy: temp files left behind"; fail=1; }
[ ! -e "$t/home/Applications/.Tokai.app.new" ] || { echo "FAIL macos interrupted copy: a half copy is left in Applications"; fail=1; }
chmod -R u+w "$t"; rm -rf "$t"

# A clean install still lands (no injected failure).
setup Linux
run_install || { echo "FAIL linux clean install: $(tail -1 "$t/out.log")"; fail=1; }
grep -q new "$t/home/.local/share/tokai/app/AppRun" 2>/dev/null || { echo "FAIL linux clean install: new app missing"; fail=1; }
rm -rf "$t"
setup Darwin
run_install || { echo "FAIL macos clean install: $(tail -1 "$t/out.log")"; fail=1; }
grep -q new "$t/home/Applications/Tokai.app/Contents/marker" 2>/dev/null || { echo "FAIL macos clean install: new app missing"; fail=1; }
chmod -R u+w "$t"; rm -rf "$t"

[ $fail = 0 ] && echo "install checks passed"
exit $fail
