# PRD-001 — Code Quality & Architectural Guardrails

**Status:** DONE (2026-12-08)
**Priority:** P2 — Prevents god files, SRP/DRY/KISS/YAGNI regressions, and unguarded CI gaps across Rust and SolidJS.
**Complexity:** 7 (HIGH); risk override: none
**Owner:** João
**Depends on:** None

## Context

Tokai spans a Rust/Tauri backend (`src-tauri/src/`) and a SolidJS/TypeScript frontend (`src/`), with strict architectural rules documented in `AGENTS.md` and `CONTRIBUTING.md`. Inspecting the repository at commit `f81d9b8` exposes concrete guardrail gaps:

- **No frontend static analysis, dead-code, duplication, or size enforcement (`package.json`, `tsconfig.json`, `src/`):**
  - TypeScript enforces `strict`, `noUnusedLocals`, and `noUnusedParameters`, but there is no linter (`biome`/`eslint`) for SolidJS hazards, complexity, nesting depth, or function/file length; no unused-export/file/dependency detector (`knip`); and no cross-file copy-paste check (`jscpd`).
  - God files and large view functions have already accumulated: `src/features/analytics/AnalyticsView.tsx` (824 lines; 348-line `AnalyticsView`), `src/components/QuickPanel.tsx` (721 lines; 607-line `QuickPanel`), `src/features/analytics/LiveView.tsx` (457 lines; `BurnGauge` 116 lines, `WeeklyQuota` 145 lines, `ActiveAgents` 110 lines), `src/styles/analytics.css` (1,253 lines), and `src/styles/panel.css` (1,080 lines).
- **Broken and unwired `check:burn` script (`package.json:14`, `.github/workflows/ci.yml`):**
  - `npm run check:burn` executes `node src/lib/burn.check.ts`, which is not run in CI and fails locally on Node `v20.19.6` (`ERR_UNKNOWN_FILE_EXTENSION: Unknown file extension ".ts"`), conflicting with `CONTRIBUTING.md`'s documented Node 20+ requirement.
- **Unconfigured Rust complexity, safety, and dead-dependency lints (`src-tauri/Cargo.toml`, `.github/workflows/ci.yml`):**
  - `src-tauri/Cargo.toml` has no `[lints.rust]` or `[lints.clippy]` tables and no `clippy.toml` thresholds. CI runs only default `cargo clippy --all-targets -- -D warnings` on Linux and does not run `cargo-machete` for unused crates.
  - A dry run of stricter lints against `--lib --bins` reports only 9 warnings: 7 `clippy::too_many_lines` (>100 lines) in `src-tauri/src/alerts.rs:113` (`evaluate`, 104 lines), `src-tauri/src/providers/claude/map.rs:68` (`bundle_from_windows`, 196 lines), `src-tauri/src/providers/codex/map.rs:306` (`bundle_from_codex`, 151 lines), `src-tauri/src/providers/cursor/map.rs:17` (`bundle_from_cursor`, 153 lines), `src-tauri/src/providers/history/sessions.rs:315` (`codex_session`, 105 lines), `src-tauri/src/providers/mod.rs:271` (`merge_bundles`, 159 lines), and `src-tauri/src/lib.rs:36` (`run`, 136 lines), plus 2 `clippy::expect_used` in `src-tauri/src/lib.rs:40,89`.
  - Largest production Rust modules (excluding `#[cfg(test)]`): `src-tauri/src/providers/cursor/map.rs` (594 prod lines), `src-tauri/src/providers/claude/oauth.rs` (530), `src-tauri/src/providers/history/sessions.rs` (507), and `src-tauri/src/window.rs` (503).
- **Unenforced `AGENTS.md` architectural invariants:**
  - `read_only_tests` in `src-tauri/src/providers/mod.rs:480-499` protects provider sign-ins from token mutations, but nothing checks for raw `env::var("HOME")` / `env::var("USERPROFILE")` outside `providers/paths.rs`, spawning a `sqlite3` binary instead of `rusqlite`, new hardcoded `#hex` colors outside theme tokens (`src/styles/analytics.css` and `src/styles/panel.css` already have legacy brand/series/heatmap literals), `src/mocks/` imports leaking into UI components outside `src/lib/{usage,history,sessions}.ts` and `src/mocks/`, or unannotated `#![allow(...)]` / `#[allow(dead_code)]` / `biome-ignore` markers.

