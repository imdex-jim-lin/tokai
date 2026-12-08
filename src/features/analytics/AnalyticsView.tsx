import { For, Show, createMemo, createSignal, onCleanup, onMount } from "solid-js";
import SettingsPane from "../settings/SettingsPane";
import SourcesPane from "./SourcesPane";
import LiveView from "./LiveView";
import { ChartIcon, ModelMark, RefreshIcon } from "../../components/icons";
import { dragFromBar } from "../../lib/windowMode";
import { usageTone } from "../../lib/usageTone";
import { projectLimit, runOutText } from "../../lib/burn";
import { staleLabel } from "../../lib/usageRows";
import {
  SOURCE_ORDER,
  ageText,
  byModel,
  cachedHistory,
  columns,
  compact,
  getUsageHistory,
  inRange,
  modelName,
  sum,
  weekGrid,
  type Column,
  type ModelRow,
  type RangeKey,
} from "../../lib/history";
import type { Appearance } from "../../lib/theme";
import type {
  AnalyticsSection,
  AnalyticsTab,
  HourBucket,
  ProviderUsage,
  ResetGrant,
  SourceId,
  UsageHistory,
  UsageLimit,
  UsageSnapshot,
} from "../../lib/types";

type ProviderSource = Exclude<SourceId, "all">;

type AnalyticsViewProps = {
  snapshot: UsageSnapshot;
  themeId: string;
  onThemeChange: (themeId: string) => void;
  appearance: Appearance;
  onAppearanceChange: (next: Appearance) => void;
  refreshing: boolean;
  refreshMs: number;
  refreshOptions: readonly { ms: number; label: string }[];
  onRefreshInterval: (ms: number) => void;
  /** Re-read limits now. */
  onRefresh: () => Promise<void>;
  onBackToPanel: () => void;
};

const RANGES: { id: RangeKey; label: string }[] = [
  { id: "today", label: "Today" },
  { id: "7d", label: "7D" },
  { id: "30d", label: "30D" },
];

const NAMES: Record<ProviderSource, string> = {
  claude: "Claude Code",
  codex: "Codex",
  cursor: "Cursor",
  opencode: "OpenCode",
  agy: "Antigravity",
};

const HISTORY_REFRESH_MS = 5 * 60_000;

