import type { HourBucket, UsageHistory } from "../lib/types";

/**
 * Browser-preview history only (never inside the app): a fixed, labelled
 * sample so the Analytics layout can be checked without local logs.
 */
export function sampleHistory(): UsageHistory {
  const now = Math.floor(Date.now() / 1000);
  const start = now - 30 * 86_400;
  const buckets: HourBucket[] = [];
  const models: [HourBucket["source"], string, number][] = [
    ["claude", "claude-opus-5-5", 900_000],
    ["claude", "claude-fable-5-2", 120_000],
    ["codex", "gpt-6.1-terra", 260_000],
    ["cursor", "default", 80_000],
    ["opencode", "opencode-go/deepseek-v4.1-flash", 110_000],
    ["agy", "gemini-4-neon", 190_000],
  ];
  for (let t = start - (start % 3600); t <= now; t += 3600) {
    const d = new Date(t * 1000);
    const working = d.getHours() >= 9 && d.getHours() <= 19 && d.getDay() % 6 !== 0;
    // Work hours, plus a lighter last few hours so the live views always have a recent rate.
    const recent = t >= now - 6 * 3600;
    if (!working && !recent) continue;
    const quiet = recent ? 0.15 : 1;
    for (const [i, [source, model, base]] of models.entries()) {
      const wave = (0.5 + 0.5 * Math.sin(t / 50_000 + i)) * quiet;
      buckets.push({
        source,
        model,
        hour: t,
        input: Math.round(base * 0.02 * wave),
        output: Math.round(base * 0.3 * wave),
        cacheRead: Math.round(base * 20 * wave),
        cacheWrite: Math.round(base * 0.4 * wave),
        requests: Math.round(20 * wave),
        cents: 0,
      });
    }
  }
  return {
    buckets,
    sources: [
      { source: "claude", status: "ok", note: "Sample data (browser preview)" },
      { source: "codex", status: "ok", note: "Sample data (browser preview)" },
      { source: "cursor", status: "ok", note: "Sample data (browser preview)" },
      { source: "opencode", status: "ok", note: "Sample data (browser preview)" },
      { source: "agy", status: "ok", note: "Sample data (browser preview)" },
    ],
    readAt: now,
  };
}
