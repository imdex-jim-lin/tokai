import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { afterEach, test } from "node:test";
import { CAPS, checkArch } from "./check-arch.mjs";

let root;
const roots = [];
afterEach(() => {
  for (const dir of roots.splice(0)) rmSync(dir, { recursive: true, force: true });
});

function repo(files, ratchet) {
  root = mkdtempSync(join(tmpdir(), "tokai-arch-"));
  roots.push(root);
  mkdirSync(join(root, "scripts"));
  for (const [path, text] of Object.entries(files)) {
    mkdirSync(dirname(join(root, path)), { recursive: true });
    writeFileSync(join(root, path), text);
  }
  if (ratchet) writeFileSync(join(root, "scripts/size-ratchet.json"), JSON.stringify(ratchet));
  return root;
}

const lines = (n) => "x\n".repeat(n);
const errorsFor = (files, ratchet) => checkArch(repo(files, ratchet));

test("a clean tree passes", () => {
  assert.deepEqual(errorsFor({ "src/a.ts": "export const a = 1;\n", "src-tauri/src/lib.rs": "fn a() {}\n" }), []);
});

test("a new file over the cap fails, at the cap passes", () => {
  assert.equal(errorsFor({ "src/a.ts": lines(CAPS.code) }).length, 0);
  assert.match(errorsFor({ "src/a.ts": lines(CAPS.code + 1) })[0], /351 lines, above 350/);
  assert.match(errorsFor({ "src/a.css": lines(CAPS.css + 1) })[0], /501 lines, above 500/);
});

test("a ratcheted file may not grow, and a shrunk one must lower its entry", () => {
  const ratchet = { lines: { "src/big.tsx": 400 } };
  assert.deepEqual(errorsFor({ "src/big.tsx": lines(400) }, ratchet), []);
  assert.match(errorsFor({ "src/big.tsx": lines(401) }, ratchet)[0], /401 lines, above 400/);
  assert.match(errorsFor({ "src/big.tsx": lines(390) }, ratchet)[0], /fell to 390/);
});

test("--update lowers a shrunk entry and drops one back under the cap", () => {
  repo(
    { "src/big.tsx": lines(390), "src/small.tsx": lines(10) },
    { lines: { "src/big.tsx": 400, "src/small.tsx": 360 } },
  );
  assert.deepEqual(checkArch(root, { update: true }), []);
  const saved = JSON.parse(readFileSync(join(root, "scripts/size-ratchet.json"), "utf8"));
  assert.deepEqual(saved.lines, { "src/big.tsx": 390 });
});

test("Rust counts only the code before its test module", () => {
  const rs = `${lines(CAPS.code)}#[cfg(test)]\nfn only_in_tests() {}\n#[cfg(test)]\nmod tests {\n${lines(100)}}\n`;
  const errors = errorsFor({ "src-tauri/src/big.rs": rs });
  assert.match(errors[0], /352 lines, above 350/);
  assert.deepEqual(
    errorsFor({ "src-tauri/src/ok.rs": `${lines(300)}#[cfg(test)]\nmod tests {\n${lines(200)}}\n` }),
    [],
  );
});

test("raw hex colors fail outside the theme files", () => {
  assert.match(errorsFor({ "src/styles/panel.css": ".a { color: #ff0000; }\n" })[0], /1 raw #hex colors, above 0/);
  assert.match(errorsFor({ "src/components/A.tsx": 'const c = "#abc";\n' })[0], /raw #hex/);
  assert.deepEqual(
    errorsFor({
      "src/styles/tokens.css": ":root { --a: #ff0000; }\n",
      "src/themes/dark.json": '{ "bg": "#000000" }\n',
      "src/lib/theme.ts": 'const fallback = "#101010";\n',
      "src/components/B.tsx": 'const amp = "&#123;"; const ok = "var(--tokai-fg)";\n',
    }),
    [],
  );
  const legacy = { hex: { "src/styles/panel.css": 2 } };
  assert.deepEqual(errorsFor({ "src/styles/panel.css": "a{color:#111}b{color:#222}\n" }, legacy), []);
  assert.match(errorsFor({ "src/styles/panel.css": "a{color:#111}b{color:#222}c{color:#333}\n" }, legacy)[0], /3 raw/);
});

test("HOME and USERPROFILE are read only in providers/paths.rs", () => {
  assert.match(errorsFor({ "src-tauri/src/a.rs": 'let h = std::env::var("HOME");\n' })[0], /providers::paths/);
  assert.match(errorsFor({ "src-tauri/src/a.rs": 'let h = env::var_os("USERPROFILE");\n' })[0], /providers::paths/);
  assert.deepEqual(errorsFor({ "src-tauri/src/providers/paths.rs": 'let h = env::var_os("HOME");\n' }), []);
});

test("eprintln is rejected outside tests", () => {
  assert.match(errorsFor({ "src-tauri/src/a.rs": 'fn f() { eprintln!("x"); }\n' })[0], /log!/);
  const inTests = 'fn f() {}\n#[cfg(test)]\nmod tests { fn g() { eprintln!("x"); } }\n';
  assert.deepEqual(errorsFor({ "src-tauri/src/a.rs": inTests }), []);
});

test("a sqlite3 binary is rejected", () => {
  assert.match(errorsFor({ "src-tauri/src/a.rs": 'Command::new("sqlite3").arg(db);\n' })[0], /rusqlite/);
});

test("mock data is imported only by the three data modules", () => {
  assert.match(errorsFor({ "src/components/A.tsx": 'import { mockUsage } from "../mocks/usage";\n' })[0], /mock data/);
  assert.match(errorsFor({ "src/App.tsx": 'const m = await import("./mocks/history");\n' })[0], /mock data/);
  assert.deepEqual(
    errorsFor({
      "src/lib/usage.ts": 'import { mockUsage } from "../mocks/usage";\n',
      "src/lib/history.ts": 'const m = await import("../mocks/history");\n',
      "src/mocks/scenarios.ts": 'import { mockUsage } from "./usage";\n',
    }),
    [],
  );
});

test("lint suppressions need a reason", () => {
  assert.match(errorsFor({ "src-tauri/src/a.rs": "#[allow(dead_code)]\nfn a() {}\n" })[0], /a\.rs:1: add `reason/);
  assert.match(errorsFor({ "src-tauri/src/a.rs": "#![allow(clippy::too_many_lines)]\n" })[0], /reason/);
  assert.deepEqual(
    errorsFor({
      "src-tauri/src/a.rs": '#[allow(\n    clippy::too_many_lines,\n    reason = "generated table"\n)]\nfn a() {}\n',
      "src-tauri/src/b.rs": "// JUSTIFIED: macro output\n#[allow(dead_code)]\nfn b() {}\n",
    }),
    [],
  );
  assert.match(
    errorsFor({ "src/a.ts": "// biome-ignore lint/style/noNonNullAssertion\nconst a = b!;\n" })[0],
    /needs a reason/,
  );
  assert.deepEqual(
    errorsFor({ "src/a.ts": "// biome-ignore lint/style/noNonNullAssertion: set above\nconst a = b!;\n" }),
    [],
  );
});
