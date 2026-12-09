import type { ActiveSession } from "./types";

/**
 * Warning flags for the Active agents card, ported from Token Furnace
 * (`core/analyze/flags.ts`). Pure, with type-only imports, so
 * `node src/lib/sessionFlags.check.ts` can check it.
 */

/**
 * Context size worth compacting at, per tool. These are Token Furnace's
 * targets, not model limits: every turn re-reads the whole context, so a turn
 * at 500k costs about five times a turn at 100k. Cursor reports no sessions.
 */
export const CONTEXT_TARGET: Partial<Record<ActiveSession["source"], number>> = {
  claude: 400_000,
  codex: 300_000,
  opencode: 128_000,
  agy: 256_000,
};

/** A session older than this is carrying many unrelated tasks. */
export const LONG_LIVED_HOURS = 12;
/** File and log reads the session ran itself instead of sending to a cheap reader. */
export const CALLER_READS = 100;
/** Teammate, task and cross-session messages: each one is a full-context turn. */
export const WAKEUPS = 50;
/** Turns per human prompt that mark an autonomous loop with no stop condition. */
export const TURNS_PER_PROMPT = 200;

export type SessionFlag = {
  kind: "context" | "long-lived" | "reads" | "wakeups" | "loop";
  /** Short chip text. */
  label: string;
  /** Why it costs tokens and what to do, for the tooltip. */
  hint: string;
};

/** The flags for one session at `nowSecs`. A context exactly at its target is within target. */
export function sessionFlags(s: ActiveSession, nowSecs: number): SessionFlag[] {
  const flags: SessionFlag[] = [];
  const target = CONTEXT_TARGET[s.source];
  if (target && s.contextTokens > target) {
    flags.push({
      kind: "context",
      label: "Large context",
      hint: `Context ${Math.round(s.contextTokens / 1000)}k is over the ${target / 1000}k target. Every turn re-reads it: compact or start a fresh session.`,
    });
  }
  const hours = (nowSecs - s.startedAt) / 3600;
  if (hours >= LONG_LIVED_HOURS) {
    flags.push({
      kind: "long-lived",
      label: "Long-lived",
      hint: `Running for ${Math.round(hours)}h, over ${LONG_LIVED_HOURS}h. Start one fresh session per task.`,
    });
  }
  if (s.reads >= CALLER_READS) {
    flags.push({
      kind: "reads",
      label: "Caller reads",
      hint: `${s.reads} file and log reads in the session itself. Send multi-range reads and log parsing to a cheap read-only subagent.`,
    });
  }
  if (s.wakeups >= WAKEUPS) {
    flags.push({
      kind: "wakeups",
      label: "Wakeups",
      hint: `${s.wakeups} teammate, task or cross-session messages, each a full-context turn. Ask for one report at the end.`,
    });
  }
  if (s.turns / Math.max(s.prompts, 1) >= TURNS_PER_PROMPT) {
    flags.push({
      kind: "loop",
      label: "Loop",
      hint: `${s.turns} turns for ${s.prompts} human prompts. Give the loop a stop condition and a turn or time budget.`,
    });
  }
  return flags;
}
