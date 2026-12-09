import type { Checkup, ConfigCheck } from "../lib/types";

const row = (
  tool: "claude" | "codex",
  id: string,
  name: string,
  value: string,
  target: string,
  ok: boolean,
  detail: string,
): ConfigCheck => ({
  id,
  tool,
  name,
  value,
  target,
  ok,
  detail,
  repair: id.includes("memory") ? null : id,
  file: tool === "claude" ? "~/.claude/settings.json" : "~/.codex/config.toml",
});

const CHECKS: ConfigCheck[] = [
  row(
    "claude",
    "claude-context",
    "Auto-compact window",
    "unset (model max)",
    "at most 400k",
    false,
    'autoCompactWindow is unset: compaction waits for the model window (about 1M on 1M models). Set "autoCompactWindow": 400000.',
  ),
  row(
    "claude",
    "claude-workers",
    "Concurrent subagents",
    "3",
    "at most 3",
    true,
    "CLAUDE_CODE_MAX_CONCURRENT_SUBAGENTS is 3 (from settings.json): ok.",
  ),
  row(
    "claude",
    "claude-depth",
    "Subagent nesting depth",
    "unset",
    "at most 1",
    false,
    "CLAUDE_CODE_MAX_SUBAGENT_SPAWN_DEPTH is unset: set it to at most 1.",
  ),
  row(
    "claude",
    "claude-tools",
    "Parallel tool calls",
    "4",
    "at most 4",
    true,
    "CLAUDE_CODE_MAX_TOOL_USE_CONCURRENCY is 4 (from settings.json): ok.",
  ),
  row(
    "claude",
    "claude-model",
    "Worker model",
    "sonnet",
    "pinned",
    true,
    "CLAUDE_CODE_SUBAGENT_MODEL is sonnet (from settings.json): ok.",
  ),
  row(
    "claude",
    "claude-memory:~/.claude/projects/storefront/memory/MEMORY.md",
    "Memory index",
    "246 lines",
    "at most 200 lines",
    false,
    "~/.claude/projects/storefront/memory/MEMORY.md has 246 lines: lines after 200 are not loaded, so those memories are invisible. Shorten it and move detail into topic files.",
  ),
  row(
    "codex",
    "codex-workers",
    "Concurrent subagents",
    "8",
    "at most 3",
    false,
    "agents.max_concurrent_threads_per_session is 8 (from config.toml): use 3.",
  ),
  row(
    "codex",
    "codex-depth",
    "Agent nesting depth",
    "1",
    "at most 1",
    true,
    "agents.max_depth is 1 (from config.toml): ok.",
  ),
  row(
    "codex",
    "codex-effort",
    "Worker reasoning",
    "medium",
    "low or medium",
    true,
    "agents.default_subagent_reasoning_effort is medium: ok.",
  ),
  row(
    "codex",
    "codex-context",
    "Auto-compact limit",
    "300k",
    "at most 300k",
    true,
    "model_auto_compact_token_limit is 300k: ok.",
  ),
];

/** Browser-preview checkup only (never inside the app). */
export function sampleCheckup(): Checkup {
  return {
    checks: CHECKS,
    repairs: [
      {
        id: "claude-context",
        tool: "claude",
        label: "Context limit: 400k tokens",
        detail: "Sets autoCompactWindow, and the saved CLAUDE_CODE_AUTO_COMPACT_WINDOW if there is one.",
      },
      {
        id: "claude-depth",
        tool: "claude",
        label: "Subagent nesting depth: at most 1",
        detail: "Some versions reject this setting or stop spawning subagents; check after an upgrade.",
      },
      {
        id: "codex-workers",
        tool: "codex",
        label: "Concurrent subagents: at most 3",
        detail: "An existing lower limit stays.",
      },
    ],
    errors: [],
  };
}
