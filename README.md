# Tokai

A small desktop panel that shows how much of your **Claude Code**, **Codex** and **Cursor** limits you have left, and an Analytics window with your token usage over time. Local-first, read-only, nothing to configure.

<p>
  <img src="docs/screenshots/panel.png" alt="Tokai quick panel: Claude, Codex and Cursor limits" width="300">
  &nbsp;
  <img src="docs/screenshots/analytics.png" alt="Tokai Analytics: tokens by day, share by tool, top models, live limits" width="520">
</p>

<sub>Screenshots use sample data.</sub>

## What it shows

- **Every limit, per tool:** Claude's session, weekly and per-model caps, Extra Credits; Codex's 5-hour and weekly windows; Cursor's included pools, on-demand spend and Grok Bot. Each with its reset time.
- **Pace:** how much of a window has passed against how much you have used, with a warning when you are burning faster than an even pace.
- **Limit resets** you can spend, and when they expire.
- **Analytics:** tokens by day or hour, share by tool, every model's input, output and cache usage, and when you work, for today, 7 or 30 days.
- **Plans** for each account type: Claude Free, Pro, Max, Ultra, Team, Enterprise and API; Codex Free through Pro, Business and Enterprise; Cursor Free through Ultra, Teams and Enterprise.

## How it connects

There is nothing to set up. Tokai reads the sign-in each tool already saved on your computer and asks that tool's own usage service for the same numbers the tool shows you (Claude Code's `/usage`, Codex's `/status`, Cursor's dashboard). Sign in to a tool and it appears on the next refresh.

- **Read-only.** Tokai never refreshes, rewrites or deletes another tool's sign-in, so it can never sign that tool out.
- **Local.** Token history comes from the tools' own records: Claude Code transcripts and Codex session logs are read in place on your computer; Cursor's usage events come from your Cursor account. Nothing is uploaded anywhere.
- **macOS:** the first read of Claude Code's sign-in asks to use its Keychain item. Choose **Always Allow**.

Where each sign-in is read on Linux, macOS and Windows: [docs/platforms.md](docs/platforms.md).

<p>
  <img src="docs/screenshots/limits.png" alt="Limits view with even-pace ticks and limit resets" width="420">
  &nbsp;
  <img src="docs/screenshots/sources.png" alt="Sources: what Tokai reads for each tool" width="420">
</p>

## Platform status

| Platform | Status |
| --- | --- |
| Linux | Verified on GNOME (Wayland session, running through XWayland). Other desktops should work but are untested |
| macOS | Builds in CI; not yet tried on real hardware |
| Windows | Builds in CI; not yet tried on real hardware |

Reports from macOS and Windows users are very welcome.

## Build from source

Requirements:

- Node.js 20+
- Rust (stable)
- Tauri 2 system libraries: see [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/). On Linux also `libdbus-1-dev` (for the system keyring).

```bash
npm install
npm run tauri:dev      # develop
npm run tauri build    # release build
```

On Linux, `npm run tauri:dev` sets `GDK_BACKEND=x11` so the panel can sit at the bottom-right and be dragged; pure Wayland compositors ignore app-driven window moves.

### Toggle shortcut

`Ctrl+Shift+U` toggles the panel. Where a desktop blocks app hotkeys (GNOME Wayland), bind a custom shortcut to:

```bash
bash -lc 'cd /path/to/tokai && npm run toggle'
```

A tray icon needs an AppIndicator / StatusNotifier host (on GNOME, the AppIndicator extension).

### Tests

```bash
cd src-tauri
cargo test                          # offline: never touches your accounts
TOKAI_LIVE_TESTS=1 cargo test       # also reads this machine's sign-ins and calls the providers
```

The browser preview (`npm run dev`, then open `http://localhost:5199`) renders the UI with sample data. Add `?view=analytics`, `&tab=sources|settings`, `&section=models|limits`, or `?mock=none|codex|error` for other states.

## Docs

- [docs/claude-accounts.md](docs/claude-accounts.md): Claude account types, plans, Extra Credits, API
- [docs/codex-accounts.md](docs/codex-accounts.md): Codex plans, windows, credits, limit resets
- [docs/platforms.md](docs/platforms.md): where every sign-in and log is read, per OS
- [DESIGN.md](DESIGN.md): surfaces, layout and chart rules
- [AGENTS.md](AGENTS.md): architecture and rules for contributors (and coding agents)

## Disclaimer

Tokai is an independent project. It is not affiliated with, endorsed by, or sponsored by Anthropic, OpenAI or Anysphere (Cursor). Claude, Codex, ChatGPT and Cursor are trademarks of their owners; their names and marks appear only to identify the tools Tokai reads.

Tokai uses the same usage endpoints the official tools use. They are not public APIs and can change without notice, so a provider may stop showing until Tokai is updated.

## License

[MIT](LICENSE)
