# Tokai design

## Surfaces

1. **Quick panel** ([`docs/references/quick-panel.png`](docs/references/quick-panel.png)): tray / `Ctrl+Shift+U` floating utility. Source tabs, daily ring, reset, weekly/burn/confidence, model bars, Open Analytics.
   - **All tab**: one card per provider (Claude, Codex, Cursor). Each card shows the account type with its plan badge, then every limit on one line: label, bar, percent, reset (or a money caption such as `$312 / $400`). API is a bar row after the limits (muted with `–` until its spend can be read). Counts and balances with no cap (credits, uncapped spend, plan status, limit resets) are a label and a value with no bar, in a bottom section below a divider, with **Limit resets always last**. Provider tabs use the same order. No ring: nothing is hidden and nothing is blended. A card's title opens that provider's tab. Percent text stays muted until 50%.
   - **Provider tabs** keep the ring for that provider's tightest limit, with the other limits as rows below.
   - **Missing accounts.** Each provider is *connected*, *not set up* (not installed or not signed in), or *error* (set up, but the read failed). All shows cards only for connected and erroring providers; not-set-up ones collapse into one muted line, `Not connected: Claude · Cursor`, whose names open their tabs. An erroring card stays, with its reason in the warning color. With nothing connected, All shows a short welcome with one setup step per tool. All four tabs always stay (the layout never shifts); a not-set-up tab is dimmed and shows its setup step.
   - Browser preview scenarios: `?mock=none`, `?mock=codex`, `?mock=error` (`src/mocks/scenarios.ts`).
2. **Analytics** ([`docs/references/analytics.png`](docs/references/analytics.png)): full window opened from the panel. Sidebar sources, Analytics/Sources/Settings nav, KPI cards, model table, source donut, 7-day trend, heatmap, confidence footer.

Layout follows those mocks. **Default color system is Dracula.**

## Brand

- Name: Tokai (Token + AI)
- Wordmark: lowercase `tokai`
- Default theme: Dracula

## Theme tokens

JSON themes under `src/themes/` drive `--tokai-*`. Default: Dracula. Editorial / Tokyo Night / Nord remain selectable in Analytics → Settings.

## Window behavior

- Panel mode: ~400×640, undecorated, always on top, bottom-right
- Analytics mode: ~1120×760, resizable, centered, not always on top
- Back to panel restores panel mode
