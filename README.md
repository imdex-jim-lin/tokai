<p align="center">
  <img src="src-tauri/icons/128x128@2x.png" alt="" width="88">
</p>

<h1 align="center">Tokai</h1>

<p align="center">
  <strong>Your AI coding token usage, live.</strong><br>
  Tokens by model and tool, and how much of each plan is left, for Claude Code, Codex, Cursor, OpenCode and Antigravity.
</p>

<p align="center">
  <a href="https://github.com/rsaz/tokai/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/rsaz/tokai?label=release&color=f08a5d"></a>
  <img alt="Linux, macOS and Windows" src="https://img.shields.io/badge/platforms-Linux%20%7C%20macOS%20%7C%20Windows-7aa2f7">
  <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/badge/license-MIT-9ece6a"></a>
</p>

<p align="center">
  <a href="https://rsaz.github.io/tokai/"><strong>Download</strong></a> ·
  <a href="#install">Install from a terminal</a> ·
  <a href="https://rsaz.github.io/tokai/docs/">Guide</a> ·
  <a href="#for-contributors">Contribute</a> ·
  <a href="https://github.com/sponsors/rsaz">Sponsor ♥</a>
</p>

<p align="center">
  <img src="docs/screenshots/panel.png" alt="The Tokai panel: Claude, Codex and Cursor limits, how much of each is used and when each resets" width="290">
  &nbsp;
  <img src="docs/screenshots/live.png" alt="Analytics, Live view: burn-rate gauge, weekly quota chart and active agents" width="520">
</p>

<p align="center"><sub>All screenshots use sample data.</sub></p>

---

# For users

## What Tokai does

Coding tools sell you a plan with limits: a 5-hour session, a weekly cap, per-model pools, credits. Tokai keeps all of them in one small panel, so you can use what you pay for without hitting a wall mid-task.

