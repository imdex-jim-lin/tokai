import type { ProviderUsage, UsageSnapshot } from "../lib/types";

/**
 * Browser-preview snapshot only (never inside the app): made-up figures for
 * all five tools, used for layout work and the README screenshots.
 */
const now = Math.floor(Date.now() / 1000);
const HOUR = 3600;
const DAY = 86_400;

const claude: ProviderUsage = {
  id: "claude-code",
  name: "Claude Code",
  symbol: "*",
  plan: "Max",
  source: "claude",
  confidence: "high",
  status: "connected",
  fetchedAt: now,
  limits: [
    {
      label: "Current Session",
      usedPercent: 42,
      resetsIn: "2h 10m",
      resetsAt: now + 2 * HOUR + 600,
      windowSecs: 5 * HOUR,
    },
    {
      label: "Weekly · all models",
      usedPercent: 74,
      resetsIn: "3d 4h",
      resetsAt: now + 3 * DAY + 4 * HOUR,
      windowSecs: 7 * DAY,
    },
    {
      label: "Fable weekly",
      usedPercent: 38,
      resetsIn: "3d 4h",
      resetsAt: now + 3 * DAY + 4 * HOUR,
      windowSecs: 7 * DAY,
    },
  ],
  info: [{ label: "Limit resets", detail: "1 · expires in 24d 6h" }],
  resets: [{ title: "One full limit reset", grantedAt: now - 6 * DAY, expiresAt: now + 24 * DAY + 6 * HOUR, count: 1 }],
};

const codex: ProviderUsage = {
  id: "codex",
  name: "Codex",
  symbol: "Cx",
  plan: "Pro 200",
  accountType: "Personal",
  source: "codex",
  confidence: "high",
  status: "connected",
  fetchedAt: now,
  heroLabel: "Weekly limit",
  limits: [
    {
      label: "5-hour limit",
      usedPercent: 23,
      resetsIn: "3h 12m",
      resetsAt: now + 3 * HOUR + 720,
      windowSecs: 5 * HOUR,
    },
    { label: "Weekly limit", usedPercent: 47, resetsIn: "4d 1h", resetsAt: now + 4 * DAY + HOUR, windowSecs: 7 * DAY },
  ],
  info: [{ label: "Limit resets", detail: "2 · expires in 9d 3h" }],
  resets: [
    { title: "Full reset (Weekly + 5 hr)", grantedAt: now - 21 * DAY, expiresAt: now + 9 * DAY + 3 * HOUR, count: 1 },
    { title: "Full reset (Weekly + 5 hr)", grantedAt: now - 4 * DAY, expiresAt: now + 26 * DAY, count: 1 },
  ],
};

const cursor: ProviderUsage = {
  id: "cursor",
  name: "Cursor",
  symbol: "Cu",
  plan: "Pro+",
  accountType: "Personal",
  source: "cursor",
  confidence: "high",
  status: "connected",
  fetchedAt: now,
  heroLabel: "Other models",
  limits: [
    { label: "Cursor models", usedPercent: 34, resetsIn: "18d 2h", resetsAt: now + 18 * DAY, windowSecs: 30 * DAY },
    { label: "Other models", usedPercent: 58, resetsIn: "18d 2h", resetsAt: now + 18 * DAY, windowSecs: 30 * DAY },
    {
      label: "On-demand",
      usedPercent: 25,
      resetsIn: "18d 2h",
      detail: "$12.40 / $50.00",
      resetsAt: now + 18 * DAY,
      windowSecs: 30 * DAY,
    },
    {
      label: "Grok Bot weekly",
      usedPercent: 12,
      resetsIn: "2d 9h",
      resetsAt: now + 2 * DAY + 9 * HOUR,
      windowSecs: 7 * DAY,
    },
  ],
};

const opencode: ProviderUsage = {
  id: "opencode",
  name: "OpenCode",
  symbol: "Oc",
  plan: "Go",
  accountType: "Personal",
  source: "opencode",
  confidence: "high",
  status: "connected",
  fetchedAt: now,
  heroLabel: "Monthly limit",
  limits: [
    {
      label: "5-hour limit",
      usedPercent: 12,
      resetsIn: "3h 40m",
      resetsAt: now + 3 * HOUR + 2400,
      windowSecs: 5 * HOUR,
    },
    {
      label: "Weekly limit",
      usedPercent: 31,
      resetsIn: "5d 20h",
      resetsAt: now + 5 * DAY + 20 * HOUR,
      windowSecs: 7 * DAY,
    },
    {
      label: "Monthly limit",
      usedPercent: 64,
      resetsIn: "25d 1h",
      resetsAt: now + 25 * DAY + HOUR,
      windowSecs: 30 * DAY,
    },
  ],
};

const agy: ProviderUsage = {
  id: "agy",
  name: "Antigravity",
  symbol: "Ag",
  plan: "Google AI",
  accountType: "Personal",
  source: "agy",
  confidence: "high",
  status: "connected",
  fetchedAt: now,
  heroLabel: "Gemini weekly",
  limits: [
    {
      label: "Gemini weekly",
      usedPercent: 36,
      resetsIn: "4d 19h",
      resetsAt: now + 4 * DAY + 19 * HOUR,
      windowSecs: 7 * DAY,
    },
    { label: "Claude and GPT weekly", usedPercent: 0, resetsIn: "n/a", windowSecs: 7 * DAY },
  ],
};

export const mockUsage: UsageSnapshot = {
  updatedAt: new Date().toISOString(),
  account: {
    mode: "individual",
    tier: "max",
    planLabel: "Max",
    planMode: "on_plan",
    planModeNote: "Max plan",
    pockets: ["individual"],
  },
  confidence: "high",
  confidenceNote: "Sample data for the browser preview.",
  trendDeltaLabel: "n/a",
  kpis: {
    primaryLabel: "Current Session",
    primaryUsedPercent: 42,
    primaryResetsIn: "2h 10m",
    sessionUsedPercent: 42,
    sessionResetsIn: "2h 10m",
    weeklyUsedPercent: 74,
    weeklyResetsIn: "3d 4h",
    extraUsedPercent: null,
    extraDetail: null,
    apiUsedPercent: null,
    apiDetail: null,
    resetsIn: "2h 10m",
    resetDetail: "",
    burnRateLabel: "n/a",
    burnRateDetail: "Burn rate needs history",
    dailyUsedPercent: 42,
  },
  models: [
    {
      id: "claude-fable",
      name: "Fable",
      source: "claude",
      usedPercent: 38,
      tokensLabel: "plan",
      remainingPercent: 62,
    },
  ],
  providers: [claude, codex, cursor, opencode, agy],
  sources: [],
  trend: [],
  heatmap: [],
};
