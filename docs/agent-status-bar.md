# Agent Command Center status bar for the GNOME panel

[Back to the README](../README.md)

The optional `model_status_bar` component shows the running agents tracked by Agent Command Center (ACC). It is a separate extension, `acc-model-status@local`, and is off by default.

## Announcement bell and logging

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

## Agent progress tiles

The panel keeps updating while the details menu is closed. ACC builds the
menu from the latest panel update when you open it. Progress and clocks
continue to update without moving the rows under your pointer.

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
(`#f472b6`), also used by its menu badge. A DRAFT agent keeps the ordinary progress colors
and shows three animated typing dots above its bar; only its menu badge is lime
green (`#84c32f`). State colors preserve fill widths, track/fill alpha,
and the existing opacity animation. Confirmed
finished agents show a full bar; unavailable workflow progress shows an empty
neutral track. The progress fills contain no percentage text.

When ACC identifies the agent working on a step, its ID flashes inside that
step in the hover card, workspace menu and hidden-task list. `A1` is the
main agent. Subagents such as `S1` and `S2` appear together when they work in
parallel. Each active ID brightens toward white and back every three seconds
and disappears when its step finishes.

Hover an agent’s progress tile to see its model and reasoning effort when ACC
has those values. The workspace menu and hidden-task recovery rows show the same
details. Hover cards and hidden-task previews append the category when known,
for example `GPT-6.3 Astra · high · BUGFIX`, with the category word in ALL CAPS
rendered in its own task color (green for `FEATURE`, red for `BUGFIX`, and so on — the
same palette that tints the tile logo and the AFK dashboard card badge). For running sessions, the hover preview and workspace menu also show
the active goal or latest human prompt when available. Goal text is purple,
prompt text is gray, and hover previews use the available row width before
ellipsizing longer text.

## Rename an agent and choose its task category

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

## Workspace groups, bars and focus outline

Progress bars are grouped by ascending workspace number, with agents ordered
by their terminal window numbers within each group. Larger round grey dots
separate workspace groups across the full taskbar height. A 13.5px workspace
label (`W2`, for example) sits inline immediately before that group's first
bar, after the provider/token summary for the first group. Label colors follow
a fixed blue-to-violet gradient from W1 (`#60a5fa`) to W8 (`#c084fc`), with each
intermediate workspace interpolated on the same scale. Higher workspace
numbers keep the W8 color; unknown workspaces show neutral `W?`. While a turn is actively running,
pursuing an active goal, or waiting for user input, its progress bar stays steady
at full opacity while its background logo softly pulses above its base
opacity (staying subdued rather than flashing full white) and back every three
seconds, matching the terminal indicator. Stale bars and logos still use the
usual dimmed appearance. A finished, unopened instance keeps full opacity while
its green fill, completion age timer, and background logo smoothly flash toward
white / full brightness and back over the same three-second cycle. Ready bars
stay at least as bright as their original green rather than fading. Other idle
bars and logos stay steady, and stale snapshots stay dimmed. The instance number
and remaining estimate stay steady throughout. Each progress
cell centers a large, subdued harness logo behind its runtime, progress track,
instance number and remaining estimate. Subtle dark text shadows behind the
runtime or completion age, instance number, and remaining estimate keep those
labels readable over bright or pulsing logos. The progress bar has no shadow, so
the tile around it keeps its normal shade. The logo is clearest through the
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

## Prompt, Git and review popups

Hold **Super** while an agent terminal is focused (X11 only) to show that
session's first and latest prompts over the window. The card appears after
150 ms, stays while the key is down, follows focus, and closes on release. Prompts load when
the window gains focus and refresh on each press, so short holds work too.
Holding **Shift** as well hides the prompts, here and over a tile, so
`Super+Shift` shortcuts do not open them.

Images attached to those prompts appear as thumbnails under their prompt, in both
the focused-terminal card and the tile preview. Hold **Ctrl+Super** instead of
**Super** alone to expand the preview card and its images to ~90% of the primary
monitor, centered on screen. Keep **Super** (or **Ctrl+Super**) held and click an
image to open it in the default image viewer. This needs an Agent Command
Center version whose `prompt-history --json` includes `prompt_images`.

