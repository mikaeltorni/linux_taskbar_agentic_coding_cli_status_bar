# Rate-limit panel display and account failover

[Back to the README](../README.md)

What the colors, countdowns and markers in the GNOME rate-limit indicator mean, and what clicking a tile does.

## Panel item order

The extension keeps these items at the left end of the right panel box, in this
order: the Linux Keyboard Workflows review queue, the rate limits, the Agent
Command Center agents, and Resource Monitor. It sorts them again whenever an item
is added. Missing items are skipped and other tray icons follow. The order is set
in `agentic-cli-status@local/acs_panel_order.js`.

## Panel percentages, colors and reset times

GNOME taskbar indicator that displays the current rate-limit / usage status of
the major agentic coding CLIs — **Codex**, **Claude Code**, and **Grok CLI**,
plus **OpenRouter**, **OpenCode Go**, and **Cursor** spending (all three
opt-in, off by default, and their quota readings stay hidden until enabled), and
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
digits keep the usual green→red usage colors.

An underlined `100` means a Codex five-hour or weekly window is unused and
needs activity to start its timer. A rounded `100` with a running timer has
no underline. Each account and window is tracked separately. The panel
recognizes an explicitly unused window immediately. Otherwise it checks
whether the reset time moves over at least 45 seconds for account data or
three minutes for a terminal clock rounded to the minute. A missing or
older update preserves recent timer history.

A trial account has its own monthly window. The click menu
lists `Codex [1]` and `Codex [2] trial *` as separate sections, with `*` on the
selected account. A Codex pane's separate `Luna Reserve` weekly pool is kept
out of the normal weekly value; when it has budget left, only its remaining
percentage appears next to the account that reported it, while the click menu
always lists the reserve under that account as `Luna Reserve`.
Claude's third value is its active model-scoped weekly limit (currently
Fable) when `/usage` exposes one. **Right-click** the indicator opens a
details menu with each window's remaining budget, plan, and reset time.

## Session activity

When Agent Command Center (ACC) reports a running turn, the matching text
brightens gradually for 2.5 seconds and fades back over the next 2.5 seconds.
Each Codex login pulses separately. Sessions on the same harness share
an indicator, so `CC` keeps pulsing while any Claude Code session is
working. Both OpenCode quota tiles follow OpenCode activity.

If a quota tile is missing, a short label appears only while the harness
works. This also covers API (`AP`), Cline (`CL`), NVIDIA (`NA`) and local
Qwen (`QA`). These labels have no click actions and do not enable quota
monitoring. You can see activity without installing the optional agent bar.

The panel checks ACC about once a second, independently of quota checks.
Drafts, sessions waiting for input and finished or stopped sessions stay
steady. If ACC stops updating, the pulse clears when the last
reading is 30 seconds old.

## Weekly floor and five-hour failsafe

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

## Click actions for quota tiles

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

## Account priority

**Ctrl+left-click** a CX tile to set its ACC routing priority. A teal
line under that tile marks the preferred account. Ctrl-click the preferred
tile again to clear it. Shift-click is also supported. This preference guides bare CX launches and
quota-blocked CX sessions when account resets are within five minutes.
From the terminal, `acc cx instance priority` prints the current id (0 when
unset), `acc cx instance priority 2` selects CX2, and
`acc cx instance priority clear` clears it. These controls use the installed
Agent Command Center.

## Codex manual resets and account readings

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
