import { For, Show, createMemo, createSignal, onCleanup, onMount } from "solid-js";
import { ModelMark } from "../../components/icons";
import { burnNow, projectWeekly, spanText, weeklyCurve, weeklyOf, type Weekly } from "../../lib/burn";
import { compact, modelName } from "../../lib/history";
import { TOOL_NAMES, burnShares, getActiveSessions, idleText, sessionsFor } from "../../lib/sessions";
import { sessionFlags, type SessionFlag } from "../../lib/sessionFlags";
import type { ActiveSession, HourBucket, ProviderUsage, SourceId } from "../../lib/types";
import "../../styles/live.css";

const HOUR = 3600;
const SESSIONS_REFRESH_MS = 30_000;

/** "Sun 11:54" in the user's locale, 24-hour clock. */
function when(unixSecs: number): string {
  return new Date(unixSecs * 1000).toLocaleString(undefined, {
    weekday: "short",
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  });
}

/** A source's line and swatch color. New sources set `--series-<id>` beside the others. */
const seriesColor = (source: string) => `var(--series-${source}, var(--tokai-accent))`;

type LiveViewProps = {
  providers: ProviderUsage[];
  buckets: HourBucket[];
  /** Milliseconds, ticks every 30 s. */
  now: number;
  /** The tool picked in the sidebar, or all. */
  source: SourceId;
};

/** Burn-rate gauge, weekly quota chart and active agents: the live picture of the plan. */
export default function LiveView(props: LiveViewProps) {
  const weeklies = createMemo(() =>
    props.providers.map((p) => weeklyOf(p)).filter((w): w is Weekly => w !== null),
  );
  const nowSecs = () => props.now / 1000;
  return (
    <div class="live">
      <div class="live__top">
        <section class="card live__gauge">
          <BurnGauge weeklies={weeklies()} buckets={props.buckets} now={nowSecs()} />
        </section>
        <section class="card live__quota">
          <WeeklyQuota weeklies={weeklies()} buckets={props.buckets} now={nowSecs()} />
        </section>
      </div>
      <section class="card">
        <ActiveAgents source={props.source} now={props.now} />
      </section>
    </div>
  );
}

// --- Burn-rate gauge ------------------------------------------------------

const G = { w: 240, h: 138, cx: 120, cy: 118, r: 92 };

/** A point on the gauge arc at `f` of the way from the left end (0) to the right end (1). */
function polar(f: number, r: number): [number, number] {
  const angle = Math.PI * (1 - f);
  return [G.cx + r * Math.cos(angle), G.cy - r * Math.sin(angle)];
}

function arc(from: number, to: number, r = G.r): string {
  const [x0, y0] = polar(from, r);
  const [x1, y1] = polar(to, r);
  return `M ${x0.toFixed(2)} ${y0.toFixed(2)} A ${r} ${r} 0 0 1 ${x1.toFixed(2)} ${y1.toFixed(2)}`;
}

