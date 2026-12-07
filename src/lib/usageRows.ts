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