export default function AnalyticsView(props: AnalyticsViewProps) {
  // Browser preview only: `?tab=sources` or `?tab=settings` opens that tab.
  const previewTab = new URLSearchParams(window.location.search).get("tab");
  const [tab, setTab] = createSignal<AnalyticsTab>(
    previewTab === "sources" || previewTab === "settings" ? previewTab : "analytics",
  );
  const [source, setSource] = createSignal<SourceId>("all");
  // Browser preview only: `?section=models` or `?section=limits` opens that view.
  const previewSection = new URLSearchParams(window.location.search).get("section");
  const [section, setSection] = createSignal<AnalyticsSection>(
    previewSection === "live" || previewSection === "models" || previewSection === "limits"
      ? previewSection
      : "usage",
  );
  const [range, setRange] = createSignal<RangeKey>("7d");
  // Open on the last read (this session's or a saved one) while a fresh read runs.
  const [history, setHistory] = createSignal<UsageHistory | null>(cachedHistory());
  const [reading, setReading] = createSignal(false);
  const [historyError, setHistoryError] = createSignal<string | null>(null);
  const [now, setNow] = createSignal(Date.now());
  const syncing = () => reading() || props.refreshing;

  /** Re-read limits and token history now. */
  function syncNow() {
    void Promise.all([props.onRefresh(), loadHistory()]);
  }

  async function loadHistory() {
    if (reading()) return;
    setReading(true);
    try {
      setHistory(await getUsageHistory());
      setHistoryError(null);
    } catch (err) {
      setHistoryError(String(err));
    } finally {
      setReading(false);
      setNow(Date.now());
    }
  }

  onMount(() => {
    void loadHistory();
    const timer = window.setInterval(() => void loadHistory(), HISTORY_REFRESH_MS);
    // Keeps "Updated 3m ago" current.
    const clock = window.setInterval(() => setNow(Date.now()), 30_000);
    onCleanup(() => {
      window.clearInterval(timer);
      window.clearInterval(clock);
    });
  });

  const slice = createMemo(() => inRange(history()?.buckets ?? [], range(), source()));
  const totals = createMemo(() => sum(slice()));
  const cols = createMemo(() => columns(slice(), range()));
  const models = createMemo(() => byModel(slice()));
  const grid = createMemo(() => weekGrid(slice()));
  const shares = createMemo(() =>
    SOURCE_ORDER.map((s) => ({
      source: s,
      tokens: sum(slice().filter((b) => b.source === s)).tokens,
    })).filter((part) => part.tokens > 0),
  );
  const providers = createMemo(() =>
    props.snapshot.providers.filter(
      (p) => (source() === "all" || p.source === source()) && p.status !== "not_set_up",
    ),
  );
  const shownSources = createMemo(() =>
    SOURCE_ORDER.filter((s) => source() === "all" || s === source()),
  );
  const rangeText = () =>
    range() === "today" ? "today" : range() === "7d" ? "last 7 days" : "last 30 days";

  return (
    <div class="analytics">
      <header class="analytics__topbar" onMouseDown={dragFromBar}>
        <div class="analytics__brand">
          <span class="analytics__brand-mark">
            <ChartIcon />
          </span>
          <span>tokai</span>
        </div>

        <nav class="analytics__nav" aria-label="Primary">
          <For each={["analytics", "sources", "settings"] as AnalyticsTab[]}>
            {(id) => (
              <button
                class={`analytics__nav-btn${tab() === id ? " is-active" : ""}`}
                type="button"
                onClick={() => setTab(id)}
              >
                {id[0].toUpperCase() + id.slice(1)}
              </button>
            )}
          </For>
        </nav>

        <button class="analytics__back" type="button" onClick={props.onBackToPanel}>
          Back to panel
        </button>
      </header>

      <div class="analytics__shell">
        <aside class="analytics__sidebar">
          <div>
            <div class="side__group-label">Sources</div>
            <For each={["all", ...SOURCE_ORDER] as SourceId[]}>
              {(id) => (
                <button
                  class={`side__btn${source() === id ? " is-active" : ""}`}
                  type="button"
                  onClick={() => setSource(id)}
                >
                  <span class={`side__dot ${id}`} />
                  {id === "all" ? "All Sources" : NAMES[id as ProviderSource]}
                </button>
              )}
            </For>
          </div>

          <div>
            <div class="side__group-label">Views</div>
            <For
              each={
                [
                  ["usage", "Usage"],
                  ["live", "Live"],
                  ["models", "Models"],
                  ["limits", "Limits"],
                ] as [AnalyticsSection, string][]
              }
            >
              {([id, label]) => (
                <button
                  class={`side__btn${section() === id ? " is-active" : ""}`}
                  type="button"
                  onClick={() => setSection(id)}
                >
                  {label}
                </button>
              )}
            </For>
          </div>
        </aside>

        <main class="analytics__main">
          <Show when={tab() === "analytics"}>
            <div class="analytics__header">
              <div>
                <h1 class="analytics__title">Usage Analytics</h1>
                <p class="analytics__subtitle">
                  Limits are live from each provider. Tokens are measured from the tools' own records.
                </p>
              </div>
              <div class="analytics__actions">
                <Show when={section() !== "limits" && history()}>
                  {(shown) => (
                    <span
                      class="sync-status"
                      role="status"
                      title={historyError() ? `Last sync failed: ${historyError()}` : undefined}
                    >
                      {reading()
                        ? `Loading analytics. Last update ${ageText(shown().readAt, now())}.`
                        : historyError()
                          ? `Sync failed. Last update ${ageText(shown().readAt, now())}.`
                          : `Updated ${ageText(shown().readAt, now())}${shown()
                              .sources.filter((s) => s.readAt)
                              .map((s) => `. ${NAMES[s.source]} failed, showing its read from ${ageText(s.readAt!, now())}`)
                              .join("")}${shown()
                              .sources.filter((s) => s.status === "partial")
                              .map((s) => `. ${NAMES[s.source]} history is incomplete: ${s.note}`)
                              .join("")}`}
                    </span>
                  )}
                </Show>
                <button
                  class={`sync-btn${syncing() ? " is-syncing" : ""}`}
                  type="button"
                  disabled={syncing()}
                  onClick={syncNow}
                  title="Read limits and token history again now"
                >
                  <RefreshIcon />
                  {syncing() ? "Syncing" : "Sync"}
                </button>
                <Show when={section() !== "limits" && section() !== "live"}>
                  <div class="range" role="group" aria-label="Range">
                    <For each={RANGES}>
                      {(item) => (
                        <button
                          class={`range__btn${range() === item.id ? " is-active" : ""}`}
                          type="button"
                          aria-pressed={range() === item.id}
                          onClick={() => setRange(item.id)}
                        >
                          {item.label}
                        </button>
                      )}
                    </For>
                  </div>
                </Show>
              </div>
            </div>

            <Show when={!history() && section() !== "limits"}>
              <p class="analytics__status" role="status">
                <Show
                  when={historyError()}
                  fallback={
                    <>
                      <span class="analytics__spinner" aria-hidden="true" />
                      Loading analytics. The first read scans every recent session once and can take a
                      minute.
                    </>
                  }
                >
                  Could not read usage history. {historyError()}
                </Show>
              </p>
            </Show>

            <Show when={section() === "usage"}>
              <div class={`analytics__content${reading() || !history() ? " is-refreshing" : ""}`}>
                <div class="stat-grid">
                  <StatTile
                    label={`Tokens, ${rangeText()}`}
                    value={compact(totals().tokens)}
                    detail="Input, output and cache writes"
                  />
                  <StatTile
                    label="Requests"
                    value={compact(totals().requests)}
                    detail="Replies, turns and usage events"
                  />
                  <StatTile
                    label="Cache reads"
                    value={compact(totals().cacheRead)}
                    detail="Context reused from cache"
                  />
                  <StatTile
                    label="Top model"
                    value={models()[0] ? modelName(models()[0].model) : "–"}
                    detail={
                      models()[0] && totals().tokens > 0
                        ? `${Math.round((models()[0].tokens / totals().tokens) * 100)}% of tokens`
                        : "No usage in this range"
                    }
                  />
                </div>

                <div class="analytics__body">
                  <div class="stack">
                    <section class="card">
                      <h2 class="card__title">
                        {range() === "today" ? "Tokens by hour" : "Tokens by day"}
                      </h2>
                      <ColumnChart cols={cols()} sources={shownSources()} />
                    </section>
                    <Show when={source() === "all" && shares().length > 1}>
                      <section class="card">
                        <h2 class="card__title">Share of tokens</h2>
                        <ShareBar parts={shares()} />
                      </section>
                    </Show>
                    <section class="card">
                      <h2 class="card__title">Top models</h2>
                      <ModelsTable rows={models().slice(0, 6)} total={totals().tokens} compactView />
                    </section>
                    <section class="card">
                      <h2 class="card__title">When you work</h2>
                      <Heatmap grid={grid()} />
                    </section>
                  </div>

                  <div class="stack">
                    <section class="card">
                      <h2 class="card__title">Limits now</h2>
                      <LimitsList providers={providers()} buckets={history()?.buckets} />
                    </section>
                  </div>
                </div>
              </div>
            </Show>

            <Show when={section() === "live"}>
              <LiveView
                providers={providers()}
                buckets={history()?.buckets ?? []}
                now={now()}
                source={source()}
              />
            </Show>

            <Show when={section() === "models"}>
              <section class={`card${reading() || !history() ? " is-refreshing" : ""}`}>
                <h2 class="card__title">Models, {rangeText()}</h2>
                <ModelsTable rows={models()} total={totals().tokens} />
              </section>
            </Show>

            <Show when={section() === "limits"}>
              <div class="limits-grid">
                <For each={providers()}>
                  {(provider) => (
                    <section class="card">
                      <LimitsList providers={[provider]} buckets={history()?.buckets} />
                    </section>
                  )}
                </For>
                <Show when={!providers().length}>
                  <p class="analytics__status">No connected provider for this source.</p>
                </Show>
              </div>
            </Show>

            <footer class="analytics__footer">
              <span class="confidence-pill">
                <span class="confidence-pill__icon" aria-hidden="true">
                  {props.snapshot.confidence === "high" ? "✓" : "!"}
                </span>
                Confidence: {props.snapshot.confidence}
              </span>
              <span>
                Limits: live from each provider. Tokens: Claude Code transcripts, Codex session logs, Cursor
                usage events, OpenCode and Antigravity conversation databases.
              </span>
            </footer>
          </Show>

          <Show when={tab() === "sources"}>
            <SourcesPane
              snapshot={props.snapshot}
              history={history()}
              onCheckAgain={() => Promise.all([props.onRefresh(), loadHistory()]).then(() => undefined)}
            />
          </Show>

          <Show when={tab() === "settings"}>
            <SettingsPane
              themeId={props.themeId}
              onThemeChange={props.onThemeChange}
              appearance={props.appearance}
              onAppearanceChange={props.onAppearanceChange}
              refreshMs={props.refreshMs}
              refreshOptions={props.refreshOptions}
              onRefreshInterval={props.onRefreshInterval}
            />
          </Show>
        </main>
      </div>
    </div>
  );
}

