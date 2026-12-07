export type Confidence = "high" | "medium" | "low" | "unavailable";

export type SourceId = "all" | "claude" | "codex" | "cursor";

/** Claude (and later other) org shapes. Individual is Free/Pro/Max/Ultra. */
export type AccountMode = "individual" | "team" | "enterprise" | "unknown";

export type IndividualTier = "free" | "pro" | "max" | "ultra" | "unknown";

/** How the user is consuming right now. */
export type PlanMode = "on_plan" | "limit_hit" | "on_credits" | "unknown";

export type UsageLimit = {
  label: string;
  usedPercent: number;
  resetsIn: string;
};

export type ProviderUsage = {
  id: string;
  name: string;
  symbol: string;
  plan: string;
  source: Exclude<SourceId, "all">;
  limits: UsageLimit[];
  confidence: Confidence;
};

export type ModelUsage = {
  id: string;
  name: string;
  source: Exclude<SourceId, "all">;
  usedPercent: number;
  tokensLabel: string;
  remainingPercent: number;
};

export type AccountInfo = {
  mode: AccountMode;
  tier: IndividualTier;
  planLabel: string;
  planMode: PlanMode;
  planModeNote: string;
};

export type PanelKpis = {
  /** Hero ring: 5-hour when present, otherwise weekly. */
  primaryLabel: string;
  primaryUsedPercent: number;
  primaryResetsIn: string;
  /** null when the tier has no session window (common on Ultra). */
  sessionUsedPercent: number | null;
  sessionResetsIn: string | null;
  weeklyUsedPercent: number;
  weeklyResetsIn: string;
  extraUsedPercent: number | null;
  extraDetail: string | null;
  resetsIn: string;
  resetDetail: string;
  burnRateLabel: string;
  burnRateDetail: string;
  /** @deprecated use primaryUsedPercent; kept for older UI paths */
  dailyUsedPercent: number;
};

export type SourceSlice = {
  id: string;
  name: string;
  percent: number;
  colorVar: string;
};

export type TrendDay = {
  label: string;
  value: number;
};

export type HeatDay = {
  label: string;
  intensity: number;
};

export type UsageSnapshot = {
  updatedAt: string;
  account: AccountInfo;
  kpis: PanelKpis;
  models: ModelUsage[];
  providers: ProviderUsage[];
  sources: SourceSlice[];
  trend: TrendDay[];
  heatmap: HeatDay[];
  confidence: Confidence;
  confidenceNote: string;
  trendDeltaLabel: string;
};

export type ThemeTokens = {
  id: string;
  name: string;
  bg: string;
  surface: string;
  border: string;
  fg: string;
  muted: string;
  accent: string;
  good: string;
  warn: string;
  bad: string;
};

export type AppView = "panel" | "analytics";
export type AnalyticsTab = "analytics" | "sources" | "settings";
export type AnalyticsSection = "usage" | "models" | "trends";
export type RangeId = "today" | "7d" | "30d";
