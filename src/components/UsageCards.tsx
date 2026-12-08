import { createMemo, createSignal, For, onCleanup, Show } from "solid-js";
import type { ProviderUsage, SourceId, UsageLimit, UsageSnapshot } from "../lib/types";
import { API_SEPARATE, bottomRows, staleLabel, unavailableNote } from "../lib/usageRows";
import { usageTone } from "../lib/usageTone";
import { ModelMark } from "./icons";
import ProgressBar from "./ProgressBar";

type ProviderSource = Exclude<SourceId, "all">;

export type CardIdentity = { type: string | null; option: string | null };

type Card = {
  source: ProviderSource;
  name: string;
  identity: CardIdentity;
  limits: UsageLimit[];
  /** API spend sits beside the plan: a bar that fills once spend can be read. */
  api: { used: number | null; detail: string } | null;
  info: { label: string; detail: string }[];
  /** Why the card has no rows. */
  note: string | null;
  /** "as of 12h ago" when the figures are old. */
  stale: string | null;
  status: "connected" | "not_set_up" | "error";
  /** Setup step or failure reason straight from the provider. */
  reason: string;
  /** Still being collected: the card shows "Checking…". */
  checking: boolean;
};

const ORDER: { source: ProviderSource; name: string }[] = [
  { source: "claude", name: "Claude" },
  { source: "codex", name: "Codex" },
  { source: "cursor", name: "Cursor" },
  { source: "opencode", name: "OpenCode" },
  { source: "agy", name: "Antigravity" },
];

/** "$312.06 / $400.00" -> "$312 / $400": the trailing column is narrow. */
function compactDetail(detail: string): string {
  return detail.replace(/(\$\d[\d,]*)\.\d{2}/g, "$1");
}

/** Reset time, or the row's own caption when it has one (money, counts). */
function trailing(limit: UsageLimit): string {
  if (limit.detail) return compactDetail(limit.detail);
  if (!limit.resetsIn || limit.resetsIn === "n/a" || limit.resetsIn === "unknown") return "";
  return limit.resetsIn;
}

/** "$200 included this month" -> "$200 incl.": the trailing column is narrow. */
function shortApiDetail(detail: string): string {
  return detail.replace(/ included this month$/, " incl.").replace(/^Separate from the plan$/, "separate");
}

/** Percent text stays quiet until a limit is half used. */
function percentColor(used: number): string | undefined {
  return used >= 50 ? usageTone(used) : undefined;
}

function providerIdentity(provider: ProviderUsage | undefined): CardIdentity {
  if (!provider?.accountType) return { type: null, option: null };
  const plan = provider.plan ?? "";
  return {
    type: provider.accountType,
    option: plan && plan !== provider.accountType ? plan : null,
  };
}

/**
 * The All tab: one card per provider, every limit on one line (label, bar,
 * percent, reset). Counts and balances with no cap show as values.
 */
