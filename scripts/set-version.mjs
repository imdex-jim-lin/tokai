#!/usr/bin/env node
// Write one version into every file that carries it, so the app, the
// installers and the About line all agree. The release workflow runs this
// with the pushed tag (v1.2.3 -> 1.2.3); run it by hand to bump locally:
//
//   node scripts/set-version.mjs 1.2.3
//
// Files: package.json, package-lock.json, src-tauri/Cargo.toml,
// src-tauri/tauri.conf.json. Cargo.lock follows on the next cargo build.

import { readFileSync, writeFileSync } from "node:fs";

const raw = process.argv[2] ?? "";
const version = raw.replace(/^v/, "");
// Semantic version, with an optional pre-release (1.0.0-rc.1).
if (!/^\d+\.\d+\.\d+(-[0-9A-Za-z.]+)?$/.test(version)) {
  console.error(`Not a version: "${raw}". Use 1.2.3 or v1.2.3.`);
  process.exit(1);
}

// Every check and every read happens before the first write, so a rejected
// version leaves the checkout as it was.
const [, core, pre] = version.match(/^(\d+\.\d+\.\d+)(?:-(.+))?$/);
// Windows MSI versions are numbers only (major.minor.patch.build), so a
// pre-release such as 1.0.0-rc.2 gets its own MSI version, 1.0.0.2. A release
// drops the override and the MSI follows the app version.
const preNumber = pre ? Number((pre.match(/(\d+)(?!.*\d)/) ?? ["0"])[0]) : null;
if (preNumber !== null && preNumber > 65535) {
  console.error(`The pre-release number in ${version} is over 65535, too big for an MSI version.`);
  process.exit(1);
}

const writes = [];
function editJson(path, edit) {
  const data = JSON.parse(readFileSync(path, "utf8"));
  edit(data);
  writes.push([path, `${JSON.stringify(data, null, 2)}\n`]);
}

editJson("package.json", (pkg) => {
  pkg.version = version;
});
editJson("package-lock.json", (lock) => {
  lock.version = version;
  if (lock.packages?.[""]) lock.packages[""].version = version;
});
editJson("src-tauri/tauri.conf.json", (conf) => {
  conf.version = version;
  conf.bundle ??= {};
  conf.bundle.windows ??= {};
  if (preNumber !== null) {
    conf.bundle.windows.wix = { ...conf.bundle.windows.wix, version: `${core}.${preNumber}` };
  } else if (conf.bundle.windows.wix) {
    delete conf.bundle.windows.wix.version;
    if (Object.keys(conf.bundle.windows.wix).length === 0) delete conf.bundle.windows.wix;
  }
  if (Object.keys(conf.bundle.windows).length === 0) delete conf.bundle.windows;
});

const cargoPath = "src-tauri/Cargo.toml";
const cargo = readFileSync(cargoPath, "utf8");
// Only the [package] version: the first `version =` line before any other table.
const updated = cargo.replace(
  /(\[package\][^[]*?\nversion\s*=\s*)"[^"]*"/,
  `$1"${version}"`,
);
if (updated === cargo && !cargo.includes(`version = "${version}"`)) {
  console.error(`Could not find the [package] version in ${cargoPath}.`);
  process.exit(1);
}
writes.push([cargoPath, updated]);

for (const [path, text] of writes) writeFileSync(path, text);

console.log(`Version set to ${version}${preNumber !== null ? ` (MSI ${core}.${preNumber})` : ""}.`);
