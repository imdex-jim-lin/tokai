/**
 * Self-check for the Analytics calendar and cache. Run: `node src/lib/history.check.ts`
 * (Node 22.18+ strips the types). Prints "history checks passed" or throws on the first failure.
 */
import { columns, inRange, mergeHistory, sourceNotes } from "./history.ts";
import type { HourBucket, UsageHistory } from "./types.ts";

const failures: string[] = [];
function assert(ok: unknown, msg: string) {
  if (!ok) failures.push(msg);
}

const bucket = (source: HourBucket["source"], hour: number, input: number): HourBucket => ({
  source,
  model: "m",
  hour,
  input,
  output: 0,
  cacheRead: 0,
  cacheWrite: 0,
  requests: 1,
  cents: 0,
});
// Node only: the check switches time zones by setting TZ.
const env = (globalThis as unknown as { process: { env: Record<string, string> } }).process.env;
const at = (iso: string) => Math.floor(Date.parse(iso) / 1000);

// H03: Kolkata (UTC+5:30). Buckets are 15-minute slots, so local midnight
// (18:30Z) is a slot edge: 23:45 local stays yesterday, 00:10 local is today.
env.TZ = "Asia/Kolkata";
{
  const now = new Date("2026-12-07T00:30:00+05:30");
  const late = bucket("claude", at("2026-12-06T18:15:00Z"), 7); // 23:45-00:00 local, yesterday
  assert(inRange([late], "today", "all", now).length === 0, "Kolkata: 23:45 yesterday counted as today");
  const b = bucket("claude", at("2026-12-06T18:30:00Z"), 100); // 00:00-00:15 local
  assert(inRange([b], "today", "all", now).length === 1, "Kolkata: Today drops the 00:10 bucket");
  const cols = columns([b], "today", now);
  assert(cols[0].total === 100, `Kolkata: first hour column holds ${cols[0].total}, want 100`);
  const week = columns([b], "7d", now);
  assert(week[week.length - 1].total === 100, "Kolkata: the 7d chart puts the bucket on the wrong day");
}

// H03: Kathmandu (UTC+5:45): midnight is 18:15Z, also a slot edge.
env.TZ = "Asia/Kathmandu";
{
  const now = new Date("2026-12-07T00:30:00+05:45");
  const late = bucket("claude", at("2026-12-06T18:00:00Z"), 5); // 23:45 local, yesterday
  const early = bucket("claude", at("2026-12-06T18:15:00Z"), 9); // 00:00 local, today
  assert(
    inRange([late, early], "today", "all", now)
      .map((b) => b.input)
      .join() === "9",
    "Kathmandu: the slots around midnight land on the wrong day",
  );
}

// H03: a fall-back day (Los Angeles; Vancouver now keeps daylight time) has two 01:00 hours. They must stay two columns.
env.TZ = "America/Los_Angeles";
{
  const now = new Date("2026-11-01T12:00:00-08:00");
  const pdt = bucket("claude", at("2026-11-01T08:00:00Z"), 10); // 01:00 PDT
  const pst = bucket("claude", at("2026-11-01T09:00:00Z"), 20); // 01:00 PST
  const cols = columns([pdt, pst], "today", now);
  assert(cols.length === 25, `Fall-back: ${cols.length} hourly columns, want 25`);
  assert(cols[1].total === 10 && cols[2].total === 20, "Fall-back: the repeated hour merged into one column");
  assert(cols[1].title !== cols[2].title, "Fall-back: the repeated hour has the same tooltip twice");
  assert(cols.reduce((n, c) => n + c.total, 0) === 30, "Fall-back: day total changed");
}

// H05: a source that fails this read keeps its last good buckets and their read time.
{
  const prev: UsageHistory = {
    buckets: [bucket("cursor", 3600, 1234), bucket("claude", 3600, 5)],
    sources: [
      { source: "cursor", status: "ok", note: "" },
      { source: "claude", status: "ok", note: "" },
    ],
    readAt: 1000,
  };
  const next: UsageHistory = {
    buckets: [bucket("claude", 3600, 7)],
    sources: [
      { source: "cursor", status: "error", note: "HTTP 500" },
      { source: "claude", status: "ok", note: "" },
    ],
    readAt: 2000,
  };
  const merged = mergeHistory(prev, next);
  const cursor = merged.buckets.filter((b) => b.source === "cursor");
  assert(cursor.length === 1 && cursor[0].input === 1234, "H05: the failed source lost its last buckets");
  const claude = merged.buckets.filter((b) => b.source === "claude");
  assert(claude.length === 1 && claude[0].input === 7, "H05: a working source kept old buckets");
  const src = merged.sources.find((s) => s.source === "cursor")!;
  assert(src.status === "error" && src.readAt === 1000, "H05: the failed source is not marked with its last read time");
  // A second failure keeps the first read time.
  const again = mergeHistory(merged, { ...next, readAt: 3000 });
  assert(again.sources.find((s) => s.source === "cursor")!.readAt === 1000, "H05: read time moved on a repeat failure");
  // Not set up is not a failure: nothing is carried.
  const gone = mergeHistory(prev, {
    ...next,
    sources: [{ source: "cursor", status: "not_set_up", note: "" }, next.sources[1]],
  });
  assert(!gone.buckets.some((b) => b.source === "cursor"), "H05: a source that is not set up kept buckets");
}

// A source that fails with nothing earlier to show is still named beside the totals.
{
  const names = { cursor: "Cursor", codex: "Codex" };
  const notes = sourceNotes([{ source: "cursor", status: "error", note: "HTTP 500" }], names, 0);
  assert(notes.includes("Cursor failed"), `a first-read failure is not mentioned: "${notes}"`);
  const ok = sourceNotes([{ source: "codex", status: "ok", note: "3 sessions read" }], names, 0);
  assert(ok === "", `an ok source adds a note: "${ok}"`);
}

if (failures.length) throw new Error(`history checks failed:\n${failures.join("\n")}`);
console.log("history checks passed");
