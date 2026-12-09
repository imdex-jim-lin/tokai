# AGENTS

Guidance for coding agents working on Tokai.

## Architecture boundaries

- **Rust (`src-tauri`)** owns tray, global shortcut, window show/hide/position, and (later) provider collection.
- **SolidJS (`src`)** owns panel UI, theme application, and presentation of a `UsageSnapshot`.
- Mock data in `src/mocks/usage.ts` is for the plain-browser preview only. Inside the app a failed refresh keeps the last real snapshot (or shows a loading/error note); it never falls back to mock numbers. Live data comes from Rust `get_usage_snapshot`, which runs collection off the main thread.

## Provider adapters

Place collectors under:

```text
src-tauri/src/providers/
  snapshot.rs          # UsageSnapshot IPC contract
  mod.rs               # UsageProvider trait + merge
  collect.rs           # all providers in parallel with a deadline; a read still running is skipped, never started twice
  claude/oauth.rs      # live GET /api/oauth/usage (preferred)
  claude/local.rs      # ~/.claude.json cache (fallback)
  codex/mod.rs         # live GET chatgpt.com/backend-api/wham/usage, session-log fallback
  codex/map.rs         # 5-hour / weekly windows, credits, ChatGPT plan -> account type
  cursor/              # local state.vscdb session + GetCurrentPeriodUsage; Stripe view + credit grants for credits and plan status
    safe_storage.rs    #   token encrypted at rest (cursor-safe-storage:v1): AES-256-GCM, key from Local State via DPAPI, Windows only, read-only
  opencode/            # OpenCode Go meters: auth.json key -> opencode.ai/zen/go/v1/usage
  agy/                 # Antigravity: agy -p /usage (no model call), cached 5 minutes; runs in its own process group, ended whole on a timeout
  meter.rs             # shared bundle for plans that report only percent meters
  reset_feed.rs        # public agentresets.com feed (no sign-in), read only while its opt-in alerts are on
  history/             # measured token history for Analytics (get_usage_history)
    claude.rs          #   Claude Code transcripts, deduped by message id + request id; files read on up to 8 threads, counted in file order
    claude_line.rs     #   one typed parse per transcript line (tokens, project, leak counts); tool inputs other than a shell command are skipped, never built
    codex.rs           #   Codex session logs, deltas of running totals
    cursor.rs          #   Cursor dashboard usage events
    sessions.rs        #   get_active_sessions: one row per source in SOURCES; Claude/Codex bounded head/tail reads of recent transcripts, OpenCode/agy read-only SQLite queries limited to the last 30 minutes (their readers sit in opencode.rs and agy.rs)
    opencode.rs        #   OpenCode assistant messages (opencode.db, read-only)
    agy.rs             #   Antigravity conversations (SQLite + protobuf, resumed by row)
    sqlite.rs          #   read-only opens that create no -wal/-shm files
    tail.rs            #   bounded reads of big logs: window, tail, lines, last event time
    leaks.rs           #   per-session leak counts (caller reads, wakeups, turns, prompts) from the same tail read
    agents.rs          #   subagents of active sessions: Claude <session>/subagents, Codex parent_thread_id
    stats.rs           #   per-session stats on each history file cursor: active slots (agent peaks) and lifetime leak counts (Checkup ranking)
```

Checkup (Analytics → Checkup) lives outside `providers/` in `src-tauri/src/checkup/`: `judge.rs` checks Claude Code `settings.json` and Codex `config.toml` against Token Furnace's targets; `repair.rs` is Auto Fix. Auto Fix is the only code that writes another tool's file: only those two settings files, only on an explicit click, always after a `<file>.tokai-backup[.n]` copy. It never touches sign-ins.

`tokai --mcp` (`src-tauri/src/mcp.rs`) serves MCP on stdio instead of opening the panel: one read-only tool, `banked_resets`, that runs the Claude and Codex collectors (`providers::collect_sources`). Keep it read-only; it never redeems a reset.

Each adapter implements `UsageProvider` and returns a `ProviderBundle` that merges into `UsageSnapshot` (`src/lib/types.ts`). Prefer event-driven collection over polling. Never call an LLM solely to measure usage. For Claude, prefer the OAuth usage endpoint Claude Code itself uses; keep the local cache only as redundancy.

Human-facing Claude account / plan / API setup lives in [`docs/claude-accounts.md`](docs/claude-accounts.md). Keep that doc in sync when pockets or credentials change.
Codex account types and sources live in [`docs/codex-accounts.md`](docs/codex-accounts.md). Where each sign-in lives on Linux, macOS, and Windows is in [`docs/platforms.md`](docs/platforms.md).

**Read-only sign-ins.** Tokai never refreshes, rewrites, or deletes another tool's credentials (Claude Code, Codex, Cursor, OpenCode, Antigravity). Rotating a refresh token can sign that tool out; OpenAI's are single use. An expired token means: show the last figures with their age and ask the user to open the tool. `read_only_tests` in `providers/mod.rs` guards this.

**Paths.** Use `providers::paths` (home, config, cache per OS), never `$HOME` directly: Windows has no `HOME`. OS credential stores go through `providers::secrets` (read-only). Cursor's database is read with the bundled SQLite (`rusqlite`), not a `sqlite3` binary.

