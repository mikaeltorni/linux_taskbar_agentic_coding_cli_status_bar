# Coding CLI usage monitors: data sources and setup

[Back to the README](../README.md)

How each provider monitor gets its data, how to turn it on, and which credentials it needs.

## How It Works

Two cooperating parts, connected only by a JSON file:

1. **Poller** (`agentic-cli-status` Rust binary, systemd user service
   `agentic-cli-status.service`) collects each enabled CLI's rate limits on a
   configurable interval — expressed **in seconds**, default every 5 — and
   atomically writes `~/.local/state/agentic-cli-status/status.json`. Slow
   sources run on background workers and protect themselves independently of
   the tick rate: the Claude endpoint is called at most every 180 s and tmux
   refreshes run at most once per minute per CLI. A slow endpoint or slash
   command therefore cannot pause the common five-second status-file cadence.
2. **GNOME Shell extension** (`agentic-cli-status@local`) watches that file
   with a file monitor plus a fallback timer paced at the same configured
   polling rate (`poll_interval_seconds` is echoed into `status.json`), so
   the indicator refreshes at the installed rate even if a monitor event is
   missed. It never talks to a CLI or the network itself.

The shared cadence defaults to 5 seconds. Configure it interactively through
the installer's `polling_rate` row, or non-interactively with
`ACS_POLL_INTERVAL_SECONDS=10 bash install.sh --select polling_rate`. The same
value drives every CLI scan, each status-file write, and the extension fallback
timer; slower billing/network refreshes retain their independent safety limits.

`polling_rate` is a settings row rather than an installed artifact, so it has no
detect or uninstall step of its own: deselecting it simply means "leave the
cadence alone", and the stored value lives in the poller's config, which the
poller's own components remove. To go back to the default, set it explicitly:
`ACS_POLL_INTERVAL_SECONDS=5 bash install.sh --select polling_rate`.

### Data sources (headless first — zero token cost)

