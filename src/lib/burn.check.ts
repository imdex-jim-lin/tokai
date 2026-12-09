/**
 * Self-check for the burn math. Run: `node src/lib/burn.check.ts` (Node 22.18+ strips the types).
 * Prints "burn checks passed" or throws on the first failure.
 */
import {
  burnNow,
  projectAverage,
  projectLimit,
  projectWeekly,
  runOutText,
  spanText,
  weeklyCurve,
  weeklyOf,
} from "./burn.ts";
import type { HourBucket, ProviderUsage, UsageLimit } from "./types.ts";

function check(ok: boolean, what: string) {
  if (!ok) throw new Error(`burn check failed: ${what}`);
}
function near(a: number, b: number, tol: number, what: string) {
  check(Math.abs(a - b) <= tol, `${what}: got ${a}, want ${b} +/- ${tol}`);
}

const HOUR = 3600;
const DAY = 24 * HOUR;
// Noon UTC on an hour edge, so "now" lands exactly on a bucket boundary.
const now = 1_800_000_000 - (1_800_000_000 % HOUR);
const start = now - 3 * DAY;

function bucket(hour: number, tokens: number, source: "claude" | "codex" = "claude"): HourBucket {
  return { source, model: "m", hour, input: 0, output: tokens, cacheRead: 999, cacheWrite: 0, requests: 1, cents: 0 };
}

// 3 days gone of 7, 60% used. 100 tokens an hour for 72 hours, then a 400-token last hour.
const weeklyLimit: UsageLimit = {
  label: "Weekly · all models",
  usedPercent: 60,
  resetsIn: "4d",
  resetsAt: start + 7 * DAY,
  windowSecs: 7 * DAY,
};
const provider: ProviderUsage = {
  id: "claude-code",
  name: "Claude Code",
  symbol: "*",
  plan: "Max",
  source: "claude",
  limits: [
    { label: "Current Session", usedPercent: 10, resetsIn: "1h", resetsAt: now + HOUR, windowSecs: 5 * HOUR },
    { label: "Fable weekly", usedPercent: 5, resetsIn: "4d", resetsAt: start + 7 * DAY, windowSecs: 7 * DAY },
    weeklyLimit,
  ],
  confidence: "high",
};
const buckets: HourBucket[] = [];
for (let h = 0; h < 71; h++) buckets.push(bucket(start + h * HOUR, 100));
buckets.push(bucket(now - HOUR, 400));
// Codex tokens never leak into Claude's numbers.
buckets.push(bucket(now - HOUR, 1_000_000, "codex"));

// The overall weekly limit is picked, not the per-model one or the 5-hour window.
const w = weeklyOf(provider)!;
check(w.limit === weeklyLimit, "weeklyOf picks 'Weekly · all models'");
check(w.start === start && w.end === start + 7 * DAY, "window bounds");
// A provider with only group limits (Antigravity: "Gemini weekly", "Claude and GPT weekly") uses its most-used one.
const groups = [
  { label: "Gemini weekly", usedPercent: 12, resetsIn: "4d", resetsAt: start + 7 * DAY, windowSecs: 7 * DAY },
  { label: "Claude and GPT weekly", usedPercent: 40, resetsIn: "4d", resetsAt: start + 7 * DAY, windowSecs: 7 * DAY },
];
check(
  weeklyOf({ ...provider, limits: groups })?.limit === groups[1],
  "with no plan-wide weekly limit, the most-used weekly group",
);
check(weeklyOf({ ...provider, limits: [provider.limits[0]] }) === null, "a 5-hour window is never the weekly limit");
// A provider whose plan runs monthly (Cursor) keeps a side weekly pool ("Grok Bot weekly") out of the chart.
const monthly = {
  label: "Cursor models",
  usedPercent: 30,
  resetsIn: "18d",
  resetsAt: start + 30 * DAY,
  windowSecs: 30 * DAY,
};
check(weeklyOf({ ...provider, limits: [monthly, groups[0]] }) === null, "a monthly plan has no weekly fallback");

