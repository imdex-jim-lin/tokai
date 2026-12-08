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

export type SessionFlag = {
  kind: "context" | "long-lived";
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
  return flags;
}
