import type { HourBucket, ProviderUsage, SourceId, UsageLimit } from "./types";

/**
 * Burn-rate and run-out estimates for weekly limits. Tokai keeps no meter
 * history, so these are derived, never reported: the live meter says how much
 * of the limit is used, the tools' own records say how many tokens that took,
 * and the two give a "% per token" that turns recent tokens into recent %.
 * Everything here is shown as "estimated".
 *
 * Pure functions with no imports at runtime, so `node src/lib/burn.check.ts`
 * can check them without a test framework.
 */

type Source = Exclude<SourceId, "all">;
const HOUR = 3600;
/** Bucket length, as `SLOT` in history.ts (kept here so this file has no runtime imports). */
const SLOT = 900;
const WEEK_MIN = 6 * 24 * HOUR;
const WEEK_MAX = 8 * 24 * HOUR;

export type Weekly = {
  source: Source;
  name: string;
  limit: UsageLimit;
  /** Window start and end, unix seconds. */
  start: number;
  end: number;
  /** When the meter was read (the provider's fetchedAt), unix seconds. */
  seenAt?: number | null;
};

/**
 * A provider's overall weekly limit: a ~7-day window whose label starts with
 * "Weekly" ("Weekly · all models", "Weekly limit"). Per-model limits such as
 * "Fable weekly" count only some tokens, so they are left out. A provider with
 * only group limits (Antigravity: "Gemini weekly", "Claude and GPT weekly")
 * uses its most-used weekly group: the rate is a ratio of its own tokens, so a
 * steady model mix keeps it fair. A monthly plan (Cursor) has no fallback: its
 * weekly pools are side products.
 */
export function weeklyOf(provider: ProviderUsage): Weekly | null {
  const weekly = provider.limits.filter(
    (l) => l.resetsAt && l.windowSecs && l.windowSecs >= WEEK_MIN && l.windowSecs <= WEEK_MAX,
  );
  const monthlyPlan = provider.limits.some((l) => l.windowSecs && l.windowSecs > WEEK_MAX);
  const limit =
    weekly.find((l) => /^weekly/i.test(l.label)) ??
    (monthlyPlan
      ? undefined
      : weekly.reduce<UsageLimit | undefined>(
          (top, l) => (!top || l.usedPercent > top.usedPercent ? l : top),
          undefined,
        ));
  if (!limit?.resetsAt || !limit.windowSecs) return null;
  return {
    source: provider.source,
    name: provider.name,
    limit,
    start: limit.resetsAt - limit.windowSecs,
    end: limit.resetsAt,
    seenAt: provider.fetchedAt ?? null,
  };
}

function fresh(b: HourBucket): number {
  return b.input + b.output + b.cacheWrite;
}

/** Fresh tokens (input, output, cache writes) in hourly buckets that overlap [from, to]. */
export function tokensBetween(buckets: HourBucket[], source: Source, from: number, to: number): number {
  let sum = 0;
  for (const b of buckets) {
    if (b.source === source && b.hour + SLOT > from && b.hour < to) sum += fresh(b);
  }
  return sum;
}

/** Tokens per hour over the last `hours` hours of buckets, never reaching before `notBefore`. */
export function recentRate(
  buckets: HourBucket[],
  source: Source,
  now: number,
  hours: number,
  notBefore: number,
): { tokens: number; hours: number } {
  // Buckets are 15-minute slots: start at the slot holding `now - hours`, so "the last hour" spans
  // 60 to 75 minutes (it used to round to whole hours and could reach two).
  const slotStart = (t: number) => Math.floor(t / SLOT) * SLOT;
  const from = Math.max(slotStart(now - hours * HOUR), slotStart(notBefore));
  const span = Math.max((now - from) / HOUR, 1 / 6);
  return { tokens: tokensBetween(buckets, source, from, now), hours: span };
}

export type Burn = {
  /** Estimated burn over the last hour, in % of the weekly limit per hour. */
  ratePct: number;
  /** The pace that would last exactly to the reset: (100 - used) / hours left. */
  idealPct: number;
  /** ratePct / idealPct; null once the limit is spent. */
  multiple: number | null;
  tokensPerHour: number;
  hoursLeft: number;
};

/** The gauge's numbers, or null when there are no measured tokens to calibrate with. */
export function burnNow(buckets: HourBucket[], w: Weekly, now: number): Burn | null {
  const used = w.limit.usedPercent;
  const total = tokensBetween(buckets, w.source, w.start, now);
  if (used <= 0 || total <= 0 || now >= w.end) return null;
  const recent = recentRate(buckets, w.source, now, 1, w.start);
  const tokensPerHour = recent.tokens / recent.hours;
  const ratePct = (used * tokensPerHour) / total;
  const hoursLeft = (w.end - now) / HOUR;
  const idealPct = Math.max(100 - used, 0) / Math.max(hoursLeft, 1 / 6);
  return {
    ratePct,
    idealPct,
    multiple: used >= 100 || idealPct <= 0 ? null : ratePct / idealPct,
    tokensPerHour,
    hoursLeft,
  };
}

