# Tokai design

## Surfaces

1. **Quick panel** ([`docs/references/quick-panel.png`](docs/references/quick-panel.png)): tray / `Ctrl+Shift+U` floating utility. Source tabs, daily ring, reset, weekly/burn/confidence, model bars, Open Analytics.
   - **All tab**: one card per provider (Claude, Codex, Cursor). Each card shows the account type with its plan badge, then every limit on one line: label, bar, percent, reset (or a money caption such as `$312 / $400`). API is a bar row after the limits (muted with `–` until its spend can be read). Counts and balances with no cap (credits, uncapped spend, plan status, limit resets) are a label and a value with no bar, in a bottom section below a divider, with **Limit resets always last**. Provider tabs use the same order. No ring: nothing is hidden and nothing is blended. A card's title opens that provider's tab. Percent text stays muted until 50%.
   - **Provider tabs** keep the ring for that provider's tightest limit, with the other limits as rows below.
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
