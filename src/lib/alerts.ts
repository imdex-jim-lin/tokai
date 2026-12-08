import { invoke } from "@tauri-apps/api/core";
import { isBrowserPreview } from "./usage";

/**
 * Alert preferences. The decisions are made in Rust (`src-tauri/src/alerts.rs`)
 * on every refresh, so alerts also fire while the panel is hidden in the tray.
 * This file only reads and saves the preferences.
 */
export type AlertSettings = {
  enabled: boolean;
  limitAlerts: boolean;
  thresholdPercent: number;
  windowReset: boolean;
  newBankedReset: boolean;
  expiryReminder: boolean;
  expiryLeadMins: number;
  sessionSpike: boolean;
  feedAnnouncements: boolean;
  feedUpcoming: boolean;
  feedLeadMins: number;
};

export const DEFAULT_ALERT_SETTINGS: AlertSettings = {
  enabled: false,
  limitAlerts: true,
  thresholdPercent: 80,
  windowReset: true,
  newBankedReset: true,
  expiryReminder: true,
  expiryLeadMins: 1440,
  sessionSpike: false,
  feedAnnouncements: false,
  feedUpcoming: false,
  feedLeadMins: 60,
};

const PREVIEW_KEY = "tokai.alerts.preview";

export async function getAlertSettings(): Promise<AlertSettings> {
  if (isBrowserPreview) {
    try {
      return { ...DEFAULT_ALERT_SETTINGS, ...JSON.parse(localStorage.getItem(PREVIEW_KEY) ?? "{}") };
    } catch {
      return DEFAULT_ALERT_SETTINGS;
    }
  }
  return invoke<AlertSettings>("get_alert_settings");
}

export async function setAlertSettings(settings: AlertSettings): Promise<AlertSettings> {
  if (isBrowserPreview) {
    localStorage.setItem(PREVIEW_KEY, JSON.stringify(settings));
    return settings;
  }
  return invoke<AlertSettings>("set_alert_settings", { settings });
}

/** Sends one real notification. The browser preview has no OS to send to. */
export async function sendTestNotification(): Promise<void> {
  if (isBrowserPreview) return;
  await invoke("send_test_notification");
}
