import { For } from "solid-js";
import { themes } from "../../lib/theme";

type ThemePickerProps = {
  value: string;
  onChange: (themeId: string) => void;
};

/** Every theme as a small preview: background, a card, the accent, and the status colors. */
export default function ThemePicker(props: ThemePickerProps) {
  return (
    <div class="theme-gallery" role="radiogroup" aria-label="Theme">
      <For each={themes}>
        {(theme) => (
          // biome-ignore lint/a11y/useSemanticElements: a button with role="radio" keeps the tile preview markup; aria-checked carries the state
          <button
            type="button"
            role="radio"
            aria-checked={props.value === theme.id}
            class={`theme-tile${props.value === theme.id ? " is-selected" : ""}`}
            onClick={() => props.onChange(theme.id)}
          >
            <span class="theme-tile__preview" style={{ background: theme.bg }} aria-hidden="true">
              <span class="theme-tile__card" style={{ background: theme.surface, "border-color": theme.border }}>
                <span class="theme-tile__line" style={{ background: theme.fg }} />
                <span class="theme-tile__line theme-tile__line--short" style={{ background: theme.muted }} />
                <span class="theme-tile__bar" style={{ background: theme.accent }} />
              </span>
              <span class="theme-tile__dots">
                <span style={{ background: theme.good }} />
                <span style={{ background: theme.warn }} />
                <span style={{ background: theme.bad }} />
              </span>
            </span>
            <span class="theme-tile__name">
              {theme.name}
              <span class="theme-tile__check" aria-hidden="true">
                {props.value === theme.id ? "✓" : ""}
              </span>
            </span>
          </button>
        )}
      </For>
    </div>
  );
}
