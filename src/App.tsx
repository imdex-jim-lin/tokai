import { Show, createEffect, createSignal, onCleanup, onMount } from "solid-js";
import QuickPanel from "./components/QuickPanel";
import AnalyticsView from "./features/analytics/AnalyticsView";
import {
  applyTheme,
  getStoredAppearance,
  getStoredThemeId,
  getThemeById,
  storeAppearance,
  type Appearance,
} from "./lib/theme";
import type { AppView, UsageSnapshot } from "./lib/types";
import { listen } from "@tauri-apps/api/event";
import { trayStatus } from "./lib/trayStatus";
import { expirePending, keepLastFigures } from "./lib/usageRows";
import {
  checkingSnapshot,
  emptySnapshot,
  getUsageSnapshot,
  isBrowserPreview,
  isPreviewFirstRun,
  onUsagePartial,
  saveSnapshot,
  savedSnapshot,
} from "./lib/usage";
import {
  enterAnalyticsMode,
  closePanel,
  getTrayMode,
  setTrayStatus,
  enterPanelMode,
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
  const [appearance, setAppearance] = createSignal<Appearance>(getStoredAppearance());
  // Browser preview only: `?view=analytics` opens Analytics directly.
  const [view, setView] = createSignal<AppView>(
    isBrowserPreview && new URLSearchParams(window.location.search).get("view") === "analytics"
      ? "analytics"
      : "panel",
  );
  // A first launch has no saved snapshot: it shows every tool being checked and
  // fills in each as it answers. Later launches open on the saved figures.
  const saved = isPreviewFirstRun ? null : savedSnapshot();
  const firstRun = !saved;
  const [snapshot, setSnapshot] = createSignal<UsageSnapshot>(
    saved ? saved.snapshot : checkingSnapshot(),
  );
  /** When the shown figures were saved, while they are a previous launch's. */
  const [savedAt, setSavedAt] = createSignal<number | null>(saved?.savedAt ?? null);
  const [refreshFailed, setRefreshFailed] = createSignal(false);
  let haveLiveSnapshot = false;
  const [refreshing, setRefreshing] = createSignal(false);
  const [refreshMs, setRefreshMs] = createSignal(readRefreshInterval());
  let refreshInFlight = false;
  let refreshCancelled = false;
  /** Counts refreshes, so a late reply never overwrites a newer one. */
  let generation = 0;

  function commit(next: UsageSnapshot) {
    // A provider whose read failed keeps its last figures, marked as failed.
    const merged = keepLastFigures(snapshot(), next);
    setSnapshot(merged);
    haveLiveSnapshot = true;
    setSavedAt(null);
    setRefreshFailed(false);
    saveSnapshot(merged);
  }

  async function refreshSnapshot() {
    if (refreshInFlight) return;
    refreshInFlight = true;
    const gen = ++generation;
    setRefreshing(true);
    try {
      const next = await getUsageSnapshot((late) => {
        if (gen === generation && !refreshInFlight && !refreshCancelled) commit(late);
      });
      if (!refreshCancelled) commit(next);
    } catch (err) {
      console.error("[tokai] usage refresh failed", err);
      // Keep the last real snapshot (this launch's or a saved one); only
      // replace the loading state. Tools that already answered stay.
      if (!refreshCancelled && !haveLiveSnapshot) {
        if (savedAt() !== null) setRefreshFailed(true);
        else if (snapshot().providers.length) setSnapshot(expirePending(snapshot(), `No answer in time. ${String(err)}`));
        else setSnapshot(emptySnapshot(`Could not load usage. ${String(err)}`));
      }
    } finally {
      refreshInFlight = false;
      if (!refreshCancelled) setRefreshing(false);
    }
  }

  onMount(() => {
    applyTheme(getThemeById(themeId()), appearance());
    // Rust shows the panel at startup, or keeps it in the tray on a login start;
    // QuickPanel's fitPanelHeight parks it bottom-right once it has a size.

    refreshCancelled = false;
    // Tool by tool, only while a first launch is still filling in.
    const stopPartials = onUsagePartial((partial) => {
      // Only while a refresh waits: a partial after the deadline would bring back "Checking…".
      if (firstRun && !haveLiveSnapshot && refreshInFlight && !refreshCancelled) setSnapshot(partial);
    });
    void refreshSnapshot();
    onCleanup(() => {
      refreshCancelled = true;
      stopPartials();
    });
  });

  // Tray mode: the X hides to the tray instead of quitting. Re-checked when
  // the window gains focus, since a tray extension can be turned on or off.
  const [trayMode, setTrayMode] = createSignal(false);
  onMount(() => {
    const check = () => void getTrayMode().then(setTrayMode);
    check();
    window.addEventListener("focus", check);
    onCleanup(() => window.removeEventListener("focus", check));
    if (isBrowserPreview) return;
    const stops = [
      listen("tray-refresh", () => void refreshSnapshot()),
      listen("tray-open-analytics", () => void openAnalytics()),
    ];
    onCleanup(() => stops.forEach((stop) => void stop.then((unlisten) => unlisten())));
  });

  // The tray tooltip follows each complete snapshot.
  createEffect(() => {
    const current = snapshot();
    if (current.pending?.length || !current.providers.length || isBrowserPreview) return;
    const { tooltip, warn } = trayStatus(current);
    void setTrayStatus(tooltip, warn);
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
    applyTheme(getThemeById(nextId), appearance());
  }

  function handleAppearanceChange(next: Appearance) {
    setAppearance(next);
    storeAppearance(next);
    applyTheme(getThemeById(themeId()), next);
  }

  async function openAnalytics() {
    setView("analytics");
    await enterAnalyticsMode();
  }

  async function backToPanel() {
    setView("panel");
    await enterPanelMode();
  }

  return (
    <Show
      when={view() === "analytics"}
      fallback={
        <QuickPanel
          snapshot={snapshot()}
          firstRun={firstRun}
          savedAt={savedAt()}
          refreshFailed={refreshFailed()}
          refreshing={refreshing()}
          refreshMs={refreshMs()}
          refreshOptions={REFRESH_OPTIONS}
          onRefreshInterval={handleRefreshInterval}
          onRefresh={() => void refreshSnapshot()}
          onOpenAnalytics={() => void openAnalytics()}
          trayMode={trayMode()}
          onClose={() => void closePanel()}
        />
      }
    >
      <AnalyticsView
        snapshot={snapshot()}
        themeId={themeId()}
        onThemeChange={handleThemeChange}
        appearance={appearance()}
        onAppearanceChange={handleAppearanceChange}
        refreshing={refreshing()}
        refreshMs={refreshMs()}
        refreshOptions={REFRESH_OPTIONS}
        onRefreshInterval={handleRefreshInterval}
        onRefresh={() => refreshSnapshot()}
        onBackToPanel={() => void backToPanel()}
      />
    </Show>
  );
}