function StatTile(props: { label: string; value: string; detail: string }) {
  return (
    <div class="card stat-tile">
      <div class="stat-tile__label">{props.label}</div>
      <div class="stat-tile__value">{props.value}</div>
      <div class="stat-tile__detail">{props.detail}</div>
    </div>
  );
}

/** Round a maximum up to 1, 2 or 5 times a power of ten, so gridlines land on clean values. */
function niceMax(max: number): number {
  if (max <= 0) return 1;
  const power = 10 ** Math.floor(Math.log10(max));
  for (const step of [1, 2, 5, 10]) {
    if (max <= step * power) return step * power;
  }
  return 10 * power;
}

/** Stacked columns by source, one per hour or day. Hover or focus a column for its values. */
function ColumnChart(props: { cols: Column[]; sources: ProviderSource[] }) {
  const [active, setActive] = createSignal<number | null>(null);
  const top = createMemo(() => niceMax(Math.max(0, ...props.cols.map((c) => c.total))));
  const ticks = createMemo(() => [top(), top() / 2, 0]);
  const empty = () => props.cols.every((c) => c.total === 0);

  return (
    <div class="col-chart">
      <Show when={props.sources.length > 1}>
        <div class="chart-legend">
          <For each={props.sources}>
            {(s) => (
              <span class="chart-legend__item">
                <span class={`chart-legend__swatch series-${s}`} />
                {NAMES[s]}
              </span>
            )}
          </For>
        </div>
      </Show>
      <Show when={!empty()} fallback={<p class="chart-empty">No tokens in this range.</p>}>
        <div class="col-chart__plot">
          <div class="col-chart__axis" aria-hidden="true">
            <For each={ticks()}>{(t) => <span>{compact(t)}</span>}</For>
          </div>
          <div class="col-chart__area">
            <div class="col-chart__grid" aria-hidden="true">
              <span />
              <span />
              <span />
            </div>
            <div class="col-chart__cols" role="list" aria-label="Tokens per column">
              <For each={props.cols}>
                {(col, i) => (
                  <div
                    class={`col-chart__col${active() === i() ? " is-active" : ""}`}
                    role="listitem"
                    tabIndex={0}
                    aria-label={`${col.title}: ${compact(col.total)} tokens`}
                    onPointerEnter={() => setActive(i())}
                    onPointerLeave={() => setActive(null)}
                    onFocus={() => setActive(i())}
                    onBlur={() => setActive(null)}
                  >
                    <div class="col-chart__stack" style={{ height: `${(col.total / top()) * 100}%` }}>
                      <For each={props.sources}>
                        {(s) => (
                          <Show when={col.bySource[s] > 0}>
                            <span
                              class={`col-chart__seg series-${s}`}
                              style={{ "flex-grow": col.bySource[s] }}
                            />
                          </Show>
                        )}
                      </For>
                    </div>
                    <Show when={active() === i()}>
                      <div class={`chart-tip${i() > props.cols.length * 0.6 ? " chart-tip--left" : ""}`}>
                        <div class="chart-tip__title">{col.title}</div>
                        <For each={props.sources}>
                          {(s) => (
                            <div class="chart-tip__row">
                              <span class={`chart-tip__key series-${s}`} />
                              <strong>{compact(col.bySource[s])}</strong>
                              <span>{NAMES[s]}</span>
                            </div>
                          )}
                        </For>
                        <Show when={props.sources.length > 1}>
                          <div class="chart-tip__row chart-tip__total">
                            <strong>{compact(col.total)}</strong>
                            <span>Total</span>
                          </div>
                        </Show>
                      </div>
                    </Show>
                  </div>
                )}
              </For>
            </div>
            <div class="col-chart__labels" aria-hidden="true">
              <For each={props.cols}>{(col) => <span>{col.label}</span>}</For>
            </div>
          </div>
        </div>
      </Show>
    </div>
  );
}

