/**
 * Self-check for the Active agents flags. Run: `node src/lib/sessionFlags.check.ts`
 * (Node 22.18+ strips the types). Prints "session flag checks passed" or throws.
 */
import { sessionFlags } from "./sessionFlags.ts";
import type { ActiveSession } from "./types.ts";

function check(ok: boolean, what: string) {
  if (!ok) throw new Error(`session flag check failed: ${what}`);
}

const now = 1_800_000_000;
const session = (over: Partial<ActiveSession>): ActiveSession => ({
  source: "claude",
  id: "s",
  title: "t",
  project: "p",
  model: "m",
  startedAt: now - 3600,
  lastAt: now,
  hourTokens: 1000,
  contextTokens: 100_000,
  ...over,
});
const kinds = (s: ActiveSession) =>
  sessionFlags(s, now)
    .map((f) => f.kind)
    .join(",");

// Context: over each tool's own target, and exactly at the target is fine.
check(kinds(session({})) === "", "a small, young session has no flag");
check(kinds(session({ contextTokens: 400_000 })) === "", "Claude at exactly 400k is within target");
check(kinds(session({ contextTokens: 400_001 })) === "context", "Claude over 400k is flagged");
check(kinds(session({ source: "codex", contextTokens: 300_001 })) === "context", "Codex over 300k is flagged");
check(kinds(session({ source: "codex", contextTokens: 300_000 })) === "", "Codex at 300k is within target");
check(kinds(session({ source: "opencode", contextTokens: 128_001 })) === "context", "OpenCode over 128k is flagged");
check(kinds(session({ source: "agy", contextTokens: 256_001 })) === "context", "Antigravity over 256k is flagged");
check(kinds(session({ source: "agy", contextTokens: 256_000 })) === "", "Antigravity at 256k is within target");
check(kinds(session({ source: "cursor", contextTokens: 9_000_000 })) === "", "a tool with no target is never flagged");

// Age: 12 hours or more.
check(kinds(session({ startedAt: now - 12 * 3600 + 1 })) === "", "just under 12h is fine");
check(kinds(session({ startedAt: now - 12 * 3600 })) === "long-lived", "12h is long-lived");
check(
  kinds(session({ startedAt: now - 16 * 3600, contextTokens: 452_000 })) === "context,long-lived",
  "both flags, context first",
);

// The tooltip names the numbers.
const [ctx, age] = sessionFlags(session({ startedAt: now - 16 * 3600, contextTokens: 452_000 }), now);
check(ctx.hint.includes("452k") && ctx.hint.includes("400k"), `context hint: ${ctx.hint}`);
check(age.hint.includes("16h"), `age hint: ${age.hint}`);
check(
  sessionFlags(session({ startedAt: now - 16 * 3600 + 30 }), now)[0].hint.includes("16h"),
  "age rounds like the Age column",
);

console.log("session flag checks passed");
