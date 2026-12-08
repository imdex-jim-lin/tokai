import { For } from "solid-js";
import InfoTip from "../../components/InfoTip";
import { type Appearance, MIN_OPACITY, WHOLE_WINDOW_OPACITY } from "../../lib/theme";
import NotificationsSection from "./NotificationsSection";
import ThemePicker from "./ThemePicker";

type RefreshOption = { ms: number; label: string };

function cacheFolder(): string {
  const ua = navigator.userAgent;
  if (/Mac/i.test(ua)) return "~/Library/Caches/tokai";
  if (/Win/i.test(ua)) return "%LOCALAPPDATA%\\tokai";
  return "~/.cache/tokai";
}

export default function SettingsPane(props: {
  themeId: string;
  onThemeChange: (themeId: string) => void;
  appearance: Appearance;
  onAppearanceChange: (next: Appearance) => void;
  refreshMs: number;
  refreshOptions: readonly RefreshOption[];
  onRefreshInterval: (ms: number) => void;
}) {
  const percent = () => Math.round(props.appearance.opacity * 100);

  return (
    <div class="settings-pane">
      <h1 class="analytics__title">Settings</h1>
      <p class="analytics__subtitle">Saved on this computer. Changes apply to the panel and this window right away.</p>

      <section class="card settings-section">
        <h2 class="card__title">Appearance</h2>

        <div class="setting">
          <div class="setting__text">
            <span class="setting__label">Theme</span>
            <span class="setting__hint">Chart colors stay readable on every theme.</span>
          </div>
        </div>
        <ThemePicker value={props.themeId} onChange={props.onThemeChange} />

        <div class="setting setting--divided">
          <div class="setting__text">
            <span class="setting__label" id="translucent-label">
              Translucent window
              <InfoTip
                text={
                  WHOLE_WINDOW_OPACITY
                    ? "See your desktop through Tokai. On Linux the window manager fades the whole window, text included, because Linux WebKit cannot draw see-through backgrounds reliably. Needs a compositing desktop (GNOME and KDE both are)."
                    : "See your desktop through Tokai. Backgrounds turn see-through while text stays solid."
                }
                label="About translucency"
              />
            </span>
            <span class="setting__hint">
              {WHOLE_WINDOW_OPACITY
                ? "On Linux the whole window fades, text included."
                : "Backgrounds turn see-through; text stays solid."}
            </span>
          </div>
          <button
            type="button"
            role="switch"
            class={`switch${props.appearance.translucent ? " is-on" : ""}`}
            aria-checked={props.appearance.translucent}
            aria-labelledby="translucent-label"
            onClick={() =>
              props.onAppearanceChange({ ...props.appearance, translucent: !props.appearance.translucent })
            }
          >
            <span class="switch__knob" />
          </button>
        </div>

        <div class={`setting${props.appearance.translucent ? "" : " is-disabled"}`}>
          <div class="setting__text">
            <label class="setting__label" for="opacity-range">
              Opacity
            </label>
            <span class="setting__hint">Lower is more see-through.</span>
          </div>
          <div class="setting__range">
            <input
              id="opacity-range"
              type="range"
              min={Math.round(MIN_OPACITY * 100)}
              max="100"
              step="5"
              value={percent()}
              disabled={!props.appearance.translucent}
              onInput={(e) =>
                props.onAppearanceChange({
                  ...props.appearance,
                  opacity: Number(e.currentTarget.value) / 100,
                })
              }
            />
            <span class="setting__value">{percent()}%</span>
          </div>
        </div>
      </section>

      <section class="card settings-section">
        <h2 class="card__title">Refresh</h2>
        <div class="setting">
          <div class="setting__text">
            <label class="setting__label" for="refresh-every">
              Read usage every
            </label>
            <span class="setting__hint">
              Limits for all tools. Claude's live usage is read at most every 3 minutes, whatever this says.
            </span>
          </div>
          <select
            id="refresh-every"
            class="theme-picker__select"
            value={String(props.refreshMs)}
            onChange={(e) => props.onRefreshInterval(Number(e.currentTarget.value))}
          >
            <For each={props.refreshOptions}>{(o) => <option value={o.ms}>{o.label}</option>}</For>
          </select>
        </div>
        <div class="setting">
          <div class="setting__text">
            <span class="setting__label">Token history</span>
            <span class="setting__hint">Read when Analytics opens, then every 5 minutes while it stays open.</span>
          </div>
        </div>
      </section>

      <NotificationsSection />

      <section class="card settings-section">
        <h2 class="card__title">Your data</h2>
        <ul class="settings-facts">
          <li>
            Tokai reads each tool's sign-in read-only. It never changes, refreshes or stores another tool's tokens.
          </li>
          <li>
            Logs on this computer are read in place. Nothing is uploaded; the only requests are to each tool's own usage
            service, plus the public reset feed at agentresets.com when its alerts are on, and your ntfy or Telegram
            channel when you switch one on.
          </li>
          <li>
            Its own cache (the last live Claude reading and the token-history index) is in <code>{cacheFolder()}</code>.
            Deleting that folder is safe; Tokai rebuilds it.
          </li>
        </ul>
      </section>
    </div>
  );
}