function BurnGauge(props: { weeklies: Weekly[]; buckets: HourBucket[]; now: number }) {
  const [picked, setPicked] = createSignal<string | null>(null);
  const weekly = createMemo(
    () => props.weeklies.find((w) => w.source === picked()) ?? props.weeklies[0] ?? null,
  );
  const burn = createMemo(() => {
    const w = weekly();
    return w ? burnNow(props.buckets, w, props.now) : null;
  });
  const geometry = createMemo(() => {
    const b = burn();
    if (!b) return null;
    const max = Math.max(b.idealPct * 3, b.ratePct * 1.15, 0.01);
    const fill = Math.min(1, b.ratePct / max);
    return { fill, ideal: Math.min(1, b.idealPct / max) };
  });
  const tone = () => {
    const m = burn()?.multiple ?? 0;
    return m > 2 ? "var(--tokai-bad)" : m > 1 ? "var(--tokai-warn)" : "var(--tokai-good)";
  };
  const pct = (n: number) => (n >= 10 ? n.toFixed(1) : n.toFixed(2));

  return (
    <>
      <div class="live__head">
        <div>
          <h2 class="card__title">Burn rate</h2>
          <p class="live__sub">Weekly limit, last hour · estimated</p>
        </div>
        <Show when={props.weeklies.length > 1}>
          <select
            class="live__select"
            aria-label="Provider"
            value={weekly()?.source}
            onChange={(e) => setPicked(e.currentTarget.value)}
          >
            <For each={props.weeklies}>{(w) => <option value={w.source}>{w.name}</option>}</For>
          </select>
        </Show>
      </div>
      <Show
        when={weekly()}
        fallback={<p class="chart-empty">No weekly limit to measure against.</p>}
      >
        {(w) => (
          <Show
            when={burn()}
            fallback={
              <p class="chart-empty">
                {w().limit.usedPercent >= 100
                  ? "Limit reached."
                  : "No measured tokens in this window yet, so the burn cannot be estimated."}
              </p>
            }
          >
            {(b) => (
              <div class="gauge">
                <svg
                  class="gauge__svg"
                  viewBox={`0 0 ${G.w} ${G.h}`}
                  role="img"
                  aria-label={`Estimated burn ${pct(b().ratePct)} percent per hour, ideal ${pct(b().idealPct)}`}
                >
                  <path class="gauge__track" d={arc(0, 1)} />
                  <Show when={geometry()!.fill > 0.004}>
                    <path class="gauge__fill" d={arc(0, geometry()!.fill)} style={{ stroke: tone() }} />
                  </Show>
                  <line
                    class="gauge__ideal"
                    x1={polar(geometry()!.ideal, G.r - 11)[0]}
                    y1={polar(geometry()!.ideal, G.r - 11)[1]}
                    x2={polar(geometry()!.ideal, G.r + 11)[0]}
                    y2={polar(geometry()!.ideal, G.r + 11)[1]}
                  />
                  <text
                    class="gauge__label"
                    x={polar(geometry()!.ideal, G.r + 17)[0]}
                    y={polar(geometry()!.ideal, G.r + 17)[1] + 3}
                    text-anchor={geometry()!.ideal < 0.4 ? "end" : geometry()!.ideal > 0.6 ? "start" : "middle"}
                  >
                    ideal
                  </text>
                  <line
                    class="gauge__needle"
                    x1={G.cx}
                    y1={G.cy}
                    x2={polar(geometry()!.fill, G.r - 16)[0]}
                    y2={polar(geometry()!.fill, G.r - 16)[1]}
                  />
                  <circle class="gauge__hub" cx={G.cx} cy={G.cy} r="5" />
                </svg>
                <div class="gauge__value">
                  {pct(b().ratePct)}
                  <span> %/h</span>
                </div>
                <div class="gauge__ideal-text">
                  ideal {pct(b().idealPct)} %/h · {compact(b().tokensPerHour)} tokens/h
                </div>
                <Show when={b().multiple !== null}>
                  <div class="gauge__pill" style={{ color: tone() }}>
                    {b().multiple! >= 10 ? Math.round(b().multiple!) : b().multiple!.toFixed(1)}× the
                    sustainable pace
                  </div>
                </Show>
                <p class="gauge__foot">
                  Ideal pace to the weekly reset {when(w().end)} ({spanText(b().hoursLeft * HOUR)} left).
                  Scaled from {w().limit.usedPercent}% used and the tokens measured this week.
                </p>
              </div>
            )}
          </Show>
        )}
      </Show>
    </>
  );
}

// --- Weekly quota chart ---------------------------------------------------

const C = { w: 640, h: 260, l: 38, r: 14, t: 12, b: 28 };

type Line = {
  weekly: Weekly;
  curve: { t: number; pct: number }[] | null;
  endAt: number | null;
  endPct: number;
  runsOutAt: number | null;
};

