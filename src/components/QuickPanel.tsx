import { For, Show, createEffect, createMemo, createSignal, onCleanup, onMount } from "solid-js";
import type { SourceId, UsageSnapshot } from "../lib/types";
import { usageTone } from "../lib/usageTone";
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
  RefreshIcon,
} from "./icons";

const PIN_STORAGE_KEY = "tokai.panel.pinned";

type RefreshOption = { ms: number; label: string };

type QuickPanelProps = {
  snapshot: UsageSnapshot;
  refreshing?: boolean;
  refreshMs: number;
  refreshOptions: readonly RefreshOption[];
  onRefreshInterval: (ms: number) => void;
  onRefresh: () => void;
  onOpenAnalytics: () => void;
  onClose: () => void;
};

/** Rows that measure the included plan (mirrors `PLAN_LABELS` in cursor/map.rs). */
const CURSOR_PLAN_LABELS = new Set(["Cursor models", "Other models", "Included", "Requests"]);

/** A reset caption, or null when the provider gave no usable time. */
function resetCaption(resetsIn: string | null | undefined): string | null {
  if (!resetsIn || resetsIn === "n/a" || resetsIn === "unknown") return null;
  if (resetsIn === "weekly" || resetsIn === "monthly") return `Resets ${resetsIn}`;
  return `Resets in ${resetsIn}`;
}

