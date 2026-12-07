# Claude accounts, plans, and API spend

How Tokai reads Claude usage, what the panel shows for each account shape, and how to turn on the Console API bar.

## Account type first, then the option

The header leads with the **account type** as a small label. The plan option is a solid Claude-colored badge after it. API is a separate purple badge, never glued onto Individual.

| Order | What it is | Values |
| --- | --- | --- |
| 1. Account type | Which Claude relationship is signed in | Individual, Team, Enterprise, API |
| 2. Option | The plan inside that account | Individual: Free, Pro, Max, Ultra. Team, Enterprise, and API show their own plan name when one exists. |

Examples:

- Label `INDIVIDUAL`, badge `Ultra`
- Label `INDIVIDUAL`, badge `Max`
- Label `INDIVIDUAL`, badge `Ultra`, plus a separate `API` badge
- Badge `Team`
- Badge `Enterprise`

**API** is not an Individual option. It is a second account type: Console spend against the included monthly API credit. The chip names it. The **API** row under the meters is the consumption bar. That percentage is never mixed into the plan ring.

A machine can have a personal plan and Console API at once. They stay two chips, with a gap. The option (Ultra, Pro, Max, Free) belongs only on the Individual chip.

## What each Individual option shows

Tokai follows the same windows Claude Monitor uses from the usage payload.

| Option | Current Session (5-hour) | Weekly · all models | Per-model weekly (Fable, Opus, …) | Extra Credits | Notes |
| --- | --- | --- | --- | --- | --- |
| **Free** | When available | When available | No | No | Claude’s usage page is often empty on Free. Limits may only appear after a chat reply. Tokai does not read reply streams yet, so Free can show a note instead of bars. |
| **Pro** | Yes | Yes | Paid sub-caps when the API returns them | If enabled | Ring prefers Current Session. Weekly stays as its own row. |
| **Max** | Yes | Yes | Yes (including Fable when present) | If enabled | Same layout as Pro, with higher caps. |
| **Ultra** | No | Yes | Yes (Fable when present) | If enabled | Ultra has no 5-hour window. The ring is Weekly, or Extra Credits once the week is spent. |

Hero rule (never a blended total of separate wallets):

1. On Extra Credits after the plan is exhausted → ring is Extra Credits
2. Else if Weekly is spent but the session is not → Weekly (that is what blocks the user)
3. Else if a session window exists → Current Session
4. Else → Weekly, or the hottest per-model weekly cap if it is fuller

"On Extra Credits" needs credits that can actually pay: enabled, not switched off by the user, and under their own monthly cap. Otherwise the mode is **Plan limit reached**.

- Extra Credits switched off (`is_enabled: false` or `user_disabled`) show nothing: that wallet cannot pay for anything.
- Spent credits (at their cap) keep their meter at 100%.
- Credits with no monthly cap show the spend as a value with no bar ("Extra usage spent · $41.20 this month").
- Amounts are minor units; `decimal_places` says how many (cents when absent).
- On **Enterprise**, extra usage is the whole bill, so the row is labelled **Spend**.

A window the API returns without a reset time still shows; its reset caption is hidden.

## Team and Enterprise

Team and Enterprise replace **Individual** as the shape on the chip.

- Team or Enterprise always wins over Individual words. A premium seat can carry a `20x` rate tier; that does not make it Individual Ultra.
- When `~/.claude.json` has `oauthAccount.seatTier` (for example `premium`), the badge shows it after the type label: `TEAM` + `Premium`. Without it the badge is just `Team` or `Enterprise`.

- Plan limits still come from the same Claude usage fields when Claude Code is signed into that org.
- Org-wide member dashboards and Admin Analytics are separate from the Claude Code OAuth usage endpoint.
- Tokai’s Team/Enterprise UI slots exist; full org Admin wiring is still incomplete.

## Limit resets

Anthropic grants occasional one-off limit resets (for example a model launch reset). Tokai reads them from the same check Claude Code makes:

```text
GET https://api.anthropic.com/api/oauth/usage?cedar_ember=1&skip_spend=1
```

- It answers only a Claude Code client (`User-Agent: claude-cli/…`), and is rate-limited hard, so Tokai reads it at most once an hour per account.
- The **Limit resets** row counts resets left on grants that are not paused or expired, with the soonest expiry: `1 · expires in 92d`.
- A failed read adds nothing; it never fails the Claude card.

## Rate limits on the usage endpoint

Claude Code polls `/api/oauth/usage` too, and the endpoint rate-limits hard. Tokai keeps its own load low:

- It reads the endpoint at most every **3 minutes**; refreshes in between reuse the last live result.
- The last live result (and the last good reset grants) are kept in `~/.cache/tokai/claude-usage.json`: percentages only, no tokens. A restart or a 429 shows that, not Claude Code's older `~/.claude.json` cache.
- After a 429 it waits for `Retry-After` (5 minutes when absent), across restarts.
- Figures older than 10 minutes get an **"as of 12h ago"** label on the card and the tab, so stale numbers never pass as live.

## API-only (Console login)

Claude Code can sign in with a Console account instead of claude.ai. Then there is no `claudeAiOauth` and no plan windows. When Tokai finds a Console key (`primaryApiKey` or approved keys in `~/.claude.json`, or `~/.config/anthropic/configs/*.json`) and no plan login, the Claude tab shows only the **API** badge, a note that plan limits do not apply, and the **API** row.

## Where plan usage comes from

Preferred path (same idea as Claude Code’s `/usage` screen):

```text
GET https://api.anthropic.com/api/oauth/usage
```

