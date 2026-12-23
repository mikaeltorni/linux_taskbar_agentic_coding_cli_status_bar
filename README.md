# Linux Taskbar Agentic Coding CLI Status Bar — GNOME panel rate-limit monitor

This repository is part of [Mt_stack](https://github.com/mikaeltorni/mt_stack), a collection of independent Linux setup projects.

Codex, Claude Code, Grok, OpenCode Go, and Mistral Vibe monitors use their matching CLI. Mt_stack reuses an existing CLI or installs the missing provider through [Linux CLI Setup](https://github.com/mikaeltorni/linux_codex_claude_code_setup). Mt_stack applies the same rule to the debug console and tmux from [Linux Installations Setup](https://github.com/mikaeltorni/linux_installations_setup). Live usage also needs the applicable account data.

[![Last commit](https://img.shields.io/github/last-commit/mikaeltorni/linux_taskbar_agentic_coding_cli_status_bar)](https://github.com/mikaeltorni/linux_taskbar_agentic_coding_cli_status_bar/commits/master)
[![Commit activity](https://img.shields.io/github/commit-activity/m/mikaeltorni/linux_taskbar_agentic_coding_cli_status_bar)](https://github.com/mikaeltorni/linux_taskbar_agentic_coding_cli_status_bar/graphs/commit-activity)
[![Issues](https://img.shields.io/github/issues/mikaeltorni/linux_taskbar_agentic_coding_cli_status_bar)](https://github.com/mikaeltorni/linux_taskbar_agentic_coding_cli_status_bar/issues)

Linux Taskbar Agentic Coding CLI Status Bar is a GNOME panel rate-limit monitor that shows usage and reset times for developers running Codex, Claude Code, and Grok CLI.

Use the GNOME panel to see usage and reset times across coding sessions. For fields inside one terminal, see the [Claude Code and Codex status lines](https://github.com/mikaeltorni/linux_coding_agents_status_bar).

[Installation guide](#installation) · [MT Stack project guide](https://github.com/mikaeltorni/mt_stack#related-linux-setup-projects) · [FAQ](#frequently-asked-questions) · [MIT License](LICENSE.md)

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

## Inspect the installer components

On Ubuntu, list the installer components and their defaults before choosing what to install.

```bash
git clone https://github.com/mikaeltorni/linux_taskbar_agentic_coding_cli_status_bar.git
cd linux_taskbar_agentic_coding_cli_status_bar
bash install.sh --list-components
```

The catalog gives the component ID, label, and default state for each selection.

![Terminal output from the installer query, showing component IDs, labels and default states.](docs/component-catalog.png)

GNOME taskbar indicator that displays the current rate-limit / usage status of
the major agentic coding CLIs — **Codex**, **Claude Code**, and **Grok CLI**,
plus **OpenRouter**, **OpenCode Go**, and **Cursor** spending (all three
opt-in, off by default, and their segments stay hidden until enabled), and
**OpenCode Free** (default-on: it only reads a local file, so it costs no
quota) — polled
in the background **without consuming plan limits**. Cline is
deliberately not monitored: it has no `/usage`-style rate-limit surface yet.

The top bar shows one compact colored segment per CLI with the percentage of
each limit window **left** (remaining, matching the CLIs' own "limit left"
phrasing). Every percentage is colored individually on a smooth full-RGB
gradient: green at 100% left, fading to orange at 1% left, and snapping to
pure red at 0%. An exhausted weekly limit shows only its red local reset time
(`GK Thu 09:04`), hiding the irrelevant 5h value. If only a 5h limit is
exhausted, its red reset countdown replaces zero and the weekly values remain
visible (`CC 4h59m-41-14`); below one hour the countdown omits zero hours
(`CC 55m-41-14`). An exhausted model-scoped weekly limit stays inline as its
red reset clock (`CC 55m-41-Sun 17:00`). The same collapse applies to a named
window group: Antigravity's external `Claude/GPT` provider is reported as
`Claude/GPT 5h` / `Claude/GPT week`, and when that group's week is exhausted
the group's 5h value is hidden too, keeping only its red reset clock
(`AG 100·39·Wed 09:26`). Once a window's reset moment passes it
has rolled over — with no fresh usage yet recorded it reads as fully available
(`100`) again rather than a stuck `0m`, so an exhausted window flips back on its
own the instant its countdown reaches zero. Reset clocks are rounded to the
nearest minute to avoid endpoint timestamp jitter. Otherwise the CLI tag takes the
color of its 5h window (Grok: its weekly window), dashes and separators stay
neutral gray, and stale data is dimmed with a trailing `?` — e.g.
`CX 43·57  CC 88·60·38  GK 12  OG 100·17·8  OR 58  CRS 77·55·88`.
When Agent Command Center has extra ChatGPT logins (`acc ca instance create`),
the Codex segment lists every account as `CX1`, `CX2`, … with a gray pipe:
`CX1 43·57 | CX2 12`. The `CXN` tags use a light-blue→purple identity
gradient (first account blue, last account purple); remaining-percent
digits keep the usual green→red usage colors. A full `100` for a Codex 5h or
weekly window flashes white when that window is confirmed idle and needs usage
to start its timer. A running timer stays steady, even while its displayed
remaining percentage rounds to 100. Each account and window is tracked
independently; missing, stale, or ambiguous timer readings do not flash. A
moving reset from precise account metadata is confirmed after observations at
least 45 seconds apart; minute-rounded pane clocks require three minutes. A
temporary missing or older status update does not discard fresh timer history.
An explicit unused window without a reset from account metadata is immediately
recognized as idle. A trial/free plan is just another instance; its month
window is independent of the paid account's 5h/week windows. While Agent
Command Center reports a live running turn on a CLI — a `CXn` instance tile,
`VB`, `AG`, `OC`, or any other enabled segment — that tile's text pulses
smoothly on a two-second cosine wave, each span fading from its own color
up to a 35%-toward-white lighten and back, to show the session is active;
tiles without an active session stay steady. The click menu
lists `Codex [1]` and `Codex [2] trial *` as separate sections, with `*` on the
selected account. A Codex pane's separate `Luna Reserve` weekly pool is kept
out of the normal weekly value; when it has budget left, only its remaining
percentage appears next to the account that reported it, while the click menu
always lists the reserve under that account as `Luna Reserve`.
Claude's third value is its active model-scoped weekly limit (currently
Fable) when `/usage` exposes one. **Right-click** the indicator opens a
details menu with each window's remaining budget, plan, and reset time.

When Agent Command Center's optional weekly floor is enabled, a restricted
account stays visible in the usage bar with a text-height red overlay at 40% opacity
across its tile. The details menu and click-to-cycle actions omit the account until
its weekly reset, and the red tile shows no failover arrow (`→CXn`), since a
restricted instance has no live console to fail over. Set the floor with
`acc cx-weekly-floor 5` and remove the saved
setting with `acc cx-weekly-floor --clear`.

The same red overlay also marks any Codex instance whose 5h window is inside
the failsafe reserve (below 5% remaining in the active 5h window with its
reset still pending, including full exhaustion at 0%; at exactly 5% the
trigger waits), even when `failover_on_5h` is off on that instance. Unlike
the weekly-restricted tile, a 5h-struck tile stays clickable and keeps its
failover arrow.

When a Codex instance has reached its 5h failover limit for incoming
transfers (`failover_on_5h` enabled with ≤ 5% remaining and reset pending),
left-click cycling skips it as a destination on other tiles. If another tile
already selected that destination (e.g. `CX1→CX2` or `CX3→CX2`), the bar
draws a red strikethrough line over the unavailable target and automatically
appends a redirect to another available Codex instance when one exists
(preferring the priority account, else the lowest available ID).

Each verified CLI account has its own interactive quota tile. Hover to
highlight the account, then use one of these gestures:

- **Left-click** cycles accounts on the same CLI. CX1 can select CX2, then
  CX3, then clear the schedule. Plain clicks on single-account CLIs such
  as Vibe and Antigravity leave the saved schedule alone.
- **Ctrl+Shift+left-click** a CX tile to toggle the `5h failover` state.
  The tile itself stays compact; the details menu's section heading shows
  ` — 5h failover` while the route is armed.
  Use the left Ctrl and Shift keys together. This keeps the CX arrow
  or chooses the first eligible CX alternative. Below 5% remaining
  in the active five-hour window, ACC interrupts the source and reopens
  the conversation on that account in the same pane. At exactly 5%
  the trigger waits. The next low-quota switch goes to CX1 and stops,
  even with circular arrows. An unavailable or low intermediate account
  is skipped. Repeat the gesture to restore normal exhaustion rules
  while keeping the arrow. A plain click changes the arrow and resets
  the marker. The toggle applies to registered consoles on that tile.
- **Alt+left-click** cycles other verified CLI providers for the clicked
  tile. For example, CX1 can schedule `→VB1`, then `→AG1`, then clear the
  schedule. A transfer into Codex uses the selected account if eligible,
  otherwise the first eligible CX account. Cross-provider destinations
  have a subtle tint, with an amber identifier and color Mistral mark
  for Vibe.
- **Super+Alt+left-click** cycles the same provider destinations and lets an
  exhausted 5h window trigger the handoff as well as an exhausted weekly
  window. The details menu (right-click) marks such a route with
  ` — 5h failover` in that CLI's section heading, keeping the tile free of
  the `5h` marker. Plain Alt
  selects a weekly-only route and clears the ` — 5h failover` heading note.
- **Right-click** opens usage details. Cursor is a spending monitor and
  has no ACC console to transfer.

The arrow updates immediately. Same-provider Codex switches resume the
native conversation when a source quota is exhausted. Provider switches
use ACC's context transfer after weekly exhaustion, or 5h exhaustion if
enabled on the route. Monthly-only providers can use immediate transfer. To schedule one specific console, use its top-left badge.
For an immediate transfer, use the console's **F6** transfer menu in Linux
Keyboard Workflows.

The indicator calls `agentic-cli-status codex-failover-click account CX1`
for a plain click or `agentic-cli-status codex-failover-click provider AG1`
for Alt+click. Super+Alt+click uses `agentic-cli-status codex-failover-click
provider-5h CX1`. Ctrl+Shift+click runs
`agentic-cli-status codex-failover-click account-5h CX2` for CX2.
All four modes also accept numeric CX IDs. The legacy `single
BADGE` and `all` helper modes remain available to scripts that use the
mixed destination cycle. The helper uses the poller's `status.json` for
eligibility and stores destinations in ACC's session registry. It releases
the registry lock before returning JSON, which the panel reads asynchronously.

**Ctrl+left-click** a CX tile to set its ACC routing priority. A teal
line under that tile marks the preferred account. Ctrl-click the preferred
tile again to clear it. Shift-click is also supported. This preference guides bare CX launches and
quota-blocked CX sessions when account resets are within five minutes.
From the terminal, `acc cx instance priority` prints the current id (0 when
unset), `acc cx instance priority 2` selects CX2, and
`acc cx instance priority clear` clears it. These controls use the installed
Agent Command Center.

Codex's manual-reset allowance is refreshed independently for each account
through the installed CLI's read-only `account/rateLimits/read` metadata request
normally once a minute. At a known five-hour or weekly reset, the poller reads
the account at its next tick. If the new window reports full usage remaining
with a future reset time, one follow-up at least five seconds later lets ACC
distinguish a sliding reset from a running timer. Fresh metadata remains
authoritative between refreshes for up to
two minutes, preserving its original observation time; an older pane cannot
replace it with a pre-probe 100% reading. The same account-validated read publishes its 5h and weekly
usage and reset timestamps to the status document for the indicator and ACC's
automatic rate-limit probes. The menu shows zero resets explicitly; a failed read
hides the old count and timer metadata until the next retry. This does not
redeem a reset or send a prompt.
The monitor prefers the Codex installed by `linux_codex_claude_code_setup`
over older system copies and submits slash commands with an Enter key.
When concurrent Codex sessions record several distinct rolling windows, the
poller uses the most depleted active window and ignores exhausted candidates
after their reset time, so an old pre-reset snapshot cannot mask current usage.
Across account homes, shared hard-linked rollouts are ignored; the newest
observed account-owned rollout wins even if an older file was touched later.
The poller keeps a newer console reading for each account until fresh usage
arrives. Codex debug consoles use `--no-daemon` when the installed CLI supports
it, so an incomplete optional background-server package cannot stop `/status`.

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

## Requirements

- **Tested on:** Ubuntu 24.04.5 LTS (x86_64) with GNOME Shell 46 on X11 — the workstation VM used for verification.
- GNOME Shell 45–50 (extension `metadata.json`), a systemd user session for the poller unit, tmux for the debug console, and a Rust toolchain for the `agentic-cli-status` / `harbor-taskbar` binaries

## Installation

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

### Optional: Agent Command Center model status bar

The ACC status indicator leads its panel bar with a clickable announcement
bell (`preferences-system-notifications-symbolic`, or
`notifications-disabled-symbolic` while muted). Clicking the bell — like the
drop-down menu's "Mute ACC announcements" / "Unmute ACC announcements" item —
runs the installed `agent-command-center silent toggle` to mute or unmute
announcements across all ACC instances, the same shared control as
`acc silent on` / `acc silent off`. Both read ACC's published
`announcements_muted` setting on every refresh. ACC's per-invocation
`ATTS_SILENT` / legacy `ACC_SILENT` environment overrides still apply.

Both taskbar extensions keep routine rendering silent: they do not dump agent
payloads, forecasts, widget objects, or function entry/return traces into the
system journal. Startup and actionable error reports remain available. Progress
widgets defer geometry queries until attached to the Shell stage, including
construction and teardown, to avoid off-stage theme warnings.

The log-volume regression runs the real JavaScript helpers against isolated
actors and observed output sinks, checking 500 status/forecast calls plus
attached/detached allocation behavior:

```bash
gjs tests/log_volume.js .
cargo test --test log_volume
```

The existing `model_status_bar` installer component deploys the corrected source
on a clean installation. System-wide retention and recovery commands belong to
`linux_configuration_setup`'s `log_retention` component; see that repository's
README when recovering an already oversized `/var/log/syslog`.

A second, independent taskbar extension (`acc-model-status@local`) shows no
provider logos in the panel: only ONE compact tok/s counter unified across all
active harnesses (`90/s` or `131k/s`, or the summed last-minute average when
the 1-second window is 0) on the left — the drop-down menu keeps the
per-harness breakdown — and a single merged total of agents **currently
running in open terminal windows** on its right. When nothing is running, the
total is omitted and the bar stays empty. Each tok/s sample is measured over
time and persisted to the tracker state directory
(`model-status-rate-history.json`, 15-second window per harness, combined into
one series for the unified counter); the counter
is colored red when the rate is 0 and green when the 15-second moving average
reaches its peak, so a single unusual spike does not dominate the color. Each
open agent also gets a **50px
progress bar** beside those counts and rates. Its fill shows ACC's actual workflow completion percentage,
with a continuous red-to-green gradient for ordinary and goal runs: red at
0%, green at 100%, and intermediate colors based on measured completion.
Active goal bars retain this gradient. Goal identity appears in the purple
runtime above the bar. A rate-limited agent uses the Notes RATE pink/purple
(`#f472b6`), also used by its menu badge. A DRAFT agent uses lime green (`#84c32f`),
matching its menu badge, for both its track and measured fill. At 0% it shows only the faint
lime track. These state colors preserve fill widths, track/fill alpha,
and the existing opacity animation. Confirmed
finished agents show a full bar; unavailable workflow progress shows an empty
neutral track. The progress fills contain no percentage text.

Hover an agent’s progress tile to see its model and reasoning effort when ACC
has those values. The workspace menu and hidden-task recovery rows show the same
details. Hover cards and hidden-task previews append the category when known,
for example `GPT-6.3 Astra · high · BUGFIX`, with the category word in ALL CAPS
rendered in its own task color (green for `FEATURE`, red for `BUGFIX`, and so on — the
same palette that tints the tile logo and the AFK dashboard card badge). For running sessions, the hover preview and workspace menu also show
the active goal or latest human prompt when available. Goal text is purple,
prompt text is gray, and hover previews use the available row width before
ellipsizing longer text.

Hover a registered ACC agent's instance tile and press **F2** to rename it.
The title becomes a focused text field in the same hover card, with the
current title selected. Below the field the reconfiguring component lists the
changeable task categories with their hotkeys — **Alt+1 feature**,
**Alt+2 bugfix**, **Alt+3 docs**, **Alt+4 query**, **Alt+5 config**,
**Alt+6 refactor**, **Alt+7 test**, **Alt+8 prompt**, **Alt+9 other**, plus
**performance** as a bare tenth entry (only Alt+1..Alt+9 exist) — in
their palette colors, plus a hint that when no Alt+number is pressed the AI
picks the category from the new title and the session's prompt context. Press
**Enter** to save through ACC's session rename command (forwarding the pick as
`--category`) and **Esc** cancels. A blank title leaves the summary unchanged.
The chosen category — manual or AI — flashes briefly as a notice at the
hover card's top-left corner. Keep the
pointer on the tile to see the saved title appear in the same hover card.

Progress bars are grouped by ascending workspace number, with agents ordered
by their terminal window numbers within each group. Larger round grey dots
separate workspace groups across the full taskbar height. A 13.5px workspace
label (`W2`, for example) sits inline immediately before that group's first
bar, after the provider/token summary for the first group. Label colors follow
a fixed blue-to-violet gradient from W1 (`#60a5fa`) to W8 (`#c084fc`), with each
intermediate workspace interpolated on the same scale. Higher workspace
numbers keep the W8 color; unknown workspaces show neutral `W?`. While a turn is actively running, its bar
smoothly pulses from 100% opacity to 30% and back every three seconds, matching
the terminal indicator. For active goals, only the progress fill and track pulse;
the runtime text and teal tile outline stay steady. Stale goal bars still use
the usual dimmed appearance. A finished, unopened instance keeps full opacity
while its green fill smoothly turns white and back over the same three-second cycle.
Ready bars stay at least as bright as their original green rather than fading.
Other idle bars stay steady, and stale snapshots stay dimmed. The background
logo joins the same flash: it dims with a running or asking bar and brightens
toward full with an unread finish on the three-second cycle, while the
instance number and remaining estimate stay steady. Each progress
cell centers a large, subdued harness logo behind its runtime, progress track,
instance number and remaining estimate. The logo is clearest through the
unfilled track. At 100%, the solid fill covers the middle of the logo while
the artwork remains visible behind the labels. Codex, Vibe and the other
bundled harnesses use their own artwork.
ACC supplies the same task color used by the Kitty idle clock. The logo
uses the six hexadecimal digits in `category_color` and dims when status
is stale. Missing or invalid colors restore the neutral logo. Green means
feature, red bug fix, blue documentation, cyan question, amber configuration,
violet refactor, pink test and silver other. Focus and progress colors stay
independent.
Unrecognized harnesses use a generic mark. [Vibe product artwork](https://mistral.ai/products/vibe/)
Status refreshes reuse the bars so they remain visible throughout the pulse.
Updates continue while the drop-down is open. An opaque **one-pixel teal
outline** (`#00ffe6`) frames the focused terminal's entire taskbar tile,
including the harness logo, runtime or completion age, progress bar,
instance number and estimate. The outline stays steady as the progress pulses.
Tiles within each workspace have a six-pixel gap. At each monitor change
within a workspace, a thin teal vertical line spans the centered half of the
taskbar height, with
six pixels of space on each side (twice the normal spacing, plus the one-pixel
line). Windows on the same monitor keep their normal gap. Monitor moves update
these boundaries automatically without changing terminal-number order. The outline follows window
focus; other terminals on the same workspace stay unoutlined.
When a terminal's window is minimized on its workspace, its tile instead gets
a faint **red background** — a full square at 8% opacity (`rgba(239, 68, 68,
0.08)`) with no outline — on the bar and in the hidden-tasks popup. Hidden login
terminals start minimized, so their popup tiles show the red square by
default. Restoring the window to the desktop clears the shading on the tile.
Hover an individual agent bar to show its colored task detail row in a separate
box anchored above that bar: project tag, provider icon, Codex instance, phase
or run clock, task title, branch, and any remaining estimate. Vibe task
details show the color Mistral logo next to the project tag. The box stays in
place as the pointer moves within the bar or inside the box itself, disappears
when the pointer leaves both, and is hidden while the right-click details menu
is open. Clicking the box or its bar keeps it open, so tile interactions such
as **Ctrl**+click unhide and **Alt**+click complete leave it visible; any other
click anywhere else on the system closes it. Left-click still focuses that
exact agent terminal.

Hold **Super** while an agent terminal is focused (X11 only) to show that
session's first and latest prompts over the window. The card appears after
150 ms, stays while the key is down, follows focus, and closes on release. Prompts load when
the window gains focus and refresh on each press, so short holds work too.
Holding **Shift** as well hides the prompts, here and over a tile, so
`Super+Shift` shortcuts do not open them.

Images attached to those prompts appear as thumbnails under their prompt, in both
the focused-terminal card and the tile preview. Keep **Super** held and click a
thumbnail to open it in the default image viewer. This needs an Agent Command
Center version whose `prompt-history --json` includes `prompt_images`.

Hover an ACC terminal tile to see its Git and review totals, for example
`↑7 · 3 unreviewed commits · +42 -8`. The arrow uses the CLI window’s
unpushed count and appears only when there are commits to push.
Linux Keyboard Workflows supplies the pending **F3** review
count and total additions and deletions for that terminal’s edited checkouts.
These counts can differ when a delivery has already been reviewed or the
review range includes merges. The card omits unavailable figures and ignores
review data for a different set of checkouts. While you hover, the card keeps
the previous totals for that terminal visible until the refresh finishes.

Hold **Super** over a registered tile to show the full first and latest user
prompts from ACC console history above the usual details. When there is one
prompt, it appears once. A smaller grey line separates two displayed prompts.
It reads `...` when the prompts are adjacent and includes the skipped count
otherwise, for example `... 1 ...`. Wheel-scroll over the tile to read a long
prompt, then release **Super** to collapse the card.

With Linux Keyboard Workflows running, **right-click the Background jobs
count** (for example, **4 queued**) to open the centered Git review overlay.
Left-click opens job details. **Alt+Right-click** (or **Right-Alt/AltGr+click**)
on the indicator when failed jobs are shown clears failed rows (dropping failed
transient jobs and removing diverged `refs/acc/push/` requests while preserving
`refs/acc/review/` approvals and active queued work). The batch starts at the
bottom of the queue,
reviews each repository’s oldest blocking patches first, and leaves agent
windows open. Press **Right** after inspecting each file, then **P** or
**Enter** to submit and continue. **Esc** ends review. Right-click again
to include newly queued work.

The hovered tile is the target of the console keys, both with and without
**Super** held. **F2** renames the task (with **Alt+1..Alt+9** picking the
task category below the title field, otherwise chosen by AI from the title
and session context), and **Shift+F2** starts a blank title.
**F3** opens committed-change review. With Linux Keyboard Workflows running, **F4**
opens review or completion, **F5** confirms a handoff copy, **F6** opens the
transfer picker, **F8** opens the conversation history, **F9** opens the Codex
account picker, and **F10** binds the agent directory. **F11** and **F12**
open archive and delete confirmations for the linked note. **F7** opens the
desktop-wide STOPPED Codex batch picker.

When multiple Codex logins are registered, each Codex bar shows its account
number in the footer. The number turns red when that account's quota is
exhausted and returns to its usual blue when quota becomes available again.
The panel reads each account's usage from the local poller's snapshot. All
footer instance numbers use a 13.75 px monospace font.

**Ctrl+left-click** an instance on the taskbar to hide it temporarily. Its
task keeps running while it is hidden, and its CLI window is minimized at the
same time. When ACC restores a hidden task at login, its terminal starts
minimized, so its popup tile carries the red minimized shading until you open
it. Hidden tasks stay out of automatic tiling. Click the
workspace label area, such as **W2** or **W4**, to show that workspace's
hidden instances in a popup above the bar. The target includes the padding around the label across the full
taskbar height. Click the same area again to close the popup, or click another
workspace label with hidden tasks to switch to its popup. Clicking inside the
popup or on another taskbar control keeps the popup available. A click
elsewhere, including inside an application on X11, closes it and reaches
the clicked window or control.

Each hidden session has one row with its task tile and the same details as the
ACC menu, including its provider, instance badge, project, title, branch, status,
progress, estimate, and active goal or prompt when available. Vibe uses its ACC
instance number (for example, **VA2**), and Codex uses its account number (for
example, **CX2**). On X11, the outline's window ID keeps same-title sessions
bound to their own terminals when you change focus.

**Left-click** a task tile in the popup to open or focus its terminal while
keeping the tile in the popup. The terminal stays open through taskbar
refreshes. Click the tile again while its terminal is focused to minimize it.
**Ctrl+left-click** the tile to show its terminal and put the tile back on the
main bar. The workspace label stays available when its last instance is hidden.
A small teal number above the label shows how many instances are hidden in
that workspace. It disappears when the count reaches zero. For tracked instances,
hiding and restoring are saved across GNOME restarts and reboots. A hidden
instance's tile stays hidden when you reopen the same session, and its count
appears on the workspace where it opens. Tasks without a stable identity can be
hidden for the current desktop session.

When ACC reports a pending question, including an Antigravity or Vibe
picker, the terminal’s **INPUT** tile flashes in **Awaiting answers** above
the taskbar. Left-click the tile to focus the asking terminal. The question
stays there through outside clicks, searches and changes to other sessions.
Opening a workspace’s hidden sessions shows them below the question.

A question uses no slot in the bottom row. When you answer, the tile returns
to its workspace or to hidden sessions according to its saved visibility.

To finish a task, hold **Left Alt** and **left-click** its instance tile
on the taskbar or in the workspace recovery popup. A confirmation appears
above it. If another session starts while you are deciding, the confirmation
stays attached to the selected task. The new session's tile appears after
you dismiss the confirmation. Click **Close and mark Done** or press
**Enter** to open the selected task’s review. Confirm completion in the
review UI to move the task to Done and close its CLI window. The workspace
recovery popup stays open so you can finish another hidden task. After the
last one closes, it shows **No hidden tasks** until you click outside. Click **Cancel** or press
**Escape** to dismiss the confirmation. Clicking away from the taskbar and
both popups dismisses them. **§+0** remains available from the focused
terminal through Linux Keyboard Workflows.

This uses the same review flow as **F4** in Linux Keyboard Workflows. A
queued push with an earlier review blocker offers **F5** for ten seconds.
F5 focuses the matching CLI when available and reviews the blocking patch.
Only the initiating task can be closed from the resulting confirmation. The installed `pa` command
must support `mark-in-progress-done --close-session SESSION_ID`. The taskbar
passes only the selected registered session ID; Linux Keyboard Workflows resolves and
validates the note association. The panel's display note ID is not used as a
completion ownership check. Sessions without
saved note-link fields use Linux Keyboard Workflows's existing recovery matcher: the
full launch prompt, tagged project and saved task title must identify one
in-progress task. Missing or ambiguous ownership is rejected with a desktop
error showing the native failure reason; other tasks stay open. Ordinary
left-click continues to focus the selected terminal.

The public render probe runs with
`cargo test --test panel_progress --test panel_interaction --test task_confirmation` (or
`gjs tests/panel_progress.js .`, `gjs tests/panel_interaction.js .`, and
`gjs tests/task_hover.js .`, `gjs tests/task_confirmation.js .`, and
`gjs tests/task_completion_subprocess.js .`) using
isolated actors without changing the desktop or user metadata. These checks
cover per-instance clicks and hover, right-click details, retained clocks,
and the existing menu shortcut.

The drop-down
starts with per-harness tok/s, tok/min, and tok/hour for those same active
harnesses (aggregated by harness, not by numbered instance such as `ca1`/`ca2`;
idle 0 tok/s rows and missing counters are omitted — the panel bar shows the
single unified counter instead) and then lists those
windows across every GNOME workspace. When a visible agent used
two or more distinct linked Git worktrees, the panel count and that agent's
menu origin show `·N` next to the worktree identity. Each workspace appears in
one contiguous section, ordered by ascending workspace number; rows within
each section are sorted numerically by the window IDs
shown in the terminal’s top-left corner. These are read from ACC’s
`outline_window_index.json` (`number`, starting at 1 in each workspace), the
same index used by the window-focus hotkeys. The outline helper numbers one
monitor at a time in physical layout order, then rows from left to right on
that monitor. The menu follows those published numbers on every refresh;
account and conversation IDs do not determine task order. ACC's separate
`cli_window_ids.json` contains global CLI selector IDs and does not set this
menu's order.
Rows without a current published window ID follow numbered rows. A full-width grey dashed
line, aligned with the standard separators and with minimal vertical spacing,
marks each monitor change within that ID order; single-monitor workspaces
have no internal separator. Each row starts with the compact project
label from Linux Keyboard Workflows's project catalog (for example `INS`), followed by
the harness's symbolic icon instead of a repeated provider name. Each row then
shows its CLI window's permanent numeric id — the same white digits ACC paints
at the terminal's top-left corner (`cli_window_ids.json` `display_id`, e.g.
`390`) — in place of the lettered `CX1`/`GK1`/`VA2` badge; the lettered badge
keeps the same blue-to-purple identity color only as a fallback when no window
id is published for that row. Only the
active workspace heading gets a translucent teal background. Agent rows keep
their text and CX instance colors, with measured task progress behind the text. A finished agent that
has not been opened since its turn ended pulses from green toward white on its
individual bar, with no green glow around the panel and no `W<n>:<count>` workspace labels
on the panel. The expanded menu retains a steady green unread row highlight
and workspace completion counts. These counts include only finished, unopened
turns; waiting, stopped, and already opened turns do not appear in them.
Focusing that agent's CLI window stops its pulse and clears its menu highlights; a turn that finishes while its window is focused
starts acknowledged. The extension keeps acknowledgements in
`~/.local/state/codex-agent-tracker/model-status-unread.json` so a Shell reload
does not revive an opened completion. Each new turn can raise a new highlight.
ACC's published `ready_completed_at` identifies a confirmed finish;
`last_worked_at` remains work history. Temporary RUNNING states, older payload
redraws, and history updates cannot rearm an opened completion. When saved
state is missing or first migrated, historical finishes start acknowledged;
only a confirmed finish within 30 seconds can create an initial unread mark.
Saved unread turns remain unread across reloads until selected. Legacy ACC
payloads lacking the confirmed field still use phase transitions.

Each agent's bar has small timing labels centered above and below its fill.
The upper label shows runtime as `HH:MM` (hours and whole minutes, without
seconds) in 13.5px text, 1.5 times its original size. While the agent runs,
it uses the current task's start or ACC's published active-duration measurement
when the start is unavailable. Regular runtime text is yellow (`#e6c200`);
active goal runtime text is purple (`#a855f7`). These running colors stay steady
while the progress fill pulses. An instance that is rate-limited and still
waiting to start uses that same upper slot for the launch countdown, prefixed
with `-` (for example `-02:45`). A partial minute stays visible as `-00:01`.
The countdown is yellow-green (`#b5d747`), or red (`#ef4444`) when the session
is interrupted. Finished work does not show this countdown.

During a model-capacity wait without a retry deadline, the tile keeps its
elapsed time frozen in the upper slot. The taskbar hover popup shows the
same time with seconds beside the phase, for example `RATE · 54:47`.

When a task is Ready and ACC publishes its confirmed finish, the upper label
shows how long ago it finished, using the CLI's compact format such as
`35s ago`, `8m ago`, or `2h ago`. Unread ages flash green to white with the
completed bar on the same three-second cycle. Opening or focusing the terminal
acknowledges the completion and leaves the age visible in steady green.
Starting another task shows its own running clock. The confirmed finish is
enough to restore the age after a workspace move or extension reload. If a
finished tile has no valid confirmed finish, it shows the time since ACC last
recorded work in steady gray, as on a restored Mistral Vibe session. Unread
highlighting requires a confirmed finish. The label stays blank if neither
timestamp is valid.

A DRAFT tile also shows the last-worked age in steady gray while the prompt
is being edited. The lime draft bar continues to show workflow progress.

The lower right shows the running agent's remaining estimate in 13.5px
monospace text. The lower left shows the account number when multiple Codex
accounts are registered. With one Codex account, the number is hidden, even
when several Codex sessions are open. Mistral Vibe and the other harnesses
have no account number on their progress bars. The estimate shows only the
compact duration, such as `~3m` or
`~1h30m`. It disappears when the agent stops running, when a
launch countdown is showing, or when no estimate is available. A rate-limited
wait does not put time left under the bar. The far-right aggregate time estimate is removed. Timing labels
stay readable while the progress fill pulses, update in place with the menu
open, and freeze at reduced opacity when the snapshot is stale.
All timings come from ACC's local `model_status_bar.json` data, with no AI
requests or writes to history or notes. Install/update with
`bash install.sh --select model_status_bar`. On Wayland, newly installed
extension code takes effect after logout/login.

Questions and status replies color the taskbar and menu badge violet while the
question is active and blue after it is answered. The badge keeps the task's
normal phase or clock, and no question/answer label appears below the bar.
These colors come from ACC's `workflow.interaction` activity, while
`workflow.task_complete=false` keeps the unfinished task's measured fraction.
A completed answer does not fill the task bar or discard its retained steps.
Explicit continue/resume and automatic goal turns retain the same task plan,
including after restart. ACC owns the plan and interaction lifecycle; this
extension renders the published fields and does not modify task files.
Check the question rendering with `gjs tests/workflow_questions.js .`.

Each task with an ACC workflow plan has colored background segments matching
its terminal workflow bar. Completed Investigate blocks are green, followed by
blue for Plan, purple for Establish worktree, teal for Write code, and amber
for Write documentation — in every state, so a coding step stays teal always. The
active action only flashes toward white on the three-second cycle, and pending
or skipped work shows the same phase hue dimmed. Wider gaps separate
phases and Write code features; each feature's teal block splits into its
steps (3.1 checks, 3.2 code, 3.3 testing, 3.4 commit), each showing its own status.
A failed test run adds debug, code and testing steps before the commit. ACC publishes the measured
`workflow.segments` with completed/total actions and fraction
from that session's `tmp/workflow/<session-id>.md` in
`~/.local/state/codex-agent-tracker/model_status_bar.json`. Skipped actions are
excluded; legacy phase-only plans count each enabled phase once. Missing plans
show no progress fill. The background follows the row's width, preserves its
focus/click behavior, and updates in place while the menu is open. At confirmed
completion, it disappears in the same refresh that applies the green glow.
The status badge shows `[1/4] 2:05`: completed/total actionable steps in the
current phase, in brackets immediately before the timer, without a phase name.
Legacy plans without microsteps use completed/enabled phases. Missing or invalid
counts omit the brackets, and confirmed completion removes the count. The live
clock and count update together while the menu remains open.
Focusing a completed task removes its unread glow without bringing the old
progress fill back; a new running turn can show progress again.

The bar tracks workspace switches, terminal moves, opens, closes, and
ACC-managed title changes. Detached tmux
sessions remain in ACC but are not listed in the menu until their terminal
window is opened; active detached agents still contribute to the remaining-time
maximum.
The extension is opt-in and unrelated to the rate-limit indicator or the CLI
status line:

Left-click an individual agent segment, including its runtime or remaining-time
label, to jump to that agent's terminal. Hover highlights only that instance's
portion of the bar. Provider icons, workspace labels and gaps stay neutral.
The highlight and tile positions stay steady during status refreshes while
the pointer is on a tile. Task progress, timers and menu details continue
updating in place. Changes to tile membership, ordering and provider summary
chips appear when the pointer leaves the tiles.
Right-click anywhere on the panel indicator, or press **Alt+§**
(`Alt+Above_Tab`), to open the detailed agent status menu. While this extension is enabled, it temporarily takes that
accelerator from GNOME's window-group switcher and restores the existing
shortcut list when disabled or uninstalled. Clicking a tile or selecting a
menu row focuses its displayed terminal and moves the pointer into that
window. All displayed live agents can be selected, including agents without a
linked ACC note. If a terminal closes before you select it, the selection
leaves focus where it is.
Press **Super+Shift+F** (`<Super><Shift>f`) to open a search bar centered on
the taskbar's monitor, above the tiles on a bottom panel. As you type, the
taskbar shows only matching live sessions, including hidden sessions. Search
terms are case-insensitive and must all match, so `codex parser` finds a
Codex session with “parser” in its title. You can also search by model, phase,
session ID, tmux name, project tag, workspace such as `w4`, the terminal
window's top-left corner badge such as `#2` (the per-workspace number from
`outline_window_index.json`; combine with a workspace like `w3 #2` to
disambiguate the per-workspace numbering), or the global window ID painted as
white digits in the same corner such as `376` (the permanent `display_id` from
ACC's `cli_window_ids.json`, unique across all workspaces). When nothing
matches, the bar shows **No results** in red.
Click a matching tile or use **Up** and **Down** to select a tile and
**Enter** to focus its terminal. To show a hidden search result’s terminal,
use Ctrl-click in its workspace recovery popup. Clearing the field restores the usual tiles
and sends hidden sessions back to workspace recovery. **Esc** does the same
and closes the bar.

To configure the hotkey during installation, set `ACC_MODEL_STATUS_SEARCH_HOTKEY` (for
example `ACC_MODEL_STATUS_SEARCH_HOTKEY="super+shift+s" bash install.sh
--select model_status_bar`) or run the installer with
`ISC_HOTKEY_INTERACTIVE=1` on a real terminal to press a custom key; the
resolved accelerator is stored in
`gsettings org.gnome.shell.extensions.acc-model-status search-accelerator`
and defaults to `['<Super><Shift>f']`.
Green highlighting marks finished-but-unopened work.
Super+§ still cycles only through unopened completions.
Configured GNOME Shell shortcuts, including workspace switching, continue
to work while the menu is open. Its rows and panel layout remain a stable
snapshot so background status updates cannot move or replace a row mid-click.
Existing run clocks, task progress, completion glows and the panel remaining-time
label update in place. Changes to menu membership and ordering appear
immediately after dismissal.
Selecting a row closes the popup and releases its keyboard grab before the
terminal receives focus.

```bash
bash install.sh --select model_status_bar     # install just this component
bash install.sh --uninstall model_status_bar  # remove it again
```

The Codex mark copied by that install is
`acc-model-status@local/icons/acc-provider-codex-symbolic.svg` (panel name
`acc-provider-codex-symbolic`). It is a 16×16 symbolic OpenAI Blossom with
interlocking bands and an open center, using a single recolorable `#2e3436`
fill. The outline is adapted from the [OpenAI Blossom](<https://commons.wikimedia.org/wiki/File:OpenAI_logo_2025_(symbol).svg>);
the mark belongs to OpenAI.

Keep comments above the `<svg` tag short in every bundled mark: the image loader
checks only the start of the file, and a long preamble leaves the logo blank.
`cargo test --test deploy` enforces this. Run `gnome-shell-reload` after replacing
an icon that was already loaded.

The agent portion has no poller of its own: it renders
`~/.local/state/codex-agent-tracker/model_status_bar.json`, which the Agent
Command Center monitor publishes (honoring `ACC_TRACKER_STATE_DIR`).
It joins those agent rows to GNOME's live window titles and actual workspace
metadata; it only launches the shared selector when an agent row is clicked,
and never polls tmux. Segments are green while
agents run, yellow when an agent needs input, gray when idle, and dimmed when
the payload stops being refreshed.
In the Agent Command Center menu, a Codex row queued for auto-continue shows
ACC's negative reset countdown (such as `-1:22`) in yellow-green. The menu
updates the clock locally from `queued_reset_at`, including for terminals with
no Linux Keyboard Workflows note. The same wait shows `-HH:MM` above that instance's
taskbar bar. `RATE` is only for an instance still waiting to start. A finished
plan, a completion timestamp, or a visible completion footer is marked `DONE`
instead, including while the account remains rate-limited.

An ACC conversation currently marked `INTERRUPTED` uses red (`#ef4444`) for
its taskbar progress track, fill and menu badge, including focused windows and
windows without a workflow plan. Goal and retry metadata cannot recolor this
state. ACC owns interruption detection: quota warnings and unsent text leave it
interrupted until a newer task-start hook or resumed assistant output proves
recovery. The installed model status extension reads this shared status locally.

An actively pursued `/goal` colors a live agent's elapsed timer purple
(`#a855f7`) in the ACC menu. ACC publishes the goal flag with the row;
ordinary runs keep their yellow timer, and queued reset clocks keep their
yellow-green countdown.

### Independent Harbor runs

The same `model_status_bar` component installs `harbor-taskbar`, a separate
Rust observer and `harbor-taskbar.service` user service. It detects host-side
Harbor processes owned by your user through `/proc`, reads their job artifacts,
and adds Harbor cells to the existing taskbar workspace groups. ACC can be
stopped or absent: no wrapper, ACC registry entry, programming-prompts hook,
model request or Harbor modification is required.

Desktop bars and completion speech are intended for runs you start directly.
Agent verification should use `run_benchmark.sh --agent-run …` in the
programming-prompts benchmark, or `harbor run --quiet …` for raw Harbor. The
wrapper converts `--agent-run` to native `--quiet`; Harbor saves `quiet: true`
in the job config. Such jobs are excluded from both the taskbar snapshot and
completion announcements, including after completion, observer restarts or
`harbor jobs resume`. Native `--quiet` also suppresses Harbor's terminal progress.

As a backstop, the observer recognizes supported coding-agent executables in
the launch's parent chain (Codex, Claude, Grok, Qwen, Cline, opencode and tracked
provider launchers), including their known Node entrypoints. It remembers agent
origin in `watched.json`, keeping those runs hidden if the parent exits. Always
use the quiet parameter for verification: detached jobs whose agent ancestry
was never observable need the persisted config setting. Ordinary direct-user
launches without quiet mode retain their bars, estimates and completion speech.

Each Harbor cell sits beside agent cells under their shared workspace heading
(for example, `W2`), using the same dimensions, typography and progress-fill
colors. Only the **completed/total count above the bar** is pink, replacing the
agent timer in that position; the fill follows measured instance completion
and the approximate remaining time appears underneath. There is no separate
`H W2` label. Errors count as finished instances once; cancelled or interrupted
runs do not become successful completions. Finished and interrupted tracked
runs remain visible for five minutes. A missing/stale observer snapshot hides
the Harbor cells rather than leaving apparently live bars.

Detection supports direct or Python-script `harbor run`, `harbor jobs start`,
and `harbor jobs resume --job-path DIR` launches. It resolves relative paths
from the process's own working directory, reads YAML/JSON `-c`/`--config`,
honors `-o`/`--jobs-dir` and `--job-name`, and distinguishes concurrent default
timestamp-named jobs. Inaccessible processes or containers outside the host's
process/filesystem view cannot be discovered. Explicit `--jobs-dir` roots also
allow artifact-only monitoring; a stopped job without a previously discovered
process needs Harbor's final result to establish that it has stopped.

Estimates use the median duration per concurrency wave from up to 20 completed
runs with the same task set, agent models/reasoning effort and environment type.
The observer scans known job roots and live Harbor working directories for
history, bounded to five directory levels and 20,000 directory visits, caches
up to 1,000 samples for 60 seconds, and scales the estimate by the current
trial/concurrency wave count. As instances finish, elapsed wall time per
completed instance also projects the remaining work; the estimate uses the
larger of that projection and the historical countdown, so slow runs keep a
positive forecast after exceeding history. Without history, the live completion
pace supplies the forecast. Before the first completion, the observer uses
history when available, otherwise a provisional minute per concurrency wave,
increasing that duration if the first wave takes longer. While Harbor finalizes
its result, the display stays at `~1m` until the terminal status arrives. A
briefly missing estimate also displays a provisional `~1m`.

The bar always shows approximate remaining minutes for running jobs rather
than an overdue label. Early forecasts and runs with slow final instances can
be inaccurate; the observer recalculates every poll. Forecasts never increase
the measured progress fill. Harbor's naive timestamps are read in the machine's
local timezone.

A run observed running and then fully completed queues one announcement:
**“Harbor run on workspace 2 is done.”** Harbor uses the distinct female Kokoro
voice **`af_nicole`**. The persistent completion ledger prevents repeats after
service restarts; runs first discovered already finished are silent. Workspace
identity comes from actual Shell windows, including attached tmux clients;
moving a terminal updates it. Detached, sticky, ambiguous or stale placement
says **“an unknown workspace”**, never the focused workspace.

Speech uses the separately installed `agent-tts` engine and honors its existing
finish-event, silent, speed and volume settings. If the engine is missing,
progress and estimates keep working. Install the engine independently when
needed (no ACC installation or agent hooks are necessary):

```bash
bash ../linux_codex_claude_code_tts_announcements/install.sh --select engine
bash install.sh --select model_status_bar
systemctl --user status harbor-taskbar.service
journalctl --user -u harbor-taskbar.service
```

The service polls every two seconds. Routine observer traces are discarded by
its unit and the Shell rendering callbacks stay quiet. State lives under
`$XDG_STATE_HOME/harbor-taskbar` (default `~/.local/state/harbor-taskbar`):
`status.json`, remembered run paths in `watched.json`, `history.json`, fresh
Shell `placements.json`, `announcements.json`, and the singleton `observer.lock`.
Only one observer can own a state directory. Provider config is normalized to
public workload fields before tracing; credentials are not published or copied
into observer state. Uninstalling `model_status_bar` stops/removes the Harbor
service and executable while preserving this history.

The standalone public CLI accepts:

| Option | Meaning and default |
| --- | --- |
| `--once` | Publish one snapshot, process completion transitions and exit; otherwise monitor continuously. |
| `--jobs-dir DIR` | Additional artifact container, repeatable; default `~/jobs`. Process discovery also runs. |
| `--state-dir DIR` | Observer output directory; default `$XDG_STATE_HOME/harbor-taskbar`. Use a separate directory for diagnostic runs while the service owns the normal one. |
| `--proc-root DIR` | Process filesystem; default `/proc`. Useful for isolated fixtures. |
| `--interval SECONDS` | Finite positive polling interval; default `2`. |
| `--tts-command FILE` | Speech executable; default `~/.local/bin/agent-tts`. An absent engine leaves monitoring silent. |
| `-h`, `--help` | Print CLI usage and exit. |

```bash
harbor-taskbar --help
# Inspect a separate snapshot without touching the installed service's state:
harbor-taskbar --once --jobs-dir "$PWD/jobs" \
  --state-dir /tmp/harbor-inspect --tts-command /nonexistent
cat /tmp/harbor-inspect/status.json
# Continuous monitoring of additional roots in a separate diagnostic instance:
harbor-taskbar --jobs-dir /data/jobs --jobs-dir /other/jobs \
  --state-dir /tmp/harbor-extra --interval 5 --tts-command /nonexistent
# Build either native binary through the shared release builder:
bash scripts/build_agentic_cli_status.sh --bin harbor-taskbar --print
```

The service's delay and options can be changed with a normal user-unit
`ExecStart` override followed by `systemctl --user daemon-reload` and
`systemctl --user restart harbor-taskbar.service`. The GNOME indicator reads
the normal XDG state directory; custom diagnostic state directories do not
replace its input.

## Usage

```bash
systemctl --user status agentic-cli-status.service   # poller health
agentic-cli-status --show                            # print current status.json
agentic-cli-status --once                            # force one poll tick
agentic-cli-status --once --no-tmux-refresh          # metadata/local refresh without console slash commands
journalctl --user -u agentic-cli-status.service      # poller logs (installed)
```

### `agentic-cli-status` command reference

| Invocation | Effect |
| --- | --- |
| `--once` | Run one poll tick and exit (conflicts with `--daemon`, `--show`). |
| `--once --no-tmux-refresh` | One tick using local/headless data only, without tmux slash commands. |
| `--daemon` | Poll at `poll_interval_seconds` until SIGTERM/SIGINT (this is what the systemd unit runs). |
| `--show` | Print the current `status.json` and exit. |
| `config-get KEY` | Print one dotted config key's effective value. |
| `config-set KEY JSON` | Set one dotted config key from a JSON value. |
| `config-init` | Seed `~/.config/agentic-cli-status/config.json` with defaults when missing. |
| `has-openrouter-key` | Exit 0 when an OpenRouter management API key is configured. |
| `register-opencode-plugin PATH` | Register the opencode-go-usage plugin in an `opencode.json`. |
| `write-opencode-creds PATH WS COOKIE` / `opencode-creds-valid PATH` / `opencode-workspace-id PATH` | Write / validate OpenCode Go credentials; print the stored workspace ID. |
| `crs setup` | Enable the Cursor spending monitor from `ACS_CRS_AUTH_COOKIE` / `ACS_CRS_FETCH_INTERVAL_SECONDS` (no TTY). |
| `write-cursor-creds PATH COOKIE` / `cursor-creds-valid PATH` | Write / validate the Cursor spending session cookie. |
| `codex-failover-click MODE [ID]` | Cycle a CLI tile's persisted ACC failover destination. `MODE` is `account` (same-provider accounts), `account-5h` (toggle early CX switching), `provider`, `provider-5h`, or legacy `single`/`all`; `ID` is a badge like `AG1` or numeric CX id (required except with `all`). |

The sibling `harbor-taskbar` binary observes Harbor job directories:
`--once`, `--jobs-dir DIR` (repeatable, default `~/jobs`), `--state-dir`
(default `$XDG_STATE_HOME/harbor-taskbar`), `--proc-root` (default `/proc`),
`--interval` (default 2 s), `--tts-command` (default `~/.local/bin/agent-tts`).

## Environment variables

All environment variables owned by this repository use the `ACS_` prefix
(**A**gentic **C**LI **S**tatus bar); the stack-owned Agent Command Center
variables it reads are `ACC_*` (renamed from `AGENT_COMMAND_CENTER_*` /
`CODEX_AGENT_*`). `install.sh` prints a notice on mutating runs when any of
them is already set in the current environment, a shell rc file,
`/etc/environment`, or the systemd user environment, and
`acs_write_openrouter_management_key` prints a notice before overwriting an
existing `OPENROUTER_MANAGEMENT_API_KEY` in `~/.config/agentic-cli-status/.env`.

| Variable | Meaning | Default | Read / written |
| --- | --- | --- | --- |
| `ACS_LOG_DIR` | Rust logger file-sink directory | repo `.log/` | read by `src/logging.rs`; shell side via `lib/logging.sh` (was `AGENTIC_CLI_STATUS_LOG_DIR`) |
| `ACS_INSTALL_LOG` | Installer log file | `$ACS_LOG_DIR/install.log` | read by `lib/logging.sh` |
| `ACS_LOGGING_SH_LOADED` | Source guard for `lib/logging.sh` | unset | read by `lib/logging.sh` (was `AGENTIC_CLI_STATUS_LOGGING_SH_LOADED`) |
| `ACS_FRAMEWORK_LOADED` | Source guard for the installer framework bootstrap | unset | read by `install.sh` |
| `ACS_BIN` | Prebuilt `agentic-cli-status` binary path | built `dist/agentic-cli-status` | read/exported by `lib/acs_bin.sh` |
| `ACS_QUERY_BIN` | Override binary for native config queries | `$ACS_BIN` | read by `lib/acs_bin.sh` |
| `ACS_RUST_IMAGE` | Container image for the build fallback | `rust:1.99.1-bookworm` | read by `scripts/build_agentic_cli_status.sh` |
| `ACS_POLL_INTERVAL_SECONDS` | Poller interval for non-interactive `--select polling_rate` runs (5–3600) | config `poll_interval_seconds` (5) | read by `lib/status_setup_poller.sh` |
| `ACS_CRS_AUTH_COOKIE` | Cursor `WorkosCursorSessionToken` cookie for the spending scrape | unset | read by `lib/status_setup_cursor.sh`, `scripts/crs`, `src/collectors/cursor/` (was `CRS_AUTH_COOKIE`) |
| `ACS_CRS_FETCH_INTERVAL_SECONDS` | Cursor spending scrape interval (5–3600 s) | `30` | read by `lib/status_setup_cursor.sh`, `src/collectors/cursor/config.rs`, `src/installer_ops.rs` (was `CRS_FETCH_INTERVAL_SECONDS`) |
| `ACS_CRS_SPENDING_URL` | Override URL for the Cursor spending page (tests/diagnostics) | dashboard URL | read by `src/collectors/cursor/config.rs` (was `CRS_SPENDING_URL`) |
| `ACS_OPENCODE_GO_WORKSPACE_ID` | opencode.ai workspace id for the `/go` scrape | from `~/.config/opencode/opencode-go-usage.json` | read by `lib/status_setup_opencode_go.sh`, `src/collectors/opencode_go.rs` (was `OPENCODE_GO_WORKSPACE_ID`) |
| `ACS_OPENCODE_GO_AUTH_COOKIE` | opencode Go auth cookie | from the config file | read by `lib/status_setup_opencode_go.sh`, `src/collectors/opencode_go.rs` (was `OPENCODE_GO_AUTH_COOKIE`) |
| `ACC_TRACKER_STATE_DIR` | Codex agent tracker state dir (stack-owned, linux_agent_command_center) | `~/.local/state/codex-agent-tracker` | read by `src/collectors/codex/accounts.rs`, `acc-model-status@local/acc_constants.js`, `agentic-cli-status@local/acs_config.js` (was `CODEX_AGENT_TRACKER_STATE_DIR`) |
| `ACC_STATE_DIR` | Agent Command Center state dir fallback (stack-owned) | unset | read by `src/collectors/codex/accounts.rs`, `agentic-cli-status@local/acs_config.js` (was `AGENT_COMMAND_CENTER_STATE_DIR`) |
| `ACC_SKIP_TRACKER` | `1` skips tracker writes when launching idle TUIs (stack-owned) | unset | passed by `src/tmux/runner.rs` (was `CODEX_AGENT_SKIP_TRACKER`) |
| `ACC_MODEL_STATUS_SEARCH_HOTKEY` | Install-time override for the acc-model-status search accelerator | `super+shift+f` | read by `lib/status_setup_taskbar.sh` |

Not owned by this repository (kept as-is): `OPENROUTER_MANAGEMENT_API_KEY`
(OpenRouter product key, written by the installer into
`~/.config/agentic-cli-status/.env`), `CLAUDE_CODE_OAUTH_TOKEN_URL` /
`CLAUDE_CODE_OAUTH_CLIENT_ID` (upstream Claude Code CLI), `CODEX_HOME`,
`VIBE_HOME`, `ATTS_*` (TTS announcements), and generic system variables
(`PATH`, `HOME`, `XDG_*`, …).

## Configuration reference

`~/.config/agentic-cli-status/config.json` (seed with `agentic-cli-status
config-init`, inspect with `config-get`, change with `config-set`) has this
shape and these defaults:

```json
{
  "poll_interval_seconds": 5,
  "tmux": { "enabled": true, "session": "agentic-cli-status" },
  "clis": {
    "codex":         { "enabled": true,  "source": "auto",     "stale_after_seconds": 1800 },
    "claude_code":   { "enabled": false, "source": "auto",     "stale_after_seconds": 1800, "endpoint_min_interval_seconds": 180 },
    "grok":          { "enabled": false, "source": "auto",     "stale_after_seconds": 1800 },
    "opencode_go":   { "enabled": false, "source": "auto",     "stale_after_seconds": 1800, "fetch_min_interval_seconds": 300 },
    "opencode_free": { "enabled": true,  "source": "auto",     "stale_after_seconds": 300 },
    "openrouter":    { "enabled": false, "source": "headless", "stale_after_seconds": 1800, "fetch_min_interval_seconds": 60, "model_slug": "stealth/ox-alpha", "daily_limit": 1000 },
    "antigravity":   { "enabled": true,  "source": "headless", "stale_after_seconds": 300 },
    "vibe":          { "enabled": false, "source": "headless", "stale_after_seconds": 1800 },
    "cursor":        { "enabled": false, "source": "headless", "stale_after_seconds": 1800, "fetch_min_interval_seconds": 30 }
  },
  "codex_reset_forecast": { "enabled": true, "stale_after_seconds": 10800, "fetch_min_interval_seconds": 30, "horizon": "24h", "sites": { "<id>": { "enabled": true } } }
}
```

`source` is one of `auto` (headless first, tmux fallback), `headless`, or
`tmux`. Only `codex`, `antigravity`, and the Codex reset forecast are on by
default; every other CLI is opt-in via its installer component.

Keys are addressed as dotted paths; `config-get` prints the effective value
(exit 1 with `missing config key …` when unset) and `config-set` takes a JSON
literal, persists it, and creates intermediate objects as needed. The poller
re-reads the file on every tick, so changes apply without a restart, though
out-of-range values (e.g. `poll_interval_seconds` outside `[5, 3600]`) are
reset to the default with a warning on the next load:

```sh
agentic-cli-status config-get poll_interval_seconds        # 5
agentic-cli-status config-get clis.codex.enabled           # true
agentic-cli-status config-get clis.grok.stale_after_seconds # 1800
agentic-cli-status config-set poll_interval_seconds 10     # faster polling
agentic-cli-status config-set clis.grok.enabled true       # opt in to Grok
agentic-cli-status config-set tmux.session my-status       # rename debug session
agentic-cli-status config-set clis.openrouter.daily_limit 500
agentic-cli-status config-set clis.codex.source '"headless"' # skip tmux refresh
```

API keys and cookies live in `~/.config/agentic-cli-status/.env`
(`OPENROUTER_MANAGEMENT_API_KEY`), `~/.config/agentic-cli-status/cursor-spending.json`,
and `~/.config/opencode/opencode-go-usage.json` — all local secret files, never
committed. The systemd unit `agentic-cli-status.service` loads `.env` via
`EnvironmentFile=-%h/.config/agentic-cli-status/.env`.

Runtime state is written to `~/.local/state/agentic-cli-status/status.json`
(the file the GNOME extension watches) and `…/panes/`; Harbor observer state
lives under `~/.local/state/harbor-taskbar/`.

### ACC model status bar gsettings keys

The optional `model_status_bar` component installs `acc-model-status@local`,
whose schema `org.gnome.shell.extensions.acc-model-status` has two keys:

| Key | Default | Effect |
| --- | --- | --- |
| `menu-accelerator` | `['<Alt>Above_Tab']` (Alt+§) | Opens the detailed agent status menu; temporarily taken from GNOME's window-group switcher while the extension is enabled. |
| `search-accelerator` | `['<Super><Shift>f']` | Opens the taskbar agent search bar; override with `ACC_MODEL_STATUS_SEARCH_HOTKEY`. |

### Panel hotkeys and pointer gestures

Hold **Right Ctrl** anywhere over a registered ACC terminal window to see
the same shortcut guide centered over the window. Move between terminals
while holding the key to change guides. Release it or move to an unrelated
window to dismiss the guide. This leaves focus unchanged. Actions labeled
for the taskbar tile still require pointing at that tile.

Hold **Right Ctrl** while hovering over or typing in a plain (untracked) Kitty
console window where an ACC launcher command is being typed (for example
`cd /path/to/repo && cx1 `, `ca`, `va2`, `cca`, `ga`, `aa`, etc.) to show a
compact tooltip of that command's models, per-model reasoning efforts, and
launcher options pulled live from ACC's parameter configuration via
`agent-command-center kitty-guide --pid <PID>`. Release Right Ctrl to dismiss
the tooltip; plain shell prompts without an ACC launcher command stay quiet.

With **ACC Model Status** enabled, hold **Right Ctrl** and point at a task
or CLI quota tile. A small guide follows the hovered control and disappears
when you release the key or move away. It sits above the control, or below
when the panel is at the top edge. Try moving from a visible task to its
workspace's hidden-task count, a hidden task, the announcements bell or the
Background jobs count. Search results and the Awaiting answers row omit
the hide action.

On a registered session tile, the guide separates hover actions from
focused-terminal and desktop shortcuts. **Ctrl+Super+←/↑/↓/→** moves from
the focused terminal to its neighbor. Hovering alone leaves focus unchanged.
Use **Ctrl+Super+1…0** for badges 1–10 or add **Shift** for 11–20.
In focused Kitty, **Ctrl+F1** opens ACC commands and **Alt+F1** shows the
active harness flags and reasoning guide. ACC assigns no bare F1 action.

The guide shows your configured task search key and ACC desktop defaults.
**Super+S** opens sessions and **Super+F** opens the AFK dashboard.
On a Nordic layout, **§** hides rate-limited terminals and **Super+´**
(the key left of Backspace) restores them. These shortcuts require their
corresponding ACC components. F7 always targets the stopped Codex batch.

Right Ctrl still counts as Ctrl for clicks. Release it before using a plain
click or a function key. Left Ctrl alone never shows the guide. On X11,
the extension runs its bundled `acc-popup-clicks --right-control` helper
to receive held/released state even when a terminal has focus. Without
arguments the helper continues to report outside clicks for popup dismissal.

| Input | Effect |
| --- | --- |
| Left-click an agent task | Focus that agent's terminal. |
| Right-click indicator, or `Alt+§` | Detailed agent status menu. |
| `Super+Shift+F` | Search bar over live sessions (Up/Down + Enter to focus, Esc to close). |
| `Super+§` | Cycle through unopened (green-highlighted) completions. |
| Hover a tile + `F2` / `Shift+F2` | Rename the task / start a blank title (also with Super held). While renaming, `Alt+1..Alt+9` pick the task category shown below the field; without a pick the AI classifies the new title with the session context and the choice flashes at the card's top-left. |
| Hover a tile + `F3` | Open committed-change review. |
| `F4` `F5` `F6` `F8` `F9` `F10` `F11` `F12` `F7` (with Linux Keyboard Workflows bridging) | Review/completion, handoff confirm, transfer picker, history, account picker, bind directory, archive/delete confirmations, STOPPED batch picker. |
| `Ctrl`+click a tile | Temporarily hide the instance (recover via the workspace label popup). |
| Hidden task in a workspace popup | Click to focus or minimize, Ctrl+click to restore to the panel. |
| Left Alt+click a registered task | Review and confirm completion. |
| Click a CX quota tile | Cycle eligible accounts or clear the schedule. Ctrl+click or Shift+click toggles priority. |
| Alt+click an eligible CLI quota tile | Cycle weekly provider failover. Super+Alt+click includes five-hour limits. Right-click opens usage details. |
| `Super` held on a focused agent terminal | Show its first/latest prompts until release (X11). Hidden while `Shift` is also held. |
| `Super` held over a tile, wheel scroll | Show first/latest prompts from console history; scroll a long prompt. Hidden while `Shift` is also held. |


Repository checkouts log to `.log/` instead of the journal; the GNOME
extension logs to the Shell journal
(`journalctl --user -o cat /usr/bin/gnome-shell`, prefix
`[agentic-cli-status]`).

## Architecture

```
src/                         Rust poller crate (installed to ~/.local/bin/agentic-cli-status)
  logging.rs                 Centralized environment-aware logging (repo .log/ vs journald)
  config.rs                  Config schema/defaults/validation (~/.config/agentic-cli-status/config.json)
  http.rs                    HTTP opener used by Claude, OpenRouter, OpenCode Go, and Cursor collectors
  snapshot.rs                Shared status-window JSON shape
  collectors/                Headless collectors (codex/claude_code/grok/opencode_go/openrouter/cursor) + tmux pane parser
  tmux.rs                    Debug console: session/window management, slash-command refresh
  poller.rs                  Aggregating tick loop; writes status.json atomically
  harbor_main.rs             Independent Harbor process/artifact observer, historical ETA and speech claims
  installer_ops.rs           Installer config/credential helpers (config-get/set, OpenCode, OpenRouter)
  openrouter_client.rs       OpenRouter analytics query + management-key lookup
scripts/build_agentic_cli_status.sh  Shared release builder (--bin agentic-cli-status or harbor-taskbar)
lib/acs_bin.sh               Installer helper that builds and invokes the poller CLI
agentic-cli-status@local/    GNOME Shell extension (file-monitor + poll-rate-paced timer + renderer only)
acc-model-status@local/      Optional agent and Harbor taskbar extension
  harbor.js                  Harbor entries for shared workspace cells and workspace handoff
  icons/                     Symbolic provider marks (Claude, Codex, Grok, Qwen, … + generic fallback)
installer/components.sh      Component manifest (shared installer framework)
lib/status_setup.sh          Install functions (core deploy, per-CLI config, service, tmux)
systemd/agentic-cli-status.service  Rate-limit user unit (WantedBy=default.target)
systemd/harbor-taskbar.service      Independent Harbor observer user unit
tests/                       cargo tests (collectors/config/poller/gjs/deploy) + installer test
```

## Testing

```bash
cargo test                   # Rust unit and integration tests
cargo test --test harbor     # isolated Harbor CLI, ETA, progress, workspace and mocked-speech checks
bash tests/test_install.sh   # sandboxed installer behavior test (no sudo, no desktop changes)
bash tests/check_build_target.sh # release builder output routing
bash scripts/check.sh        # fmt, clippy, tests, shell syntax, installer test
```

For local Cargo builds, `CARGO_TARGET_DIR` can point to a separate build volume.
A relative directory is resolved from the repository root. The builder
publishes `agentic-cli-status`, `harbor-taskbar`, and `acc-popup-clicks` in
`dist/`. The `model_status_bar` installer builds and installs
`acc-popup-clicks` with the extension for X11 click detection.

### Isolated GNOME Shell tests

Use the launcher for X11 smoke tests from a checkout. It requires a running
systemd user manager with cgroup v2 memory and swap accounting, plus
`xvfb-run`, `xauth`, and `dbus-run-session`. The GNOME/IBus regression also
uses `gnome-shell`, `ibus`, and `xprop`. The workspace-popup regression
uses `gnome-shell`, `xprop`, `xdotool`, and GJS with GTK 3.

```bash
bash scripts/run_nested_desktop_test.sh --help  # -h also prints usage
bash scripts/run_nested_desktop_test.sh -- xprop -root
bash tests/test_nested_desktop.sh              # real GNOME Shell and IBus regression
bash tests/test_workspace_popup.sh             # real X11 popup dismissal and click delivery
bash tests/test_super_prompt.sh                # real X11 Super holds, Super+Shift, release and focus changes
```

Pass a command and its arguments directly, with an optional `--` separator.
The launcher runs it on a fresh Xvfb display and private session bus and passes
its exit status back. Start GNOME Shell and the rest of the test from that
command. The test HOME and XDG directories are disposable. Write any retained
logs or screenshots to absolute paths outside those directories. The private
bus allows the test processes to register and use services they start, with
automatic desktop service activation disabled.

A short private cache path keeps the IBus socket below the Unix socket path
limit, avoiding a bind retry loop seen with deep worktree paths. The transient
user service allows 1 GiB of RAM, zero swap, and up to five minutes per run.
Systemd cleans up the service's descendants when the command exits.

## Troubleshooting

- **Indicator shows `CX –`** — the poller has not produced data yet, or that
  CLI has never run: start the CLI once (or wait one poll tick), and check
  `systemctl --user status agentic-cli-status.service`.
- **Codex percentages frozen after a CLI update** — check the poller journal
  for repeated `recreating Codex debug console` / `older binary` messages.
  The poller must recognize the managed launcher's `codex-native` handoff;
  upgrade the poller using `bash install.sh --select startup_service`, then run
  `systemctl --user restart agentic-cli-status.service`. Account readings
  refresh through the background consoles within about a minute. A Shell
  restart does not repair a failing collector, and this poller-only update
  needs no Shell reload.
- **Claude segment stuck / `HTTP 429`** — the OAuth usage endpoint throttles
  aggressive polling; the collector already enforces ≥ 180 s. Persistent 401 /
  "expired" errors mean Claude Code needs a fresh login.
- **Stale `?` markers** — the CLI has not written new local data and the tmux
  refresh could not parse the pane; attach to the tmux session and check the
  CLI's window (trust prompts on first launch must be answered once).

## Frequently asked questions

### Where does the rate-limit monitor appear?

Its GNOME Shell extension shows colored limit and reset indicators in the GNOME top bar. The background Rust poller supplies the data used by the extension.

### Which coding agents are monitored by default?

The installer defaults to selecting Codex. Claude Code, Grok CLI, OpenCode Go, OpenRouter, and Cursor monitoring can be selected separately where applicable.

### Does checking Codex usage send a prompt?

The monitor reads local session data and the Codex metadata method for accounts that support it. The debug console uses usage commands, so its refresh path does not send a coding prompt.

### What do faded percentages and reset times mean?

A question mark and dimmed values indicate stale data. An exhausted window can show the next local reset time or a countdown in place of a remaining percentage.

### Where can I check the installer selections?

Run the read-only catalog query above to see current component IDs and defaults. Use the installation section to choose monitors and configure the relevant provider.

## Disclaimer

This software is provided under the MIT License on an **“as is”** basis, without warranties of any kind. To the maximum extent permitted by applicable law, the authors and copyright holders shall not be liable for any claims, damages, losses, or other liability arising from the use of this software.

You are solely responsible for determining whether this software is suitable, safe, lawful, and appropriate for your intended use. Unless explicitly stated otherwise, this project is general-purpose software and is not designed, tested, certified, or approved for safety-critical, medical, automotive, aviation, industrial-control, life-support, cybersecurity-critical, financial-critical, or other high-risk use cases.

The authors and copyright holders make no guarantees regarding security, reliability, availability, correctness, compliance, non-infringement, or fitness for any particular purpose.

This notice is intended to clarify the nature of the project and does not impose additional restrictions beyond the MIT License.

Team Codex accounts without a credit facility use the same usage percentages
and reset times as personal accounts. Their premium-family
`workspace_member_credits_depleted` event does not add a dollar marker or a
"team credits out" message; accounts reporting an actual credit facility retain
credit-depletion reporting.

## Installer lifecycle

Run these commands from this checkout. The component IDs printed by discovery
are the same IDs used by the terminal menu and programmatic actions.

| Command | Behavior |
| --- | --- |
| `bash install.sh` | Open component selection on a terminal; use the default/config selection otherwise. |
| `bash install.sh --help` | Show accepted options (`-h` is equivalent). |
| `bash install.sh --list-components` | Print component IDs, labels and defaults. |
| `bash install.sh --default` | Apply default-on components. |
| `bash install.sh --all` | Apply every component. |
| `bash install.sh --select ID,...` | Apply exactly the named components. |
| `bash install.sh --reconfigure ID,...` | Reapply those components through the same install operations. |
| `bash install.sh --uninstall ID,...` | Run the selected removal operations. |
| `bash install.sh --detect` | Print `ID<TAB>installed` or `ID<TAB>absent`. |
| `bash install.sh --export-selection` | Print selection JSON without applying it. |

The shared interface also accepts `--config NAME` (an installation JSON name
or path) and `--auth` (explicit permission for authenticated component actions).
`--config=NAME`, `--select=ID,...`, `--reconfigure=ID,...`,
`--uninstall=ID,...` and `--configure-component=ID` are equivalent forms.
Advanced discovery is available through `--list-configurable-components`,
`--list-select-configure-components` and `--list-component-config-values`;
`--configure-component ID` opens an available nested screen. Atomic owners
return empty advanced listings and reject unavailable nested configuration.

Explicit `--select ""` selects no optional components; a defined mandatory core
or installation preflight still runs. `--uninstall ""` is a no-op. Unknown or
duplicate IDs, missing operands and conflicting modes reject before component
installation/removal. Help, discovery, detection and export perform no installation.
Cancelling the component menu performs no install/removal. Configuration screens
may save their own settings when explicitly accepted.

The shared terminal screen uses arrows to move, Space to toggle, Enter to
apply and `q`/Escape to cancel; installed components support `u` for removal.
A right-arrow detail action appears where the owner provides configuration.
Removal-only selections skip core installation.

The licensed `.installer-support/` package is generated by
`linux_installation_scripts_functions`; `manifest.json` records provenance and
SHA-256 hashes, and `LICENSE.md` retains the MIT grant. It is a shared library
subset, not an application checkout. The default bootstrap requires no private
download or sibling repository. Explicit `ISC_COMPONENT_LIB_DIR` /
`ISC_FUNCTIONS_DIR` overrides remain available for development and the old setup
chain. Regenerate support from its owner rather than editing copies. Bash and
Python 3 are needed for this library; project build/runtime requirements above
still apply.

Components without a reversible uninstall callback clear their installation
receipt only; they do not undo installed packages, downloaded models or settings.
Live detection can therefore continue to report an installed resource afterward.
This applies to: `polling_rate`.

For example, inspect IDs first, then use the same ID with either interface:

```bash
bash install.sh --list-components
bash install.sh --select codex_monitor
bash install.sh --detect
bash install.sh --uninstall codex_monitor
```
