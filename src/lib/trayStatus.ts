import type { UsageSnapshot } from "./types";

const SHORT_NAMES: Record<string, string> = { claude: "Claude", codex: "Codex", cursor: "Cursor" };

/** A limit at or past this share lights the tray icon's warning dot. */
export const TRAY_WARN_PERCENT = 80;

/**
 * The tray tooltip, "Tokai: Claude 42%, Codex 80%": each connected tool's
 * most-used limit, so a glance says whether to open the panel.
 */
export function trayStatus(snapshot: UsageSnapshot): { tooltip: string; warn: boolean } {
  const parts: string[] = [];
  let warn = false;
  for (const provider of snapshot.providers) {
    if (provider.status && provider.status !== "connected") continue;
    if (!provider.limits.length) continue;
    const top = Math.max(...provider.limits.map((limit) => limit.usedPercent));
    if (top >= TRAY_WARN_PERCENT) warn = true;
    parts.push(`${SHORT_NAMES[provider.source] ?? provider.name} ${Math.round(top)}%`);
  }
  return { tooltip: parts.length ? `Tokai: ${parts.join(", ")}` : "Tokai", warn };
}
