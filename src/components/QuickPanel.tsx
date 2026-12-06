import { For, Show, createEffect, createMemo, createSignal, onCleanup, onMount } from "solid-js";
import type { SourceId, UsageSnapshot } from "../lib/types";
import { fitPanelHeight, setPanelPinned, startWindowDrag } from "../lib/windowMode";
import ProgressBar from "./ProgressBar";
import {
  ChartIcon,
  ClaudeIcon,
  CloseIcon,
  CodexIcon,
  CursorIcon,
  ExternalIcon,
  ModelMark,
  PinIcon,
  ShiftArrowIcon,
} from "./icons";

const PIN_STORAGE_KEY = "tokai.panel.pinned";

type QuickPanelProps = {
  snapshot: UsageSnapshot;
  onOpenAnalytics: () => void;
  onClose: () => void;
};

const TABS: { id: SourceId; label: string }[] = [
  { id: "all", label: "All" },
  { id: "claude", label: "Claude" },
  { id: "codex", label: "Codex" },
  { id: "cursor", label: "Cursor" },
];

export default function QuickPanel(props: QuickPanelProps) {
  const [source, setSource] = createSignal<SourceId>("all");
  const [pinned, setPinned] = createSignal(
    (() => {
      try {
        return localStorage.getItem(PIN_STORAGE_KEY) === "1";
      } catch {
        return false;
      }
    })(),
  );
  let panelEl: HTMLDivElement | undefined;

  const models = createMemo(() => {
    const selected = source();
    if (selected === "all") return props.snapshot.models;
    return props.snapshot.models.filter((m) => m.source === selected);
  });

  const dailyLeft = () => Math.max(0, 100 - props.snapshot.kpis.dailyUsedPercent);
  const daily = () => props.snapshot.kpis.dailyUsedPercent;
  const radius = 29;
  const circumference = 2 * Math.PI * radius;
  const offset = () => circumference * (1 - daily() / 100);

  let lastFitHeight = 0;

  function syncPanelHeight() {
    const el = panelEl;
    if (!el) return;
    const style = getComputedStyle(el);
    const marginY =
      (parseFloat(style.marginTop) || 0) + (parseFloat(style.marginBottom) || 0);
    // offsetHeight = content + padding + border; margins sit outside and must
    // be counted or the opaque window clips the rounded bottom edge.
    const height = Math.ceil(el.offsetHeight + marginY + 10);
    if (!(height > 0) || height === lastFitHeight) return;
    lastFitHeight = height;
    void fitPanelHeight(height);
  }

  onMount(() => {
    document.documentElement.classList.add("tokai-panel-mode");
    void setPanelPinned(pinned());
    syncPanelHeight();
    requestAnimationFrame(() => {
      syncPanelHeight();
      requestAnimationFrame(syncPanelHeight);
    });

    let roTimer = 0;
    const ro = new ResizeObserver(() => {
      window.clearTimeout(roTimer);
      roTimer = window.setTimeout(() => syncPanelHeight(), 16);
    });
    if (panelEl) ro.observe(panelEl);
    onCleanup(() => {
      window.clearTimeout(roTimer);
      ro.disconnect();
    });
  });

  onCleanup(() => {
    document.documentElement.classList.remove("tokai-panel-mode");
  });

  async function togglePinned() {
    const next = !pinned();
    setPinned(next);
    try {
      localStorage.setItem(PIN_STORAGE_KEY, next ? "1" : "0");
    } catch {
      // ignore quota / private mode
    }
    await setPanelPinned(next);
  }

  createEffect(() => {
    // Re-fit when the visible model list changes (tabs / new rows).
    const count = models().length;
    void count;
    let cancelled = false;
    const run = () => {
      if (!cancelled) syncPanelHeight();
    };
    requestAnimationFrame(() => requestAnimationFrame(run));
    const t = window.setTimeout(run, 80);
    onCleanup(() => {
      cancelled = true;
      clearTimeout(t);
    });
  });

  function onHeaderMouseDown(e: MouseEvent) {
    const target = e.target as HTMLElement;
    if (target.closest("button, a, input, textarea, select, [data-no-drag]")) return;
    if (e.button !== 0) return;
    void startWindowDrag();
  }

  return (
    <div class="panel" ref={panelEl}>
      <header class="panel__header" onMouseDown={onHeaderMouseDown}>
        <div class="panel__brand">
          <span class="panel__mark">
            <ChartIcon />
          </span>
          <span class="panel__brand-name">tokai</span>
        </div>
        <div class="panel__actions" data-no-drag>
          <span class="panel__shortcut" title="Ctrl + Shift + U" aria-label="Shortcut Ctrl Shift U">
            <kbd class="panel__key">Ctrl</kbd>
            <span class="panel__shortcut-plus" aria-hidden="true">
              +
            </span>
            <kbd class="panel__key panel__key--icon" aria-hidden="true">
              <ShiftArrowIcon />
            </kbd>
            <span class="panel__shortcut-plus" aria-hidden="true">
              +
            </span>
            <kbd class="panel__key">U</kbd>
          </span>
          <button
            class={`panel__icon-btn${pinned() ? " is-active" : ""}`}
            type="button"
            aria-label={pinned() ? "Unpin panel" : "Pin panel"}
            aria-pressed={pinned()}
            title={pinned() ? "Pinned: stays on top" : "Unpinned: hides when you leave"}
            onClick={() => void togglePinned()}
          >
            <PinIcon />
          </button>
          <button class="panel__icon-btn" type="button" aria-label="Close panel" onClick={props.onClose}>
            <CloseIcon />
          </button>
        </div>
      </header>

      <div class="panel__tabs" role="tablist" aria-label="Sources">
        <For each={TABS}>
          {(tab) => (
            <button
              class={`panel__tab${source() === tab.id ? " is-active" : ""}`}
              type="button"
              role="tab"
              aria-selected={source() === tab.id}
              onClick={() => setSource(tab.id)}
            >
              <Show when={tab.id === "claude"}>
                <span class="panel__tab-icon claude">
                  <ClaudeIcon />
                </span>
              </Show>
              <Show when={tab.id === "codex"}>
                <span class="panel__tab-icon codex">
                  <CodexIcon />
                </span>
              </Show>
              <Show when={tab.id === "cursor"}>
                <span class="panel__tab-icon cursor">
                  <CursorIcon />
                </span>
              </Show>
              {tab.label}
            </button>
          )}
        </For>
      </div>

      <section class="panel__hero">
        <div class="panel__hero-top">
          <div class="ring-mini" aria-hidden="true">
            <svg class="ring-mini__svg" viewBox="0 0 74 74">
              <circle class="ring-mini__track" cx="37" cy="37" r={radius} />
              <circle
                class="ring-mini__value"
                cx="37"
                cy="37"
                r={radius}
                stroke="var(--tokai-fill)"
                stroke-dasharray={`${circumference}`}
                stroke-dashoffset={`${offset()}`}
              />
            </svg>
            <div class="ring-mini__center">{daily()}%</div>
          </div>
          <div class="panel__hero-copy">
            <div class="panel__hero-title">Daily Allowance</div>
            <div class="panel__hero-sub">{dailyLeft()}% remaining</div>
          </div>
          <div class="panel__hero-reset">Reset in {props.snapshot.kpis.resetsIn}</div>
        </div>

        <div class="panel__hero-metrics">
          <div>
            <span class="panel__metric-label">Weekly</span>
            <span class="panel__metric-value">{props.snapshot.kpis.weeklyUsedPercent}% used</span>
          </div>
          <div>
            <span class="panel__metric-label">Burn Rate</span>
            <span class="panel__metric-value">{props.snapshot.kpis.burnRateLabel}</span>
          </div>
          <div>
            <span class="panel__metric-label">Confidence</span>
            <span class="panel__metric-value panel__confidence">
              <span class="panel__dot" />
              High
            </span>
          </div>
        </div>
      </section>

      <div class="panel__models" data-no-drag>
        <For each={models()}>
          {(model) => (
            <div class="model-row">
              <ModelMark source={model.source} />
              <span class="model-row__name">{model.name}</span>
              <ProgressBar usedPercent={model.usedPercent} tone="accent" />
              <span class="model-row__pct">{model.usedPercent}%</span>
            </div>
          )}
        </For>
      </div>

      <footer class="panel__footer">
        <button class="panel__analytics" type="button" onClick={props.onOpenAnalytics}>
          <span>Open Analytics...</span>
          <ExternalIcon />
        </button>
      </footer>
    </div>
  );
}
