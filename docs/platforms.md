# Where Tokai finds each sign-in

Tokai does not sign in to anything itself. It reads the sign-in each tool already saved on the machine, read-only, and asks that tool's own usage endpoint. If you use the tool, Tokai finds it.

| | Linux | macOS | Windows |
| --- | --- | --- | --- |
| **Claude Code** | `~/.claude/.credentials.json` | Keychain item `Claude Code-credentials` (asks once) | `%USERPROFILE%\.claude\.credentials.json` |
| Claude plan / API hints | `~/.claude.json` | `~/.claude.json` | `%USERPROFILE%\.claude.json` |
| **Codex** | `~/.codex/auth.json` | `~/.codex/auth.json` | `%USERPROFILE%\.codex\auth.json` |
| Codex in keyring mode | Secret Service `Codex Auth` | Keychain `Codex Auth` (asks once) | Credential Manager `Codex Auth` |
| Codex fallback | `~/.codex/sessions/**/rollout-*.jsonl` | same | same |
| **Cursor** | `~/.config/Cursor/User/globalStorage/state.vscdb` | `~/Library/Application Support/Cursor/User/globalStorage/state.vscdb` | `%APPDATA%\Cursor\User\globalStorage\state.vscdb` |
| Claude Code token history | `~/.claude/projects/**/*.jsonl` (also `~/.config/claude/projects`, `CLAUDE_CONFIG_DIR`) | same | `%USERPROFILE%\.claude\projects` |
| Codex token history | `~/.codex/sessions/**/*.jsonl` | same | `%USERPROFILE%\.codex\sessions` |
| Cursor token history | usage events from cursor.com (signed-in session) | same | same |
| Tokai's own cache | `~/.cache/tokai` | `~/Library/Caches/tokai` | `%LOCALAPPDATA%\tokai` |

`CODEX_HOME` overrides the Codex folder on every OS.

## What a user has to do

- **Linux, Windows:** nothing. Sign in to the tools you use; Tokai picks them up on the next refresh.
- **macOS:** the same, plus one prompt the first time Tokai reads a Keychain item (Claude Code always; Codex only in keyring mode). Choose **Always Allow** so it does not ask on every refresh.

## Rules

- **Read-only.** Tokai never refreshes, rewrites, or deletes another tool's credentials, so it can never sign that tool out. When a token has expired, Tokai shows the last figures with their age ("as of 3h ago") and asks you to open the tool once.
- **No extra installs.** Cursor's database is read with the SQLite built into Tokai; no `sqlite3` command is needed.
- A tool that is not installed or not signed in shows as **Not connected** with its setup step, never as an error.

## Verified

Linux is verified end to end. The macOS and Windows paths follow each tool's documented locations and Codex's open-source storage code; they compile on every platform but have not yet been run on a Mac or Windows machine.