## Accounting rules

- Do not combine unrelated subscription limits into one percentage
- Claude header: account type first (Individual, Team, Enterprise, API), then the option inside that type (Individual: Free, Pro, Max, Ultra). API is its own chip plus a bottom meter, never merged into the plan ring or concatenated onto Individual
- Extra Credits (plan overage) and Console API credits are different wallets
- Console API fill needs Usage & Cost Analytics (`/v1/organizations/analytics/cost`) with Admin/`org:admin`; Claude Code OAuth alone cannot fill it
- Support provider-specific windows and pools
- Distinguish reported / measured / estimated / unavailable data when real collectors exist
- Show last successful sync time when live data arrives
- The panel saves the last complete snapshot (`tokai.snapshot.v1` in localStorage) and opens on it, dimmed, until the refresh lands. No saved snapshot means a first launch: every tool shows "Checking…" and fills in as `get_usage_snapshot` emits `usage-partial` events (snapshots with `pending` providers). All shows only tools the user has, from the first launch on: a tool that is not set up shows "Checking…" while a first launch looks for it, then drops out. The tab bar shows only tools the user has (set up, working or failing); a tool that is not set up gets no tab, and Analytics → Sources lists it with its setup step. With four or more tool tabs, unselected ones shrink to their logo
- Every request has a timeout, and providers collect in parallel: one slow provider must not stall the others
- Counts and balances with no cap (credits, limit resets, uncapped spend) are values, never bars, in the quick panel. Analytics draws limit resets as expiry bars
- Token history is read from the tools' own records, never stored by Tokai as its own history. Logs are large (gigabytes): readers resume from a per-file offset kept in `~/.cache/tokai/history-*.json` and read only appended lines
- A provider that is not installed or not signed in returns `ProviderError::Missing` with a setup step the user can follow ("Install Codex, then run codex login."). Any other error means it is set up but failing. The UI keys off that difference (`ProviderStatus`)

## Releases and the site

- The git tag is the version. `.github/workflows/release.yml` stamps it into every file with `scripts/set-version.mjs`, builds all three platforms into a draft release and undrafts it when all succeed. Never hand-edit versions in one file only. Before tagging, run `npm run version:set <version>` and commit the result, so a build from the checkout (`tauri dev`) shows the same version as the release.
- Every release has notes; never publish one with only the install text. As soon as the release is published, put a hand-written **What's new in X.Y.Z** above the install text: features, fixes and docs in user terms, each outside contributor thanked by GitHub handle for what they built. The release workflow adds **What's Changed** (the pull requests merged since the last published release, from GitHub's generated notes) and a **Contributors** line naming every PR author. Check both are there before announcing the release.
- The download page and the install scripts live in `site/` and deploy to GitHub Pages (`.github/workflows/pages.yml`, assembled by `scripts/build-site.mjs`). The install scripts pick assets by name (`_universal.dmg`, `_x64-setup.exe`, `_amd64.deb`, `.x86_64.rpm`, `_amd64.AppImage`); change them together with the bundle targets.
- The app identifier is `io.github.rsaz.tokai`. Changing it moves every user's settings and data.

## Editing norms

- Keep the quick panel compact; do not turn Milestone A into a dashboard
- Prefer native CSS + theme tokens over heavy UI libraries
- Background colors come from theme variables set in `src/lib/theme.ts` (`--tokai-panel-bg`, `--tokai-window-bg`, …), never hard-coded hex, so translucency and themes apply everywhere
- Never make the Linux window transparent: WebKitGTK stops repainting. Linux translucency is whole-window opacity (`set_window_opacity`); only macOS/Windows configs set `transparent: true`
- Linux runs through XWayland (`linux_display_defaults` in `lib.rs`): native Wayland cannot place the panel or keep it on top. Round corners come from an X11 window shape (`set_panel_shape`), not transparency
- GTK only on the main thread. Plugin callbacks (single-instance second launch, global shortcut) run on other threads on Linux, so they post window work with `run_on_main_thread` and never wait for it. Touching GTK elsewhere corrupts the heap: hundreds of `tokai --toggle` launches crashed the old code every time
- Nothing on the main thread waits on D-Bus or the network: sync commands run there. The tray-host check runs on a background thread (`tray::watch_host`); `tray_mode()` only reads a flag
- Log with `log!(...)`, never `eprintln!`, which panics (and aborts a release build) when the terminal that started Tokai is gone. `check-arch.mjs` enforces it
- Tray mode (`tray.rs`): with a tray to come back to, dismissing the panel hides it there (`window.hide()`, skip taskbar); without one, the panel minimizes and the X quits. On Linux a tray exists only when `org.kde.StatusNotifierWatcher` is on the session bus, checked every 5 seconds in the background. The tray tooltip and icon change only when their value does. Linux trays do not report clicks, so every action must be in the tray menu
- Linux is the verified target for Milestone A
- Do not expand scope into SQLite history, auth, or packaging unless asked. Notifications exist only as the opt-in alerts in `src-tauri/src/alerts.rs`; keep new alert conditions inside that module and its `evaluate` tests
