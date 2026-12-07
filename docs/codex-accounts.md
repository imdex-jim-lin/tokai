# Codex accounts, plans, and limits

How Tokai reads Codex usage and what the Codex tab shows for each account shape.

## Account type first, then the option

Codex signs in with ChatGPT, so the account type comes from the ChatGPT plan (`plan_type`).

| ChatGPT plan | Account type | Option badge |
| --- | --- | --- |
| `free`, `go`, `plus`, `pro` | Personal | Free, Go, Plus, Pro |
| `team`, `business` | Team | none (badge reads `Team`) |
| `enterprise` | Enterprise | none |
| `edu` | Enterprise | Edu |
| API key login (`auth_mode: apikey`) | API | none (purple `API` badge) |

An OpenAI API key stored beside a ChatGPT sign-in (`OPENAI_API_KEY` in `auth.json`) adds a separate **API** badge and an **API** row. Its spend is never mixed into the plan windows.

## What the tab shows

| Row | Source field | Notes |
| --- | --- | --- |
| **5-hour limit** | `rate_limit.primary_window` | Label comes from the window length, not a fixed name |
| **Weekly limit** | `rate_limit.secondary_window` | |
| **Code review** | `code_review_rate_limit` | Only when the plan has one |
| **<Model> · <window>** | `additional_rate_limits[]` | Per-model or per-feature caps |
| **Credits** | `credits` | A balance, never a bar: credits have no cap to measure against |
| **Limit resets** | `rate_limit_reset_credits.available_count` | Dashboard "Usage limit resets". Count only; expiry dates are not in this payload. Hidden at 0 |
| **API** | `OPENAI_API_KEY` beside a plan | Informational |

These match the OpenAI usage dashboard ("Plan limits"), which shows the same windows as percent left. Tokai shows percent used. The dashboard notes the limits are shared across Codex, Work, Workspace Agents, and ChatGPT for Excel, so the tab measures that shared pool, not Codex alone.

The ring shows the fuller of the 5-hour and weekly windows. On a tie it shows the 5-hour window, which resets first. The other windows stay as rows with their own reset time.

Credits and Limit resets are counts with no cap. The quick panel shows them as a label and value with no bar. Analytics will chart them later.

A plan with no windows yet (common on Free before the first turn) shows a note instead of 0% bars.

## Where usage comes from

Preferred, the same endpoint Codex's `/status` reads:

```text
GET https://chatgpt.com/backend-api/wham/usage
Authorization: Bearer <tokens.access_token from ~/.codex/auth.json>
ChatGPT-Account-Id: <tokens.account_id>
```

Fallback: the newest `rate_limits` snapshot Codex writes into `~/.codex/sessions/**/rollout-*.jsonl` (`event_msg` / `token_count` lines). Tokai reads only the tail of the newest files.

- Windows whose reset time already passed are hidden, not shown with last period's percent
- Confidence is Medium for a fresh snapshot, Low once it is older than 15 minutes or a window was hidden

`CODEX_HOME` is honored when set.

## Tokens

Tokai never refreshes or rewrites Codex's tokens. OpenAI refresh tokens are single use: rotating one from Tokai would sign Codex out. When the access token has expired, Tokai falls back to the session snapshot and asks you to open Codex once, which refreshes the sign-in.