| CLI | Headless source | tmux slash command |
|---|---|---|
| Codex | `~/.codex/sessions/YYYY/MM/DD/rollout-*.jsonl` plus every extra home listed in Agent Command Center's `~/.local/state/codex-agent-tracker/codex-instances.json` (each `CODEX_HOME` independently; trial/free plans are just another instance). `token_count` events (`rate_limits.primary/secondary` labeled from `window_minutes`: Plus 5h + weekly, free/inactive short windows ~monthly; `used_percent`, `resets_at`, plan). The debug-console Codex window is started with the last `caN`/`catN` `CODEX_HOME`. Stale-login detection reads that variable from the pane process (`/proc/<pid>/environ`), not `tmux show-environment`, which never sees `new-window -e`. When that process home is the selected login, `/status` updates that account even if used-percent jumped (for example remaining 0). Otherwise `/status` still applies only to the instance whose usage matches the pane | Read-only `account/rateLimits/read` for each account’s current reset count; bare `/usage` and `/status` still refresh visible 5h/weekly and/or monthly limits, and the redeem entry is never selected. Debug consoles still running an older `codex` binary are recreated onto the resolved one. The count is rechecked every minute and zero is displayed explicitly |
| Claude Code | OAuth usage endpoint (`api.anthropic.com/api/oauth/usage`) called with Claude Code's own stored credentials; returns the same 5h, weekly, and model-scoped weekly windows (including Fable) as `/usage`. Self-throttled to a configurable interval (60–3600 s, default 180) regardless of polling rate; 429 `Retry-After` lockouts are honored and the last good reading is kept on errors. An expired access token is refreshed from the stored refresh token — under an advisory lock, re-reading the credentials once held and writing them back atomically — even while Claude Code is running, because sessions launched with a long-lived `CLAUDE_CODE_OAUTH_TOKEN` never renew `~/.claude/.credentials.json` themselves | `/usage` |
| Grok CLI | `billing: fetched credits config` records in `~/.grok/logs/unified.jsonl` (historically `*.log`) — `creditUsagePercent` + weekly period + tier. Post-reset records omit `creditUsagePercent` (no usage yet) and are read as 0% used. The billing log is authoritative over the tmux `/usage` pane (its `Weekly limit left` border freezes between refreshes); a newer `balance exhausted` 402 error record with no later billing fetch reports 0% left | `/usage` |
| OpenCode Go | Headless scrape of the workspace `/go` page on `opencode.ai` (same embedded `rollingUsage`/`weeklyUsage`/`monthlyUsage` JSON as the [`opencode-go-usage`](https://github.com/ridho9/opencode-go-usage) plugin). Credentials from `ACS_OPENCODE_GO_WORKSPACE_ID`/`ACS_OPENCODE_GO_AUTH_COOKIE` or `~/.config/opencode/opencode-go-usage.json`. Self-throttled to ≥300 s | `/ogc-usage` |
| OpenCode Free | Local-only: Agent Command Center reads `~/.local/share/opencode/opencode.db` and publishes `~/.local/state/agentic-cli-status/opencode_free.json`, which this poller embeds as `clis.opencode_free`. No network, no credentials, default-on. The free tier has a **daily (24h) request window** — the reset epoch comes from the `provider.free-limit` error's `retryAfterMs` stored in the DB (the same value the TUI shows as "resets at …"); the 5h rolling window belongs to the paid Go plan above. The `OC` segment shows the estimated remaining budget as `~NN` (percent of the daily request cap left, scaled to ~tokens via the previous window's tokens-per-request) plus the reset clock; the details menu lists the window kind, requests used/cap, tokens this/previous window and the ~tokens-left estimate. When free tier is detected, the `opencode_go` segment is marked superseded and hidden | — |
| OpenRouter | Management API `POST /api/v1/analytics/query` (read-only; not chat/completions). Daily window for the configured free-model slug (default `stealth/ox-alpha`, limit 1000). Key from `OPENROUTER_MANAGEMENT_API_KEY` or `~/.config/agentic-cli-status/.env`. Self-throttled to ≥60 s | — |
| Mistral Vibe | Native `vibe-app-server` account read using the Vibe login. Reads the monthly included allowance and its reset every five minutes, refreshes at rollover, and retries failed reads after 30 seconds. | — |
| Cursor | Headless scrape of the spending dashboard's own usage endpoints (`/api/usage-summary` + `/api/dashboard/get-sand-usage-status`). The HTML `/dashboard/spending` URL 307-loops through a web bootstrap and is not fetched. Session cookie from `ACS_CRS_AUTH_COOKIE` or `~/.config/agentic-cli-status/cursor-spending.json` (percent-decoded). Included Pro pools only: Cursor Models, Other Models, Grok Bot, usage-limit reset. On-demand is never collected. Self-throttled independently of the bar tick (`ACS_CRS_FETCH_INTERVAL_SECONDS` or config, default 30 s), including after errors | — |

For Codex, a recognized plan in a fresh `/status` capture replaces an older rollout plan for the matching account. Business is displayed as Team; if the status omits a recognized plan, the rollout plan is retained.

None of these send a prompt or start a model turn, so **monitoring never
consumes plan limits**: the Codex and Grok sources are files the CLIs already
write, the Claude endpoint is the billing/metadata endpoint that powers
`/usage` itself, OpenCode Go only reads the same quota page the plugin
scrapes, and Cursor only GETs the spending dashboard with a session cookie.

### tmux debug console

The poller uses a tmux session named `agentic-cli-status` by default. Codex windows
wait until that account's `auth.json` exists, and a pane that started
before login is rebuilt afterwards, so the TUI cannot keep opening a
ChatGPT browser loop. The managed Codex launcher hands off to its adjacent
`codex-native` payload; both paths and their symlink targets count as the
current runtime. Healthy consoles survive that handoff, while consoles on
another account or an obsolete binary are still rebuilt. Each Codex pane is
captured before any key is sent.
A pane that is still blank, or that shows the ChatGPT sign-in or "finish
signing in via your browser" screen, gets no keys at all. An Enter there
would open a browser tab, and the next Escape would cancel that login's
localhost callback. That happens when an expired token still leaves an
`auth.json` behind. With one Codex account, sign in from your terminal.
For multiple distinct accounts registered in Agent Command Center, the first
time an account's pane shows that screen the poller requests
`acc ca instance login N` once. Pressing Enter in the account's sign-in console
starts the browser login. After sign-in rewrites `auth.json`, the pane is
rebuilt and polling resumes.

Start Grok Build or Claude from your terminal to sign in. Their monitoring uses
the existing headless sources. To use optional tmux usage capture for either
provider, start its signed-in CLI yourself in a window named `grok` or
`claude_code` in the debug session. The poller waits when a pane is blank or
shows a sign-in prompt.

Attach to the debug session to inspect what the CLIs report.

```bash
tmux attach -t agentic-cli-status    # detach again with Ctrl+B D
```

In `auto` source mode the console doubles as a refresher: when a CLI's
headless data is older than its staleness threshold, the poller types the
CLI's rate-limit slash command (see table above) into its window, captures the
rendered pane as a fallback reading, and stores the capture under
`~/.local/state/agentic-cli-status/panes/<cli>.txt` for debugging. Codex is a
special case: a newly captured `/status` report replaces an equally new or
older rollout percentage snapshot because Codex can reset or reconcile limits
without appending a matching local `token_count` event. Only slash commands
are ever typed — never a prompt.

Console windows are created with `ATTS_SUPPRESS_ANNOUNCEMENTS=1` and
`ACC_SKIP_TRACKER=1` in their environment so the idle TUIs stay
silent monitoring surfaces: their lifecycle hooks never speak TTS
announcements and the codex launcher skips agent-tracker registration.

## Install and configure each monitor

The public setup entrypoint is `bash install.sh`. It accepts these commands:

```bash
bash install.sh                                  # interactive menu (TTY), else defaults
bash install.sh --config NAME                    # load installation_configs/NAME
bash install.sh --default                        # install default-on components
bash install.sh --all                            # install every component
bash install.sh --select a,b,c                   # install selected component ids
bash install.sh --reconfigure a,b,c              # reapply selected component config
bash install.sh --uninstall a,b,c                # uninstall selected components
bash install.sh --auth                           # allow authenticated Git operations
bash install.sh --list-components                # list component ids and defaults
bash install.sh --list-configurable-components   # list components with detail screens
bash install.sh --list-select-configure-components # list components configured on select
bash install.sh --list-component-config-values   # list editable configuration values
bash install.sh --configure-component ID         # open a component's detail screen
bash install.sh --detect                         # show installed component state
bash install.sh --export-selection               # export resolved selection as JSON
bash install.sh --help                            # show installer help
```

No sudo needed: everything installs under `$HOME`. Building the poller needs
a Rust toolchain (`cargo` via rustup, or Docker/Podman with `rust:1-bookworm`).
tmux itself is provided by `linux_installations_setup` in the master chain.
The core deploy (poller binary to `~/.local/bin/agentic-cli-status`, extension,
default config) always runs; keep `~/.local/bin` on `PATH`. The components are:

| Component | Default | What it controls |
|---|---|---|
| `codex_monitor` | on | Codex monitoring; reconfigure source mode + staleness |
| `claude_code_monitor` | **off (opt-in)** | Claude Code monitoring; same options |
| `grok_monitor` | **off (opt-in)** | Grok CLI monitoring; same options. Grok is off by default for now and can be enabled with `bash install.sh --select grok_monitor` |
| `opencode_go_monitor` | **off (opt-in)** | OpenCode Go monitoring; registers `opencode-go-usage` in `~/.config/opencode/opencode.json` and walks through workspace ID + auth cookie setup (paste, edit `~/.config/opencode/opencode-go-usage.json`, or read from a file) |
| `openrouter_monitor` | **off (opt-in)** | OpenRouter free-model daily usage; enabling it adds the OR segment and walks through the management API key + monitored model slug. While off, no OR segment is shown and no analytics query is made |
| `vibe_monitor` | **off (opt-in)** | Vibe Code monthly allowance and reset. Enable the `VB` segment with `bash install.sh --select vibe_monitor`. |
| `cursor_monitor` | **off (opt-in)** | Cursor spending-page scrape (not a CLI); enabling it adds the CRS segment. Single-command setup: `ACS_CRS_AUTH_COOKIE=… [ACS_CRS_FETCH_INTERVAL_SECONDS=30] crs setup` |
| `polling_rate` | on | How often limits are checked — **always in seconds** (5–3600, default 5) |
| `tmux_console` | on | The background tmux debug console / refresher |
| `startup_service` | on | Poller starts at login (`systemd --user`) and keeps running |
| `model_status_bar` | **off (opt-in)** | Agent taskbar plus independent Harbor run counts, progress, ETA and completion speech |

Use `bash install.sh --reconfigure openrouter_monitor` to update the OpenRouter
monitor. The installer restarts the poller, and the taskbar updates when the
poller writes its next status snapshot.

The panel and its menu show a monitored provider only after it has a fresh,
valid usage percentage without an error. Codex accounts are checked separately:
a registered login needs authentication and a fresh account-specific reading.
The poller publishes this same availability to the ACC help overlay. A missing
or expired poller snapshot hides the panel readings until fresh data returns.
Provider monitors that are configured off remain off; enable a supported
monitor through its installer component to collect its usage.

The Codex reset forecast is part of the default Codex monitoring experience:
a clean install enables its public sources automatically, and disabling
the Codex monitor also suppresses forecast fetching and display. The panel
shows available reset consensus percentages immediately before Codex usage
counters (`28%-49% | CX1 …` when both horizons are available). If only one
horizon has a value, the panel shows that value; stale consensus carries a
trailing `?`. The forecast stays visible without opening the popup and is
hidden when there is no valid consensus. The popup has a plain
`Codex reset forecast` heading followed by one named row per source. Forecast
rows show every published horizon; WhenReset links to reset history without
adding a percentage to the consensus.

Codex Reset Monitor supplies the 24h/48h estimates when reachable. If it is
unavailable, WhenReset history is still shown when available.
Clicking or pressing Enter on a source row opens its public page in the
desktop's default browser. Each source can be disabled with its
`codex_reset_forecast.sites.<id>.enabled` setting.

The poller publishes a projected limit in `status.json` while ACC reports
a running agent on the account and recent readings from the same reset window
show measured consumption. A newly started run needs its own readings. The
projection clears when the account goes idle or the activity or usage data
expires. The taskbar details menu shows each window's remaining allowance and
local reset time. ACC's AFK dashboard shows the projection alongside them.

The poller retains a rolling `usage_history` for each window (up to 240 samples
or six hours, always keeping the latest measured rise). The history carries over
new turns, idle breaks and quota resets, so a measured rate is not discarded
when a session starts another turn. It uses an exponentially weighted average to
estimate the burn rate through the latest increase. If readings then stay
flat, the estimate spreads that measured consumption over the additional
elapsed time, slowing the rate and pushing the projected limit later. When
usage rises again, the estimator adapts to the new readings.
`usage_rate_change` flags a rate shift of more than a factor of 1.75.
The window reports `usage_rate` in percentage points per second.

The poller checks on its configured interval (five seconds by default) without
sending prompts. Projections use activity reports up to two minutes old, so a
busy machine that publishes late keeps its estimate. Codex quota readings also
count for two minutes. Claude Code readings count for the configured
`endpoint_min_interval_seconds` plus one minute. Run `agentic-cli-status --show` to
inspect the published account windows and available projections. When fresh
readings in the retained history show no increase, the window reports
`exhaustion_state: "flat"` with a freshness deadline in
`exhaustion_valid_until`. A measured zero rate has no projected depletion time.

Polymarket is discovered through its public Gamma search API. An open Codex
reset market appears in the forecast menu with its current Yes prices; weekly
reset-count outcomes are separate from the 24h/48h consensus. The source
reports when there is no open market. `codex_reset` (codex-reset.com) and
`will_codex_reset` (Will Codex Reset) remain retired sources; their old settings
and cached rows are ignored.

### Public Codex reset sources

These sites follow discretionary, broadly announced Codex resets. They cannot
show when **your** 5-hour or weekly allowance will reset; use Codex `/status`
or [OpenAI's usage guidance](https://help.openai.com/en/articles/11369540-using-codex-with-your-chatgpt-plan) for your account. OpenAI says occasional one-time resets are not guaranteed.

| Site | What it publishes | Available surface |
| --- | --- | --- |
| Codex Reset Monitor (`codexreset.org`) | Timeline and 24h/48h estimates when reachable | Public HTML page. The domain did not resolve during the December 2026 link check. |
| [WhenReset](https://whenreset.dev/codex) | Latest direct or banked reset, with original posts and history | Public Codex RSS feed; shown as historical context |
| [Polymarket](https://polymarket.com/) | Live Codex reset market prices | Public Gamma search; shown separately from timed consensus |

Every CLI exposes the same reconfigurable option set (via the menu's edit
action or `bash install.sh --configure-component <id>`):

- **source** — `auto` (headless first, tmux pane fallback when stale),
  `headless` (never touch tmux), or `tmux` (pane capture only).
- **stale_after_seconds** — age after which headless data counts as stale.

**Claude Code is opt-in.** A default `bash install.sh` run leaves its `CC`
segment hidden. Enable it on demand with:

```bash
bash install.sh --select claude_code_monitor     # enable + configure it
bash install.sh --uninstall claude_code_monitor  # turn it back off
```

**OpenCode Go is opt-in.** A default `bash install.sh` run leaves it disabled:
no `opencode.ai` scraping, no plugin registration, and no OpenCode segment in
the taskbar. Enable it on demand with:

```bash
bash install.sh --select opencode_go_monitor     # enable + configure it
bash install.sh --uninstall opencode_go_monitor  # turn it back off
```

**OpenCode Go credentials** (for `opencode_go_monitor`): in the installer menu,
highlight **OpenCode Go usage** and press **→** (right arrow) to configure
credentials, or run `bash install.sh --configure-component opencode_go_monitor`.
The menu line shows `creds missing (press →)` until a workspace ID and auth
cookie are saved. To find the cookie: log in at [opencode.ai](https://opencode.ai),
open DevTools (**F12**), go to **Application** → **Cookies** →
`https://opencode.ai`, and copy the **Value** of the **`auth`** row (starts with
`Fe26.2…`). It is not in the page HTML — searching Elements/Styles for `fe26`
will not find it.

**Cursor spending is opt-in.** Cursor is not a coding CLI; CRS scrapes
[cursor.com/dashboard/spending](https://cursor.com/dashboard/spending) for
included Pro pools (Cursor Models, Other Models, Grok Bot) plus the usage
limit reset. On-demand usage is never collected. A default install leaves CRS
hidden. Enable it with one command (no TTY):

```bash
ACS_CRS_AUTH_COOKIE='WorkosCursorSessionToken-value' \
  ACS_CRS_FETCH_INTERVAL_SECONDS=30 \
  crs setup
```

`ACS_CRS_FETCH_INTERVAL_SECONDS` (default 30, range 5–3600) is independent of the
bar's 5-second poll tick. The cookie is the **WorkosCursorSessionToken** value
from DevTools → Application → Cookies → `cursor.com` while logged in on the
spending page. Equivalent installer path:
`ACS_CRS_AUTH_COOKIE=… bash install.sh --select cursor_monitor`.

`claude_code_monitor` additionally exposes **endpoint_min_interval_seconds**
(60–3600, default 180) — how often the OAuth usage endpoint may be checked.
The endpoint enforces its own small call budget (HTTP 429 with a multi-minute
`Retry-After` lockout when polled aggressively — measured 2026-07-03), so the
Claude reading cannot follow second-scale polling rates; on endpoint errors
the poller honors `Retry-After` and keeps showing the last good reading.

All options live in `~/.config/agentic-cli-status/config.json`; the poller
re-reads it every tick, so changes apply without a service restart.

### Mistral Vibe monthly allowance

Sign in once with Vibe (or ACC's `va`). In this checkout, enable or disable the
monitor with:

```bash
bash install.sh --select vibe_monitor
systemctl --user restart agentic-cli-status.service
# To turn off monitoring:
bash install.sh --uninstall vibe_monitor
```

The `VB` segment shows the rounded percentage of the monthly allowance
remaining. Open the taskbar indicator menu for the Mistral Vibe row and its
local reset date. ACC's AFK display also shows the local reset time.

When the Mistral sign-in expires, the segment stays visible as `VB –` and the
menu shows the reason. Run `vibe --setup` to sign in again; the poller retries
every 30 seconds.

Vibe renews its sign-in by itself, including during a usage read. The poller
waits up to 60 seconds for the reply and 20 more for Vibe to exit, so a slow
network, such as right after a reboot, does not interrupt a renewal and sign
you out.

While a Vibe session is running, the poller also estimates when the monthly
allowance will run out from the retained history of consecutive account reads
(up to ten minutes apart), using the same adaptive rate estimator as Codex
windows, and publishes `exhaustion_at`, `exhaustion_seconds` and
`exhaustion_state` on the `month` window. ACC's AFK dashboard renders that
projection next to the monthly line, the same way it does for Codex windows.

The monitor reads the same billing budget that feeds the Vibe console's
monthly usage display. It calls the native `vibe-app-server` method
`account/read` with the signed-in Vibe account. Both browser
sign-ins and API keys work; the poller identifies itself as a `programmatic` CLI
client because Vibe ignores a stored browser sign-in otherwise. This read sends no model
prompts and needs no browser cookies. The account must have permission to
view usage.

The row appears after a successful reading. If the read fails, the poller
retries on the first tick after 30 seconds. Successful reads are refreshed
every five minutes or at the reported reset, whichever comes first. The
display includes the reset when Mistral supplies one.

In an interactive Vibe session, use `/status` for session token counts and
`/context` for context window usage. Programmatic runs support `--output-dir`
for run totals in `export.json`. Vibe 3.1.2 also records input, cached input,
output and total tokens in its local unified session journal under
`${VIBE_HOME:-$HOME/.vibe}/logs/session/unified/`. These are session counts.
The monthly allowance shown by the monitor comes from billing. See the
[Mistral Vibe CLI guide](https://docs.mistral.ai/vibe/code/cli/work-with-cli)
and [Enterprise organization usage metrics](https://docs.mistral.ai/admin/admin-api/usage-metrics).

## Google Antigravity quota

Install the managed Antigravity CLI with the
[`antigravity_cli` component](https://github.com/mikaeltorni/linux_codex_claude_code_setup)
and sign in through Antigravity. To enable or remove the usage segment explicitly:

```bash
bash install.sh --select antigravity_monitor,startup_service
bash install.sh --uninstall antigravity_monitor
```

The `AG` segment appears after a successful account quota read. It shows
remaining Gemini and Claude/GPT allowances. The details menu formats each
window's remaining percentage and local reset weekday and time in the same
format as Codex account windows. The poller calls the installed
`agy usage --json` command for account metadata. It refreshes a successful
reading once per minute and can retry an unavailable reading after ten
seconds, including at login.

While an Antigravity session is running, the poller also estimates when each
quota window will run out from the retained history of consecutive quota
reads, using the same adaptive rate estimator as Codex windows, and
publishes `exhaustion_at`, `exhaustion_seconds` and `exhaustion_state` on
each window. ACC's AFK dashboard renders that projection on the Antigravity
row, the same way it does for Codex and Vibe windows.

## Codex Team accounts and credits

Team Codex accounts without a credit facility use the same usage percentages
and reset times as personal accounts. Their premium-family
`workspace_member_credits_depleted` event does not add a dollar marker or a
"team credits out" message; accounts reporting an actual credit facility retain
credit-depletion reporting.
