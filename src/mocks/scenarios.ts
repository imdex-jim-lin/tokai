import type { ProviderUsage, UsageSnapshot } from "../lib/types";
import { emptySnapshot } from "../lib/usage";
import { mockUsage } from "./usage";

/**
 * Browser-preview snapshots for account shapes this machine may not have.
 * Open the preview with `?mock=none`, `?mock=codex`, or `?mock=error`.
 * Never used inside the app.
 */

function stub(
  source: ProviderUsage["source"],
  name: string,
  status: "not_set_up" | "error",
  note: string,
): ProviderUsage {
  return {
    id: source,
    name,
    symbol: "",
    plan: "Unavailable",
    accountType: "",
    source,
    limits: [],
    confidence: "unavailable",
    note,
    status,
  };
}

const codexPlus: ProviderUsage = {
  id: "codex",
  name: "Codex",
  symbol: "Cx",
  plan: "Plus",
  accountType: "Personal",
  source: "codex",
  confidence: "high",
  heroLabel: "Weekly limit",
  limits: [
    { label: "5-hour limit", usedPercent: 0, resetsIn: "5h 0m" },
    { label: "Weekly limit", usedPercent: 80, resetsIn: "3d 4h" },
  ],
  info: [{ label: "Limit resets", detail: "2 · expires in 5d 2h" }],
  status: "connected",
};

const notSetUp = {
  claude: stub("claude", "Claude Code", "not_set_up", "Install Claude Code, then run claude /login."),
  codex: stub("codex", "Codex", "not_set_up", "Install Codex, then run codex login."),
  cursor: stub("cursor", "Cursor", "not_set_up", "Install Cursor and sign in."),
};

function withProviders(providers: ProviderUsage[]): UsageSnapshot {
  return { ...emptySnapshot(""), providers };
}

export function scenario(name: string | null): UsageSnapshot | null {
  switch (name) {
    case "none":
      return withProviders([notSetUp.claude, notSetUp.codex, notSetUp.cursor]);
    case "codex":
      return withProviders([notSetUp.claude, codexPlus, notSetUp.cursor]);
    case "error":
      return {
        ...mockUsage,
        providers: [
          ...mockUsage.providers.filter((p) => p.source === "claude"),
          stub("codex", "Codex", "error", "Codex sign-in expired. Open Codex once to refresh it."),
          notSetUp.cursor,
        ],
      };
    default:
      return null;
  }
}
