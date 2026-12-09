/**
 * Self-check for latestSave. Run: `node src/lib/latestSave.check.ts` (Node 22.18+).
 */
import { latestSave } from "./latestSave.ts";

const failures: string[] = [];
const assert = (ok: unknown, msg: string) => void (ok || failures.push(msg));

// Two quick edits; the newer save's reply would come back first.
{
  const shown: string[] = [];
  const pending: Record<string, () => void> = {};
  let inFlight = 0;
  let overlapped = false;
  const save = (v: string) =>
    new Promise<string>((resolve) => {
      if (inFlight++) overlapped = true;
      pending[v] = () => {
        inFlight--;
        resolve(v);
      };
    });
  const edit = latestSave(
    save,
    (v) => shown.push(v),
    () => {},
  );
  const a = edit("A", "0");
  const b = edit("AB", "A");
  const tick = () => new Promise((r) => setTimeout(r, 0));
  await tick();
  pending.AB?.(); // newest first, if it was already sent
  await tick();
  pending.A?.();
  await tick();
  pending.AB?.();
  await Promise.all([a, b]);
  assert(shown[shown.length - 1] === "AB", `an older reply undid the newer edit: shows ${shown[shown.length - 1]}`);
  assert(!overlapped, "two saves were in flight at once, so the file can end on the older one");
}

// A failed newest save shows the last saved value, not an unsaved one.
{
  const shown: string[] = [];
  let calls = 0;
  const save = (v: string) => (++calls === 2 ? Promise.reject(new Error("EACCES")) : Promise.resolve(v));
  let error = "";
  const edit = latestSave(
    save,
    (v) => shown.push(v),
    (e) => (error = String(e)),
  );
  await edit("A", "0");
  await edit("AB", "A");
  assert(shown[shown.length - 1] === "A" && error.includes("EACCES"), `failed save shows ${shown[shown.length - 1]}`);
}

if (failures.length) throw new Error(`latestSave checks failed:\n${failures.join("\n")}`);
console.log("latestSave checks passed");
