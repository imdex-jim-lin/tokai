import { For, Show, createMemo, createSignal } from "solid-js";
import ThemePicker from "../settings/ThemePicker";
import ProgressBar from "../../components/ProgressBar";
import { usageTone } from "../../lib/usageTone";
import { ChartIcon, ModelMark } from "../../components/icons";
import type {
  AnalyticsSection,
  AnalyticsTab,
  RangeId,
  SourceId,
  UsageSnapshot,
} from "../../lib/types";

type AnalyticsViewProps = {
  snapshot: UsageSnapshot;
  themeId: string;
  onThemeChange: (themeId: string) => void;
  onBackToPanel: () => void;
};

const RANGES: { id: RangeId; label: string }[] = [
  { id: "today", label: "Today" },
  { id: "7d", label: "7D" },
  { id: "30d", label: "30D" },
];

export default function AnalyticsView(props: AnalyticsViewProps) {
  const [tab, setTab] = createSignal<AnalyticsTab>("analytics");
  const [source, setSource] = createSignal<SourceId>("all");
  const [section, setSection] = createSignal<AnalyticsSection>("usage");
  const [range, setRange] = createSignal<RangeId>("today");

  const models = createMemo(() => {
    const selected = source();
    if (selected === "all") return props.snapshot.models;
    return props.snapshot.models.filter((m) => m.source === selected);
  });

  const primary = () => props.snapshot.kpis.primaryUsedPercent;
  const weekly = () => props.snapshot.kpis.weeklyUsedPercent;

  return (
    <div class="analytics">
      <header class="analytics__topbar">
        <div class="analytics__brand">
          <span class="analytics__brand-mark">
            <ChartIcon />
          </span>
          <span>tokai</span>
        </div>

        <nav class="analytics__nav" aria-label="Primary">
          <button
            class={`analytics__nav-btn${tab() === "analytics" ? " is-active" : ""}`}
            type="button"
            onClick={() => setTab("analytics")}
          >
            Analytics
          </button>
          <button
            class={`analytics__nav-btn${tab() === "sources" ? " is-active" : ""}`}
            type="button"
            onClick={() => setTab("sources")}
          >
            Sources
          </button>
          <button
            class={`analytics__nav-btn${tab() === "settings" ? " is-active" : ""}`}
            type="button"
            onClick={() => setTab("settings")}
          >
            Settings
          </button>
        </nav>

        <button class="analytics__back" type="button" onClick={props.onBackToPanel}>
          Back to panel
        </button>
      </header>

      <div class="analytics__shell">
        <aside class="analytics__sidebar">
          <div>
            <div class="side__group-label">Sources</div>
            <button
              class={`side__btn${source() === "all" ? " is-active" : ""}`}
              type="button"
              onClick={() => setSource("all")}
            >
              <span class="side__dot" />
              All Sources
            </button>
            <button
              class={`side__btn${source() === "claude" ? " is-active" : ""}`}
              type="button"
              onClick={() => setSource("claude")}
            >
              <span class="side__dot claude" />
              Claude Code
            </button>
            <button
              class={`side__btn${source() === "codex" ? " is-active" : ""}`}
              type="button"
              onClick={() => setSource("codex")}
            >
              <span class="side__dot codex" />
              Codex
            </button>
            <button
              class={`side__btn${source() === "cursor" ? " is-active" : ""}`}
              type="button"
              onClick={() => setSource("cursor")}
            >
              <span class="side__dot cursor" />
              Cursor
            </button>
          </div>

          <div>
            <div class="side__group-label">Views</div>
            <button
              class={`side__btn${section() === "usage" ? " is-active" : ""}`}
              type="button"
              onClick={() => setSection("usage")}
            >
              Usage
            </button>
            <button
              class={`side__btn${section() === "models" ? " is-active" : ""}`}
              type="button"
              onClick={() => setSection("models")}
            >
              Models
            </button>
            <button
              class={`side__btn${section() === "trends" ? " is-active" : ""}`}
              type="button"
              onClick={() => setSection("trends")}
            >
              Trends
            </button>
          </div>
        </aside>

        <main class="analytics__main">
          <Show when={tab() === "analytics"}>
            <div class="analytics__header">
              <div>
                <h1 class="analytics__title">Usage Analytics</h1>
                <p class="analytics__subtitle">
                  Usage, limits, and trends across Claude Code, Codex, and Cursor.
                </p>
              </div>
              <div class="range" role="group" aria-label="Range">
                <For each={RANGES}>
                  {(item) => (
                    <button
                      class={`range__btn${range() === item.id ? " is-active" : ""}`}
                      type="button"
                      onClick={() => setRange(item.id)}
                    >
                      {item.label}
                    </button>
                  )}
                </For>
              </div>
            </div>

            <div class="kpi-grid">
              <KpiRing
                label={props.snapshot.kpis.primaryLabel}
                used={primary()}
                detail={`${Math.max(0, 100 - primary())}% remaining`}
              />
              <KpiRing
                label="Weekly"
                used={weekly()}
                detail={`${Math.max(0, 100 - weekly())}% remaining`}
              />
              <div class="kpi-card">
                <div class="kpi-card__label">Account</div>
                <div class="kpi-card__value">{props.snapshot.account.planLabel}</div>
                <div class="kpi-card__detail">{props.snapshot.account.planModeNote}</div>
              </div>
              <div class="kpi-card">
                <div class="kpi-card__label">Reset</div>
                <div class="kpi-card__value">in {props.snapshot.kpis.primaryResetsIn}</div>
                <div class="kpi-card__detail">{props.snapshot.kpis.resetDetail}</div>
              </div>
            </div>

            <div class="analytics__body">
              <section class="card">
                <h2 class="card__title">
                  {section() === "models" ? "Models" : section() === "trends" ? "Trends focus" : "Usage by Model"}
                </h2>
                <table class="model-table">
                  <thead>
                    <tr>
                      <th>Model</th>
                      <th>Usage</th>
                      <th>Limit (Daily)</th>
                      <th>Remaining</th>
                    </tr>
                  </thead>
                  <tbody>
                    <For each={models()}>
                      {(model) => (
                        <tr>
                          <td>
                            <div class="model-table__model">
                              <ModelMark source={model.source} />
                              {model.name}
                            </div>
                          </td>
                          <td>{model.tokensLabel} tok</td>
                          <td>
                            <div class="model-table__bar-wrap">
                              <ProgressBar usedPercent={model.usedPercent} tone="semantic" />
                              <span class="model-table__bar-label">{model.usedPercent}%</span>
                            </div>
                          </td>
                          <td>{model.remainingPercent}%</td>
                        </tr>
                      )}
                    </For>
                  </tbody>
                </table>
              </section>

              <div class="stack">
                <SourceDonut snapshot={props.snapshot} />
                <TrendCard snapshot={props.snapshot} />
                <HeatmapCard snapshot={props.snapshot} />
              </div>
            </div>

            <footer class="analytics__footer">
              <span class="confidence-pill">
                <span class="confidence-pill__icon">✓</span>
                Confidence: High
              </span>
              <span>{props.snapshot.confidenceNote}</span>
              <span aria-hidden="true">i</span>
            </footer>
          </Show>

          <Show when={tab() === "sources"}>
            <div class="sources-pane">
              <h1 class="analytics__title">Sources</h1>
              <p class="analytics__subtitle">Connected coding tools and collection confidence.</p>
              <For each={props.snapshot.providers}>
                {(provider) => (
                  <section class="card">
                    <h2 class="card__title">
                      {provider.symbol} {provider.name} · {provider.plan}
                    </h2>
                    <For each={provider.limits}>
                      {(limit) => (
                        <div style={{ "margin-bottom": "10px" }}>
                          <div class="panel__hero-sub">
                            {limit.label} · {100 - limit.usedPercent}% left · resets in {limit.resetsIn}
                          </div>
                          <ProgressBar usedPercent={limit.usedPercent} tone="semantic" />
                        </div>
                      )}
                    </For>
                  </section>
                )}
              </For>
            </div>
          </Show>

          <Show when={tab() === "settings"}>
            <div class="settings-pane">
              <h1 class="analytics__title">Settings</h1>
              <p class="analytics__subtitle">Appearance and local preferences.</p>
              <section class="card">
                <h2 class="card__title">Theme</h2>
                <ThemePicker value={props.themeId} onChange={props.onThemeChange} />
                <p class="kpi-card__detail" style={{ "margin-top": "10px" }}>
                  Default theme is Dracula. Panel and analytics share the active theme.
                </p>
              </section>
            </div>
          </Show>
        </main>
      </div>
    </div>
  );
}

