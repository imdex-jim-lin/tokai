import { For } from "solid-js";
import { SOURCE_ORDER } from "../../lib/history";
import { TOOL_NAMES } from "../../lib/sessions";
import type { AnalyticsSection, SourceId } from "../../lib/types";

const VIEWS: [AnalyticsSection, string][] = [
  ["usage", "Usage"],
  ["live", "Live"],
  ["models", "Models"],
  ["limits", "Limits"],
];

/**
 * The Sources filter and the Views of the Analytics tab. On Checkup, Sources
 * and Settings nothing is marked, and a click goes to that Analytics view.
 */
export default function AnalyticsSidebar(props: {
  source: SourceId;
  section: AnalyticsSection;
  /** The Analytics tab is open, so the current source and view are marked. */
  active: boolean;
  onSource: (id: SourceId) => void;
  onSection: (id: AnalyticsSection) => void;
}) {
  const mark = (on: boolean) => `side__btn${props.active && on ? " is-active" : ""}`;
  return (
    <aside class="analytics__sidebar">
      <div>
        <div class="side__group-label">Sources</div>
        <For each={["all", ...SOURCE_ORDER] as SourceId[]}>
          {(id) => (
            <button class={mark(props.source === id)} type="button" onClick={() => props.onSource(id)}>
              <span class={`side__dot ${id}`} />
              {id === "all" ? "All Sources" : TOOL_NAMES[id as Exclude<SourceId, "all">]}
            </button>
          )}
        </For>
      </div>

      <div>
        <div class="side__group-label">Views</div>
        <For each={VIEWS}>
          {([id, label]) => (
            <button class={mark(props.section === id)} type="button" onClick={() => props.onSection(id)}>
              {label}
            </button>
          )}
        </For>
      </div>
    </aside>
  );
}
