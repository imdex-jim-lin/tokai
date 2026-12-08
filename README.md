# Tokai

A desktop monitor for your **Claude Code**, **Codex**, **Cursor**, **OpenCode** and **Antigravity** token usage: tokens by model and tool, and how much of each plan is left before it resets. A small panel shows it live, and an Analytics window shows your usage over time. Local-first, read-only, nothing to configure.

<p>
  <img src="docs/screenshots/panel.png" alt="Tokai quick panel: how much of each Claude, Codex and Cursor plan is used, and when it resets" width="300">
  &nbsp;
  <img src="docs/screenshots/analytics.png" alt="Tokai Analytics: tokens by day, share by tool, top models, live limits" width="520">
</p>

<sub>Screenshots use sample data.</sub>

## Install

**macOS and Linux**

```bash
curl -fsSL https://rsaz.github.io/tokai/install.sh | sh
```

**Windows** (PowerShell)

```powershell
irm https://rsaz.github.io/tokai/install.ps1 | iex
```

Or download an installer from the [latest release](https://github.com/rsaz/tokai/releases/latest): `.dmg` (macOS, Apple Silicon and Intel), `-setup.exe` or `.msi` (Windows), `.deb`, `.rpm` or `.AppImage` (Linux, x64). The install script unpacks the AppImage, so it does not need FUSE. The download page is at **[rsaz.github.io/tokai](https://rsaz.github.io/tokai/)**.

The install scripts are in [`site/`](site/); read them before you pipe them to a shell. `TOKAI_DRY_RUN=1` prints what they would do.

**Not code-signed yet.** macOS may say the app is from an unidentified developer and Windows may show a SmartScreen notice on first launch. The install scripts avoid the macOS prompt; with a downloaded `.dmg`, right-click Tokai and choose Open the first time.

## What it shows

- **Every limit, per tool:** Claude's session, weekly and per-model caps, Extra Credits; Codex's 5-hour and weekly windows; Cursor's included pools, on-demand spend and Grok Bot; OpenCode Go's 5-hour, weekly and monthly meters; Antigravity's weekly Google AI limits. Each with its reset time.
- **Pace:** how much of a window has passed against how much you have used, with a warning when you are burning faster than an even pace.
- **Limit resets** you can spend, and when they expire.
- **Notifications** (off until you turn them on in Settings): your desktop's own notification when a limit passes a level you pick (80% by default) or reaches 100%, when a window resets, and when a limit reset appears or is about to expire. They are checked on every refresh, also while Tokai sits in the tray, and nothing leaves your computer.
- **Analytics:** tokens by day or hour, share by tool, every model's input, output and cache usage, and when you work, for today, 7 or 30 days.
- **Plans** for each account type: Claude Free, Pro, Max, Ultra, Team, Enterprise and API; Codex Free through Pro, Business and Enterprise; Cursor Free through Ultra, Teams and Enterprise; OpenCode Go; Antigravity on a Google AI plan.

## How it connects

There is nothing to set up. Tokai reads the sign-in each tool already saved on your computer and asks that tool's own usage service for the same numbers the tool shows you (Claude Code's `/usage`, Codex's `/status`, Cursor's dashboard, OpenCode Go's usage service, Antigravity's `/usage`). Sign in to a tool and it appears on the next refresh.

- **Read-only.** Tokai never refreshes, rewrites or deletes another tool's sign-in, so it can never sign that tool out.
- **Local.** Token history comes from the tools' own records: Claude Code transcripts, Codex session logs, OpenCode's `opencode.db` and Antigravity's conversation files are read in place on your computer; Cursor's usage events come from your Cursor account. Nothing is uploaded anywhere.
- **OpenCode and Antigravity.** OpenCode Go's meters use the `opencode-go` key OpenCode already saved (or `OPENCODE_API_KEY`). Antigravity's meters come from running `agy -p /usage` (no model call), at most every 5 minutes, with agy's own sign-in: no Antigravity token ever reaches Tokai. Both history databases are opened read-only.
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

On Linux, Tokai runs through XWayland by default (`GDK_BACKEND=x11,wayland`, set at startup unless you set it yourself): Wayland compositors such as GNOME do not let an app place its own window or keep it on top, so the panel could not sit at the bottom-right or stay pinned. Under X11 the window is also shaped to the panel's rounded corners.

### Toggle shortcut

`Ctrl+Shift+U` toggles the panel. Where a desktop blocks app hotkeys (GNOME Wayland), bind a custom shortcut to:

```bash
bash -lc 'cd /path/to/tokai && npm run toggle'
```

### Tray

Where there is a tray (Windows, the macOS menu bar, KDE, XFCE, Cinnamon, Ubuntu, or GNOME with the AppIndicator extension), Tokai lives there: clicking away or the panel's X hides it to the tray, and the tray menu has Show Tokai, Refresh now, Open Analytics, Start at login and Quit. The icon's tooltip shows each tool's highest use, and a dot appears when a limit passes 80%. On macOS there is no Dock icon.

Without a tray (plain GNOME), clicking away minimizes the panel to the dock and the X quits, since a hidden app would have no way back. Tokai checks for a tray each time, so turning the AppIndicator extension on or off takes effect without a restart.

### Tests

```bash
cd src-tauri
cargo test                          # offline: never touches your accounts
TOKAI_LIVE_TESTS=1 cargo test       # also reads this machine's sign-ins and calls the providers
```

The browser preview (`npm run dev`, then open `http://localhost:5199`) renders the UI with sample data. Add `?view=analytics`, `&tab=sources|settings`, `&section=models|limits`, or `?mock=none|codex|error` for other states.

## Releasing

The version comes from the tag. To publish 1.2.3:

```bash
git tag v1.2.3
git push origin v1.2.3
```

The [Release workflow](.github/workflows/release.yml) writes `1.2.3` into `package.json`, `Cargo.toml` and `tauri.conf.json`, builds macOS (universal), Linux and Windows, attaches the installers to a draft release and publishes it once every platform succeeded. A tag with a hyphen (`v1.3.0-rc.1`) becomes a pre-release. `npm run version:set 1.2.3` writes the same version locally; run it on `main` after a release so the repository matches.

Run the workflow by hand (Actions, Release, Run workflow) to build every platform without publishing.

## Docs

- [docs/claude-accounts.md](docs/claude-accounts.md): Claude account types, plans, Extra Credits, API
- [docs/codex-accounts.md](docs/codex-accounts.md): Codex plans, windows, credits, limit resets
- [docs/platforms.md](docs/platforms.md): where every sign-in and log is read, per OS
- [DESIGN.md](DESIGN.md): surfaces, layout and chart rules
- [AGENTS.md](AGENTS.md): architecture and rules for contributors (and coding agents)

## Contributing

Issues and pull requests are welcome, especially real plans that look wrong and reports from macOS and Windows. See [CONTRIBUTING.md](CONTRIBUTING.md).

If Tokai is useful to you, you can [sponsor it on GitHub](https://github.com/sponsors/rsaz) ♥

## Disclaimer

Tokai is an independent project. It is not affiliated with, endorsed by, or sponsored by Anthropic, OpenAI, Anysphere (Cursor), Anomaly (OpenCode) or Google. Claude, Codex, ChatGPT, Cursor, OpenCode, Antigravity and Google are trademarks of their owners; their names and marks appear only to identify the tools Tokai reads.

Tokai uses the same usage endpoints the official tools use. They are not public APIs and can change without notice, so a provider may stop showing until Tokai is updated.

## License

[MIT](LICENSE)