/** One whole (all tokens in range) split by source. */
function ShareBar(props: { parts: { source: ProviderSource; tokens: number }[] }) {
  const total = () => props.parts.reduce((n, p) => n + p.tokens, 0) || 1;
  const pct = (tokens: number) => Math.round((tokens / total()) * 100);
  return (
    <div class="share">
      <div
        class="share__bar"
        role="img"
        aria-label={props.parts.map((p) => `${NAMES[p.source]} ${pct(p.tokens)}%`).join(", ")}
      >
        <For each={props.parts}>
          {(part) => (
            <span
              class={`share__part series-${part.source}`}
              style={{ "flex-grow": part.tokens }}
              title={`${NAMES[part.source]}: ${compact(part.tokens)} tokens (${pct(part.tokens)}%)`}
            >
              <Show when={pct(part.tokens) >= 12}>{pct(part.tokens)}%</Show>
            </span>
          )}
        </For>
      </div>
      <div class="chart-legend">
        <For each={props.parts}>
          {(part) => (
            <span class="chart-legend__item">
              <span class={`chart-legend__swatch series-${part.source}`} />
              {NAMES[part.source]}
              <span class="chart-legend__value">{compact(part.tokens)}</span>
            </span>
          )}
        </For>
      </div>
    </div>
  );
}

