import { invoke } from "@tauri-apps/api/core";
import type { UsageSnapshot } from "./types";
import { mockUsage } from "../mocks/usage";

/** Live snapshot from Rust providers; falls back to mock outside Tauri. */
export async function getUsageSnapshot(): Promise<UsageSnapshot> {
  try {
    return await invoke<UsageSnapshot>("get_usage_snapshot");
  } catch {
    return mockUsage;
  }
}
