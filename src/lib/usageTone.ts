/** Quota color: green under 50%, yellow from 50%, red from 80%. */
export function usageTone(usedPercent: number): string {
  if (usedPercent >= 80) return "var(--tokai-bad)";
  if (usedPercent >= 50) return "var(--tokai-warn)";
  return "var(--tokai-good)";
}
