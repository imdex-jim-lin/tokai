import { For, Show, createResource, createSignal } from "solid-js";
import { isBrowserPreview } from "../../lib/usage";
import { latestSave } from "../../lib/latestSave";
import {
  sendTestNotification,
  setAlertSettings,
  getAlertSettings,
  type AlertSettings,
} from "../../lib/alerts";

const THRESHOLDS = [50, 60, 70, 75, 80, 85, 90, 95];
const LEADS = [
  { mins: 60, label: "1 hour" },
  { mins: 360, label: "6 hours" },
  { mins: 1440, label: "1 day" },
  { mins: 4320, label: "3 days" },
  { mins: 10080, label: "7 days" },
];

const FEED_LEADS = [
  { mins: 15, label: "15 minutes" },
  { mins: 30, label: "30 minutes" },
  { mins: 60, label: "1 hour" },
  { mins: 180, label: "3 hours" },
  { mins: 1440, label: "1 day" },
];

type Toggle =
  | "limitAlerts"
  | "windowReset"
  | "newBankedReset"
  | "expiryReminder"
  | "sessionSpike"
  | "feedAnnouncements"
  | "feedUpcoming";

export default function NotificationsSection() {
  const [loaded] = createResource(getAlertSettings);
  const [override, setOverride] = createSignal<AlertSettings | null>(null);
  const [note, setNote] = createSignal("");
  const settings = () => override() ?? loaded();

  // Saves in order; a failed save shows what is really saved again.
  const save = latestSave(setAlertSettings, setOverride, (err) => setNote(`Could not save: ${String(err)}`));

  async function update(patch: Partial<AlertSettings>) {
    const current = settings();
    if (!current) return;
    await save({ ...current, ...patch }, current);
  }

  async function test() {
    setNote("");
    try {
      await sendTestNotification();
      setNote(isBrowserPreview ? "Preview only: the app sends a real notification." : "Sent. Check your notifications.");
    } catch (err) {
      setNote(`Could not send: ${String(err)}`);
    }
  }

  const row = (toggle: Toggle, id: string, label: string, hint: string) => (
    <div class="setting">
      <div class="setting__text">
        <span class="setting__label" id={id}>{label}</span>
        <span class="setting__hint">{hint}</span>
      </div>
      <button
        type="button"
        role="switch"
        class={`switch${settings()?.[toggle] ? " is-on" : ""}`}
        aria-checked={settings()?.[toggle] ?? false}
        aria-labelledby={id}
        onClick={() => void update({ [toggle]: !settings()?.[toggle] })}
      >
        <span class="switch__knob" />
      </button>
    </div>
  );

  return (
    <section class="card settings-section">
      <h2 class="card__title">Notifications</h2>
      <Show when={settings()}>
        {(s) => (
          <>
            <div class="setting">
              <div class="setting__text">
                <span class="setting__label" id="alerts-master">Desktop notifications</span>
                <span class="setting__hint">
                  Off by default. Alerts are checked on every refresh, also while Tokai sits in the tray.
                  Nothing about you is sent over the network.
                </span>
              </div>
              <button
                type="button"
                role="switch"
                class={`switch${s().enabled ? " is-on" : ""}`}
                aria-checked={s().enabled}
                aria-labelledby="alerts-master"
                onClick={() => void update({ enabled: !s().enabled })}
              >
                <span class="switch__knob" />
              </button>
            </div>

            <div class={`settings-group${s().enabled ? "" : " is-disabled"}`}>
              {row("limitAlerts", "alerts-limit", "Limit alerts", "Once per limit and window, at the level below and again at 100%.")}
              <div class={`setting${s().limitAlerts ? "" : " is-disabled"}`}>
                <div class="setting__text">
                  <label class="setting__label" for="alerts-threshold">Alert at</label>
                  <span class="setting__hint">Used share of a limit.</span>
                </div>
                <select
                  id="alerts-threshold"
                  class="theme-picker__select"
                  disabled={!s().limitAlerts}
                  value={String(s().thresholdPercent)}
                  onChange={(e) => void update({ thresholdPercent: Number(e.currentTarget.value) })}
                >
                  <For each={THRESHOLDS.includes(s().thresholdPercent) ? THRESHOLDS : [...THRESHOLDS, s().thresholdPercent].sort((a, b) => a - b)}>
                    {(t) => <option value={t}>{t}%</option>}
                  </For>
                </select>
              </div>
              {row("windowReset", "alerts-window", "Window reset", "A limit that was high starts a new window.")}
              {row("newBankedReset", "alerts-new", "New limit reset", "A limit reset you can spend becomes available.")}
              {row("expiryReminder", "alerts-expiry", "Limit reset expiring", "One reminder before an unused limit reset expires.")}
              <div class={`setting${s().expiryReminder ? "" : " is-disabled"}`}>
                <div class="setting__text">
                  <label class="setting__label" for="alerts-lead">Remind me</label>
                  <span class="setting__hint">How long before it expires.</span>
                </div>
                <select
                  id="alerts-lead"
                  class="theme-picker__select"
                  disabled={!s().expiryReminder}
                  value={String(s().expiryLeadMins)}
                  onChange={(e) => void update({ expiryLeadMins: Number(e.currentTarget.value) })}
                >
                  <For each={LEADS}>{(l) => <option value={l.mins}>{l.label}</option>}</For>
                </select>
              </div>
              {row(
                "sessionSpike",
                "alerts-spike",
                "Burn spike",
                "One session burns a weekly limit at more than twice the pace that lasts to the reset. Reads the token history on each refresh.",
              )}
              {row(
                "feedAnnouncements",
                "alerts-feed-new",
                "Reset announced",
                "A vendor announces a reset for everyone (Claude, Codex). Reads the public feed at agentresets.com every 5 minutes. It sends nothing about you.",
              )}
              {row(
                "feedUpcoming",
                "alerts-feed-soon",
                "Announced reset soon",
                "A reset the vendor scheduled is about to happen. Same public feed.",
              )}
              <div class={`setting${s().feedUpcoming ? "" : " is-disabled"}`}>
                <div class="setting__text">
                  <label class="setting__label" for="alerts-feed-lead">Warn me</label>
                  <span class="setting__hint">How long before the announced reset.</span>
                </div>
                <select
                  id="alerts-feed-lead"
                  class="theme-picker__select"
                  disabled={!s().feedUpcoming}
                  value={String(s().feedLeadMins)}
                  onChange={(e) => void update({ feedLeadMins: Number(e.currentTarget.value) })}
                >
                  <For each={FEED_LEADS}>{(l) => <option value={l.mins}>{l.label}</option>}</For>
                </select>
              </div>
            </div>

            <div class="setting setting--divided">
              <div class="setting__text">
                <span class="setting__label">Test</span>
                <span class="setting__hint">{note() || "See how an alert looks on your desktop."}</span>
              </div>
              <button type="button" class="analytics__back" onClick={() => void test()}>
                Send test notification
              </button>
            </div>
          </>
        )}
      </Show>
    </section>
  );
}
