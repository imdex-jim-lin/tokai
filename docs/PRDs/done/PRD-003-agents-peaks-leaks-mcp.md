# PRD-003: Subagent tree, agent peaks, leak ranking and an MCP tool

**Status:** DONE
**Owner:** João (agent: Claude Code)
**Source:** Token Furnace (`~/projects/token-furnace`): PRD-033 (`services/session-agents.ts`), PRD-028 (agent activity history), `core/analyze/issues.ts` (`topIssues`), `src/mcp.ts`
**Branch:** `feat/agents-peaks-leaks-mcp`, stacked on PR #10 (Checkup)

## Problem

Active agents shows one row per transcript: it does not say which sessions are subagents, or what model each worker runs. Tokai counts agents running now, but not how many ran at the same time earlier. The leak flags look only at sessions active now, so a past loop or a heavy reader never shows up. Other agents cannot ask Tokai for the banked resets it already reads.

## Solution

1. **Subagent tree** (`history/agents.rs`). Claude Code: each active row lists the transcripts in `<session>/subagents/agent-*.jsonl` with the name from the `.meta.json` file, the model and last event from a 64 KB tail probe (newest 12 files probed, the rest counted). Codex: `session_meta.source.subagent.thread_spawn.parent_thread_id` marks a child; a child row names its parent, and the parent row lists its active children. The UI shows an "N agents" chip that opens the list.
2. **Active-agent peaks.** The Claude and Codex history readers already stream every new line. Each file cursor gains a small `SessionStats` record: 15-minute slots with a turn, first and last event, cost-weighted tokens, peak context, and the leak counts. A session counts as active for 30 minutes after a turn (Token Furnace's rule). `get_usage_history` returns the number of active sessions per slot; Analytics → Live draws the daily peak and names the highest one in the range.
3. **Leak ranking over history.** The same records give each session's leak counts over its whole life. Rust flags sessions with the Token Furnace thresholds (late compaction above the context target, caller reads ≥ 100, wakeups ≥ 50, ≥ 200 turns per prompt) and returns them with their share of the range's weighted tokens. Checkup groups them per tool and leak, ranks by share, and copies a fix prompt that lists the transcripts.
4. **Read-only MCP tool.** `tokai --mcp` serves MCP over stdio (JSON-RPC, one message per line) instead of opening the window. One tool, `banked_resets`, runs the existing Claude and Codex collectors and returns each tool's reset grants. It never redeems a reset.

## Boundaries

- Read-only: no new writes outside Tokai's cache folder. The history index version bumps once, so the first refresh after the update reads the range again.
- Message text is classified and dropped, as in PRD-002. Only paths, ids, project folders and counts leave the reader.
- Claude subagent transcripts stay out of the peak count (they belong to their parent session); Codex children count, as in Token Furnace.

## Acceptance criteria

- [x] Active Claude rows list their subagents with name and model; Codex child rows name their parent and parent rows list active children. Rust tests cover both readers.
- [x] Analytics → Live shows daily active-agent peaks and the range's highest peak; a Rust test covers the 30-minute rule and overlapping sessions.
- [x] Checkup ranks history leaks by token share with a fix prompt; Rust tests cover the flags and the incremental (appended-lines) counts.
- [x] `tokai --mcp` answers `initialize`, `tools/list` and `tools/call banked_resets`; unknown methods and bad JSON get JSON-RPC errors. Rust tests cover the dispatcher; a real stdio run is recorded.
- [x] `npm run check`, `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test` pass; the new UI is checked in the browser preview.

## Progress log

- 2026-12-08: PRD written; branch opened.
- 2026-12-08: Done. Local verification: `npm run check` exit 0 (new `insights.check.ts`: daily peaks, leak grouping and ranking); `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` clean; `cargo test` 193 passed (new: 2 subagent, 3 stats, 1 Codex appended-read stats, 2 MCP dispatcher tests). Read-only probes on the real machine with a temporary cache folder: 7 days of history gave a peak of 34 sessions at once and 121 flagged sessions (top: a Codex session with 1,784 caller reads over 2,759 turns); a real stdio `tokai --mcp` run answered initialize, tools/list, a parse error and tools/call (Claude Code 4 resets, Codex 2). Browser preview: subagent chip and list, Codex "Subagent" badge, Agent peaks chart, leak ranking and its copied prompt checked by hand.
- Cost: the index version bump reads the range again once. Cold 7-day scan in a debug build went from 156 s (old line filters) to 268 s with the leak lines; a warm refresh takes 0.48 s.
- Not verified: the native window, and Claude subagent listing on a live session (no active session had workers during the probe; covered by a temp-folder test).