function WeeklyQuota(props: { weeklies: Weekly[]; buckets: HourBucket[]; now: number }) {
  const lines = createMemo<Line[]>(() =>
    props.weeklies.map((weekly) => {
      const projection = projectWeekly(props.buckets, weekly, props.now);
      return {
        weekly,
        curve: weeklyCurve(props.buckets, weekly, props.now),
        endAt: projection?.endAt ?? null,
        endPct: projection?.endPct ?? weekly.limit.usedPercent,
        runsOutAt: projection?.runsOutAt ?? null,
      };
    }),
  );
  const span = createMemo(() => ({
    from: Math.min(...props.weeklies.map((w) => w.start)),
    to: Math.max(...props.weeklies.map((w) => w.end)),
  }));
  const x = (t: number) =>
    C.l + ((t - span().from) / (span().to - span().from)) * (C.w - C.l - C.r);
  const y = (pct: number) => C.t + (1 - Math.min(100, Math.max(0, pct)) / 100) * (C.h - C.t - C.b);
  const days = createMemo(() => {
    const out: number[] = [];
    const d = new Date(span().from * 1000);
    d.setHours(24, 0, 0, 0);
    for (; d.getTime() / 1000 < span().to; d.setDate(d.getDate() + 1)) out.push(d.getTime() / 1000);
    return out;
  });
  const dayLabel = (t: number) =>
    new Date(t * 1000).toLocaleDateString(undefined, { weekday: "short", day: "numeric" });
  const path = (points: [number, number][]) =>
    points.map(([t, pct], i) => `${i ? "L" : "M"}${x(t).toFixed(1)} ${y(pct).toFixed(1)}`).join(" ");

  return (
    <>
      <div class="live__head">
        <div>
          <h2 class="card__title">Weekly quota</h2>
          <p class="live__sub">
            Each provider's weekly limit on one calendar and one 0–100% scale · estimated
          </p>
        </div>
      </div>
      <Show when={props.weeklies.length} fallback={<p class="chart-empty">No weekly limits to draw.</p>}>
        <svg
          class="quota"
          viewBox={`0 0 ${C.w} ${C.h}`}
          role="img"
          aria-label="Estimated weekly quota used per provider, with the pace that would last to the reset and a projection"
        >
          <For each={[0, 25, 50, 75, 100]}>
            {(g) => (
              <>
                <line class="quota__grid" x1={C.l} x2={C.w - C.r} y1={y(g)} y2={y(g)} />
                <text class="quota__tick" x={C.l - 6} y={y(g) + 3.5} text-anchor="end">
                  {g}%
                </text>
              </>
            )}
          </For>
          <For each={days()}>
            {(t) => (
              <>
                <line class="quota__day" x1={x(t)} x2={x(t)} y1={C.t} y2={C.h - C.b} />
                <text class="quota__tick" x={x(t)} y={C.h - 9} text-anchor="middle">
                  {dayLabel(t)}
                </text>
              </>
            )}
          </For>
          <line class="quota__now" x1={x(props.now)} x2={x(props.now)} y1={C.t} y2={C.h - C.b} />
          <For each={lines()}>
            {(line) => {
              const color = seriesColor(line.weekly.source);
              const used = line.weekly.limit.usedPercent;
              return (
                <g style={{ color }}>
                  <path
                    class="quota__even"
                    d={path([
                      [line.weekly.start, 0],
                      [line.weekly.end, 100],
                    ])}
                  />
                  <Show when={line.curve}>
                    {(curve) => (
                      <path class="quota__curve" d={path(curve().map((p) => [p.t, p.pct]))} />
                    )}
                  </Show>
                  <Show when={line.endAt}>
                    {(end) => (
                      <>
                        <path
                          class="quota__projection"
                          d={path([
                            [props.now, used],
                            [end(), line.endPct],
                          ])}
                        />
                        <line
                          class="quota__end"
                          x1={x(end())}
                          x2={x(end())}
                          y1={y(line.endPct) - 5}
                          y2={y(line.endPct) + 5}
                        />
                      </>
                    )}
                  </Show>
                  <circle class="quota__dot" cx={x(props.now)} cy={y(used)} r="4" />
                </g>
              );
            }}
          </For>
        </svg>
        <ul class="quota__legend">
          <For each={lines()}>
            {(line) => (
              <li>
                <span class="quota__swatch" style={{ background: seriesColor(line.weekly.source) }} />
                <strong>{line.weekly.name}</strong> {line.weekly.limit.usedPercent}% ·{" "}
                {line.runsOutAt
                  ? `runs out ${when(line.runsOutAt)}`
                  : `resets ${when(line.weekly.end)}`}
                <Show when={!line.curve}>
                  <span class="quota__note"> · no measured tokens this week</span>
                </Show>
              </li>
            )}
          </For>
        </ul>
        <p class="quota__keys" aria-hidden="true">
          <span>
            <i class="quota__key quota__key--even" /> even pace
          </span>
          <span>
            <i class="quota__key quota__key--curve" /> estimated used
          </span>
          <span>
            <i class="quota__key quota__key--projection" /> projection at the last 24 h
          </span>
        </p>
      </Show>
    </>
  );
}