- **See every limit at a glance:** how much is used, when it resets, and whether you are ahead of an even pace.
- **Know where your tokens go:** tokens by day, model and tool, read from each tool's own records.
- **Watch the burn live:** your rate against the sustainable pace, a projection of when you run out, and which sessions and subagents are using it.
- **Find what wastes tokens:** Checkup compares your Claude Code and Codex settings with sensible targets, ranks the habits that cost the most over 30 days, and can fix the settings for you, after a backup.
- **Nothing to set up:** Tokai finds the tools you have signed in and shows only those.
- **Private by design:** read-only, local, nothing uploaded. See [Privacy](#privacy).

## Install

**macOS and Linux**

```bash
curl -fsSL https://rsaz.github.io/tokai/install.sh | sh
```

**Windows** (PowerShell)

```powershell
irm https://rsaz.github.io/tokai/install.ps1 | iex
```

The scripts pick the right build for your system. Prefer a file? Download an installer from the [latest release](https://github.com/rsaz/tokai/releases/latest):

| System | Files |
| --- | --- |
| macOS (Apple Silicon and Intel) | `.dmg` |
| Windows (x64) | `-setup.exe` or `.msi` |
| Linux (x64) | `.deb`, `.rpm` or `.AppImage` (the install script unpacks the AppImage, so no FUSE is needed) |

The install scripts live in [`site/`](site/). Read them before you pipe them to a shell; `TOKAI_DRY_RUN=1` prints what they would do without changing anything.

> **Not code-signed yet.** macOS may say the app is from an unidentified developer, and Windows may show a SmartScreen notice the first time. The install scripts avoid the macOS prompt. With a downloaded `.dmg`, right-click Tokai and choose **Open** the first time.

## Features

The **[guide](https://rsaz.github.io/tokai/docs/)** explains every screen, every number and how Tokai gets it. This is the short version.

### The panel

A compact panel at the corner of your screen with one card per tool: every limit on one line (bar, percent, reset time), the plan you are on, banked limit resets and when they expire.

- **Tabs only for what you use.** All, plus one tab per tool you have. With many tools, the unselected tabs shrink to their logo.
- **Opens instantly.** It shows the last figures while it refreshes, then updates them. Refresh every 1, 2, 5, 10 or 30 minutes, or on demand.
- **Pin** keeps it above other windows; unpinned, it tucks away when you click elsewhere.
- **First launch** fills in tool by tool as Tokai finds each one. Tools you do not have never clutter the panel; **Analytics → Sources** shows how to connect them.

<p align="center">
  <img src="docs/screenshots/first-run.png" alt="First launch: each tool shows Checking while Tokai looks for it" width="260">
</p>

### Analytics

Open Analytics from the panel for the bigger picture, for today, 7 or 30 days, per tool or all together.

<table>
  <tr>
    <td width="50%"><strong>Usage</strong>: tokens by day or hour, share by tool, top models, when you work, and your live limits.</td>
    <td width="50%"><strong>Live</strong>: burn rate against the sustainable pace, a weekly quota chart with a run-out projection, and the sessions active in the last 30 minutes. Sessions are flagged when their context is over target (Claude 400k, Codex 300k, OpenCode 128k, Antigravity 256k), they run 12 hours or more, they read 100+ files and logs themselves, get 50+ wakeups, or run 200+ turns per prompt; click a flag to copy a fix prompt. Each session lists its subagents and their models, you can rename it, and a chart shows the most sessions you ran at once each day.</td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/analytics.png" alt="Analytics, Usage view"></td>
    <td><img src="docs/screenshots/live.png" alt="Analytics, Live view"></td>
  </tr>
  <tr>
    <td><strong>Limits</strong>: every limit with an even-pace marker, "ahead of pace" warnings and an estimated run-out time.</td>
    <td><strong>Models</strong>: every model's requests, input, output, cache writes and cache reads.</td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/limits.png" alt="Analytics, Limits view"></td>
    <td><img src="docs/screenshots/models.png" alt="Analytics, Models view"></td>
  </tr>
</table>

Estimates are labelled as estimates. Limits come straight from each provider; token counts are measured from the tools' own records.

### Checkup

**Analytics → Checkup** compares your Claude Code `settings.json` and Codex `config.toml` with targets that keep token use down: compact before the context gets huge (at most 400k for Claude, 300k for Codex), at most 3 concurrent subagents nested at most 1 deep, a pinned worker model, low or medium worker reasoning, at most 4 parallel tool calls, and every `MEMORY.md` within the 200 lines Claude Code loads. Each setting that misses has **Copy fix prompt**, a prompt you paste into an agent.

Below the settings, **Active sessions** lists the warnings on sessions running now, and **Leaks in the last 30 days** ranks four habits across your past sessions by their share of tokens: compacting late, the session reading files and logs itself, wakeups, and loops that run without a budget.

**Auto Fix** lists every repair that would change a file, all ticked. Untick what you want to keep, then **Back up and apply**: each file is copied to `<file>.tokai-backup` first, an existing lower limit or a pinned model stays, JSON keeps its key order and TOML its comments. Nothing is written until you click, and if one file cannot be written the others are put back.

<p align="center">
  <img src="docs/screenshots/checkup.png" alt="Checkup: each Claude Code and Codex setting against its target, active-session warnings and the 30-day leak ranking" width="560">
</p>

### Tray and menu bar

Where your desktop has a tray (Windows, the macOS menu bar, KDE, XFCE, Cinnamon, Ubuntu, or GNOME with the AppIndicator extension), Tokai lives there:

- Clicking away or the panel's **X** hides it to the tray. The tray menu has **Show Tokai, Refresh now, Open Analytics, Start at login** and **Quit**.
- The icon's tooltip shows each tool's highest use, and a small dot appears when a limit passes 80%.
- On macOS there is no Dock icon.

Without a tray (plain GNOME), clicking away minimizes the panel to the dock and the **X** quits.

### Notifications

Off until you turn them on in **Settings → Notifications**. Then your desktop's own notifications tell you when a limit passes a level you choose (80% by default) or reaches 100%, when a busy window resets, when a limit reset becomes available or is about to expire, and (opt-in) when one session burns a weekly limit at more than twice the pace that lasts to the reset, when Claude or Codex announces a reset for everyone, or when an announced reset is close. Each alert fires once per window, even across restarts.

To get the same alerts on your phone, switch on **ntfy** (a topic in the free ntfy app, or your own server) or **Telegram** (your own bot from @BotFather) under *On your phone*. A send that fails is tried again on the next refreshes, three times in all. The settings file that holds the bot token is readable only by you (mode 0600).

<p align="center">
  <img src="docs/screenshots/settings.png" alt="Settings: notifications, each alert with its own switch" width="560">
</p>

### Ask Tokai from an agent (MCP)

`tokai --mcp` serves one read-only [MCP](https://modelcontextprotocol.io) tool, `banked_resets`: the limit resets your Claude Code and Codex sign-ins still hold, and when each one expires. Your agent starts it as a hidden helper; no window opens and no port is opened. It never redeems a reset.

```bash
claude mcp add --scope user tokai -- tokai --mcp
```

For Codex, add `[mcp_servers.tokai]` with `command = "tokai"` and `args = ["--mcp"]` to `~/.codex/config.toml`. Use the full path to the app if `tokai` is not on your PATH; the [guide](https://rsaz.github.io/tokai/docs/#mcp) lists it for each system.

### Looks

Ten themes (Tokyo Night, Catppuccin Mocha, Dracula, Nord, One Dark, Gruvbox Dark, Rosé Pine, Solarized Dark, GitHub Dark, Editorial) and adjustable translucency, in **Settings**.

## Supported tools

| Tool | Limits | Token history |
| --- | --- | --- |
| **Claude Code** | Session, weekly and per-model caps, Extra Credits, API spend, limit resets. Free, Pro, Max, Ultra, Team, Enterprise and API | Claude Code's transcripts on your computer |
| **Codex** | 5-hour and weekly windows, credits, limit resets. Free through Pro, Business and Enterprise | Codex's session logs on your computer |
| **Cursor** | Included pools, on-demand spend, Grok Bot. Free through Ultra, Teams and Enterprise | Your account's usage events |
| **OpenCode** | OpenCode Go's 5-hour, weekly and monthly meters | OpenCode's database on your computer |
| **Antigravity** | Weekly limits on a Google AI plan, from agy's own `/usage` | Antigravity's conversation files on your computer |

Sign in to a tool and it appears on the next refresh. **Analytics → Sources** shows what Tokai reads for each tool and how to connect the ones it did not find.

## Privacy

Tokai is built to be safe to leave running:

- **Read-only sign-ins.** It reads the sign-in each tool already saved and never refreshes, rewrites or deletes it, so it can never sign a tool out.
- **Changes settings only when you ask.** Auto Fix is the one feature that writes another tool's file: Claude Code's `settings.json` and Codex's `config.toml`, only after you click **Back up and apply**, and only after copying each file to `<file>.tokai-backup`.
- **Local.** Token history is read from files on your computer. Nothing is uploaded, and there is no Tokai server, account or analytics.
- **Only the tools' own services.** The only network requests go to each tool's own usage service, the same one the tool uses to show you its limits. Two exceptions are opt-in. With the *Reset announced* or *Announced reset soon* alerts on, Tokai reads the public feed at [agentresets.com](https://agentresets.com/api/v1/resets.json) every 5 minutes; that request carries no sign-in and nothing about you. If you switch on ntfy or Telegram, alert texts also go to the server you chose.
- **Its own files** are settings, the last figures and a history index, in Tokai's cache and config folders. Deleting them is safe; Tokai rebuilds them.

Where each sign-in and log is read on Linux, macOS and Windows: [docs/platforms.md](docs/platforms.md).

## Tips and troubleshooting

- **macOS asks to use a Keychain item** on the first read of Claude Code's sign-in. Choose **Always Allow**.
- **A tool does not show up.** Open it once and sign in, then press **Refresh**, or check **Analytics → Sources** for the exact step.
- **Analytics is slow the first time.** Tokai reads the last 30 days of transcripts once (a few seconds for gigabytes of logs), then only what was added since.
- **Undo an Auto Fix.** Copy the `.tokai-backup` file back over the original.
- **No tray icon on GNOME.** Install or enable the AppIndicator extension; Tokai switches to the tray without a restart.
- **A keyboard shortcut** (`Ctrl+Shift+U`) toggles the panel where the desktop allows app shortcuts. On GNOME Wayland, add a custom shortcut in Settings that runs `tokai --toggle`.
- **Start at login** is in the tray menu.

## Uninstall

- **macOS:** turn off Start at login, then drag Tokai from Applications to the Trash.
- **Windows:** Settings → Apps → Installed apps → Tokai → Uninstall.
- **Linux:** remove the `.deb` or `.rpm` with your package manager. For the script's AppImage install, it printed the exact command at the end; it removes `~/.local/share/tokai`, `~/.local/bin/tokai` and Tokai's menu entry and icon.

## Platform status

| Platform | Status |
| --- | --- |
| Linux | Verified on GNOME (Wayland session, through XWayland). Other desktops should work |
| macOS | Builds and passes tests in CI; reports from real Macs are welcome |
| Windows | Builds and passes tests in CI; reports from real PCs are welcome |

If Tokai is useful to you, you can [sponsor it on GitHub](https://github.com/sponsors/rsaz) ♥

---

# For contributors

Issues and pull requests are welcome, especially plans that look wrong, new tools, and reports from macOS and Windows. Start with [CONTRIBUTING.md](CONTRIBUTING.md) and [AGENTS.md](AGENTS.md), which holds the architecture and the rules every change keeps.

## Build from source

Requirements: Node.js 20+, Rust (stable), and the [Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/). On Linux also `libdbus-1-dev` (for the system keyring).

```bash
npm install
npm run tauri:dev      # run the app with hot reload
npm run tauri build    # release build for this system
```

On Linux the app runs through XWayland by default (`GDK_BACKEND=x11,wayland`, unless you set it yourself): Wayland compositors do not let an app place its own window or keep it on top. Under X11 the window is also shaped to the panel's rounded corners.

## Project layout

| Path | What lives there |
| --- | --- |
| `src-tauri/src/providers/` | One adapter per tool (limits), `history/` (token history, active sessions), `snapshot.rs` (the data the UI receives) |
| `src-tauri/src/window.rs`, `tray.rs` | Panel placement, show and hide, pin, tray mode |
| `src-tauri/src/alerts.rs` | Notification decisions (pure, tested) and sending |
| `src-tauri/src/checkup/` | Checkup judgements and Auto Fix repairs (the only code that writes another tool's file) |
| `src-tauri/src/mcp.rs` | `tokai --mcp`: the read-only MCP server |
| `src/components/`, `src/features/` | The panel, Analytics, Checkup, Sources and Settings (SolidJS) |
| `src/mocks/` | Sample data for the browser preview |
| `site/` | The download page, the guide (`site/docs/`) and install scripts (GitHub Pages) |

## Preview with sample data

`npm run dev`, then open `http://localhost:5199`. The preview renders the whole UI with sample data, never real accounts. Query options:

- `?view=analytics`, with `&section=live|models|limits` or `&tab=checkup|sources|settings`
- `?mock=core|codex|error|none` for other setups (`core` is Claude Code, Codex and Cursor)
- `?firstRun` replays a first launch, tool by tool

## Tests

```bash
cd src-tauri
cargo test                       # offline: never touches your accounts
TOKAI_LIVE_TESTS=1 cargo test    # also reads this machine's sign-ins and calls the providers
```

Plus `npm run check` for everything else: typecheck, Biome, Knip (dead code), jscpd (copy-paste), the architecture guard, the frontend unit checks and the build. CI runs it in its `quality` job, and formatting, `clippy -D warnings` and the tests on Linux, macOS and Windows.

**Never paste real output into an issue, a pull request or a test fixture:** live runs and logs can contain account names, plan details, session titles and file paths. Use the sample data, or redact.

## Releasing

The version comes from the git tag:

```bash
git tag v1.2.3
git push origin v1.2.3
```

The [Release workflow](.github/workflows/release.yml) writes the version into `package.json`, `Cargo.toml` and `tauri.conf.json`, builds macOS (universal), Linux and Windows into a draft release, and publishes it once every platform has succeeded. A tag with a hyphen (`v1.3.0-rc.1`) becomes a pre-release. Run the workflow by hand (Actions → Release → Run workflow) to build every platform without publishing.

## Docs

- [The guide](https://rsaz.github.io/tokai/docs/) (source in [`site/docs/`](site/docs/)): how to use every screen and how Tokai works
- [docs/claude-accounts.md](docs/claude-accounts.md): Claude account types, plans, Extra Credits and API
- [docs/codex-accounts.md](docs/codex-accounts.md): Codex plans, windows, credits and limit resets
- [docs/platforms.md](docs/platforms.md): where every sign-in and log is read, per OS
- [DESIGN.md](DESIGN.md): surfaces, layout and chart rules
- [AGENTS.md](AGENTS.md): architecture and rules for contributors and coding agents

---

## Disclaimer

Tokai is an independent project. It is not affiliated with, endorsed by or sponsored by Anthropic, OpenAI, Anysphere (Cursor), Anomaly (OpenCode) or Google. Claude, Codex, ChatGPT, Cursor, OpenCode, Antigravity and Google are trademarks of their owners; their names and marks appear only to identify the tools Tokai reads.

Tokai uses the same usage services the official tools use. They are not public APIs and can change without notice, so a tool may stop showing until Tokai is updated.

## License

[MIT](LICENSE)
