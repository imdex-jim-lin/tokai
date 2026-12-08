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
  opencode: stub(
    "opencode",
    "OpenCode",
    "not_set_up",
    "Install OpenCode, then run opencode auth login and choose OpenCode Go.",
  ),
  agy: stub(
    "agy",
    "Antigravity",
    "not_set_up",
    "Install Antigravity (agy), then run agy and sign in with Google.",
  ),
};

function withProviders(providers: ProviderUsage[]): UsageSnapshot {
  return { ...emptySnapshot(""), providers };
}

export function scenario(name: string | null): UsageSnapshot | null {
  switch (name) {
    case "core":
      // The common setup: Claude Code, Codex and Cursor (README screenshots).
      return {
        ...mockUsage,
        providers: mockUsage.providers.filter((p) => ["claude", "codex", "cursor"].includes(p.source)),
      };
    case "none":
      return withProviders(Object.values(notSetUp));
    case "codex":
      return withProviders([notSetUp.claude, codexPlus, notSetUp.cursor, notSetUp.opencode, notSetUp.agy]);
    case "error":
      return {
        ...mockUsage,
        providers: [
          ...mockUsage.providers.filter((p) => p.source === "claude"),
          stub("codex", "Codex", "error", "Codex sign-in expired. Open Codex once to refresh it."),
          notSetUp.cursor,
          notSetUp.opencode,
          stub("agy", "Antigravity", "error", "agy /usage failed. Run agy once and sign in with Google."),
        ],
      };
    default:
      return null;
  }
}
