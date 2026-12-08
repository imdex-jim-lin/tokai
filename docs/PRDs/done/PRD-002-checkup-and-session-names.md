# PRD-002: Checkup, Auto Fix and session names

**Status:** DONE
**Owner:** João (agent: Claude Code)
**Source:** Token Furnace (`~/projects/token-furnace`): `core/analyze/config-checks.ts`, `issues.ts`, `flags.ts`, `sources/agent-source.ts`, `setup/agents.ts` (`runFixConfig`), PRD-023/025 (session names)
**Branch:** `feat/checkup-and-session-names`, stacked on PR #9 (quality guardrails)

## Problem

Tokai shows where tokens go, but not which settings and habits waste them. Codex sessions show a raw prompt excerpt instead of their own name, and no session can be renamed.

## Solution

1. **Checkup tab** (Analytics → Checkup). Rust `get_checkup` reads Claude Code `settings.json` (plus process env) and Codex `config.toml`, and judges each setting against Token Furnace's targets: compact window (Claude 400k, Codex 300k), concurrent subagents ≤ 3, nesting depth ≤ 1, pinned worker model (Claude), worker reasoning low/medium (Codex), tool concurrency ≤ 4 (Claude), and `MEMORY.md` indexes ≤ 200 lines. Each row has a "Copy fix prompt" button.
2. **Three more session leak flags** on Active agents (and listed in Checkup): caller reads ≥ 100, wakeups ≥ 50, ≥ 200 turns per human prompt. Counted over the same bounded 4 MB tail read the card already does.
3. **Auto Fix** in Checkup: a checklist of the repairs that would change a file, all checked by default. "Back up and apply" copies each changed file to `<file>.tokai-backup[.n]` first, then writes. Claude JSON keeps key order; Codex TOML keeps comments and layout (`toml_edit`). Existing lower caps and pinned values stay. An unreadable or unsupported file is left unchanged with an error.
4. **Session names**: Codex `session_index.jsonl` `thread_name` and Claude `custom-title` (`/rename`) win over the prompt excerpt. A Rename control on each Active agents row stores a local name in `localStorage` (`tokai.sessionNames.v1`); clearing it restores the tool's name.

## Boundaries

- Tokai still never touches credentials. Auto Fix writes only `settings.json` and `config.toml`, only on an explicit click, always after a backup.
- Repairs live in `src-tauri/src/checkup/`, outside `providers/` (which stays read-only).

## Acceptance criteria

- [x] Checkup tab lists the Claude and Codex checks for installed tools, with value, target and status; failing rows copy a fix prompt.
- [x] Active agents flags caller reads, wakeups and loops with the Token Furnace thresholds; unit tests cover the read and prompt classifiers.
- [x] Auto Fix applies only the checked repairs, backs up first, keeps unrelated settings, comments and key order; Rust tests cover JSON, TOML, lower-cap preservation, backup naming and invalid files.
- [x] Codex and Claude native names show on Active agents; rename persists across reloads and clears back.
- [x] `npm run check` and `cargo test` / `cargo clippy` pass locally; the Checkup tab is checked visually in the browser preview.

## Progress log

- 2026-12-08: PRD written; branch opened.
- 2026-12-08: Done. Local verification: `npm run check` exit 0 (17 unit checks incl. new `sessionNames.check.ts` and leak-flag edges); `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` clean; `cargo test` 185 passed (8 Checkup/Auto Fix tests, 4 leak-count tests, 1 Codex thread-name test). Read-only probes on the real machine: leak counts read from live Claude transcripts (e.g. 181 reads / 245 turns / 10 prompts in one session); Checkup judged the real `settings.json` and `config.toml` (10 checks, all ok, no pending repairs). Browser preview: Checkup tab, Auto Fix checklist (untick + apply + result), Caller reads chip, Rename (Enter saves, Escape keeps, empty restores) checked by hand.
- Not verified: Auto Fix writing a real user's files inside the native app (covered by tests on temp files only), and the native window (debug binary needs the appindicator workaround).
