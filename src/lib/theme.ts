import type { ThemeTokens } from "./types";
import dracula from "../themes/dracula.json";
import editorial from "../themes/editorial.json";
import tokyoNight from "../themes/tokyo-night.json";
import nord from "../themes/nord.json";

const STORAGE_KEY = "tokai-theme";
const STORAGE_VERSION_KEY = "tokai-theme-version";
const STORAGE_VERSION = "4";
const DEFAULT_THEME_ID = "dracula";

export const themes: ThemeTokens[] = [
  dracula as ThemeTokens,
  editorial as ThemeTokens,
  tokyoNight as ThemeTokens,
  nord as ThemeTokens,
];

export function getThemeById(id: string): ThemeTokens {
  return themes.find((t) => t.id === id) ?? (dracula as ThemeTokens);
}

export function getStoredThemeId(): string {
  try {
    if (localStorage.getItem(STORAGE_VERSION_KEY) !== STORAGE_VERSION) {
      localStorage.setItem(STORAGE_KEY, DEFAULT_THEME_ID);
      localStorage.setItem(STORAGE_VERSION_KEY, STORAGE_VERSION);
      return DEFAULT_THEME_ID;
    }
    return localStorage.getItem(STORAGE_KEY) ?? DEFAULT_THEME_ID;
  } catch {
    return DEFAULT_THEME_ID;
  }
}

export function applyTheme(theme: ThemeTokens): void {
  const root = document.documentElement;
  root.style.setProperty("--tokai-fg", theme.fg);
  root.style.setProperty("--tokai-muted", theme.muted);
  root.style.setProperty("--tokai-accent", theme.accent);
  root.style.setProperty("--tokai-good", theme.good);
  root.style.setProperty("--tokai-warn", theme.warn);
  root.style.setProperty("--tokai-bad", theme.bad);

  if (theme.id === "dracula") {
    root.style.setProperty("--tokai-bg", "#1e1f29");
    root.style.setProperty("--tokai-bg-elevated", "rgba(40, 42, 54, 0.92)");
    root.style.setProperty("--tokai-surface", "rgba(49, 51, 65, 0.88)");
    root.style.setProperty("--tokai-border", "rgba(68, 71, 90, 0.9)");
    root.style.setProperty("--tokai-border-soft", "rgba(68, 71, 90, 0.55)");
    root.style.setProperty("--tokai-fill", "#c9a0fa");
    root.style.setProperty("--tokai-cyan", "#8BE9FD");
    root.style.setProperty("--tokai-pink", "#FF79C6");
    root.style.setProperty("--tokai-sidebar", "#191a21");
    root.style.setProperty("--tokai-canvas", "#23242f");
    root.style.setProperty("--tokai-card", "#2b2d3a");
  } else {
    root.style.setProperty("--tokai-bg", theme.bg);
    root.style.setProperty("--tokai-bg-elevated", theme.bg);
    root.style.setProperty("--tokai-surface", theme.surface);
    root.style.setProperty("--tokai-border", theme.border);
    root.style.setProperty("--tokai-border-soft", theme.border);
    root.style.setProperty("--tokai-fill", theme.accent);
    root.style.setProperty("--tokai-cyan", theme.accent);
    root.style.setProperty("--tokai-pink", theme.warn);
    root.style.setProperty("--tokai-sidebar", theme.bg);
    root.style.setProperty("--tokai-canvas", theme.surface);
    root.style.setProperty("--tokai-card", theme.surface);
  }

  try {
    localStorage.setItem(STORAGE_KEY, theme.id);
  } catch {
    // ignore
  }
}
