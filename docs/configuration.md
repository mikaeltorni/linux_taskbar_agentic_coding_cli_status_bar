# Agentic CLI status bar configuration and commands

[Back to the README](../README.md)

Settings, commands, environment variables and state files.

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

All of these are optional. The installer prints a notice when one is already set
in your shell, a shell startup file, `/etc/environment` or your systemd user
session. **That notice includes the value, so remove cookies and keys from
installer output before you share it.**

### Used when you run the installer

| Variable | Default | What it does |
| --- | --- | --- |
| `ACS_POLL_INTERVAL_SECONDS` | saved setting, initially `5` | Seconds between checks (5-3600) when `polling_rate` is installed |
| `ACS_CRS_AUTH_COOKIE` | unset | Cursor `WorkosCursorSessionToken` cookie to save for the spending monitor; also used by `crs setup` |
| `ACS_CRS_FETCH_INTERVAL_SECONDS` | `30` | Seconds between Cursor spending checks (5-3600); also used by `crs setup` |
| `ACS_OPENCODE_GO_WORKSPACE_ID` | unset | OpenCode Go workspace ID to use |
| `ACS_OPENCODE_GO_AUTH_COOKIE` | unset | OpenCode Go `auth` cookie to use |
| `ACC_MODEL_STATUS_SEARCH_HOTKEY` | `super+shift+f` | Agent search shortcut saved with `model_status_bar` |
| `ACS_RUST_IMAGE` | `rust:1-bookworm` | Container image used to build when `cargo` is missing |
| `ACS_INSTALL_LOG` | `install.log` inside the log directory | Installer log file |
| `ACS_LOG_DIR` | `.log/` in the checkout | Log directory. The installed poller logs to the system journal unless this is set |
| `ACS_DEBUG` | unset | Set to `1` in GNOME Shell's environment to print the taskbar extensions' function traces to the system journal |

### Used by the installed monitor

The poller runs as a background service, so it does not see variables you only
export in a terminal. Put them in `~/.config/agentic-cli-status/.env`, one
`NAME=value` per line, then restart the service:

```bash
systemctl --user restart agentic-cli-status.service
```

| Variable | Default | What it does |
| --- | --- | --- |
| `OPENROUTER_MANAGEMENT_API_KEY` | unset | OpenRouter management key. A value in the environment wins over the `.env` file |
| `ACS_CRS_AUTH_COOKIE` | saved Cursor cookie | Replaces the saved Cursor cookie |
| `ACS_CRS_FETCH_INTERVAL_SECONDS` | saved setting, initially `30` | Replaces the saved Cursor check interval |
| `ACS_OPENCODE_GO_WORKSPACE_ID` | saved workspace ID | Replaces the saved OpenCode Go workspace ID |
| `ACS_OPENCODE_GO_AUTH_COOKIE` | saved cookie | Replaces the saved OpenCode Go cookie |
| `ACS_CRS_SPENDING_URL` | `https://cursor.com/dashboard/spending` | Cursor spending page. Use only a trusted address because the request includes the session cookie |
| `CLAUDE_CODE_OAUTH_TOKEN_URL` | `https://api.anthropic.com/v1/oauth/token` | Address that receives the Claude refresh token. Keep the default unless you trust the replacement |
| `CLAUDE_CODE_OAUTH_CLIENT_ID` | Claude Code’s built-in client ID | Identifies the client when renewing the Claude session |
| `ACC_TRACKER_STATE_DIR` | `~/.local/state/codex-agent-tracker` | Where Agent Command Center (ACC) stores its data. Set this only if you moved it |
| `ACC_STATE_DIR` | unset | Second choice when `ACC_TRACKER_STATE_DIR` is not set |
| `CODEX_AGENT_TRACKER_STATE_DIR` | unset | Older fallback for the panel’s session activity when both ACC paths are unset |
| `XDG_CONFIG_HOME` | `~/.config` | Base directory for the monitor's settings |
| `XDG_STATE_HOME` | `~/.local/state` | Base directory for the monitor's saved readings |

The two OpenCode Go variables work only when both are set. Saving an OpenRouter key through the installer replaces the whole `.env` file.
Add your other lines back afterwards.

The GNOME panel reads `ACC_TRACKER_STATE_DIR`, `ACC_STATE_DIR`, `CODEX_AGENT_TRACKER_STATE_DIR`,
`XDG_CONFIG_HOME` and `XDG_STATE_HOME`, but it does not read the `.env` file. If
you change one of them, set it for your whole login session, for example in
`~/.config/environment.d/`, then log out and back in.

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

Codex, OpenCode's free tier, Antigravity and the Codex reset forecast are on by
default. Turn on the others through their installer components, which also ask
for any credentials they need.

| Setting | Allowed values | What it does |
| --- | --- | --- |
| `poll_interval_seconds` | 5-3600 | Seconds between checks |
| `tmux.enabled` | `true`, `false` | Allows the background tmux console used when local data is old |
| `tmux.session` | a tmux session name | Name of that console |
| `clis.NAME.enabled` | `true`, `false` | Shows or hides one provider |
| `clis.NAME.source` | `"auto"`, `"headless"`, `"tmux"` | `auto` reads local or account data first and falls back to the console; `headless` never uses the console; `tmux` uses only the console. OpenRouter, Cursor, Vibe and Antigravity always use `headless` |
| `clis.NAME.stale_after_seconds` | 60 or more | Age at which a reading is marked with `?` |
| `clis.claude_code.endpoint_min_interval_seconds` | 60-3600 | Shortest time between Claude account checks. Low values can cause HTTP 429 lockouts |
| `clis.opencode_go.fetch_min_interval_seconds` | 300-3600 | Shortest time between OpenCode Go checks |
| `clis.openrouter.fetch_min_interval_seconds` | 60-3600 | Shortest time between OpenRouter checks |
| `clis.openrouter.model_slug` | an OpenRouter model name | Free model whose requests are counted |
| `clis.openrouter.daily_limit` | 1-100000 | Daily request limit used for the percentage |
| `clis.cursor.fetch_min_interval_seconds` | 5-3600 | Seconds between Cursor spending checks |
| `codex_reset_forecast.enabled` | `true`, `false` | Fetches and shows public Codex reset forecasts |
| `codex_reset_forecast.fetch_min_interval_seconds` | 30-3600 | Shortest time between forecast checks; some sites are checked less often |
| `codex_reset_forecast.stale_after_seconds` | 60 or more | Age at which a forecast is treated as old |
| `codex_reset_forecast.horizon` | `"24h"`, `"48h"` | Forecast period used for the panel |
| `codex_reset_forecast.sites.SITE.enabled` | `true`, `false` | Uses one source: `codex_reset_monitor`, `polymarket` or `whenreset` |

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

After installing `model_status_bar`, change a shortcut with:

```bash
gsettings --schemadir ~/.local/share/gnome-shell/extensions/acc-model-status@local/schemas \
  set org.gnome.shell.extensions.acc-model-status search-accelerator "['<Super><Shift>g']"
```

Use `reset` instead of `set`, without the last value, to restore the default.
