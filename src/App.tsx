import { Show, createSignal, onMount } from "solid-js";
import QuickPanel from "./components/QuickPanel";
import AnalyticsView from "./features/analytics/AnalyticsView";
import { applyTheme, getStoredThemeId, getThemeById } from "./lib/theme";
import type { AppView } from "./lib/types";
import {
  enterAnalyticsMode,
  hideMainWindow,
  showPanel,
} from "./lib/windowMode";
import { mockUsage } from "./mocks/usage";
import "./styles/tokens.css";
import "./styles/panel.css";
import "./styles/analytics.css";

export default function App() {
  const [themeId, setThemeId] = createSignal(getStoredThemeId());
  const [view, setView] = createSignal<AppView>("panel");

  onMount(() => {
    applyTheme(getThemeById(themeId()));
    // Ensure panel mode lands bottom-right even if Rust setup raced Wayland configure.
    void showPanel();
  });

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
          snapshot={mockUsage}
          onOpenAnalytics={() => void openAnalytics()}
          onClose={() => void hideMainWindow()}
        />
      }
    >
      <AnalyticsView
        snapshot={mockUsage}
        themeId={themeId()}
        onThemeChange={handleThemeChange}
        onBackToPanel={() => void backToPanel()}
      />
    </Show>
  );
}
