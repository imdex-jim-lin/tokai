import { invoke, isTauri } from "@tauri-apps/api/core";
import type { UsageSnapshot } from "./types";
import { mockUsage } from "../mocks/usage";

/** Longest a refresh may take before it is treated as failed. */
const SNAPSHOT_TIMEOUT_MS = 30_000;

/** True when running in a plain browser (vite preview), where mock data is expected. */
export const isBrowserPreview = !isTauri();

/**
 * Live snapshot from Rust providers. Mock data is only for the browser preview:
 * inside the app a failure rejects, so fake numbers never pose as real usage.
 */
export async function getUsageSnapshot(): Promise<UsageSnapshot> {
  if (isBrowserPreview) {
    const { scenario } = await import("../mocks/scenarios");
    return scenario(new URLSearchParams(window.location.search).get("mock")) ?? mockUsage;
  }
  let timer = 0;
  const timeout = new Promise<never>((_, reject) => {
    timer = window.setTimeout(
      () => reject(new Error("usage refresh timed out")),
      SNAPSHOT_TIMEOUT_MS,
    );
  });
  try {
    return await Promise.race([invoke<UsageSnapshot>("get_usage_snapshot"), timeout]);
  } finally {
    window.clearTimeout(timer);
  }
}

/** A snapshot with no providers, used while loading or after a first-load failure. */
export function emptySnapshot(note: string): UsageSnapshot {
  return {
    updatedAt: "",
    account: {
      mode: "unknown",
      tier: "unknown",
      planLabel: "",
      planMode: "unknown",
      planModeNote: note,
      pockets: [],
    },
    kpis: {
      primaryLabel: "",
      primaryUsedPercent: 0,
      primaryResetsIn: "n/a",
      sessionUsedPercent: null,
      sessionResetsIn: null,
      weeklyUsedPercent: 0,
      weeklyResetsIn: "n/a",
      extraUsedPercent: null,
      extraDetail: null,
      apiUsedPercent: null,
      apiDetail: null,
      resetsIn: "n/a",
      resetDetail: "",
      burnRateLabel: "n/a",
      burnRateDetail: "",
      dailyUsedPercent: 0,
    },
    models: [],
    providers: [],
    sources: [],
    trend: [],
    heatmap: [],
    confidence: "unavailable",
    confidenceNote: note,
    trendDeltaLabel: "n/a",
  };
}