function cursorHeroLabel(limits: { label: string; usedPercent: number }[]): string | null {
  const pools = limits.filter((limit) => CURSOR_PLAN_LABELS.has(limit.label));
  const hero = pools.reduce<(typeof pools)[number] | null>((best, limit) => {
    if (!best || limit.usedPercent > best.usedPercent) return limit;
    return best;
  }, null);
  return hero?.label ?? limits[0]?.label ?? null;
}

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

  /** Claude Monitor-shaped meter list, in Tokai row layout. */
  const meters = createMemo(() => {
    const k = props.snapshot.kpis;
    const selected = source();
    const rows: {
      id: string;
      label: string;
      usedPercent: number | null;
      detail: string | null;
      source: "claude" | "codex" | "cursor";
    }[] = [];

    if (selected === "cursor") {
      const limits = props.snapshot.providers.find((p) => p.source === "cursor")?.limits ?? [];
      const hero = cursorHeroLabel(limits);
      for (const limit of limits) {
        if (limit.label === hero) continue;
        const reset = limit.label === "Grok Bot weekly" ? resetCaption(limit.resetsIn) : null;
        rows.push({
          id: `cursor-${limit.label}`,
          label: limit.label,
          usedPercent: limit.usedPercent,
          detail: limit.detail ?? reset,
          source: "cursor",
        });
      }
      const cursor = props.snapshot.providers.find((p) => p.source === "cursor");
      if (cursor?.hasApi) {
        rows.push({
          id: "cursor-api",
          label: "API",
          usedPercent: null,
          detail: "Usage API spend is separate from the plan",
          source: "cursor",
        });
      }
      return rows;
    }

    if (selected === "all" || selected === "claude") {
      const hero = k.primaryLabel;
      if (k.extraUsedPercent != null && hero !== "Extra Credits") {
        rows.push({
          id: "extra",
          label: "Extra Credits",
          usedPercent: Math.min(100, k.extraUsedPercent),
          detail: k.extraDetail,
          source: "claude",
        });
      }
      if (k.sessionUsedPercent != null && hero !== "Current Session") {
        rows.push({
          id: "session",
          label: "Current Session",
          usedPercent: k.sessionUsedPercent,
          detail: resetCaption(k.sessionResetsIn),
          source: "claude",
        });
      }
      if (k.weeklyResetsIn !== "n/a" && !hero.startsWith("Weekly")) {
        rows.push({
          id: "weekly",
          label: "Weekly · all models",
          usedPercent: k.weeklyUsedPercent,
          detail: resetCaption(k.weeklyResetsIn),
          source: "claude",
        });
      }
    }

    for (const model of models()) {
      const isClaude = model.source === "claude";
      const label = isClaude ? `${model.name} weekly` : model.name;
      // The ring already shows this cap.
      if (label === k.primaryLabel) continue;
      rows.push({
        id: model.id,
        label,
        usedPercent: model.usedPercent,
        detail: null,
        source: model.source,
      });
    }

    if (
      (selected === "all" || selected === "claude") &&
      props.snapshot.account.pockets.includes("api")
    ) {
      rows.push({
        id: "api",
        label: "API",
        usedPercent: k.apiUsedPercent,
        detail: k.apiDetail,
        source: "claude",
      });
    }

    return rows;
  });

  const cursorProvider = () =>
    props.snapshot.providers.find((provider) => provider.source === "cursor");

  const limitsMissing = () => {
    const k = props.snapshot.kpis;
    return (
      k.sessionUsedPercent == null &&
      k.extraUsedPercent == null &&
      k.weeklyResetsIn === "n/a" &&
      !props.snapshot.models.some((model) => model.source === "claude")
    );
  };

  const shown = createMemo(() => {
    if (source() !== "cursor") {
      const k = props.snapshot.kpis;
      return {
        label: k.primaryLabel,
        used: k.primaryUsedPercent,
        resets: k.primaryResetsIn,
        detail: k.primaryLabel === "Extra Credits" ? k.extraDetail : null,
        missing: limitsMissing(),
        missingNote: props.snapshot.account.planModeNote,
      };
    }
    const cursor = cursorProvider();
    const limits = cursor?.limits ?? [];
    const heroLabel = cursorHeroLabel(limits);
    const hero = limits.find((limit) => limit.label === heroLabel);
    if (!hero) {
      const reason = cursor?.note?.trim();
      return {
        label: "Cursor",
        used: 0,
        resets: "n/a",
        detail: null as string | null,
        missing: true,
        missingNote: !cursor
          ? "Cursor usage is not available. Sign in to Cursor on this machine."
          : cursor.confidence === "unavailable" && !cursor.accountType
            ? `Cursor usage is not available. ${reason ?? ""}`.trim()
            : reason || "Cursor is signed in, but this billing period has no usage figures yet.",
      };
    }
    return {
      label: hero.label,
      used: hero.usedPercent,
      resets: hero.resetsIn,
      detail: hero.detail ?? null,
      missing: false,
      missingNote: "",
    };
  });

  const heroTitle = createMemo(() => {
    const label = shown().label;
    const split = label.split(" · ");
    if (split.length === 2) {
      return { title: split[0], qualifier: split[1] };
    }
    return { title: label, qualifier: null as string | null };
  });

  const primary = () => shown().used;
  const primaryLeft = () => Math.max(0, 100 - Math.min(100, primary()));
  const primarySub = () => shown().detail ?? `${primaryLeft()}% remaining`;
  const radius = 29;
  const circumference = 2 * Math.PI * radius;
  const offset = () => circumference * (1 - Math.min(100, primary()) / 100);

  const identity = createMemo(() => {
    if (source() === "cursor") {
      const cursor = cursorProvider();
      // A failed collection has no seat to describe.
      if (!cursor?.accountType) return { type: null, option: null, hasApi: false };
      const type = cursor.accountType;
      const plan = cursor?.plan ?? "";
      const option = plan && plan !== type ? plan : null;
      return { type, option, hasApi: Boolean(cursor?.hasApi) };
    }
    const label = props.snapshot.account.planLabel;
    const pockets = props.snapshot.account.pockets;
    const kinds = pockets.length
      ? pockets
      : props.snapshot.account.mode === "unknown"
        ? []
        : [props.snapshot.account.mode];
    const hasApi = kinds.includes("api");
    const primary = kinds.find((pocket) => pocket !== "api");
    const individualOptions = new Set(["Free", "Pro", "Max", "Ultra"]);
    const type =
      primary === "team"
        ? "Team"
        : primary === "enterprise"
          ? "Enterprise"
          : primary === "individual"
            ? "Individual"
            : null;
    const option =
      primary === "individual" && individualOptions.has(label)
        ? label
        : primary &&
            primary !== "individual" &&
            label &&
            label !== type &&
            label !== "API" &&
            !individualOptions.has(label)
          ? label
          : null;
    return { type, option, hasApi };
  });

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
    // Re-fit when the visible meter list changes (tabs / new rows).
    const count = meters().length;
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
          <label class="panel__interval" title="How often usage refreshes">
            <span class="sr-only">Refresh every</span>
            <select
              class="panel__interval-select"
              aria-label="Refresh every"
              value={String(props.refreshMs)}
              onChange={(event) => props.onRefreshInterval(Number(event.currentTarget.value))}
            >
              <For each={props.refreshOptions}>
                {(option) => <option value={option.ms}>{option.label}</option>}
              </For>
            </select>
          </label>
          <button
            class={`panel__icon-btn panel__icon-btn--solid${props.refreshing ? " is-refreshing" : ""}`}
            type="button"
            aria-label="Refresh usage"
            title="Refresh usage now"
            disabled={props.refreshing}
            onClick={() => props.onRefresh()}
          >
            <RefreshIcon />
          </button>
          <button
            class={`panel__icon-btn panel__icon-btn--solid${pinned() ? " is-active" : ""}`}
            type="button"
            aria-label={pinned() ? "Unpin panel" : "Pin panel"}
            aria-pressed={pinned()}
            title={pinned() ? "Pinned: stays on top" : "Unpinned: hides when you leave"}
            onClick={() => void togglePinned()}
          >
            <PinIcon />
          </button>
          <button
            class="panel__icon-btn panel__icon-btn--solid"
            type="button"
            aria-label="Close panel"
            title="Close panel"
            onClick={props.onClose}
          >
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
        <div class="panel__account">
          <div class="panel__account-row">
            <div class="panel__identity">
              <Show when={identity().type && identity().option}>
                <span class="panel__identity-type">{identity().type}</span>
              </Show>
              <Show when={identity().option}>
                <span
                  class={`panel__badge ${source() === "cursor" ? "panel__badge--cursor" : "panel__badge--plan"}`}
                >
                  {identity().option}
                </span>
              </Show>
              <Show when={identity().type && !identity().option}>
                <span
                  class={`panel__badge ${identity().type === "API" ? "panel__badge--api" : "panel__badge--type"}`}
                >
                  {identity().type}
                </span>
              </Show>
              <Show when={identity().hasApi}>
                <span class="panel__badge panel__badge--api">API</span>
              </Show>
            </div>
            <span class="panel__app-version">v0.0.1</span>
          </div>
        </div>

        <Show
          when={!shown().missing}
          fallback={<p class="panel__empty">{shown().missingNote}</p>}
        >
        <div class="panel__hero-top">
          <div class="ring-mini" aria-hidden="true">
            <svg class="ring-mini__svg" viewBox="0 0 74 74">
              <circle class="ring-mini__track" cx="37" cy="37" r={radius} />
              <circle
                class="ring-mini__value"
                cx="37"
                cy="37"
                r={radius}
                stroke={usageTone(primary())}
                stroke-dasharray={`${circumference}`}
                stroke-dashoffset={`${offset()}`}
              />
            </svg>
            <div class="ring-mini__center" style={{ color: usageTone(primary()) }}>
              {primary()}%
            </div>
          </div>
          <div class="panel__hero-copy">
            <div class="panel__hero-title">{heroTitle().title}</div>
            <Show when={heroTitle().qualifier}>
              <div class="panel__hero-qualifier">{heroTitle().qualifier}</div>
            </Show>
            <div class="panel__hero-sub">{primarySub()}</div>
          </div>
          <Show when={shown().resets !== "n/a" && shown().resets !== "unknown"}>
            <div class="panel__hero-reset">Reset in {shown().resets}</div>
          </Show>
        </div>
        </Show>

      </section>

      <div class="panel__models" data-no-drag>
        <For each={meters()}>
          {(meter) => (
            <div class="model-row model-row--meter">
              <ModelMark source={meter.source} />
              <div class="model-row__copy">
                <span class="model-row__name">{meter.label}</span>
                <Show when={meter.detail}>
                  <span class="model-row__detail">{meter.detail}</span>
                </Show>
              </div>
              <ProgressBar
                usedPercent={meter.usedPercent ?? 0}
                tone={meter.usedPercent == null ? "muted" : "semantic"}
              />
              <span class="model-row__pct">
                {meter.usedPercent == null ? "–" : `${meter.usedPercent}%`}
              </span>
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