const WEEKDAYS = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

/** Tokens by weekday and hour, one blue ramp from quiet to busy. */
function Heatmap(props: { grid: number[][] }) {
  const [readout, setReadout] = createSignal<string | null>(null);
  const max = createMemo(() => Math.max(0, ...props.grid.flat()));
  const level = (v: number) => (v <= 0 || max() === 0 ? 0 : Math.min(5, Math.ceil((v / max()) * 5)));
  return (
    <div class="heat">
      <Show when={max() > 0} fallback={<p class="chart-empty">No activity in this range.</p>}>
        <div class="heat__grid" role="grid" aria-label="Tokens by weekday and hour">
          <For each={props.grid}>
            {(row, d) => (
              <div class="heat__row" role="row">
                <span class="heat__day">{WEEKDAYS[d()]}</span>
                <For each={row}>
                  {(value, h) => {
                    const text = () =>
                      `${WEEKDAYS[d()]} ${String(h()).padStart(2, "0")}:00 · ${compact(value)} tokens`;
                    return (
                      <span
                        class={`heat__cell heat-${level(value)}`}
                        role="gridcell"
                        tabIndex={value > 0 ? 0 : -1}
                        aria-label={text()}
                        onPointerEnter={() => setReadout(text())}
                        onPointerLeave={() => setReadout(null)}
                        onFocus={() => setReadout(text())}
                        onBlur={() => setReadout(null)}
                      />
                    );
                  }}
                </For>
              </div>
            )}
          </For>
          <div class="heat__row heat__hours" aria-hidden="true">
            <span class="heat__day" />
            <For each={Array.from({ length: 24 }, (_, h) => h)}>
              {(h) => <span class="heat__hour">{h % 6 === 0 ? String(h).padStart(2, "0") : ""}</span>}
            </For>
          </div>
        </div>
        <div class="heat__foot">
          <span class="heat__readout">{readout() ?? "Hover a cell for its total."}</span>
          <span class="heat__scale" aria-hidden="true">
            Less
            <For each={[1, 2, 3, 4, 5]}>{(n) => <span class={`heat__cell heat-${n}`} />}</For>
            More
          </span>
        </div>
      </Show>
    </div>
  );
}

