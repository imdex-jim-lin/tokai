# Tokai design

## Surfaces

1. **Quick panel** ([`docs/references/quick-panel.png`](docs/references/quick-panel.png)): tray / `Ctrl+Shift+U` floating utility. Source tabs, daily ring, reset, weekly/burn/confidence, model bars, Open Analytics.
   - **All tab**: one plan chip per provider (provider mark + plan). The ring is the single tightest limit across providers, labelled with its provider; it never blends percentages. Below it, one row per other provider with that provider's tightest limit, sorted fullest first. Chips and rows open the provider's tab.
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
