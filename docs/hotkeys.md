# GNOME panel hotkeys and pointer gestures

[Back to the README](../README.md)

Shortcuts for the agent status bar. Most need the optional `model_status_bar` component.

## Shortcut guides and actions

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
| `Shift`+click a tile | Mark an unread flashing completion as read without focusing or switching to its window. |
| `Ctrl`+click a tile | Temporarily hide the instance (recover via the workspace label popup). |
| Hidden task in a workspace popup | Click to focus or minimize, Ctrl+click to restore to the panel. |
| Left Alt+click a registered task | Review and confirm completion. |
| Click a CX quota tile | Cycle eligible accounts or clear the schedule. Ctrl+click or Shift+click toggles priority. |
| Alt+click an eligible CLI quota tile | Cycle weekly provider failover. Super+Alt+click includes five-hour limits. Right-click opens usage details. |
| `Super` held on a focused agent terminal | Show its first/latest prompts and the images from all its prompts until release (X11). Hold `Ctrl+Super` to expand the card and images to ~90% of the primary monitor. Click an image to open it. Hidden while `Shift` is also held. |
| `Super` held over a tile, wheel scroll | Show first/latest prompts from console history and the images from all prompts; scroll a long prompt. Hold `Ctrl+Super` to expand the card and images to ~90% of the primary monitor. Hidden while `Shift` is also held. |


Repository checkouts log to `.log/` instead of the journal; the GNOME
extension logs to the Shell journal
(`journalctl --user -o cat /usr/bin/gnome-shell`, prefix
`[agentic-cli-status]`).