function ModelsTable(props: { rows: ModelRow[]; total: number; compactView?: boolean }) {
  return (
    <Show when={props.rows.length} fallback={<p class="chart-empty">No model usage in this range.</p>}>
      <table class="model-table">
        <thead>
          <tr>
            <th>Model</th>
            <th class="num">Requests</th>
            <Show when={!props.compactView}>
              <th class="num">Input</th>
              <th class="num">Output</th>
              <th class="num">Cache write</th>
              <th class="num">Cache read</th>
            </Show>
            <th class="num">Tokens</th>
            <th>Share</th>
          </tr>
        </thead>
        <tbody>
          <For each={props.rows}>
            {(row) => {
              const share = () => (props.total > 0 ? Math.round((row.tokens / props.total) * 100) : 0);
              return (
                <tr>
                  <td>
                    <div class="model-table__model" title={row.model}>
                      <ModelMark source={row.source} />
                      {modelName(row.model)}
                    </div>
                  </td>
                  <td class="num">{compact(row.requests)}</td>
                  <Show when={!props.compactView}>
                    <td class="num">{compact(row.input)}</td>
                    <td class="num">{compact(row.output)}</td>
                    <td class="num">{compact(row.cacheWrite)}</td>
                    <td class="num">{compact(row.cacheRead)}</td>
                  </Show>
                  <td class="num">{compact(row.tokens)}</td>
                  <td>
                    <div class="model-table__bar-wrap">
                      <span class="meter meter--share">
                        <span class={`meter__fill series-${row.source}`} style={{ width: `${share()}%` }} />
                      </span>
                      <span class="model-table__bar-label">{share()}%</span>
                    </div>
                  </td>
                </tr>
              );
            }}
          </For>
        </tbody>
      </table>
    </Show>
  );
}

type Pace = { elapsed: number; ahead: boolean; spent: boolean };

/** How much of the window has passed, and whether usage is running ahead of an even burn. */
function pace(limit: UsageLimit, nowSecs = Date.now() / 1000): Pace | null {
  if (!limit.resetsAt || !limit.windowSecs || limit.windowSecs <= 0) return null;
  const elapsed = Math.min(1, Math.max(0, 1 - (limit.resetsAt - nowSecs) / limit.windowSecs));
  const spent = limit.usedPercent >= 100;
  return { elapsed, spent, ahead: !spent && limit.usedPercent / 100 > elapsed + 0.1 };
}

function until(unixSecs: number): string {
  const delta = unixSecs - Date.now() / 1000;
  if (delta <= 0) return "now";
  const days = Math.floor(delta / 86_400);
  const hours = Math.floor((delta % 86_400) / 3600);
  if (days > 0) return `${days}d ${hours}h`;
  return `${hours}h ${Math.floor((delta % 3600) / 60)}m`;
}