function KpiRing(props: { label: string; used: number; detail: string }) {
  const radius = 26;
  const circumference = 2 * Math.PI * radius;
  const offset = circumference * (1 - props.used / 100);
  return (
    <div class="kpi-card">
      <div class="kpi-card__label">{props.label}</div>
      <div class="kpi-card__row">
        <div class="ring-mini" style={{ width: "64px", height: "64px" }} aria-hidden="true">
          <svg class="ring-mini__svg" viewBox="0 0 72 72" style={{ width: "64px", height: "64px" }}>
            <circle class="ring-mini__track" cx="36" cy="36" r={radius} />
            <circle
              class="ring-mini__value"
              cx="36"
              cy="36"
              r={radius}
              stroke={usageTone(props.used)}
              stroke-dasharray={`${circumference}`}
              stroke-dashoffset={`${offset}`}
            />
          </svg>
          <div class="ring-mini__center" style={{ "font-size": "14px", color: usageTone(props.used) }}>
            {props.used}%
          </div>
        </div>
        <div>
          <div class="kpi-card__value">{props.used}% used</div>
          <div class="kpi-card__detail">{props.detail}</div>
        </div>
      </div>
    </div>
  );
}

function SourceDonut(props: { snapshot: UsageSnapshot }) {
  const slices = () => props.snapshot.sources;
  const gradient = createMemo(() => {
    let cursor = 0;
    const parts = slices().map((slice) => {
      const start = cursor;
      const end = cursor + slice.percent;
      cursor = end;
      return `var(${slice.colorVar}) ${start}% ${end}%`;
    });
    return `conic-gradient(${parts.join(", ")})`;
  });

  return (
    <section class="card">
      <h2 class="card__title">Usage by Source (Today)</h2>
      <div class="donut">
        <div
          class="donut__svg"
          style={{
            "border-radius": "50%",
            background: gradient(),
            "mask-image": "radial-gradient(circle at center, transparent 48%, black 49%)",
            "-webkit-mask-image":
              "radial-gradient(circle at center, transparent 48%, black 49%)" as string,
          }}
          aria-hidden="true"
        />
        <div class="legend">
          <For each={slices()}>
            {(slice) => (
              <div class="legend__row">
                <span class="legend__name">
                  <span class="legend__swatch" style={{ background: `var(${slice.colorVar})` }} />
                  {slice.name}
                </span>
                <span>{slice.percent}%</span>
              </div>
            )}
          </For>
        </div>
      </div>
    </section>
  );
}

