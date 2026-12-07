# AGENTS

Guidance for coding agents working on Tokai.

## Architecture boundaries

- **Rust (`src-tauri`)** owns tray, global shortcut, window show/hide/position, and (later) provider collection.
- **SolidJS (`src`)** owns panel UI, theme application, and presentation of a `UsageSnapshot`.
- Mock data in `src/mocks/usage.ts` is the browser/fallback snapshot only. Live data comes from Rust `get_usage_snapshot`.

## Provider adapters

Place collectors under:

```text
src-tauri/src/providers/
  snapshot.rs          # UsageSnapshot IPC contract
  mod.rs               # UsageProvider trait + merge
  claude/oauth.rs      # live GET /api/oauth/usage (preferred)
  claude/local.rs      # ~/.claude.json cache (fallback)
  codex/               # next
  cursor/              # later
```

Each adapter implements `UsageProvider` and returns a `ProviderBundle` that merges into `UsageSnapshot` (`src/lib/types.ts`). Prefer event-driven collection over polling. Never call an LLM solely to measure usage. For Claude, prefer the OAuth usage endpoint Claude Code itself uses; keep the local cache only as redundancy.

## Accounting rules

- Do not combine unrelated subscription limits into one percentage
- Support provider-specific windows and pools
- Distinguish reported / measured / estimated / unavailable data when real collectors exist
- Show last successful sync time when live data arrives

## Editing norms

- Keep the quick panel compact; do not turn Milestone A into a dashboard
- Prefer native CSS + theme tokens over heavy UI libraries
- Linux is the verified target for Milestone A
- Do not expand scope into SQLite history, notifications, auth, or packaging unless asked