## Solution

Establish automated, fast, zero-bypass static gates covering SRP, KISS, DRY, YAGNI, SolidJS/Rust anti-patterns, and Tokai's `AGENTS.md` architecture rules, wired into a single local command (`npm run check`) and a dedicated CI `quality` job.

| Principle / Rule | Guardrail Tool | Config / Policy | Threshold / Invariant |
|---|---|---|---|
| **SRP & Anti-God-File** | Clippy + Biome + `check-arch.mjs` | `src-tauri/Cargo.toml`, `src-tauri/clippy.toml`, `biome.json`, `scripts/size-ratchet.json` | Rust prod fn ≤ 100 lines; TS/TSX fn ≤ 80 lines (`noExcessiveLinesPerFunction`); new TS/Rust-prod files ≤ 350 lines, CSS ≤ 500 lines; pre-existing larger files locked via shrink-only ratchet |
| **KISS (Complexity & Nesting)** | Clippy + Biome | `src-tauri/clippy.toml`, `biome.json` | Rust `cognitive_complexity` ≤ 15, params ≤ 6, struct bools ≤ 3; TS `noExcessiveCognitiveComplexity` ≤ 15, `noUselessElse`, consistent formatting across TS/TSX/CSS/JSON |
| **DRY (Cross-File Duplication)** | `jscpd` | `.jscpd.json` | Scan `src/` (excluding `src/mocks/`) and non-test `src-tauri/src/`; `minLines: 8`, `minTokens: 70`, `threshold: 3` (tightened to baseline if lower) |
| **YAGNI (Dead Code & Unused Deps)** | `rustc` + `knip` + `cargo-machete` | `src-tauri/Cargo.toml`, `knip.json`, `.github/workflows/ci.yml` | Fail on unused files, exports, types, npm packages, Cargo crates, `dead_code`, `unused_imports`, `todo`, `unimplemented`, `dbg_macro` |
| **SolidJS & Rust Anti-Patterns** | Biome (`solid` + `types` domains) + Clippy | `biome.json`, `src-tauri/Cargo.toml` | `noSolidDestructuredProps`, `useSolidForComponent`, `noReactSpecificProps`, `noExplicitAny`, `useImportType`, `noUnusedVariables`, `noUnusedImports`, `noFloatingPromises`; Rust `unwrap_used`, `expect_used`, `panic` (allowed in tests via `clippy.toml`), `large_enum_variant`, `type_complexity`, `redundant_clone`, `needless_pass_by_value` |
| **Tokai Architecture Rules** | `scripts/check-arch.mjs` | `scripts/check-arch.mjs`, `scripts/size-ratchet.json` | Ban `env::var("HOME"\|"USERPROFILE")` outside `paths.rs`, `Command::new("sqlite3")`, new `#hex` outside tokens/themes/allowlist, `src/mocks/` imports outside `src/lib/{usage,history,sessions}.ts` & `src/mocks/`, unjustified suppression markers |

### Architecture & Execution Flow

```mermaid
flowchart LR
  Dev["Developer PR / Local Check"] --> Local["npm run check (Node 20+)"]
  Local --> TS["tsc --noEmit (. & node)"]
  Local --> Lint["Biome check (TS/TSX/CSS/JSON + Solid + SRP/KISS)"]
  Local --> Dead["Knip (Dead Code & Deps)"]
  Local --> Dup["jscpd (TS + Rust DRY)"]
  Local --> Arch["check-arch.mjs (Size Ratchet + Hex + Mocks + Paths)"]
  Local --> Burn["tsx src/lib/burn.check.ts"]
  Local --> Build["vite build"]
  Dev --> CI["GitHub Actions CI"]
  CI --> QualityJob["quality job (ubuntu-latest): npm run check + cargo-machete"]
  CI --> RustMatrix["check matrix (Linux -D warnings / macOS / Windows): fmt + clippy + cargo test"]
```

