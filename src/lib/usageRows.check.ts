/**
 * Self-check for how the panel keeps and labels provider rows. Run:
 * `node src/lib/usageRows.check.ts` (Node 22.18+ strips the types).
 */
import { expirePending, isSnapshot, keepLastFigures, sourceStatus, staleLabel } from "./usageRows.ts";
import type { ProviderUsage, UsageSnapshot } from "./types.ts";

const failures: string[] = [];
function assert(ok: unknown, msg: string) {
  if (!ok) failures.push(msg);
}

const row = (source: ProviderUsage["source"], extra: Partial<ProviderUsage> = {}): ProviderUsage => ({
  id: source,
  name: source,
  symbol: "",
  plan: "",
  source,
  limits: [],
  confidence: "high",
  ...extra,
});
const snap = (providers: ProviderUsage[], pending: string[] = []) =>
  ({ providers, pending }) as unknown as UsageSnapshot;

// F12: a tool still being checked shows Checking, before and after the first answer.
assert(sourceStatus(snap([], ["claude", "cursor"]), "cursor") === "checking", "F12: pending tool shows Connected before any answer");
assert(
  sourceStatus(snap([row("claude")], ["cursor"]), "cursor") === "checking",
  "F12: pending tool shows Not connected after the first answer",
);
assert(sourceStatus(snap([row("claude")]), "cursor") === "not_set_up", "F12: an absent tool in a full snapshot is not set up");

// F01: a failed read keeps the last figures and their read time, marked as an error.
const cursor42 = row("cursor", {
  id: "cursor-pro", // Rust names an error row by its source, a read row by its own id
  limits: [{ label: "Monthly", usedPercent: 42, resetsIn: "9d" }],
  fetchedAt: 1000,
  status: "connected",
});
const failed = keepLastFigures(
  snap([cursor42]),
  snap([row("cursor", { status: "error", note: "Sign-in expired. Open Cursor.", confidence: "unavailable" })]),
);
const kept = failed.providers[0];
assert(kept.limits[0]?.usedPercent === 42, "F01: the failed provider lost its last figures");
assert(kept.fetchedAt === 1000, "F01: the failed provider lost its read time");
assert(kept.status === "error" && kept.note === "Sign-in expired. Open Cursor.", "F01: the kept row does not say it failed");
// Not set up stays not set up: nothing is carried.
const gone = keepLastFigures(snap([cursor42]), snap([row("cursor", { status: "not_set_up" })]));
assert(gone.providers[0].limits.length === 0 && gone.providers[0].status === "not_set_up", "F01: a signed-out tool kept figures");
// A fresh read replaces the old one.
const fresh = keepLastFigures(snap([cursor42]), snap([row("cursor", { limits: [{ label: "Monthly", usedPercent: 50, resetsIn: "9d" }] })]));
assert(fresh.providers[0].limits[0].usedPercent === 50, "F01: a fresh read did not replace the old one");

assert(staleLabel(1000, 1_100_000, true) === "not refreshed", "F01: kept figures from a failed read look live");
assert(staleLabel(1000, 1_100_000) === null, "fresh figures got a stale label");

// F02: when a refresh times out, the rows already shown stay and the rest stop "Checking…".
const late = expirePending(snap([cursor42], ["codex"]), "Timed out.");
assert(late.providers.some((p) => p.source === "cursor" && p.limits[0]?.usedPercent === 42), "F02: timeout dropped the rows already shown");
assert(!late.pending?.length, "F02: timeout left tools checking");
const codex = late.providers.find((p) => p.source === "codex");
assert(codex?.status === "error" && codex.note === "Timed out.", "F02: the tool that did not answer is not marked as failed");

// A05: a saved snapshot the panel cannot render is not a snapshot.
const good = {
  updatedAt: "",
  account: { mode: "unknown", tier: "unknown", planLabel: "", planMode: "unknown", planModeNote: "", pockets: [] },
  kpis: {},
  models: [],
  providers: [cursor42],
  sources: [],
  trend: [],
  heatmap: [],
};
assert(isSnapshot(good), "A05: a whole snapshot was rejected");
assert(!isSnapshot({ providers: [] }), "A05: a snapshot with no account or kpis passes");
assert(!isSnapshot({ ...good, providers: [null] }), "A05: a null provider row passes");
assert(!isSnapshot({ ...good, providers: [{ source: "cursor" }] }), "A05: a provider row with no limits passes");
assert(!isSnapshot({ ...good, account: {} }), "A05: an account with no pockets passes");
assert(!isSnapshot(null), "A05: null passes");

if (failures.length) throw new Error(`usageRows checks failed:\n${failures.join("\n")}`);
console.log("usageRows checks passed");
