# Tokai

Local-first desktop utility that shows how much AI coding subscription capacity you have left across Claude Code, Codex, and Cursor.

Linux-first: quick panel, analytics view, live Claude plan limits via Claude Code OAuth, Dracula theme.

## Claude setup

How account shapes (Individual / Team / Enterprise), plan options (Free / Pro / Max / Ultra), Extra Credits, and the Console **API** bar work, plus how to enable real API spend:

→ **[docs/claude-accounts.md](docs/claude-accounts.md)**

Short version:

1. Sign in to Claude Code (`claude /login`) for plan bars (session, weekly, Fable, Extra Credits).
2. The header leads with the account type, then a Claude-colored plan badge (`Individual`, then `Ultra`). API is a separate badge, not glued onto Individual.
3. The bottom **API** row is Console spend. A filled percentage needs a Console Admin key (or `org:admin`). A normal Claude Code login is not enough.

## Requirements (Linux)

- Node.js 20+
- Rust stable (`rustc` / `cargo`)
- System deps for Tauri 2 on Linux (WebKitGTK, etc.): see [Tauri Linux prerequisites](https://v2.tauri.app/start/prerequisites/#linux)

## Develop

```bash
npm install
npm run tauri:dev
```

Use `npm run tauri:dev` (not plain `tauri dev`) on GNOME Wayland. It forces `GDK_BACKEND=x11` so the panel can be placed at the bottom-right and dragged. Pure Wayland compositors ignore app-driven window moves.

The panel should open immediately at the bottom-right of the primary monitor. Drag it from the header. **Open Analytics...** centers the larger window.

### GNOME Wayland (CachyOS default)

GNOME Wayland often blocks tray icons, in-app global hotkeys, and window positioning.

**What works with `npm run tauri:dev`**
- Panel opens bottom-right on the main monitor
- Header drag moves the panel
- Analytics opens centered
- Window appears in the GNOME dash/task switcher
- Close minimizes (reopen from the dash)

**Tray icon**
- Needs an AppIndicator / StatusNotifier host. On GNOME, install and enable an AppIndicator extension, then restart Tokai.

**Toggle hotkey**
- `Ctrl+Shift+U` may not fire under GNOME Wayland
- Bind a custom shortcut in **Settings → Keyboard → Custom Shortcuts**:
  - Name: `Tokai Toggle`
  - Command: `bash -lc 'cd /home/dev/Projects/tokai && npm run toggle'`
  - Shortcut: whatever you want (for example `Ctrl+Shift+U`)

`npm run toggle` talks to the already-running instance and toggles the panel.

## Build

```bash
npm run tauri build
```

## Verified target

- Linux (this milestone), with GNOME Wayland caveats above
- Windows / macOS: structurally possible via Tauri, not verified yet

## Project shape

- `src/` SolidJS quick panel + analytics
- `src-tauri/` window modes, tray, shortcut, single-instance toggle, provider collectors
- `docs/claude-accounts.md` Claude plan and API setup for humans and agents
- Claude live path: `src-tauri/src/providers/claude/` (OAuth preferred, local cache fallback)
- Codex / Cursor adapters: next