function TrendCard(props: { snapshot: UsageSnapshot }) {
  const max = () => Math.max(...props.snapshot.trend.map((d) => d.value), 1);
  return (
    <section class="card trend">
      <h2 class="card__title">7-Day Trend</h2>
      <span class="trend__badge">{props.snapshot.trendDeltaLabel}</span>
      <div class="trend__bars">
        <For each={props.snapshot.trend}>
          {(day) => (
            <div class="trend__col">
              <div class="trend__bar" style={{ height: `${(day.value / max()) * 100}%` }} />
              <span class="trend__label">{day.label}</span>
            </div>
          )}
        </For>
      </div>
    </section>
  );
}

function HeatmapCard(props: { snapshot: UsageSnapshot }) {
  return (
    <section class="card">
      <h2 class="card__title">Weekly Usage Heatmap</h2>
      <div class="heatmap">
        <For each={props.snapshot.heatmap}>
          {(day) => (
            <div
              class="heatmap__cell"
              style={{
                background: `color-mix(in srgb, var(--tokai-accent) ${Math.round(day.intensity * 85)}%, var(--tokai-surface))`,
              }}
              title={`${day.label}: ${Math.round(day.intensity * 100)}%`}
            />
          )}
        </For>
      </div>
      <div class="heatmap__labels">
        <For each={props.snapshot.heatmap}>{(day) => <span>{day.label}</span>}</For>
      </div>
    </section>
  );
}
