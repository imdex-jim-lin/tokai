import { invoke, isTauri } from "@tauri-apps/api/core";
import type { Checkup, RepairResult } from "./types";

/** Claude Code and Codex settings judged against their targets. Reads only. */
export async function getCheckup(): Promise<Checkup> {
  if (!isTauri()) {
    const { sampleCheckup } = await import("../mocks/checkup");
    return sampleCheckup();
  }
  return invoke<Checkup>("get_checkup");
}

/** Auto Fix: backs up each changed file, then writes the ticked repairs. */
export async function applyRepairs(ids: string[]): Promise<RepairResult> {
  if (!isTauri()) {
    return { backups: ["~/.claude/settings.json.tokai-backup"], updated: ["~/.claude/settings.json"] };
  }
  return invoke<RepairResult>("apply_repairs", { ids });
}
