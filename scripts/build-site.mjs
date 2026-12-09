#!/usr/bin/env node
// Assemble the GitHub Pages site into _site/: the page, the guide (site/docs/)
// and the install scripts from site/, the README screenshots they show, and
// the app icon (which the Linux installer also downloads). Run by the Pages workflow; run it locally
// to preview: node scripts/build-site.mjs && npx serve _site

import { cpSync, mkdirSync, rmSync, writeFileSync } from "node:fs";

const out = "_site";
rmSync(out, { recursive: true, force: true });
mkdirSync(`${out}/img`, { recursive: true });

cpSync("site", out, { recursive: true });
// The landing page and the guide (site/docs/) show these.
const shots = [
  ...["panel", "first-run", "analytics", "live", "subagents", "models", "limits"],
  ...["checkup", "autofix", "sources", "settings"],
];
for (const shot of shots) {
  cpSync(`docs/screenshots/${shot}.png`, `${out}/img/${shot}.png`);
}
cpSync("src-tauri/icons/128x128@2x.png", `${out}/icon.png`);
// Serve files as they are; no Jekyll processing.
writeFileSync(`${out}/.nojekyll`, "");

console.log(`Site assembled in ${out}/`);
