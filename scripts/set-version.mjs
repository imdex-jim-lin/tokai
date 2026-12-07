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
// Semantic version, with an optional pre-release (1.0.0-rc.1). MSI installers
// only accept numeric pre-releases, so keep those to digits and dots.
if (!/^\d+\.\d+\.\d+(-[0-9A-Za-z.]+)?$/.test(version)) {
  console.error(`Not a version: "${raw}". Use 1.2.3 or v1.2.3.`);
  process.exit(1);
}

function editJson(path, edit) {
  const data = JSON.parse(readFileSync(path, "utf8"));
  edit(data);
  writeFileSync(path, `${JSON.stringify(data, null, 2)}\n`);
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
writeFileSync(cargoPath, updated);

console.log(`Version set to ${version}.`);
