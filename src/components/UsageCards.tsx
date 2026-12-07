import { For, Show } from "solid-js";
import type { ProviderUsage, SourceId, UsageLimit, UsageSnapshot } from "../lib/types";
import { usageTone } from "../lib/usageTone";
import { API_SEPARATE, bottomRows, staleLabel, unavailableNote } from "../lib/usageRows";
import ProgressBar from "./ProgressBar";
import { ModelMark } from "./icons";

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
};

const ORDER: { source: ProviderSource; name: string }[] = [
  { source: "claude", name: "Claude" },
  { source: "codex", name: "Codex" },
  { source: "cursor", name: "Cursor" },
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
  onOpen: (source: ProviderSource) => void;
}) {
  const loading = () => props.snapshot.providers.length === 0;

  const cards = (): Card[] =>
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
      const note = limits.length || info.length ? null : unavailableNote(name, status, reason);
      return {
        source,
        name,
        identity,
        limits,
        api,
        info,
        note,
        stale: staleLabel(provider?.fetchedAt),
        status,
        reason,
      };
    });

  // Connected and failing providers get a card; ones that are not set up
  // collapse into one line, so a single account is never buried.
  const shownCards = () => cards().filter((card) => card.status !== "not_set_up");
  const notConnected = () => cards().filter((card) => card.status === "not_set_up");

  return (
    <Show when={!loading()} fallback={<p class="panel__empty">{props.snapshot.account.planModeNote}</p>}>
      <Show when={shownCards().length} fallback={<Welcome cards={cards()} onOpen={props.onOpen} />}>
      <div class="usage-cards" data-no-drag>
        <For each={shownCards()}>
          {(card) => (
            <section class="usage-card">
              <button
                type="button"
                class="usage-card__head"
                title={`Open the ${card.name} tab`}
                onClick={() => props.onOpen(card.source)}
              >
                <span class="usage-card__name">{card.name}</span>
                <ModelMark source={card.source} />
              </button>
              <div class="usage-card__body">
                <Show when={card.identity.type || card.identity.option || card.stale}>
                  <div class="usage-card__account">
                    <span class="usage-card__type">{card.identity.type}</span>
                    <span class="usage-card__account-end">
                      <Show when={card.stale}>
                        <span class="usage-stale" title="Live data could not be read; these are the last figures">
                          {card.stale}
                        </span>
                      </Show>
                      <Show when={card.identity.option}>
                        <span class="usage-card__plan">{card.identity.option}</span>
                      </Show>
                    </span>
                  </div>
                </Show>
                <Show when={card.note}>
                  <p class={`usage-card__note${card.status === "error" ? " usage-card__note--error" : ""}`}>
                    {card.note}
                  </p>
                </Show>
                <For each={card.limits}>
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
                <Show when={card.api}>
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
                <Show when={card.info.length && (card.limits.length || card.api)}>
                  <div class="usage-card__divider" role="separator" />
                </Show>
                <For each={card.info}>
                  {(row) => (
                    <div class="usage-line usage-line--value">
                      <span class="usage-line__label">{row.label}</span>
                      <span class="usage-line__value">{row.detail}</span>
                    </div>
                  )}
                </For>
              </div>
            </section>
          )}
        </For>
        <Show when={notConnected().length}>
          <p class="usage-cards__missing">
            <span>Not connected:</span>
            <For each={notConnected()}>
              {(card, index) => (
                <>
                  <Show when={index() > 0}>
                    <span aria-hidden="true">·</span>
                  </Show>
                  <button
                    type="button"
                    class="usage-cards__missing-link"
                    title={card.reason}
                    onClick={() => props.onOpen(card.source)}
                  >
                    {card.name}
                  </button>
                </>
              )}
            </For>
          </p>
        </Show>
      </div>
      </Show>
    </Show>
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