- Auth: Claude Code's bearer token (`claudeAiOauth.accessToken`): `~/.claude/.credentials.json` on Linux and Windows (`%USERPROFILE%\.claude`), the **`Claude Code-credentials` Keychain item** on macOS
- Headers: `anthropic-beta: oauth-2025-04-20`, Claude Code User-Agent
- **Read-only.** Tokai never refreshes or rewrites Claude Code's sign-in, so it cannot sign Claude Code out. The token lasts hours and Claude Code renews it whenever it runs. While it is expired (or answers 401), Tokai shows the last live result with its age, then the local cache.

Fallback if the network or auth path fails:

```text
~/.claude.json → cachedUsageUtilization
```

That cache can lag. Prefer a successful OAuth read for live KPIs. When Tokai falls back to it:

- Windows whose reset time has already passed are hidden, not shown with last period's percent
- Confidence drops to Medium when the cache is older than 15 minutes or a window was hidden

### Setup for plan bars (Individual / Team / Enterprise via Claude Code)

1. Install and sign in to [Claude Code](https://docs.anthropic.com/en/docs/claude-code) (`claude /login`).
2. Linux / Windows: confirm `~/.claude/.credentials.json` exists and contains `claudeAiOauth`. macOS: Claude Code keeps it in the Keychain; the first time Tokai reads it, macOS asks to allow access. Choose **Always Allow**.
3. Open Tokai. The Claude tab should show the plan chip and meters after the first refresh.
4. Use the interval menu next to refresh (1m / 2m / 5m / 10m / 30m), or hit refresh for an immediate pull.

No API key is required for plan session/weekly/Fable/Extra Credits bars.

## Extra Credits vs API credits

Do not mix these.

| Pocket | What it pays for | Where Tokai shows it |
| --- | --- | --- |
| **Extra Credits** | Pay-as-you-go after Claude Code / claude.ai plan limits | Meter under the plan (and ring when that is the live constraint) |
| **API / Console credits** | Console and API products only. Included monthly credit on Max ($100) and Ultra ($200); no rollover | Bottom **API** row |

Included Console credits do **not** extend Claude Code capacity. Extra Credits do **not** refill Console API credit.

## API bar: what it shows today

When Tokai detects Console presence on this machine (for example `~/.config/anthropic/configs/*.json`, or approved API keys recorded under `~/.claude.json`), it adds an **API** row.

Today that row shows the **included monthly credit for the plan** when known:

- Ultra → `$200 included this month`
- Max → `$100 included this month`
- Other plans → a note that Console spend is separate

The fill percentage stays empty until spend can be read. Showing `0%` would look like unused credit and would be wrong.

## API bar: how to collect real Console spend

Live fill uses Anthropic’s Usage & Cost Analytics API (not the Claude Code OAuth usage endpoint):

```text
GET https://api.anthropic.com/v1/organizations/analytics/cost
```

- Beta header: `anthropic-beta: analytics-usage-cost-2026-08-24`
- Also send `anthropic-version` on every request
- Query a window for the current billing month (`starting_at` / `ending_at`)
- Each row’s `cost.amount` is a decimal string in **cents** with six decimal places (`"41280.000000"` → `$412.80`)
- Amounts are after discounts and **before** credits are applied

Suggested fill:

```text
usedPercent = clamp(monthSpendUsd / includedCreditUsd * 100, 0, 100+)
detail      = "$spent / $included this month"
```

Docs: [Usage and Cost Analytics API](https://platform.claude.com/docs/en/manage-claude/usage-cost-analytics-api)

### Credentials required for that call

| Org type | Credential |
| --- | --- |
| Claude Console organization | Console **Admin API key**, or OAuth with `org:admin` |
| Claude Enterprise | Key with `read:analytics` (owner enables Analytics API in claude.ai first) |

Important limits:

- An **individual** Claude Console account cannot create an Admin API key until it belongs to a Console **organization** ([Organization settings](https://platform.claude.com/settings/organization)).
- A plain **claude.ai** / Claude Code login does **not** grant Admin Analytics. The Claude Code OAuth token on this machine does not replace an Admin key.
- The Claude.ai Team plan does not get the Admin API the same way Console orgs do.

### Setup checklist for a filled API bar

1. Create or join a Claude Console organization at [platform.claude.com](https://platform.claude.com/settings/organization).
2. Create an Admin API key for that organization (or use OAuth with `org:admin`).
3. Give Tokai that key in a future settings field or env (Tokai does not store Admin keys in the Claude Code credentials file). Planned surface: Analytics → Settings, or a local secret file under the user config dir. Do not put Admin keys in git.
4. Confirm the key can call `/v1/organizations/analytics/cost` for the current month.
5. Refresh Tokai. The API row should show spend vs the included Max/Ultra credit (or raw spend when no included credit applies).

Until step 3–5 work, the API row stays informational (included credit label, no fake percentage).

### What not to use for the API bar

- Claude Code `projects.*.lastCost` / transcript JSONL: session/tool costs for the IDE, not Console Analytics spend
- OAuth `/api/oauth/usage` `extra_usage`: plan Extra Credits, not Console API credits
- A normal inference API key (`x-api-key` for Messages): can run models; Admin Analytics needs Admin scope

## Color scale for rings and bars

Shared helper: `src/lib/usageTone.ts`

- Green under 50%
- Yellow from 50% up to 80%
- Red from 80%

## Refresh

- Manual refresh button in the panel header
- Interval menu: 1m, 2m, 5m (default), 10m, 30m
- Preference stored in `localStorage` as `tokai.refresh.ms`

## Related agent notes

- Provider layout and OAuth details: [`AGENTS.md`](../AGENTS.md)
- Design surfaces: [`DESIGN.md`](../DESIGN.md)