### Detailed Design

1. **Rust Lint & Helper Extraction (`src-tauri/Cargo.toml`, `src-tauri/clippy.toml`):**
   - Configure `[lints.rust]` (`dead_code = "deny"`, `unused_imports = "deny"`, `unused_variables = "deny"`, `unreachable_pub = "warn"`) and `[lints.clippy]` (`too_many_lines`, `cognitive_complexity`, `too_many_arguments`, `struct_excessive_bools`, `fn_params_excessive_bools`, `large_enum_variant`, `type_complexity`, `redundant_clone`, `needless_pass_by_value`, `todo`, `unimplemented`, `dbg_macro`, `unwrap_used`, `expect_used`, `panic` as `"warn"`, promoted to errors by CI's `-D warnings` on Linux).
   - Add `src-tauri/clippy.toml` setting `too-many-lines-threshold = 100`, `cognitive-complexity-threshold = 15`, `too-many-arguments-threshold = 6`, `max-struct-bools = 3`, `allow-expect-in-tests = true`, `allow-unwrap-in-tests = true`, and `allow-panic-in-tests = true`.
   - Split the 7 functions flagged by `too_many_lines` into cohesive private helpers (`alerts::evaluate`, `claude::map::bundle_from_windows`, `codex::map::bundle_from_codex`, `cursor::map::bundle_from_cursor`, `history::sessions::codex_session`, `providers::merge_bundles`, and `lib::run`), replace `app.default_window_icon().expect(...)` in `src-tauri/src/lib.rs:89` with graceful error propagation (`ok_or_else`), and place a narrowly scoped `#[allow(clippy::expect_used)]` with a rationale comment only on the `tauri::Builder::run` entry-point call in `src-tauri/src/lib.rs:185-186`. Add zero `#[allow(clippy::too_many_lines)]` attributes.

2. **Frontend Static Analysis (Biome v2), Knip, jscpd & `check:burn` (`package.json`, `biome.json`, `knip.json`, `.jscpd.json`):**
   - Add `@biomejs/biome`, `knip`, `jscpd`, and `tsx` to `devDependencies`.
   - Update `"check:burn"` to `"tsx src/lib/burn.check.ts"` so it passes on Node 20+ and Node 22 identically.
   - Configure `biome.json` (`domains.solid = "all"`, `domains.types = "recommended"`) for `biome check .` across TS/TSX/CSS/JSON formatting, import sorting, SolidJS domain rules (`noSolidDestructuredProps`, `useSolidForComponent`, `noReactSpecificProps`), type-aware `noFloatingPromises`, `noExplicitAny`, `useImportType`, `noUnusedVariables`, `noUnusedImports`, `noUselessElse`, `noExcessiveCognitiveComplexity` (`maxAllowedComplexity: 15`), and `noExcessiveLinesPerFunction` (`maxLines: 80`). Add one explicit `overrides` block for the 8 pre-existing >80-line TS/TSX component files (`App.tsx`, `QuickPanel.tsx`, `UsageCards.tsx`, `AnalyticsView.tsx`, `LiveView.tsx`, `SourcesPane.tsx`, `NotificationsSection.tsx`, `SettingsPane.tsx`) relaxing only `noExcessiveLinesPerFunction`, paired with `scripts/size-ratchet.json` so none of those 8 files can grow.
   - Configure `knip.json` covering `src/index.tsx`, `src/lib/burn.check.ts`, `scripts/*.mjs`, `vite.config.ts` and failing on unused files, exports, types, or npm dependencies.
   - Configure `.jscpd.json` across `src/` (ignoring `src/mocks/**`, `src/themes/**`) and `src-tauri/src/` (ignoring test code blocks / test-only duplication), with `minLines: 8`, `minTokens: 70`, and `threshold: 3` (lowered to actual measured baseline if smaller).

3. **Tokai Architecture Guard (`scripts/check-arch.mjs`, `scripts/size-ratchet.json`, `scripts/check-arch.test.mjs`):**
   - Implement a zero-dependency Node ESM script checking:
     - **File-size ratchet:** New `.ts`/`.tsx`/`.mjs` files and Rust production sections (lines before `#[cfg(test)]`) ≤ 350 lines; new `.css` files ≤ 500 lines. Pre-existing files above those caps are listed with exact current line counts in `scripts/size-ratchet.json`; growing above the cap fails, and a stale entry whose current count is lower than its recorded cap warns/fails so ratchets tighten monotonically.
     - **CSS/UI theme-token guard:** Reject new raw `#RGB`/`#RRGGBB`/`#RRGGBBAA` hex colors in `src/` outside `src/styles/tokens.css`, `src/themes/**`, `src/mocks/**`, `src/lib/theme.ts` fallback definitions, and an explicit ceiling count matching existing legacy colors in `src/styles/analytics.css` and `src/styles/panel.css`.
     - **Boundary & suppression guard:** Reject `env::var("HOME")`, `env::var("USERPROFILE")`, or `env::var_os("HOME"|"USERPROFILE")` outside `src-tauri/src/providers/paths.rs`; reject `Command::new("sqlite3")` anywhere in `src-tauri/src/`; reject `src/mocks/` imports outside `src/lib/{usage,history,sessions}.ts` and `src/mocks/`; and reject `#![allow(...)]`, `#[allow(dead_code)]`, `#[allow(clippy::too_many_lines)]`, or `biome-ignore` without an inline justification comment (`// JUSTIFIED:` or `: <reason>`).
   - Cover each failure mode and passing baseline in `scripts/check-arch.test.mjs` using `node:test` against temporary fixture directories.

4. **CI & Developer Entry Points (`package.json`, `.github/workflows/ci.yml`, `CONTRIBUTING.md`):**
   - Add `"lint"` (`"biome check ."`), `"check:dead-code"`, `"check:dup"`, `"check:arch"`, and `"check"` (`tsc` both configs, `lint`, `check:dead-code`, `check:dup`, `check:arch`, `check:burn`, `build`) to `package.json`.
   - Add a lightweight `quality` job on `ubuntu-latest` (without WebKitGTK apt packages) in `.github/workflows/ci.yml` running `npm run check` and `cargo-machete`, alongside the existing 3-OS `check` matrix.
   - Update `CONTRIBUTING.md`'s "Before a pull request" commands to use `npm run check`.

### Risks & Mitigations

- **Test-only `.unwrap()` / `.expect()` noise in Rust:** Enabling `unwrap_used`/`expect_used`/`panic` globally would break existing `#[cfg(test)]` modules; mitigate by setting `allow-unwrap-in-tests = true`, `allow-expect-in-tests = true`, and `allow-panic-in-tests = true` in `src-tauri/clippy.toml` and verifying `cargo clippy --all-targets -- -D warnings` passes on all unit tests.
- **Biome Solid domain / formatting noise on existing files:** Running `biome check .` for the first time across existing TS/TSX/CSS/JSON files may surface formatting diffs or complexity spikes in grandfathered components; mitigate by applying clean formatting in Phase 2 and keeping any `noExcessiveLinesPerFunction` override strictly scoped to the 8 named pre-existing oversized files in `biome.json`.
- **Stale size ratchets or jscpd noise in Rust `#[cfg(test)]`:** Rust tests repeat fixture builders; mitigate by splitting test-only regions cleanly in `check-arch.mjs` and filtering test files/test blocks or setting `jscpd` exclusions transparently only for test-only fixtures while keeping production code covered.

## Non-Goals

- Refactoring pre-existing oversized SolidJS components (`QuickPanel.tsx`, `AnalyticsView.tsx`, `LiveView.tsx`) or splitting existing CSS stylesheets (`analytics.css`, `panel.css`) — locked against growth by `scripts/size-ratchet.json` and deferred to a follow-up refactor PRD.
- Adding Playwright/browser E2E suites or visual screenshot diffing.
- Installing automatic git hooks (`husky` / `lint-staged`) during `npm install`.
- Turning Clippy warnings into build-failing errors on macOS and Windows CI legs before those targets have been audited separately.

## Acceptance Criteria

- [x] AC-1 [local]: Rust crate compiles cleanly under strict complexity, safety, and dead-code Clippy lints with zero function-length suppressions — proof: `cd src-tauri && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test` — Evidence: 2026-12-08, on `upstream/main` 701df8a + Phase 1: fmt clean, clippy `-D warnings` clean, `cargo test` 172 passed; native debug launch reaches tray, `show_panel`, placement and focus-hide.
- [x] AC-2 [local]: Frontend passes Biome check (SolidJS domain + TypeScript/CSS lint & format), Knip dead-code audit, plus jscpd duplication gate with zero errors — proof: `npm run lint && npm run check:dead-code && npm run check:dup` — Evidence: 2026-12-08, Node 20.19.6: Biome 73 files clean, Knip clean, jscpd 0.67% (threshold 1%). Red check: a 92-line function fails Biome, an unused file fails Knip.
- [x] AC-3 [local]: Architecture guard catches size-ratchet growth, hardcoded theme hex leaks, mock-import leaks, plus banned Rust path/sqlite/suppression patterns — proof: `node --test scripts/check-arch.test.mjs && npm run check:arch` — Evidence: 2026-12-08: 10/10 tests pass, `check:arch` ok; a planted `#ff0000` in a component fails it.
- [x] AC-4 [local]: Unified local quality command runs typecheck, linters, burn math check, plus production Vite build cleanly on Node 20+ — proof: `npm run check` — Evidence: 2026-12-08, Node 20.19.6: exit 0; `check:unit` runs all 6 `src/lib/*.check.ts` (burn included) plus the arch tests, 16/16 pass; Vite build ok.
- [x] AC-5 [shared]: GitHub Actions CI enforces the quality job (Biome, Knip, jscpd, arch guard, burn check, cargo-machete) alongside the 3-OS Rust check matrix on a pull request — proof: GitHub Actions `CI` workflow green on PR — Evidence: 2026-12-08, local run of the job's steps on Node 20.19.6 (`npm ci`, `npm run check`, `cargo machete`): all exit 0. GitHub Actions run 48155473650 on rsaz/tokai#9 at 237b451: `quality` (19s, check-arch ok, 16 unit checks, `cargo machete` clean), `ubuntu-latest`, `macos-latest`, `windows-latest` and `secret scan` all pass.

## Integration Ledger

| Capability | Reachable consumer/trigger | Replaces / disposition | Evidence |
|---|---|---|---|
| Rust lint & complexity gate | `cargo clippy` (local + `.github/workflows/ci.yml` Rust lint step) → `src-tauri/Cargo.toml`, `src-tauri/clippy.toml` | Replaces default Clippy-only configuration | AC-1 |
| Frontend static analysis, formatting, dead-code & DRY gates | `npm run check` / CI `quality` job → `biome.json`, `knip.json`, `.jscpd.json` | New gates (no prior frontend linter, formatter, dead-code, or duplication check) | AC-2, AC-4 |
| Tokai architectural & size-ratchet gate | `npm run check:arch` / CI `quality` job → `scripts/check-arch.mjs`, `scripts/size-ratchet.json` | Complements `read_only_tests` in `src-tauri/src/providers/mod.rs:480-499` | AC-3, AC-4 |
| Burn math self-check | `npm run check:burn` / CI `quality` job → `src/lib/burn.check.ts` via `tsx` | Replaces Node-22.18-only `node src/lib/burn.check.ts` | AC-4, AC-5 |
| CI quality pipeline | PR / `main` push → `.github/workflows/ci.yml` (`quality` job + `check` matrix) | Extends existing 3-OS `check` workflow | AC-5 |

## Decisions

- 2026-12-08 (João): Chose Biome v2 (`@biomejs/biome`) over ESLint for frontend linting and formatting (single Rust binary, built-in TS/TSX/CSS formatting, `solid` domain, and cognitive-complexity/function-length rules), accepting the trade-off of not having `eslint-plugin-solid`'s `solid/reactivity` or dedicated `max-params` rules.

## Execution Phases

#### Phase 1: Rust Clippy, Complexity & Dead-Code Guardrails

**Status:** DONE (2026-12-08)

**Notes (measured on upstream/main 701df8a, not f81d9b8):**
- The lints found 208 `unreachable_pub` items and ~38 other warnings, not 9. `cargo clippy --fix` narrowed the visibility to `pub(crate)`/`pub(super)` and removed 7 redundant clones.
- `lib::run` ends with `if let Err(err) = ... { eprintln!; exit(1) }` instead of `expect`, so no `expect_used` allow is needed.
- Three allows carry a native `reason = "..."`: `needless_pass_by_value` on `commands.rs` (Tauri commands receive owned arguments), `struct_excessive_bools` on `AlertSettings` (the saved `alerts.json` schema), `fn_params_excessive_bools` on `window::focus_action` (a pure truth table). Zero `too_many_lines` allows.
**Files:** `src-tauri/Cargo.toml`, `src-tauri/clippy.toml`, `src-tauri/src/lib.rs`, `src-tauri/src/alerts.rs`, `src-tauri/src/providers/mod.rs`, `src-tauri/src/providers/claude/map.rs`, `src-tauri/src/providers/codex/map.rs`, `src-tauri/src/providers/cursor/map.rs`, `src-tauri/src/providers/history/sessions.rs`
**Implementation:**
1. Add `[lints.rust]` (`dead_code`, `unused_imports`, `unused_variables` denied; `unreachable_pub` warned) and `[lints.clippy]` complexity, safety, and hygiene lints to `src-tauri/Cargo.toml`.
2. Create `src-tauri/clippy.toml` configuring thresholds (`too-many-lines-threshold = 100`, `cognitive-complexity-threshold = 15`, `too-many-arguments-threshold = 6`, `max-struct-bools = 3`) and enabling `allow-expect-in-tests`, `allow-unwrap-in-tests`, and `allow-panic-in-tests`.
3. Extract focused private helper functions for the 7 >100-line Rust functions (`lib::run`, `alerts::evaluate`, `providers::merge_bundles`, `claude::map::bundle_from_windows`, `codex::map::bundle_from_codex`, `cursor::map::bundle_from_cursor`, `history::sessions::codex_session`) without changing external behavior or adding `too_many_lines` suppressions.
4. Replace `app.default_window_icon().expect(...)` in `src-tauri/src/lib.rs:89` with `ok_or_else`, and keep a single commented `#[allow(clippy::expect_used)]` on the Tauri runtime entry call (`src-tauri/src/lib.rs:185-186`).

- [x] Rust crate passes `cargo fmt --check`, strict `cargo clippy --all-targets -- -D warnings`, plus `cargo test` with zero function-length suppressions — proof: `cd src-tauri && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test` — covers AC-1.

#### Phase 2: Frontend Biome v2, Knip, jscpd & Architecture Guard

**Status:** DONE (2026-12-08)

**Notes:**
- Biome 2.6.10, `lineWidth: 120` (the smallest reformat of the three widths measured: 100, 110, 120). JSON uses `expand: "always"`, so `scripts/set-version.mjs` output (`JSON.stringify`) stays lint-clean. Markdown, SVG assets and `site/` are outside Biome.
- Biome counts function lines differently from `wc`: only 5 files exceed 80 lines (`App`, `QuickPanel`, `UsageCards`, `AnalyticsView`, `NotificationsSection`). Each has its own override locked at its current worst function (lines and cognitive complexity), so it can shrink but not grow.
- Recommended Biome rules also flagged legacy components: 40 a11y, 22 non-null assertions, 15 CSS specificity. They are off only in the 5 legacy component files and in `analytics.css`/`panel.css`. That is follow-up refactor work (Non-Goals).
- Fixed: `history.columns` (complexity 24, split into hour and day helpers), 2 optional chains, a `forEach` callback return, a duplicate `height` in `analytics.css`. Three `biome-ignore` lines carry reasons (reduced-motion `!important` twice, ThemePicker `role="radio"` tiles).
- Knip removed dead code: `showPanel`, `hideMainWindow`, `ShiftArrowIcon`, `RangeId`, and the unused npm package `@tauri-apps/plugin-global-shortcut` (the Rust plugin stays). `ignoreExportsUsedInFile` keeps the IPC types in `types.ts` exported.
- jscpd baseline 0.67%, so the threshold is 1%.
- `check:unit` runs every `src/lib/*.check.ts` with `node --import tsx --test`, not only the burn check. `check:burn` now uses `tsx` and runs on Node 20.
- `check-arch.mjs` requires `reason = "..."` on every Rust `#[allow]`/`#[expect]`, not only the three listed patterns. All current ones already comply.
**Files:** `package.json`, `package-lock.json`, `biome.json`, `knip.json`, `.jscpd.json`, `scripts/check-arch.mjs`, `scripts/size-ratchet.json`, `scripts/check-arch.test.mjs`, plus targeted dead-code or Biome cleanups in `src/`
**Implementation:**
1. Install `@biomejs/biome`, `knip`, `jscpd`, and `tsx` as `devDependencies`; update `"check:burn"` to `"tsx src/lib/burn.check.ts"` and add `"lint": "biome check ."`, `"check:dead-code"`, `"check:dup"`, `"check:arch"`, and `"check"` scripts in `package.json`.
2. Add `biome.json` enabling `domains.solid = "all"` and `domains.types = "recommended"`, TS/TSX/CSS/JSON formatting, `noExplicitAny`, `useImportType`, `noUnusedVariables`, `noUnusedImports`, `noUselessElse`, `noExcessiveCognitiveComplexity` (`maxAllowedComplexity: 15`), and `noExcessiveLinesPerFunction` (`maxLines: 80`), with one scoped `overrides` block relaxing `noExcessiveLinesPerFunction` only for the 8 pre-existing oversized component files.
3. Add `knip.json` and `.jscpd.json` calibrated to `src/` and non-test `src-tauri/src/`, fixing any real dead code or Biome lint defects surfaced in `src/`.
4. Implement `scripts/check-arch.mjs`, `scripts/size-ratchet.json`, and `scripts/check-arch.test.mjs` to enforce file-size ratchets, CSS theme-token compliance, `src/mocks/` isolation, banned `HOME`/`USERPROFILE`/`sqlite3` usage, and justified-only suppression markers (`#![allow(...)]`, `#[allow(dead_code)]`, `#[allow(clippy::too_many_lines)]`, `biome-ignore`).

- [x] Frontend Biome check, dead-code, duplication, architecture guard, plus unified `npm run check` pass on Node 20+ — proof: `node --test scripts/check-arch.test.mjs && npm run check` — covers AC-2, AC-3, AC-4.

#### Phase 3: CI Pipeline Integration & Contributor Docs

**Status:** DONE (2026-12-08)

**Notes:**
- The `quality` job runs on Node 20 (the lowest supported) and installs `cargo-machete` with `taiki-e/install-action` (prebuilt). `cargo-machete` 0.10.1 does not compile on Rust 1.96. Locally, 0.9.x reports no unused crates.
- `dead_code`, `unused_imports` and `unused_variables` are `warn`, not `deny`. With `deny`, they would fail macOS and Windows builds (release included) on platform-gated code, against the Non-Goal. Linux CI still fails on them through `-D warnings`. Red check: a planted unused function fails `cargo clippy --all-targets -- -D warnings`.
**Files:** `.github/workflows/ci.yml`, `CONTRIBUTING.md`
**Implementation:**
1. Add a `quality` job to `.github/workflows/ci.yml` running on `ubuntu-latest` (`npm ci`, `npm run check`, and `cargo-machete` check on `src-tauri`) in parallel with the 3-OS `check` matrix.
2. Verify `check` matrix continues running `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` (Linux), and `cargo test`.
3. Update `CONTRIBUTING.md` pre-PR verification commands to run `npm run check` alongside the Rust check commands.

- [x] Pull request CI runs the `quality` job alongside the 3-OS Rust check matrix and passes — proof: GitHub Actions `CI` workflow green on PR — covers AC-5.