/** Live limits per provider: a meter per limit with an even-pace tick, resets as expiry bars, values last. */
function LimitsList(props: { providers: ProviderUsage[]; buckets?: HourBucket[] }) {
  return (
    <div class="limits">
      <For each={props.providers}>
        {(provider) => (
          <div class="limits__provider">
            <div class="limits__head">
              <ModelMark source={provider.source} />
              <span class="limits__name">{NAMES[provider.source]}</span>
              <Show when={provider.plan && provider.plan !== "Unavailable"}>
                <span class="limits__plan">{provider.plan}</span>
              </Show>
              <Show when={staleLabel(provider.fetchedAt)}>
                {(label) => <span class="usage-stale">{label()}</span>}
              </Show>
            </div>
            <Show when={provider.status === "error" || (!provider.limits.length && !(provider.info ?? []).length)}>
              <p class="limits__note">{provider.note}</p>
            </Show>
            <For each={provider.limits}>
              {(limit) => (
                <LimitMeter
                  limit={limit}
                  runOut={runOutText(
                    projectLimit(provider, limit, props.buckets ?? [], Date.now() / 1000),
                    Date.now() / 1000,
                  )}
                />
              )}
            </For>
            <For each={provider.resets ?? []}>{(grant) => <ResetMeter grant={grant} />}</For>
            <For each={(provider.info ?? []).filter((row) => !(provider.resets?.length && row.label === "Limit resets"))}>
              {(row) => (
                <div class="limits__value">
                  <span>{row.label}</span>
                  <strong>{row.detail}</strong>
                </div>
              )}
            </For>
          </div>
        )}
      </For>
      <Show when={!props.providers.length}>
        <p class="limits__note">No connected provider for this source.</p>
      </Show>
    </div>
  );
}

function LimitMeter(props: { limit: UsageLimit; runOut: string | null }) {
  const p = () => pace(props.limit);
  const reset = () =>
    props.limit.resetsIn && !["n/a", "unknown"].includes(props.limit.resetsIn)
      ? props.limit.resetsIn === "monthly"
        ? "resets monthly"
        : `resets in ${props.limit.resetsIn}`
      : "";
  return (
    <div class="limit">
      <div class="limit__top">
        <span class="limit__label">{props.limit.label}</span>
        <span class="limit__pct">{props.limit.usedPercent}%</span>
      </div>
      <span class="meter" role="img" aria-label={`${props.limit.label} ${props.limit.usedPercent}% used`}>
        <span
          class="meter__fill"
          style={{
            width: `${Math.min(100, props.limit.usedPercent)}%`,
            background: usageTone(props.limit.usedPercent),
          }}
        />
        <Show when={p()}>
          {(pc) => <span class="meter__tick" style={{ left: `${pc().elapsed * 100}%` }} title="Even pace" />}
        </Show>
      </span>
      <div class="limit__meta">
        <span>{props.limit.detail ?? reset()}</span>
        <Show when={p()}>
          {(pc) => (
            <span class={pc().spent ? "limit__spent" : pc().ahead ? "limit__ahead" : ""}>
              {pc().spent ? "■ Limit reached · " : pc().ahead ? "▲ Ahead of pace · " : ""}
              {Math.round(pc().elapsed * 100)}% of window gone
            </span>
          )}
        </Show>
      </div>
      <Show when={p()?.ahead && props.runOut}>
        {(text) => <div class="limit__runout">{text()}</div>}
      </Show>
    </div>
  );
}

/** A limit reset drawn against its own lifetime: the bar fills as expiry nears. */
function ResetMeter(props: { grant: ResetGrant }) {
  const spent = () => {
    const g = props.grant;
    if (!g.grantedAt || g.expiresAt <= g.grantedAt) return null;
    const now = Date.now() / 1000;
    return Math.min(1, Math.max(0, (now - g.grantedAt) / (g.expiresAt - g.grantedAt)));
  };
  return (
    <div class="limit">
      <div class="limit__top">
        <span class="limit__label" title={props.grant.title}>
          Limit reset{props.grant.count > 1 ? ` ×${props.grant.count}` : ""}
        </span>
        <span class="limit__pct">expires in {until(props.grant.expiresAt)}</span>
      </div>
      <Show when={spent() !== null}>
        <span class="meter" role="img" aria-label={`${props.grant.title}, ${Math.round(spent()! * 100)}% of its time gone`}>
          <span
            class="meter__fill"
            style={{ width: `${spent()! * 100}%`, background: usageTone(spent()! * 100) }}
          />
        </span>
      </Show>
      <div class="limit__meta">
        <span class="limit__grant">{props.grant.title}</span>
      </div>
    </div>
  );
}