export default function UsageCards(props: {
  snapshot: UsageSnapshot;
  claudeIdentity: CardIdentity;
  claudeNote: string;
  /** First launch: a welcome line while every tool is checked, then which tools were found. */
  firstRun: boolean;
  /** Set while the figures are a previous launch's: when they were saved. */
  savedAt: number | null;
  refreshFailed: boolean;
  onOpen: (source: ProviderSource) => void;
}) {
  const pending = () => props.snapshot.pending ?? [];
  const loading = () => props.snapshot.providers.length === 0 && pending().length === 0;

  const cards = createMemo((): Card[] =>
    ORDER.map(({ source, name }) => {
      const provider = props.snapshot.providers.find((p) => p.source === source);
      const identity = source === "claude" ? props.claudeIdentity : providerIdentity(provider);
      const limits = provider?.limits ?? [];
      const info = bottomRows(provider?.info ?? []);
      const k = props.snapshot.kpis;
      const api =
        source === "claude"
          ? props.snapshot.account.pockets.includes("api")
            ? { used: k.apiUsedPercent, detail: k.apiDetail ?? API_SEPARATE }
            : null
          : provider?.hasApi
            ? { used: null, detail: API_SEPARATE }
            : null;
      // A provider missing from a loaded snapshot was never collected: treat it as not set up.
      const status = provider?.status ?? (provider ? "connected" : "not_set_up");
      const reason = provider?.note?.trim() || (source === "claude" ? props.claudeNote : "");
      // A failed read that kept the last figures still says why it failed.
      const note = (limits.length || info.length) && status !== "error" ? null : unavailableNote(name, status, reason);
      return {
        source,
        name,
        identity,
        limits,
        api,
        info,
        note,
        stale: staleLabel(provider?.fetchedAt, Date.now(), status === "error"),
        status,
        reason,
        checking: pending().includes(source),
      };
    }),
  );
  const cardFor = (source: ProviderSource) => cards().find((card) => card.source === source)!;

  /** Tools that are set up, working or failing. */
  const found = () => cards().filter((card) => !card.checking && card.status !== "not_set_up");
  // Only the tools the user has: connected or failing. While a first launch
  // checks, every tool shows "Checking…"; one that turns out not to be set up
  // drops out (Analytics → Sources keeps its setup step). Sources (not card
  // objects) key the list, so a card's element survives refreshes and
  // reveals itself once.
  const visible = createMemo((): ProviderSource[] => {
    if (!pending().length && !found().length) return [];
    return cards()
      .filter((card) => card.checking || card.status !== "not_set_up")
      .map((card) => card.source);
  });

  // The list scrolls without a scrollbar; a fade at the bottom says there is more.
  const [moreBelow, setMoreBelow] = createSignal(false);
  const watchScroll = (el: HTMLDivElement) => {
    const update = () => setMoreBelow(el.scrollTop + el.clientHeight < el.scrollHeight - 2);
    // Re-check when the box resizes, its cards change, a reveal animation ends
    // (it overflows by a few pixels while running) or the user scrolls.
    const resized = new ResizeObserver(update);
    resized.observe(el);
    const changed = new MutationObserver(() => requestAnimationFrame(update));
    changed.observe(el, { childList: true, subtree: true });
    el.addEventListener("scroll", update, { passive: true });
    el.addEventListener("animationend", update);
    queueMicrotask(update);
    onCleanup(() => {
      resized.disconnect();
      changed.disconnect();
      el.removeEventListener("scroll", update);
      el.removeEventListener("animationend", update);
    });
  };

  const statusLine = (): string | null => {
    if (props.savedAt !== null) {
      const age = figuresAge(props.savedAt);
      return props.refreshFailed
        ? `Couldn't refresh. Showing figures from ${age}.`
        : `Showing figures from ${age}. Refreshing…`;
    }
    if (!props.firstRun) return null;
    if (pending().length) {
      return "Welcome. Tokai is looking for Claude Code, Codex, Cursor, OpenCode and Antigravity on this computer. It only reads what they already store.";
    }
    const names = found().map((card) => TOOL_NAMES[card.source]);
    const list = names.length > 1 ? `${names.slice(0, -1).join(", ")} and ${names[names.length - 1]}` : names[0];
    return `Found ${list}.`;
  };

  return (
    <Show when={!loading()} fallback={<p class="panel__empty">{props.snapshot.account.planModeNote}</p>}>
      <Show when={visible().length} fallback={<Welcome cards={cards()} onOpen={props.onOpen} />}>
        <Show when={statusLine()}>
          <p class="usage-cards__status" role="status">
            {statusLine()}
          </p>
        </Show>
        <div class={`usage-cards${moreBelow() ? " has-more" : ""}`} data-no-drag ref={watchScroll}>
          <For each={visible()}>
            {(source) => {
              const card = () => cardFor(source);
              return (
                <section class={`usage-card${props.savedAt !== null ? " is-saved" : ""}`}>
                  <button
                    type="button"
                    class="usage-card__head"
                    title={`Open the ${card().name} tab`}
                    onClick={() => props.onOpen(card().source)}
                  >
                    <span class="usage-card__name">{card().name}</span>
                    <ModelMark source={card().source} />
                  </button>
                  <Show when={!card().checking} fallback={<CheckingBody name={TOOL_NAMES[source]} />}>
                    <div class={`usage-card__body${props.firstRun ? " usage-card__body--reveal" : ""}`}>
                      <Show when={card().identity.type || card().identity.option || card().stale}>
                        <div class="usage-card__account">
                          <span class="usage-card__type">{card().identity.type}</span>
                          <span class="usage-card__account-end">
                            <Show when={card().stale}>
                              <span class="usage-stale" title="Live data could not be read; these are the last figures">
                                {card().stale}
                              </span>
                            </Show>
                            <Show when={card().identity.option}>
                              <span class="usage-card__plan">{card().identity.option}</span>
                            </Show>
                          </span>
                        </div>
                      </Show>
                      <Show when={card().note}>
                        <p class={`usage-card__note${card().status === "error" ? " usage-card__note--error" : ""}`}>
                          {card().note}
                        </p>
                      </Show>
                      <For each={card().limits}>
                        {(limit) => (
                          <div class="usage-line" title={limit.detail ?? undefined}>
                            <span class="usage-line__label">{limit.label}</span>
                            <ProgressBar usedPercent={limit.usedPercent} tone="semantic" />
                            <span class="usage-line__pct" style={{ color: percentColor(limit.usedPercent) }}>
                              {limit.usedPercent}%
                            </span>
                            <span class="usage-line__trail">{trailing(limit)}</span>
                          </div>
                        )}
                      </For>
                      <Show when={card().api}>
                        {(api) => (
                          <div class="usage-line" title={api().detail}>
                            <span class="usage-line__label">API</span>
                            <ProgressBar
                              usedPercent={api().used ?? 0}
                              tone={api().used == null ? "muted" : "semantic"}
                            />
                            <span class="usage-line__pct">{api().used == null ? "–" : `${api().used}%`}</span>
                            <span class="usage-line__trail">{shortApiDetail(api().detail)}</span>
                          </div>
                        )}
                      </Show>
                      <Show when={card().info.length && (card().limits.length || card().api)}>
                        <div class="usage-card__divider" role="separator" />
                      </Show>
                      <For each={card().info}>
                        {(row) => (
                          <div class="usage-line usage-line--value">
                            <span class="usage-line__label">{row.label}</span>
                            <span class="usage-line__value">{row.detail}</span>
                          </div>
                        )}
                      </For>
                    </div>
                  </Show>
                </section>
              );
            }}
          </For>
        </div>
      </Show>
    </Show>
  );
}