export type Projection = {
  /** Estimated burn in % of the limit per hour. */
  ratePct: number;
  /** Where the dashed line ends: 100% at `runsOutAt`, or the reset with what is left. */
  endAt: number;
  endPct: number;
  /** Set when the limit would be spent before the reset. */
  runsOutAt: number | null;
  /** "measured": last 24 h of tokens. "average": the meter's own average since the window began. */
  basis: "measured" | "average";
};

function finish(
  used: number,
  ratePct: number,
  now: number,
  end: number,
  basis: Projection["basis"],
): Projection | null {
  if (used >= 100 || ratePct <= 0 || now >= end) return null;
  const hoursToEmpty = (100 - used) / ratePct;
  const runsOutAt = now + hoursToEmpty * HOUR;
  return runsOutAt < end
    ? { ratePct, endAt: runsOutAt, endPct: 100, runsOutAt, basis }
    : { ratePct, endAt: end, endPct: used + (ratePct * (end - now)) / HOUR, runsOutAt: null, basis };
}

/** Weekly projection at the last 24 h's rate (the week's own length if it is younger). */
export function projectWeekly(buckets: HourBucket[], w: Weekly, now: number): Projection | null {
  const used = w.limit.usedPercent;
  const total = tokensBetween(buckets, w.source, w.start, now);
  if (used <= 0 || total <= 0) return null;
  const recent = recentRate(buckets, w.source, now, 24, w.start);
  return finish(used, (used * recent.tokens) / total / recent.hours, now, w.end, "measured");
}

/** Any windowed limit at the pace it has averaged so far. Needs no history. */
export function projectAverage(limit: UsageLimit, now: number): Projection | null {
  if (!limit.resetsAt || !limit.windowSecs) return null;
  const elapsed = (now - (limit.resetsAt - limit.windowSecs)) / HOUR;
  if (elapsed < 0.25 || limit.usedPercent <= 0) return null;
  return finish(limit.usedPercent, limit.usedPercent / elapsed, now, limit.resetsAt, "average");
}

/** The measured projection for a provider's weekly limit, the average one for every other limit. */
export function projectLimit(
  provider: ProviderUsage,
  limit: UsageLimit,
  buckets: HourBucket[],
  now: number,
): Projection | null {
  const weekly = weeklyOf(provider);
  if (weekly && weekly.limit === limit) {
    // Measured tokens decide, even when the last 24 h were idle (no run-out);
    // the meter's average stands in only when there are none.
    const measured = tokensBetween(buckets, weekly.source, weekly.start, now) > 0;
    return measured ? projectWeekly(buckets, weekly, now) : projectAverage(limit, now);
  }
  return projectAverage(limit, now);
}

export type CurvePoint = { t: number; pct: number };

/**
 * Estimated used% over the window: cumulative measured tokens since the window
 * began, scaled so the curve ends at the live meter. Null with no measured tokens.
 */
export function weeklyCurve(buckets: HourBucket[], w: Weekly, now: number): CurvePoint[] | null {
  const used = w.limit.usedPercent;
  // The meter covers its own window up to when it was read: an expired or old
  // meter must not absorb the next window's tokens.
  const until = Math.min(now, w.end, w.seenAt ?? now);
  const mine = buckets
    .filter((b) => b.source === w.source && b.hour + SLOT > w.start && b.hour < until && fresh(b) > 0)
    .sort((a, b) => a.hour - b.hour);
  const total = mine.reduce((n, b) => n + fresh(b), 0);
  if (!total || used <= 0) return null;
  const points: CurvePoint[] = [{ t: w.start, pct: 0 }];
  let cum = 0;
  for (const b of mine) {
    cum += fresh(b);
    points.push({ t: Math.min(b.hour + SLOT, until), pct: (used * cum) / total });
  }
  if (points[points.length - 1].t < until) points.push({ t: until, pct: used });
  return points;
}

/** "1d 4h", "5h 10m", "40m" for a span in seconds. */
export function spanText(secs: number): string {
  const mins = Math.max(0, Math.round(secs / 60));
  const days = Math.floor(mins / 1440);
  const hours = Math.floor((mins % 1440) / 60);
  if (days > 0) return `${days}d ${hours}h`;
  if (hours > 0) return `${hours}h ${mins % 60}m`;
  return `${mins}m`;
}

/** "At this pace (estimated): runs out in ~1d 4h, before the reset", for limits that would run out. */
export function runOutText(p: Projection | null, now: number): string | null {
  if (!p || p.runsOutAt === null) return null;
  return `At this pace (estimated): runs out in ~${spanText(p.runsOutAt - now)}, before the reset`;
}
