/** Value rows (no cap, no bar) sit in a bottom section; limit resets close it. */
export const RESETS_LABEL = "Limit resets";

export function bottomRows<T extends { label: string }>(rows: readonly T[]): T[] {
  return [
    ...rows.filter((row) => row.label !== RESETS_LABEL),
    ...rows.filter((row) => row.label === RESETS_LABEL),
  ];
}

/** What the API row says for providers whose API spend Tokai cannot read yet. */
export const API_SEPARATE = "Separate from the plan";

/** Figures older than this get an age label so stale data never passes as live. */
const STALE_AFTER_SECS = 10 * 60;

/** "as of 12h ago" for old figures; null while they are fresh or undated. */
export function staleLabel(fetchedAt: number | null | undefined, nowMs = Date.now()): string | null {
  if (!fetchedAt) return null;
  const age = Math.floor(nowMs / 1000) - fetchedAt;
  if (age < STALE_AFTER_SECS) return null;
  if (age < 3600) return `as of ${Math.floor(age / 60)}m ago`;
  if (age < 86_400) return `as of ${Math.floor(age / 3600)}h ago`;
  return `as of ${Math.floor(age / 86_400)}d ago`;
}

/** The sentence a tab or card shows when a provider has no figures. */
export function unavailableNote(
  name: string,
  status: "connected" | "not_set_up" | "error" | undefined,
  reason: string | undefined,
): string {
  const why = reason?.trim() ?? "";
  if (status === "not_set_up") return `${name} is not connected. ${why}`.trim();
  if (status === "error") return `Couldn't read ${name} usage. ${why}`.trim();
  return why || `${name} reported no usage figures yet.`;
}