Hover an ACC terminal tile to see its Git and review totals, for example
`↑7 · +42 -8`. The arrow shows the CLI window’s outgoing unpushed commit count
and appears only when there are commits to push.
Linux Keyboard Workflows supplies the total line additions and deletions for
that terminal’s edited checkouts (shown when positive).
The card omits unavailable figures and ignores
review data for a different set of checkouts. While you hover, the card keeps
the previous totals for that terminal visible until the refresh finishes.

Hold **Super** over a registered tile to show the full first and latest user
prompts from ACC console history above the usual details. When there is one
prompt, it appears once. A smaller grey line separates two displayed prompts.
It reads `...` when the prompts are adjacent and includes the skipped count
otherwise, for example `... 1 ...`. Wheel-scroll over the tile to read a long
prompt, then release **Super** to collapse the card.

## Background jobs and console keys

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

## Hidden sessions and the workspace recovery popup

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

## Finish a task from the taskbar

To finish a task, hold **Left Alt** and **left-click** its instance tile
on the taskbar or in the workspace recovery popup. A confirmation appears
above it. If another session starts while you are deciding, the confirmation
stays attached to the selected task. The new session's tile appears after
you dismiss the confirmation. The confirmation has keyboard focus immediately.
Press **Enter** or **keypad Enter**, or click **Close and mark Done**.
Linux Keyboard Workflows opens a review if changes still need one.
For an already reviewed delivery, it pushes or queues the changes and
closes the task without another confirmation. The workspace
recovery popup stays open so you can finish another hidden task. After the
last one closes, it shows **No hidden tasks** until you click outside. Click **Cancel** or press
**Escape** to dismiss the confirmation. Clicking away from the taskbar and
both popups dismisses them. **§+0** remains available from the focused
terminal through Linux Keyboard Workflows.

**F4** still opens the usual Linux Keyboard Workflows review. A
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

## Render checks

The public render probe runs with
`cargo test --test panel_progress --test panel_interaction --test task_confirmation` (or
`gjs tests/panel_progress.js .`, `gjs tests/panel_interaction.js .`, and
`gjs tests/task_hover.js .`, `gjs tests/task_confirmation.js .`, and
`gjs tests/task_completion_subprocess.js .`) using
isolated actors without changing the desktop or user metadata. These checks
cover per-instance clicks and hover, right-click details, retained clocks,
and the existing menu shortcut.

## Agent status menu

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
Focusing that agent's CLI window—or holding only `Shift` and left-clicking its taskbar tile—stops its pulse and clears its menu highlights without switching to or focusing that window on `Shift`+click; a turn that finishes while its window is focused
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

## Timing labels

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
is being edited. Its bar continues to show workflow progress.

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

## Questions and workflow phases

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
blue for Plan, teal for Write code, and amber for Write documentation. Older
plans with a separate Establish worktree phase show it in purple. Colors stay the
same in every state, so a coding step stays teal always. The
active action only flashes toward white on the three-second cycle, and pending
or skipped work shows the same phase hue dimmed. Wider gaps separate
phases and Write code features; each feature's teal block splits into its
steps (3.0 worktree, 3.1 checks, 3.2 code, 3.3 testing, 3.4 commit), each showing its own status.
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

## Focus, menus and agent search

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

## Search hotkey and installation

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

## Provider icons

The Codex mark copied by that install is
`acc-model-status@local/icons/acc-provider-codex-symbolic.svg` (panel name
`acc-provider-codex-symbolic`). It is a 16×16 symbolic OpenAI Blossom with
interlocking bands and an open center, using a single recolorable `#2e3436`
fill. The outline is adapted from the [OpenAI Blossom](<https://commons.wikimedia.org/wiki/File:OpenAI_logo_2025_(symbol).svg>);
the mark belongs to OpenAI.

Keep comments above the `<svg` tag short in every bundled mark: the image loader
checks only the start of the file, and a long preamble leaves the logo blank.
`cargo test --test deploy` enforces this. After replacing an icon that was already
loaded, log out and back in. On X11, the managed [reload helper](../README.md#installation)
can also load the change if installed.

## Agent data source and state colors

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
