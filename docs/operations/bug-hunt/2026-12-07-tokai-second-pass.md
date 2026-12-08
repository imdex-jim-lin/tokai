# Tokai Second-Pass Bug Hunt

Read-only audit of areas thinly covered or uncovered by [2026-12-07-tokai.md](../../../docs/operations/bug-hunt/2026-12-07-tokai.md). None of the 24 defects (F01–F15, H01–H06, D01–D02, X03–X04) or 3 unverified items (F11, X01, X02) are re-reported.

**12 additional defects confirmed from source** (7 medium, 5 low).

---

## Medium severity

### A01 · "Start at login" (`--hidden`) immediately pops the panel open instead of staying in the tray
- **Severity:** Medium
- **Location:** [src/App.tsx:119-122](../../../src/App.tsx#L119-L122), [src-tauri/src/lib.rs:115-120](../../../src-tauri/src/lib.rs#L115-L120)
- **Concrete failing state:** Launch Tokai with `--hidden` (the argument registered by `tauri_plugin_autostart` at [lib.rs:49-52](../../../src-tauri/src/lib.rs#L49-L52)) while a system tray is available (`tray::tray_mode() == true`).
- **Wrong result:** Rust `.setup()` calls `window::start_in_tray(app.handle())`, setting `PANEL_DISMISSED = true`, `skip_taskbar = true`, and hiding the window. Immediately afterward, the WebView finishes loading and mounts `<App />`, whose `onMount` unconditionally calls `void showPanel()` ([App.tsx:122](../../../src/App.tsx#L122)). That invokes `window::show_panel`, which clears `PANEL_DISMISSED`, calls `present_window` (`unminimize`, `show`, `set_focus`, `request_user_attention`), and pops the panel onto the desktop. "Start at login" never remains hidden in the tray.
- **Minimal fix:** Remove the unconditional `void showPanel()` from `App`'s `onMount` (Rust `.setup()` already calls `window::show_panel` when not launched with `--hidden`, and [lib.rs:138-150](../../../src-tauri/src/lib.rs#L138-L150) already snaps bottom-right on first configure/resize), or have `onMount` call a reposition-only command that returns early when `PANEL_DISMISSED` is true.

---

### A02 · Physical width compared against logical threshold `900` breaks quick-panel auto-hide, shaping, and initial snap on >=235% HiDPI displays
- **Severity:** Medium
- **Location:** [src-tauri/src/window.rs:328-331](../../../src-tauri/src/window.rs#L328-L331), [src-tauri/src/window.rs:463](../../../src-tauri/src/window.rs#L463), [src-tauri/src/lib.rs:142-145](../../../src-tauri/src/lib.rs#L142-L145)
- **Concrete failing state:** Run the compact quick panel (`PANEL_WIDTH = 384.0` logical px) on a display with `scale_factor >= 2.35` (e.g., 250% or 300% scaling on a 4K laptop/monitor: `outer_size().width` is `960` or `1152` physical px).
- **Wrong result:** `window.outer_size()` returns physical pixels, but all three guards test `size.width > 900` directly without dividing by `window.scale_factor()`:
  1. `on_focus_changed` ([window.rs:328-331](../../../src-tauri/src/window.rs#L328-L331)) sets `analytics = true`, so `focus_action` returns `FocusAction::Nothing` on blur — an unpinned quick panel never auto-hides when clicking away, and dock-restore skips `apply_pin_top`.
  2. `set_panel_shape` ([window.rs:463](../../../src-tauri/src/window.rs#L463)) returns early without shaping, leaving square corners on Linux.
  3. Initial configure placement ([lib.rs:142-145](../../../src-tauri/src/lib.rs#L142-L145)) returns early and skips snapping bottom-right.
- **Minimal fix:** Track panel vs. analytics mode in an explicit atomic flag (set by `enter_panel_mode` / `enter_analytics_mode`), or convert `outer_size().width` to logical pixels via `f64::from(size.width) / window.scale_factor().unwrap_or(1.0) > 900.0`.

---

### A03 · `position_bottom_right` rejects valid panel repositioning across mixed-DPI monitors
- **Severity:** Medium
- **Location:** [src-tauri/src/window.rs:48-80](../../../src-tauri/src/window.rs#L48-L80)
- **Concrete failing state:** Multi-monitor setup with a 1x primary monitor (`scale = 1.0`, `expected_w = 384`, guard limit `expected_w + 120 = 504`) and a 2x secondary monitor. Drag the quick panel onto the 2x monitor so its physical `window.outer_size().width` becomes `768`, then hide and re-show the panel (or switch tabs, triggering `fit_panel_height` -> `position_bottom_right`).
- **Wrong result:** Line 61 computes `expected_w` using `primary_monitor`'s `scale` (`1.0`), while line 53 reads `win.width` at the **window's current monitor's** scale (`2.0` -> `768`). Because `768 > 504`, line 62 rejects the window as `"unstable size"` and returns `Err(WindowNotFound)` immediately and on every delayed retry (`80ms`, `200ms`, `450ms`), permanently refusing to move the panel back to the primary monitor. In the reverse setup (2x primary, 1x secondary), `win.width` is `384`, so line 71 places `x` 384 px too far right, overflowing half the panel off-screen once the OS rescales it on the 2x monitor.
- **Minimal fix:** Compute the panel's current logical size with `let win_scale = window.scale_factor()?;` (`logical_w = win.width as f64 / win_scale`), validate `logical_w <= PANEL_WIDTH + 120.0 && logical_h >= 200.0`, and compute target `x`/`y` using the target monitor's scaled dimensions `(logical_w * scale).round()` and `(logical_h * scale).round()`.

---

### A04 · `ProgressBar` captures `props.usedPercent` and `props.tone` non-reactively, freezing in-place bar updates
- **Severity:** Medium
- **Location:** [src/components/ProgressBar.tsx:14-27](../../../src/components/ProgressBar.tsx#L14-L27) (called from [src/components/UsageCards.tsx:232-244](../../../src/components/UsageCards.tsx#L232-L244))
- **Concrete failing state:** Open the All tab with a saved snapshot where Claude has an API pocket (`card().api` is truthy, e.g. `{ used: 40, detail: "$80 / $200" }` or `{ used: null, detail: "Separate from the plan" }`). A live refresh arrives with an updated `api.used` (e.g. `85`).
- **Wrong result:** In SolidJS, component functions execute once; reading `props.usedPercent` and `props.tone` directly into plain `const clamped` and `const mode` at [ProgressBar.tsx:15-16](../../../src/components/ProgressBar.tsx#L15-L16) evaluates them only on mount. Because `<Show when={card().api}>{(api) => ...}</Show>` in [UsageCards.tsx:232](../../../src/components/UsageCards.tsx#L232) does not remount while `card().api` remains truthy, the adjacent percentage label updates to `85%`, while `<ProgressBar>`'s width, semantic color, and `aria-valuenow` stay frozen at the initial `40%` (green) or `0%` (transparent).
- **Minimal fix:** Turn `clamped` and `mode` into reactive accessors inside `ProgressBar`:
  ```tsx
  const clamped = () => Math.max(0, Math.min(100, props.usedPercent));
  const mode = () => props.tone ?? "accent";
  ```
  and invoke `clamped()` / `mode()` in the JSX attributes and `style`.

---

### A05 · Shallow `savedSnapshot()` validation permanently crashes startup on partially corrupt `tokai.snapshot.v1`
- **Severity:** Medium
- **Location:** [src/lib/usage.ts:137-147](../../../src/lib/usage.ts#L137-L147) (consumed at [src/App.tsx:67-71](../../../src/App.tsx#L67-L71))
- **Concrete failing state:** `localStorage["tokai.snapshot.v1"]` contains a structurally incomplete or schema-mismatched JSON value that still passes `typeof saved.savedAt === "number" && Array.isArray(saved.snapshot?.providers)`, e.g. `{"savedAt":1700000000000,"snapshot":{"providers":[]}}` (missing `account`, `kpis`, or `models`) or `{"savedAt":1700000000000,"snapshot":{"providers":[null],"account":{},"kpis":{},"models":[]}}`.
- **Wrong result:** `savedSnapshot()` returns the malformed object instead of `null`. During initial synchronous render of `<QuickPanel>` / `<UsageCards>`, unguarded accesses (`props.snapshot.account.planLabel` at [QuickPanel.tsx:383](../../../src/components/QuickPanel.tsx#L383), `props.snapshot.account.pockets.includes("api")` at [UsageCards.tsx:97](../../../src/components/UsageCards.tsx#L97), `p.source` at [UsageCards.tsx:90](../../../src/components/UsageCards.tsx#L90)) throw an uncaught `TypeError`. Because there is no `<ErrorBoundary>` in [src/index.tsx](../../../src/index.tsx) or `App`, rendering aborts before `onMount` runs — so `refreshSnapshot()` and `saveSnapshot()` never execute and the app remains permanently blank on every launch.
- **Minimal fix:** Validate the required nested fields in `savedSnapshot()` (`account` object with `Array.isArray(account.pockets)`, `kpis` object, `Array.isArray(models)`, and every entry in `providers` being an object with string `source` and array `limits`), returning `null` otherwise.

---

### A06 · `claude::roots()` uses `Vec::dedup()` on non-adjacent paths (duplicating active sessions) and omits `~/.config/claude` on macOS
- **Severity:** Medium
- **Location:** [src-tauri/src/providers/history/claude.rs:55-68](../../../src-tauri/src/providers/history/claude.rs#L55-L68), [src-tauri/src/providers/history/sessions.rs:144-165](../../../src-tauri/src/providers/history/sessions.rs#L144-L165)
- **Concrete failing state:**
  1. On Linux, set `CLAUDE_CONFIG_DIR="$HOME/.config/claude"` (the XDG path Claude Code uses and `docs/platforms.md` documents) when `$HOME/.config/claude/projects` exists.
  2. On macOS, store Claude transcripts in `~/.config/claude/projects` (documented as `"same"` for macOS in [docs/platforms.md:15](../../../docs/platforms.md#L15)) without setting `CLAUDE_CONFIG_DIR`.
- **Wrong result:**
  1. `roots` is built in order `[CLAUDE_CONFIG_DIR/projects, ~/.claude/projects, paths::config()/claude/projects]`. Because the duplicate entries at indices `0` and `2` are separated by `~/.claude/projects`, `Vec::dedup()` removes neither. `claude_files()` ([sessions.rs:146](../../../src-tauri/src/providers/history/sessions.rs#L146)) emits every active transcript twice, causing duplicate rows in Active agents and doubling those sessions' `hourTokens` in `burnShares()` ([src/lib/sessions.ts:32-35](../../../src/lib/sessions.ts#L32-L35)). `history/claude.rs:79` also scans every transcript twice, doubles the `"N transcripts read"` count, and double-counts any reply lacking both `message.id` and `requestId`.
  2. On macOS, `paths::config()` resolves to `~/Library/Application Support`, so `~/.config/claude/projects` is never scanned (unlike [claude/account.rs:60-63](../../../src-tauri/src/providers/claude/account.rs#L60-L63), which checks both `~/.config` and `paths::config()`).
- **Minimal fix:** Deduplicate `roots` using a `HashSet<PathBuf>` (preserving order, optionally canonicalizing existing dirs) instead of `Vec::dedup()`, and also push `home.join(".config").join("claude").join("projects")`.

---

### A07 · `secrets::read` collapses keyring access errors into `None`, misclassifying signed-in tools as "Not connected" and skipping Codex fallback
- **Severity:** Medium
- **Location:** [src-tauri/src/providers/secrets.rs:10-26](../../../src-tauri/src/providers/secrets.rs#L10-L26), [src-tauri/src/providers/claude/oauth.rs:391-399](../../../src-tauri/src/providers/claude/oauth.rs#L391-L399), [src-tauri/src/providers/codex/mod.rs:151-156](../../../src-tauri/src/providers/codex/mod.rs#L151-L156)
- **Concrete failing state:** A user denies the macOS Keychain prompt for `"Claude Code-credentials"` or `"Codex Auth"`, or has a locked Linux Secret Service / failing Windows Credential Manager so `entry.get_password()` returns `Err(keyring::Error::PlatformFailure(_))` or `NoStorageAccess(_)` (not `NoEntry`).
- **Wrong result:** `secrets::read` logs the error and returns `None`, indistinguishable from `keyring::Error::NoEntry`.
  - In `claude/oauth.rs:391-399`, `load_credentials()` returns `ProviderError::Missing(...)`, which `claude/mod.rs:35` turns into `ProviderStatus::NotSetUp` ("Not connected"), hiding Claude's tab instead of reporting a Keychain access error.
  - In `codex/mod.rs:151-156`, `load_auth()` returns `ProviderError::Missing(NOT_SIGNED_IN)` and exits `collect_codex()` at line 54 — hiding Codex's tab **and bypassing the session-log fallback** at [codex/mod.rs:102](../../../src-tauri/src/providers/codex/mod.rs#L102).
- **Minimal fix:** Return `Result<Option<String>, String>` from `secrets::read` (`Ok(None)` only for `keyring::Error::NoEntry`, `Err(err.to_string())` for all other keyring errors). Map `Err` to `ProviderError::Auth`/`ProviderError::Io` in Claude, and let Codex fall through to session logs on keyring read failure when `~/.codex/sessions` exists.

---

## Low severity

### A08 · Linux `fit_panel_height` locks a GTK minimum size request that `enter_analytics_mode` never clears
- **Severity:** Low
- **Location:** [src-tauri/src/window.rs:382-390](../../../src-tauri/src/window.rs#L382-L390), [src-tauri/src/window.rs:406-423](../../../src-tauri/src/window.rs#L406-L423)
- **Concrete failing state:** On Linux, open the quick panel with enough provider rows that `fit_panel_height` runs with `height > 760` (e.g. `860`, within `380..=900`), then click **Open Analytics...**.
- **Wrong result:** `fit_panel_height` sets `gtk_window.set_size_request(384, 860)` to pin GTK's minimum size. `enter_analytics_mode` calls `window.set_size(LogicalSize::new(1120.0, 760.0))` without clearing `set_size_request(-1, -1)`. GTK enforces the lingering 860 px minimum height, so Analytics opens taller than `ANALYTICS_HEIGHT` (760 px) and cannot be resized shorter than the prior panel height.
- **Minimal fix:** Call `gtk_window.set_size_request(-1, -1)` under `#[cfg(target_os = "linux")]` in `enter_analytics_mode` (and `enter_panel_mode`) before calling `window.set_size(...)`.

---

### A09 · Cursor's auth reader bypasses `sqlite::open_read_only`, leaving orphaned `-wal`/`-shm` files in Cursor's folder
- **Severity:** Low
- **Location:** [src-tauri/src/providers/cursor/mod.rs:123-127](../../../src-tauri/src/providers/cursor/mod.rs#L123-L127)
- **Concrete failing state:** Cursor is closed cleanly with `state.vscdb` in WAL journal mode (no `-wal`/`-shm` sidecars present), or `globalStorage` is on a read-only directory/mount, and Tokai runs `collect_cursor()`.
- **Wrong result:** Unlike OpenCode and Antigravity, `cursor::read_auth_from` opens `state.vscdb` directly with `OpenFlags::SQLITE_OPEN_READ_ONLY` instead of `sqlite::open_read_only`. As documented in [sqlite.rs:3-6](../../../src-tauri/src/providers/history/sqlite.rs#L3-L6) and [docs/platforms.md:32](../../../docs/platforms.md#L32), a plain read-only open of a WAL database creates `-wal` and `-shm` files in Cursor's `globalStorage` folder and cannot remove them on close (and fails with a SQLite error if the directory is not writable).
- **Minimal fix:** Make `history::sqlite::open_read_only` `pub(crate)` (after applying the relative-path fix from X04) and call it in `cursor::read_auth_from`.

---

### A10 · `projectLimit` falls back to 7-day average when 24h usage is zero, warning idle users of imminent run-out
- **Severity:** Low
- **Location:** [src/lib/burn.ts:156-167](../../../src/lib/burn.ts#L156-L167) (rendered by [src/features/analytics/AnalyticsView.tsx:725-728](../../../src/features/analytics/AnalyticsView.tsx#L725-L728))
- **Concrete failing state:** A 7-day weekly limit is 3 days in (`elapsed = 42.9%`) at `60%` used (`ahead = true`), with measured tokens from Day 1 (`total = 7,500`) and **0 tokens in the last 24 hours** (`recent.tokens = 0`).
- **Wrong result:** `projectWeekly` computes `ratePct = 0` and `finish(...)` returns `null`. `projectLimit` (`burn.ts:164`) treats that `null` as missing history and falls back to `projectAverage(limit, now)`, which projects `60% / 72h = 0.833%/h` -> run-out in `48h` (before the `96h` reset). In **Limits**, Tokai tells a user who has consumed zero tokens for 24+ hours `"At this pace (estimated): runs out in ~2d 0h, before the reset"`, directly contradicting **Live → Weekly quota**, which calls `projectWeekly` directly and predicts no run-out.
- **Minimal fix:** Only fall back to `projectAverage` in `projectLimit` when no measured tokens exist in the weekly window (`tokensBetween(buckets, weekly.source, weekly.start, now) <= 0`), not when `projectWeekly` returns `null` because the recent 24-hour rate is zero.

---

### A11 · `ActiveAgents` ignores the Analytics sidebar's source filter and mislabels unincluded sources
- **Severity:** Low
- **Location:** [src/features/analytics/LiveView.tsx:348-457](../../../src/features/analytics/LiveView.tsx#L348-L457), [src/features/analytics/AnalyticsView.tsx:352-358](../../../src/features/analytics/AnalyticsView.tsx#L352-L358)
- **Concrete failing state:** Have active sessions in both Claude Code and Antigravity (or Codex), open **Analytics → Live**, and select **Claude Code** in the left Sources sidebar.
- **Wrong result:** `AnalyticsView` filters `props.providers` to Claude Code (so `BurnGauge` and `WeeklyQuota` filter correctly), but `ActiveAgents` renders all sessions from `getActiveSessions()` unfiltered ([LiveView.tsx:372, 412](../../../src/features/analytics/LiveView.tsx#L372)). Other tools' sessions remain in the table, dilute Claude Code's `burnShares` percentages, and miss `props.providers.find(...)` at [LiveView.tsx:373-375](../../../src/features/analytics/LiveView.tsx#L373-L375), falling back to raw ID capitalization (`"Agy"` instead of `"Antigravity"`, `"Opencode"` instead of `"OpenCode"`).
- **Minimal fix:** Pass `source={source()}` from `AnalyticsView` to `LiveView` and `ActiveAgents`, filter `sessions()` by `props.source === "all" || s.source === props.source` before `burnShares` and `<For>`, and look up display names from a static source-name map.

---

### A12 · Windows installer treats `$env:TOKAI_DRY_RUN = "0"` or `"false"` as dry-run mode
- **Severity:** Low
- **Location:** [site/install.ps1:21](../../../site/install.ps1#L21)
- **Concrete failing state:** In PowerShell, run `$env:TOKAI_DRY_RUN = "0"; irm https://rsaz.github.io/tokai/install.ps1 | iex` (or set `$env:TOKAI_DRY_RUN = "false"`, e.g. to disable a prior dry-run setting in the same shell or CI job).
- **Wrong result:** In PowerShell, `[bool]$string` evaluates to `$true` for every non-empty string, including `"0"` and `"false"`. `$dryRun` becomes `$true`, so the script prints `would download:` / `would run:` and returns at line 48 without downloading or installing Tokai.
- **Minimal fix:** Check explicit truthy values instead of casting to `[bool]`, e.g.:
  ```powershell
  $dryRun = $env:TOKAI_DRY_RUN -in @('1', 'true', 'yes')
  ```