// Calibration: 7500 tokens measured = 60%, so 400 tokens in the last hour = 3.2 %/h.
const burn = burnNow(buckets, w, now)!;
near(burn.tokensPerHour, 400, 1e-6, "tokens per hour");
near(burn.ratePct, 3.2, 1e-9, "burn %/h");
// Ideal: 40% left over 96 h.
near(burn.idealPct, 40 / 96, 1e-9, "ideal %/h");
near(burn.multiple!, 3.2 / (40 / 96), 1e-9, "multiple of the sustainable pace");
check(burnNow([], w, now) === null, "no tokens, no gauge");
// Mid-hour, "the last hour" reaches back at most one 15-minute slot further, not to the previous hour edge.
const midHour = now + 20 * 60;
// At 12:20 the window starts at 11:15, so a burst in the 11:00 slot (80 minutes ago) is left out.
const eightyMinutesAgo = bucket(now - HOUR, 50_000);
const late = burnNow([...buckets, eightyMinutesAgo], w, midHour)!;
check(late.tokensPerHour < 1_000, "a slot 80 minutes back is outside the last hour");
check(burnNow(buckets, { ...w, limit: { ...weeklyLimit, usedPercent: 0 } }, now) === null, "0% used, no calibration");

// The curve starts at 0, ends at the live meter, and never decreases.
const curve = weeklyCurve(buckets, w, now)!;
check(curve[0].pct === 0 && curve[0].t === start, "curve starts at the window start");
near(curve[curve.length - 1].pct, 60, 1e-9, "curve ends at the live meter");
check(curve[curve.length - 1].t === now, "curve ends now");
check(
  curve.every((p, i) => i === 0 || p.pct >= curve[i - 1].pct),
  "curve is monotonic",
);

// F09: an expired meter keeps its curve inside its own window: a bucket after
// the reset belongs to the next window and must not bend the old curve.
const later = w.end + 2 * HOUR;
const expired = weeklyCurve([...buckets, bucket(w.end + HOUR, 50_000)], w, later)!;
check(
  expired[expired.length - 1].t === w.end,
  `expired curve ends at its reset, not ${expired[expired.length - 1].t - w.end}s after`,
);
near(expired.find((p) => p.t >= now)!.pct, (60 * 7500) / 7500, 1e-9, "next-window tokens do not rescale the old curve");
// The meter was read at seenAt: tokens after that are not part of its percent.
const seen = weeklyCurve([...buckets, bucket(now, 7500)], { ...w, seenAt: now }, now + HOUR)!;
check(seen[seen.length - 1].t === now, "curve ends when the meter was read");
near(seen[seen.length - 1].pct, 60, 1e-9, "tokens after the read do not rescale the curve");

// Projection at the last 24 h's rate. 24 h = 23 hours of 100 plus one of 400 = 2700 tokens
// -> 60 * 2700 / 7500 = 21.6% over 24 h = 0.9 %/h. 40% left -> 44.4 h, well before the 96 h reset.
const proj = projectWeekly(buckets, w, now)!;
near(proj.ratePct, 0.9, 1e-9, "24 h rate");
near(proj.endAt - now, (40 / 0.9) * HOUR, 1, "runs out in 44.4 h");
check(proj.runsOutAt !== null && proj.endPct === 100, "runs out before the reset");
check(runOutText(proj, now) === "At this pace (estimated): runs out in ~1d 20h, before the reset", "run-out text");

// A slow week reaches the reset with room to spare and says nothing.
const slow = projectWeekly([bucket(start, 7500), bucket(now - HOUR, 1)], w, now)!;
check(slow.runsOutAt === null && slow.endAt === w.end && slow.endPct < 100, "resets before running out");
check(runOutText(slow, now) === null, "no text when the limit lasts");

// A10: tokens measured this week but none in the last 24 h: the measured pace is
// zero, so no run-out warning. The meter's average (60% in 72 h) must not stand in.
const idle = projectLimit(provider, weeklyLimit, [bucket(start, 7500)], now);
check(idle === null, `idle day projects no run-out, got ${idle?.basis} run-out ${idle?.runsOutAt}`);
// With no measured tokens at all, the average pace still applies.
check(projectLimit(provider, weeklyLimit, [], now)?.basis === "average", "no history falls back to the average");

// No history needed for the average pace: 60% in 72 h = 0.8333 %/h, 48 h to empty.
const avg = projectAverage(weeklyLimit, now)!;
near(avg.ratePct, 60 / 72, 1e-9, "average rate");
near(avg.endAt - now, 48 * HOUR, 1, "average run-out");
check(avg.basis === "average", "average basis");
check(projectAverage({ ...weeklyLimit, usedPercent: 100 }, now) === null, "spent limit has no projection");

check(
  spanText(4 * HOUR + 600) === "4h 10m" && spanText(2400) === "40m" && spanText(DAY + 4 * HOUR) === "1d 4h",
  "span text",
);

console.log("burn checks passed");
