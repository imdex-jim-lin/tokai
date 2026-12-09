# Contributing to Tokai

Thanks for wanting to help. Tokai is young, and there is plenty to do:

- **Your plan looks wrong?** Open an issue with what the provider's own dashboard shows next to what Tokai shows. Plans and pockets differ a lot between accounts, and real examples are the most useful thing you can give.
- **macOS and Windows testers.** Linux is the platform verified day to day. Reports from other systems, with screenshots, help a lot.
- **New providers.** Another coding tool with usage limits? Adapters live in `src-tauri/src/providers/`; [AGENTS.md](AGENTS.md) describes the shape.
- **Bugs, docs, themes.** Small pull requests are welcome.

## Set up

You need Node.js 20+, stable Rust and the [Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/) (on Linux also `libdbus-1-dev`).

```bash
npm install
npm run tauri:dev     # the app, with your real sign-ins
npm run dev           # the UI alone at http://localhost:5199, with sample data
```

## Before a pull request

```bash
npm run check   # typecheck, Biome, Knip, jscpd, architecture guard, unit checks, build
cd src-tauri && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

`npm run lint -- --write` applies Biome's formatting and safe fixes. A file over its size cap must be split, not raised: `scripts/size-ratchet.json` only shrinks (`npm run check:arch -- --update` lowers an entry after a file gets smaller). Every Rust `#[allow]` needs `reason = "..."` and every `biome-ignore` a reason after `:`.

CI runs the Rust checks on Linux, macOS and Windows, and `npm run check` plus `cargo machete` in the `quality` job.

## Ground rules

- **Read-only.** Tokai never refreshes, rewrites or deletes another tool's sign-in. Rotating a token can sign that tool out. `read_only_tests` guards this.
- **Never call a model to measure usage.** Read what the tools already record or report.
- **Keep limits apart.** Different plans, pockets and wallets are never merged into one percentage.
- **No secrets in issues.** Redact tokens, emails and account ids from logs and screenshots.

The full set of conventions is in [AGENTS.md](AGENTS.md) and [DESIGN.md](DESIGN.md).

## Support the project

If Tokai saves you a surprise limit, you can [sponsor it on GitHub](https://github.com/sponsors/rsaz). It is entirely optional and appreciated.
