/**
 * Self-check for session renaming. Run: `node src/lib/sessionNames.check.ts`.
 */
import { displayTitle, rename, sessionKey } from "./sessionNames.ts";
import type { ActiveSession } from "./types.ts";

function check(ok: boolean, what: string) {
  if (!ok) throw new Error(`session name check failed: ${what}`);
}

const s = { source: "codex", id: "abc", title: "Fix login" } as ActiveSession;
const key = sessionKey(s);
check(key === "codex:abc", "key joins tool and id");
check(displayTitle(s, {}) === "Fix login", "no name shows the tool's title");

let names = rename({}, key, "  Payments bug  ");
check(displayTitle(s, names) === "Payments bug", "a name wins and is trimmed");
names = rename(names, key, "   ");
check(displayTitle(s, names) === "Fix login" && !(key in names), "a blank name restores the tool's title");
check(rename({}, key, "x".repeat(200))[key].length === 80, "names are cut at 80 characters");

let many = {};
for (let i = 0; i < 205; i++) many = rename(many, `claude:${i}`, `n${i}`);
check(Object.keys(many).length === 200 && !("claude:0" in many) && "claude:204" in many, "the oldest names drop first");

console.log("session name checks passed");
