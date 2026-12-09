import type { ActiveSession } from "../lib/types";

/** Browser-preview sessions only (never inside the app): made-up titles and projects. */
export function sampleSessions(): ActiveSession[] {
  const now = Math.floor(Date.now() / 1000);
  const session = (
    source: ActiveSession["source"],
    title: string,
    project: string,
    model: string,
    ageMin: number,
    idleMin: number,
    hourTokens: number,
    contextTokens: number,
  ): ActiveSession => ({
    source,
    id: `${source}-${title.length}-${project}`,
    title,
    project,
    model,
    startedAt: now - ageMin * 60,
    lastAt: now - idleMin * 60,
    hourTokens,
    contextTokens,
    // The busiest preview session reads files itself, so the Caller reads flag shows.
    reads: hourTokens > 500_000 ? 138 : Math.round(hourTokens / 20_000),
    wakeups: 0,
    turns: Math.round(ageMin * 1.5),
    prompts: Math.max(1, Math.round(ageMin / 60)),
  });
  return [
    session(
      "claude",
      "Migrate the buy menu to the base UI",
      "storefront",
      "claude-opus-5-5",
      42,
      0.3,
      612_000,
      206_000,
    ),
    session("claude", "Strata terrain editor follow-up", "world-editor", "claude-opus-5-5", 25, 4, 388_000, 452_000),
    session("codex", "Add the retry queue to the sync worker", "sync-worker", "gpt-6.1-terra", 18, 1, 214_000, 93_000),
    session("claude", "Card consistency and benchmark dots", "dashboard", "claude-fable-5-2", 960, 12, 71_000, 95_000),
    session("agy", "Review the export schema", "data-pipeline", "gemini-4-neon", 33, 2, 158_000, 88_000),
    session(
      "opencode",
      "Fix the flaky date parser test",
      "sync-worker",
      "opencode-go/deepseek-v4.1-flash",
      11,
      6,
      46_000,
      52_000,
    ),
    session("codex", "Untitled session", "storefront", "gpt-6.1-terra", 7, 22, 24_000, 41_000),
  ];
}
