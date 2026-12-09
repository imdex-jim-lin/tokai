import { createMemo, For, Show } from "solid-js";
import { createCopy, leakFixPrompt } from "../../lib/fixPrompts";
import { HISTORY_DAYS } from "../../lib/history";
import { LEAK_TITLES, leakIssues, leakMeasure } from "../../lib/insights";
import { TOOL_NAMES } from "../../lib/sessions";
import type { UsageHistory } from "../../lib/types";

/** Sessions shown under each leak; the fix prompt lists more. */
const SHOWN = 3;

/**
 * The four session leaks over every Claude Code and Codex session of the
 * last 30 days, not only the ones running now. Ranked by the part of the
 * range's weighted tokens the flagged sessions used.
 */
export default function LeakRanking(props: { history: UsageHistory | null }) {
  const issues = createMemo(() => (props.history ? leakIssues(props.history) : []));
  const { copied, copy } = createCopy();
  const day = (t: number) => new Date(t * 1000).toLocaleDateString(undefined, { day: "numeric", month: "short" });
  return (
    <section class="card checkup__card">
      <div class="limits__head">
        <span class="limits__name">Leaks in the last {HISTORY_DAYS} days</span>
      </div>
      <Show
        when={issues().length}
        fallback={
          <p class="chart-empty">
            {props.history ? "No session in the last 30 days crossed a leak threshold." : "Reading history…"}
          </p>
        }
      >
        <For each={issues()}>
          {(issue) => {
            const key = `${issue.source}:${issue.kind}`;
            return (
              <div class="checkup__row">
                <span class="checkup__dot" aria-hidden="true" />
                <div class="checkup__text">
                  <div class="checkup__name">
                    {LEAK_TITLES[issue.kind]}
                    <span class="checkup__value">
                      {TOOL_NAMES[issue.source]} · {issue.sessions.length}{" "}
                      {issue.sessions.length === 1 ? "session" : "sessions"} · {Math.round(issue.share * 100)}% of
                      tokens
                    </span>
                  </div>
                  <For each={issue.sessions.slice(0, SHOWN)}>
                    {(s) => (
                      <div class="checkup__detail" title={s.path}>
                        {s.project || "unknown project"} · {day(s.lastAt)} · {leakMeasure(s, issue.kind)}
                      </div>
                    )}
                  </For>
                </div>
                <button class="checkup__copy" type="button" onClick={() => void copy(key, leakFixPrompt(issue))}>
                  {copied(key) ? "Copied" : "Copy fix prompt"}
                </button>
              </div>
            );
          }}
        </For>
      </Show>
    </section>
  );
}
