# Linux Taskbar Agentic Coding CLI Status Bar — GNOME panel rate-limit monitor

This repository is part of [Mt_stack](https://github.com/mikaeltorni/mt_stack), a collection of independent Linux setup projects.

Mt_stack checks the prerequisites for each selected component. On a clean system it installs and verifies only the required tools. It reuses tools already installed. For a standalone install, provide these tools first.

- [Linux CLI Setup](https://github.com/mikaeltorni/linux_codex_claude_code_setup) provides Codex (`codex_cli` for `codex_monitor`), Claude Code (`claude_code` for `claude_code_monitor`), Grok (`grok_cli` for `grok_monitor`), OpenCode (`opencode_cli` for `opencode_go_monitor`) and Mistral Vibe (`vibe_cli` for `vibe_monitor`).
- [Linux Installations Setup](https://github.com/mikaeltorni/linux_installations_setup) provides `tmux` for the debug console (`tmux_console`).

Linux Taskbar Agentic Coding CLI Status Bar is a GNOME panel rate-limit monitor that shows usage and reset times for developers running Codex, Claude Code, and Grok CLI.

It puts the remaining percentage and reset countdown for each account in the top bar, so you can see which coding agent still has quota before you start a task. It is for Ubuntu GNOME users who work with one or more coding CLIs. The monitors read local session data and account usage endpoints; they do not send coding prompts, so checking usage does not consume plan limits.

[![Last commit](https://img.shields.io/github/last-commit/mikaeltorni/linux_taskbar_agentic_coding_cli_status_bar)](https://github.com/mikaeltorni/linux_taskbar_agentic_coding_cli_status_bar/commits/master)
[![Commit activity](https://img.shields.io/github/commit-activity/m/mikaeltorni/linux_taskbar_agentic_coding_cli_status_bar)](https://github.com/mikaeltorni/linux_taskbar_agentic_coding_cli_status_bar/graphs/commit-activity)
[![Issues](https://img.shields.io/github/issues/mikaeltorni/linux_taskbar_agentic_coding_cli_status_bar)](https://github.com/mikaeltorni/linux_taskbar_agentic_coding_cli_status_bar/issues)

[Install](#installation) · [Usage](#use-the-gnome-rate-limit-indicator) · [Configuration](#configuration-and-environment-variables) · [Troubleshooting](#troubleshooting-the-rate-limit-monitor) · [FAQ](#frequently-asked-questions) · [MIT License](LICENSE.md)

## GNOME rate-limit monitor features

- One compact segment per CLI, colored from green (plenty left) to red (none left).
- A local reset time or countdown replaces the percentage when a limit is exhausted.
- Separate tiles for multiple Codex accounts, with click actions to choose where the next session goes.
- Codex reset forecasts from public sources, shown apart from your measured usage.
- A details menu with remaining usage, plan and reset time for each account.
- A fixed left-to-right panel order: review queue, rate limits, agents, system
  usage monitor. Items keep their places when one reloads or reappears.
- Optional Agent Command Center (ACC) status bar with flashing agent IDs inside active workflow steps, plus progress for Harbor benchmark runs.

This is a usage display, not a billing tool or a way to raise provider limits. For fields inside the terminal, use the [Claude Code and Codex status lines](https://github.com/mikaeltorni/linux_coding_agents_status_bar).

## Requirements

| Need | Details |
| --- | --- |
| Operating system | Tested on Ubuntu 24.04.5 LTS (x86_64) |
| Desktop | Tested with GNOME Shell 46 on X11. The extension metadata also declares GNOME 45-50; those other versions are declared, not verified. |
| Services | A systemd user session for the background poller |
| Build tools | Rust with `cargo`, or Docker/Podman as a fallback |
| Other tools | Bash and Python 3 for the installer; `tmux` for the background debug console |
| Accounts | A signed-in CLI for each provider you monitor. OpenRouter needs a management key; Cursor and OpenCode Go need a browser session cookie. |

Local and container builds use the dependency versions in `Cargo.lock`. If Cargo reports an outdated lockfile, restore `Cargo.toml` and `Cargo.lock` from the same revision.

If a container build fails, the installer stops and keeps the previous binary. Repair Docker or Podman and rerun the installer.

## Inspect the installer components

List what can be installed before changing anything:

```bash
git clone https://github.com/mikaeltorni/linux_taskbar_agentic_coding_cli_status_bar.git
cd linux_taskbar_agentic_coding_cli_status_bar
bash install.sh --list-components
```

![Terminal output from the installer query, showing component IDs, labels and default states.](docs/component-catalog.png)

| Component | Default | What it adds |
| --- | --- | --- |
| `codex_monitor` | on | Codex five-hour, weekly and free monthly limits |
| `antigravity_monitor` | on | Google Antigravity account usage |
| `claude_code_monitor` | off | Claude Code five-hour and weekly limits |
| `grok_monitor` | off | Grok CLI weekly credit usage |
| `vibe_monitor` | off | Mistral Vibe monthly usage |
| `opencode_go_monitor` | off | OpenCode Go rolling, weekly and monthly usage |
| `openrouter_monitor` | off | OpenRouter free-model daily usage |
| `cursor_monitor` | off | Cursor spending |
| `polling_rate` | on | How often limits are checked |
| `tmux_console` | on | Background console used as a fallback data source |
| `startup_service` | on | Starts the poller at login |
| `model_status_bar` | off | Agent Command Center and Harbor status in the panel |

## Installation

From the checkout above, install the defaults. Everything goes under your home directory, so do not use `sudo`:

```bash
bash install.sh --default
```

Run `bash install.sh` without options for an interactive menu, or select exact components:

```bash
bash install.sh --select codex_monitor,claude_code_monitor,startup_service
```

Log out and back in to load the new panel indicator. On X11, if the managed reload helper is installed, you can instead run `"$HOME/.local/bin/gnome-shell-reload"`. It sounds two short beeps and one long beep before restarting GNOME Shell in place.

The first install builds a small program with Rust, so it needs a network connection. The [installer reference](docs/installer.md#what-the-installer-changes) lists every file it adds to your home directory.

Some monitors need a key or cookie. The interactive menu asks for it: OpenRouter needs a [management key](https://openrouter.ai/settings/management-keys), and the [monitor setup guide](docs/monitors.md) shows where to find the Cursor and OpenCode Go cookies.

You can also install it through [MT Stack](https://github.com/mikaeltorni/mt_stack). From an MT Stack checkout, preview the commands first:

```bash
bash install.sh --select linux_taskbar_agentic_coding_cli_status_bar --dry-run
```

### Verify, update or uninstall the monitor

```bash
# Verify
bash install.sh --detect
systemctl --user status agentic-cli-status.service

# Update
git pull
bash install.sh --reconfigure codex_monitor,startup_service

# Remove selected components
bash install.sh --uninstall codex_monitor
```

List your own component IDs in the update and uninstall commands. After an update, log out and back in to load new panel code. Uninstalling a monitor hides it but keeps the panel indicator, settings and saved credentials; see [remove everything](docs/installer.md#remove-everything). The [installer reference](docs/installer.md) covers every option.

## Use the GNOME rate-limit indicator

With Agent Command Center (ACC), the [active harness](docs/panel-display.md#session-activity)
pulses gently while it works. Idle accounts stay steady. An underlined Codex
`100` means the quota timer has yet to start.

- **Left-click a quota tile** to choose the account that takes over when this one runs out.
- **Alt+left-click** a tile to choose a different provider for that handoff.
- **Ctrl+left-click a Codex tile** to set its routing priority in ACC.
- **Right-click** the indicator for account details and reset times.

Account handoffs and priorities need Agent Command Center. The [panel display guide](docs/panel-display.md) explains every color, marker and click action.

The poller also has a command-line interface:

```bash
agentic-cli-status --show             # print the current status
agentic-cli-status --once             # poll once now
journalctl --user -u agentic-cli-status.service
```

See the [full command reference](docs/configuration.md#agentic-cli-status-command-reference) for all commands.

## Configuration and environment variables

Settings live in `~/.config/agentic-cli-status/config.json`. The poller re-reads the file on every tick, so changes need no restart:

```bash
agentic-cli-status config-get poll_interval_seconds
agentic-cli-status config-set poll_interval_seconds 10
agentic-cli-status config-set clis.grok.enabled true
```

These environment variables are optional. Set installer variables in front of the command, such as `ACS_POLL_INTERVAL_SECONDS=10 bash install.sh --select polling_rate`. For the background poller, put them in `~/.config/agentic-cli-status/.env` and restart the service; see [where to set them](docs/configuration.md#environment-variables).

| Variable | Default | What it does |
| --- | --- | --- |
| `ACS_POLL_INTERVAL_SECONDS` | configured value, initially `5` | Poll interval (5-3600 seconds) for a scripted `polling_rate` install |
| `ACS_CRS_AUTH_COOKIE` | unset | Cursor session cookie for the spending monitor |
| `ACS_CRS_FETCH_INTERVAL_SECONDS` | `30` | Seconds between Cursor spending checks (5-3600) |
| `ACS_OPENCODE_GO_WORKSPACE_ID` | from the saved credentials file | OpenCode Go workspace ID |
| `ACS_OPENCODE_GO_AUTH_COOKIE` | from the saved credentials file | OpenCode Go session cookie |
| `OPENROUTER_MANAGEMENT_API_KEY` | from `~/.config/agentic-cli-status/.env` | OpenRouter key used to read usage |
| `ACC_MODEL_STATUS_SEARCH_HOTKEY` | `super+shift+f` | Agent search shortcut, applied when `model_status_bar` is installed |
| `ACC_TRACKER_STATE_DIR` | `~/.local/state/codex-agent-tracker` | Where ACC stores its state |
| `ACS_LOG_DIR` | `.log/` in the checkout | Directory for log files |
| `ACS_RUST_IMAGE` | `rust:1-bookworm` | Container image used when `cargo` is missing |
| `MT_STACK_VERBOSE` | `0` | Set to `1` to print installer diagnostic traces to stderr |

Cookies and keys are secrets. They stay in local files; never commit or share them. The installer prints the values of variables that are already set, so check its output before sharing it. The [configuration reference](docs/configuration.md) lists all settings and variables, and the [monitor setup guide](docs/monitors.md) explains credentials for each provider.

## Optional: Agent Command Center model status bar

`model_status_bar` adds a second panel extension that shows running agents and their progress. Right-click the ACC indicator or press `Alt+§` to open the latest task details. The component also installs the Harbor observer.

To [finish a task](docs/agent-status-bar.md#finish-a-task-from-the-taskbar), hold **Left Alt** and left-click its tile. Press **Enter** to confirm or **Esc** to cancel.

When an agent needs a reply, click its **INPUT** tile in **Awaiting answers** to focus the terminal. The tile leaves that row as soon as you answer.

```bash
bash install.sh --select model_status_bar
```

Read the [agent status bar guide](docs/agent-status-bar.md), the [panel hotkeys](docs/hotkeys.md) and the [Harbor progress guide](docs/harbor-taskbar.md).

## Troubleshooting the rate-limit monitor

- **A segment shows `-`:** the CLI has not produced data yet. Start it once, wait for a poll, then check the service with the `systemctl` command above.
- **A segment shows `?`:** the reading is stale. Open the debug console with `tmux attach -t agentic-cli-status` and look for a sign-in or trust prompt.
- **Claude Code reports HTTP 429 or an expired login:** 429 means the usage endpoint is limiting requests and the poller will retry. For a persistent 401, sign in to Claude Code again.
- **Codex values freeze after an update:** run `bash install.sh --select startup_service`, then `systemctl --user restart agentic-cli-status.service`.

More symptoms are in the [troubleshooting guide](docs/troubleshooting.md).

## Frequently asked questions

### Where does the rate-limit monitor appear?

Its GNOME Shell extension shows colored limit and reset indicators in the top bar. A background Rust program supplies the data.

### Which coding agents are monitored by default?

Codex and Google Antigravity. Claude Code, Grok CLI, Mistral Vibe, OpenCode Go, OpenRouter and Cursor are separate opt-in components. OpenCode's free tier is also read from local data when ACC publishes it.

### Does checking Codex usage send a prompt?

No. The monitor reads local session data and Codex account metadata. The debug console uses usage commands, so its refresh path does not send a coding prompt.

### What do faded percentages and reset times mean?

A question mark and dimmed values mean the data is stale. An exhausted window shows its next local reset time or a countdown in place of the percentage.

### Where can I check the installer selections?

Run `bash install.sh --list-components` for IDs and defaults, or `bash install.sh --detect` for what is installed. Neither command installs anything.

## Related projects and development

- [Linux Coding Agents Status Bar](https://github.com/mikaeltorni/linux_coding_agents_status_bar) configures status lines inside the terminal.
- [Linux Codex Claude Code Setup](https://github.com/mikaeltorni/linux_codex_claude_code_setup) installs the coding CLIs.
- [MT Stack project guide](https://github.com/mikaeltorni/mt_stack#related-linux-setup-projects) lists the other Linux setup projects.

To work on the code, read the [development and testing guide](docs/development.md).

## License

Released under the [MIT License](LICENSE.md). It is provided without warranty; see the [disclaimer](DISCLAIMER.md).
