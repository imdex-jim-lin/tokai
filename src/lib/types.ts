export type Confidence = "high" | "medium" | "low" | "unavailable";

export type SourceId = "all" | "claude" | "codex" | "cursor";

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

export type PanelKpis = {
  dailyUsedPercent: number;
  weeklyUsedPercent: number;
  resetsIn: string;
  resetDetail: string;
  burnRateLabel: string;
  burnRateDetail: string;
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
