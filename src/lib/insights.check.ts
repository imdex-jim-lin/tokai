/**
 * Self-check for agent peaks and the history leak ranking. Run: `node src/lib/insights.check.ts`
 * (Node 22.18+ strips the types). Prints "insights checks passed" or throws.
 */
import { dailyPeaks, leakIssues, leakMeasure } from "./insights.ts";
import type { LeakSession } from "./types.ts";

function check(ok: boolean, what: string) {
  if (!ok) throw new Error(`insights check failed: ${what}`);
}

// Peaks: the highest slot of each local day, empty days at 0, out-of-range slots ignored.
{
  const midnight = new Date(2026, 11, 7).getTime() / 1000;
  const h = 3600;
  const { days, top } = dailyPeaks(
    [
      { slot: midnight - h, sessions: 9 },
      { slot: midnight + 10 * h, sessions: 3 },
      { slot: midnight + 11 * h, sessions: 5 },
      { slot: midnight + 2 * 86_400 + 9 * h, sessions: 2 },
    ],
    midnight,
    midnight + 2 * 86_400 + 12 * h,
  );
  check(days.length === 3, `three days in range, got ${days.length}`);
  check(days.map((d) => d.peak).join(",") === "5,0,2", `daily peaks, got ${days.map((d) => d.peak)}`);
  check(top?.sessions === 5 && top.slot === midnight + 11 * h, "the top slot is the highest in range");
  check(dailyPeaks([], midnight, midnight + h).top === null, "no activity, no top");
}

// Leaks: grouped per tool and kind, ranked by share of the weighted tokens.
{
  const leak = (source: LeakSession["source"], weight: number, kinds: LeakSession["kinds"]): LeakSession => ({
    source,
    path: `/${source}/${weight}.jsonl`,
    project: "p",
    firstAt: 0,
    lastAt: 0,
    weight,
    peakContext: 450_000,
    reads: 120,
    wakeups: 0,
    turns: 600,
    prompts: 2,
    kinds,
  });
  const issues = leakIssues({
    leaks: [leak("codex", 30, ["reads", "loop"]), leak("claude", 20, ["reads"]), leak("codex", 10, ["reads"])],
    leakWeight: 100,
  });
  const keys = issues.map((i) => `${i.source}:${i.kind}:${Math.round(i.share * 100)}`).join(" ");
  check(keys === "codex:reads:40 codex:loop:30 claude:reads:20", `ranking, got ${keys}`);
  check(issues[0].sessions.length === 2, "both Codex readers are listed");
  check(leakIssues({}).length === 0, "a history from an older Tokai has no leaks");
  check(leakMeasure(issues[0].sessions[0], "loop") === "600 turns for 2 prompts", "loop measure");
  check(leakMeasure(issues[0].sessions[0], "context") === "context peaked at 450k", "context measure");
}

console.log("insights checks passed");
