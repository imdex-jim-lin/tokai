# AGENTS

Guidance for coding agents working on Tokai.

## Architecture boundaries

- **Rust (`src-tauri`)** owns tray, global shortcut, window show/hide/position, and (later) provider collection.
- **SolidJS (`src`)** owns panel UI, theme application, and presentation of a `UsageSnapshot`.
- Milestone A uses TypeScript mock data in `src/mocks/usage.ts`. Do not invent fake backend APIs.

## Future provider adapters

When real collectors are added, place them under:

```text
src-tauri/src/providers/
  claude/
  codex/
  cursor/
```

Each adapter should normalize into the shared usage contract used by the panel (`ProviderUsage` / `UsageSnapshot` in `src/lib/types.ts`). Prefer event-driven collection over polling. Never call an LLM solely to measure usage.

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