// --- Active agents --------------------------------------------------------

function ActiveAgents(props: { source: SourceId; now: number }) {
  const [read, setSessions] = createSignal<ActiveSession[] | null>(null);
  const sessions = () => {
    const all = read();
    return all && sessionsFor(all, props.source);
  };
  const [error, setError] = createSignal<string | null>(null);
  let loading = false;

  async function load() {
    if (loading) return;
    loading = true;
    try {
      setSessions(await getActiveSessions());
      setError(null);
    } catch (err) {
      setError(String(err));
    } finally {
      loading = false;
    }
  }

  onMount(() => {
    void load();
    const timer = window.setInterval(() => void load(), SESSIONS_REFRESH_MS);
    onCleanup(() => window.clearInterval(timer));
  });

  const shares = createMemo(() => burnShares(sessions() ?? []));
  const flags = (s: ActiveSession) => sessionFlags(s, props.now / 1000);
  const has = (s: ActiveSession, kind: SessionFlag["kind"]) => flags(s).some((f) => f.kind === kind);
  const sourceName = (source: ActiveSession["source"]) => TOOL_NAMES[source] ?? source;

  return (
    <>
      <div class="live__head">
        <div>
          <h2 class="card__title">Active agents</h2>
          <p class="live__sub">
            Sessions with activity in the last 30 minutes · burn share is each one's part of the last
            hour's tokens
          </p>
        </div>
      </div>
      <Show when={error()}>
        <p class="limits__note">Could not read sessions. {error()}</p>
      </Show>
      <Show
        when={sessions()?.length}
        fallback={
          <p class="chart-empty">{sessions() ? "No session active in the last 30 minutes." : "Reading sessions…"}</p>
        }
      >
        <div class="agents" role="table" aria-label="Active agents">
          <div class="agents__row agents__row--head" role="row">
            <span role="columnheader">Session</span>
            <span role="columnheader">Model</span>
            <span role="columnheader">Burn share</span>
            <span class="num" role="columnheader">
              Context
            </span>
            <span class="num" role="columnheader">
              Age
            </span>
            <span class="num" role="columnheader">
              Idle
            </span>
          </div>
          <For each={sessions()}>
            {(s, i) => (
              <div class="agents__row" role="row">
                <span class="agents__session" role="cell">
                  <span class="agents__title" title={s.title}>
                    {s.title}
                  </span>
                  <span class="agents__sub">
                    <span class="agents__badge">
                      <ModelMark source={s.source} />
                      {sourceName(s.source)}
                    </span>
                    <For each={flags(s)}>
                      {(f) => (
                        <span class="agents__flag" title={f.hint}>
                          {f.label}
                        </span>
                      )}
                    </For>
                    <Show when={s.project}>
                      <span>{s.project}</span>
                    </Show>
                  </span>
                </span>
                <span class="agents__model" role="cell" title={s.model}>
                  {s.model ? modelName(s.model) : "–"}
                </span>
                <span class="agents__share" role="cell">
                  <span class="agents__share-pct">{Math.round(shares()[i()] * 100)}%</span>
                  <span class="meter meter--share">
                    <span
                      class="meter__fill"
                      style={{ width: `${shares()[i()] * 100}%`, background: seriesColor(s.source) }}
                    />
                  </span>
                </span>
                <span
                  class="num"
                  classList={{ "num--warn": has(s, "context") }}
                  role="cell"
                  title="Input and cache tokens of the last turn"
                >
                  {compact(s.contextTokens)}
                </span>
                <span class="num" classList={{ "num--warn": has(s, "long-lived") }} role="cell">
                  {idleText(props.now / 1000 - s.startedAt)}
                </span>
                <span class="num" role="cell">
                  {idleText(props.now / 1000 - s.lastAt)}
                </span>
              </div>
            )}
          </For>
        </div>
      </Show>
    </>
  );
}
