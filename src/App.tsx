import { Show, createEffect, createSignal, onCleanup, onMount } from "solid-js";
import QuickPanel from "./components/QuickPanel";
import AnalyticsView from "./features/analytics/AnalyticsView";
import { applyTheme, getStoredThemeId, getThemeById } from "./lib/theme";
import type { AppView, UsageSnapshot } from "./lib/types";
import { emptySnapshot, getUsageSnapshot } from "./lib/usage";
import {
  enterAnalyticsMode,
  hideMainWindow,
  showPanel,
} from "./lib/windowMode";
import "./styles/tokens.css";
import "./styles/panel.css";
import "./styles/analytics.css";

const REFRESH_INTERVAL_KEY = "tokai.refresh.ms";
const REFRESH_OPTIONS = [
  { ms: 60_000, label: "1m" },
  { ms: 120_000, label: "2m" },
  { ms: 300_000, label: "5m" },
  { ms: 600_000, label: "10m" },
  { ms: 1_800_000, label: "30m" },
] as const;
const DEFAULT_REFRESH_MS = 300_000;

function readRefreshInterval(): number {
  try {
    const stored = Number(localStorage.getItem(REFRESH_INTERVAL_KEY));
    if (REFRESH_OPTIONS.some((option) => option.ms === stored)) return stored;
  } catch {
    // ignore quota / private mode
  }
  return DEFAULT_REFRESH_MS;
}

export default function App() {
  const [themeId, setThemeId] = createSignal(getStoredThemeId());
  const [view, setView] = createSignal<AppView>("panel");
  const [snapshot, setSnapshot] = createSignal<UsageSnapshot>(emptySnapshot("Loading usage…"));
  let haveLiveSnapshot = false;
  const [refreshing, setRefreshing] = createSignal(false);
  const [refreshMs, setRefreshMs] = createSignal(readRefreshInterval());
  let refreshInFlight = false;
  let refreshCancelled = false;

  async function refreshSnapshot() {
    if (refreshInFlight) return;
    refreshInFlight = true;
    setRefreshing(true);
    try {
      const next = await getUsageSnapshot();
      if (!refreshCancelled) {
        setSnapshot(next);
        haveLiveSnapshot = true;
      }
    } catch (err) {
      console.error("[tokai] usage refresh failed", err);
      // Keep the last real snapshot; only replace the loading state.
      if (!refreshCancelled && !haveLiveSnapshot) {
        setSnapshot(emptySnapshot(`Could not load usage. ${String(err)}`));
      }
    } finally {
      refreshInFlight = false;
      if (!refreshCancelled) setRefreshing(false);
    }
  }

  onMount(() => {
    applyTheme(getThemeById(themeId()));
    // Ensure panel mode lands bottom-right even if Rust setup raced Wayland configure.
    void showPanel();

    refreshCancelled = false;
    void refreshSnapshot();
    onCleanup(() => {
      refreshCancelled = true;
    });
  });

  createEffect(() => {
    const ms = refreshMs();
    const timer = window.setInterval(() => void refreshSnapshot(), ms);
    onCleanup(() => window.clearInterval(timer));
  });

  function handleRefreshInterval(ms: number) {
    setRefreshMs(ms);
    try {
      localStorage.setItem(REFRESH_INTERVAL_KEY, String(ms));
    } catch {
      // ignore quota / private mode
    }
  }

  function handleThemeChange(nextId: string) {
    setThemeId(nextId);
    applyTheme(getThemeById(nextId));
  }

  async function openAnalytics() {
    setView("analytics");
    await enterAnalyticsMode();
  }

  async function backToPanel() {
    setView("panel");
    await showPanel();
  }

  return (
    <Show
      when={view() === "analytics"}
      fallback={
        <QuickPanel
          snapshot={snapshot()}
          refreshing={refreshing()}
          refreshMs={refreshMs()}
          refreshOptions={REFRESH_OPTIONS}
          onRefreshInterval={handleRefreshInterval}
          onRefresh={() => void refreshSnapshot()}
          onOpenAnalytics={() => void openAnalytics()}
          onClose={() => void hideMainWindow()}
        />
      }
    >
      <AnalyticsView
        snapshot={snapshot()}
        themeId={themeId()}
        onThemeChange={handleThemeChange}
        onBackToPanel={() => void backToPanel()}
      />
    </Show>
  );
}