const TOOL_NAMES: Record<ProviderSource, string> = {
  claude: "Claude Code",
  codex: "Codex",
  cursor: "Cursor",
  opencode: "OpenCode",
  agy: "Antigravity",
};

/** "a moment ago", "12m ago", "3h ago", "2d ago". */
function figuresAge(savedAt: number, nowMs = Date.now()): string {
  const secs = Math.max(0, Math.floor((nowMs - savedAt) / 1000));
  if (secs < 60) return "a moment ago";
  if (secs < 3600) return `${Math.floor(secs / 60)}m ago`;
  if (secs < 86_400) return `${Math.floor(secs / 3600)}h ago`;
  return `${Math.floor(secs / 86_400)}d ago`;
}

/** A card whose tool has not answered yet. */
function CheckingBody(props: { name: string }) {
  return (
    <div class="usage-card__body usage-card__checking" aria-busy="true">
      <span class="usage-card__checking-label">Checking {props.name}…</span>
      <span class="usage-skel" aria-hidden="true">
        <i style={{ width: "70%" }} />
        <i />
        <i />
      </span>
      <span class="usage-skel" aria-hidden="true">
        <i style={{ width: "52%" }} />
        <i />
        <i />
      </span>
    </div>
  );
}

/** First run, or nothing signed in: what Tokai reads and how to connect each. */
function Welcome(props: { cards: Card[]; onOpen: (source: ProviderSource) => void }) {
  return (
    <div class="usage-welcome" data-no-drag>
      <p class="usage-welcome__title">Connect a coding tool</p>
      <p class="usage-welcome__lead">
        Tokai reads usage from the tools signed in on this machine. Nothing is set up yet.
      </p>
      <For each={props.cards}>
        {(card) => (
          <button type="button" class="usage-welcome__row" onClick={() => props.onOpen(card.source)}>
            <ModelMark source={card.source} />
            <span class="usage-welcome__copy">
              <span class="usage-welcome__name">{card.name}</span>
              <span class="usage-welcome__step">{card.reason}</span>
            </span>
          </button>
        )}
      </For>
    </div>
  );
}
