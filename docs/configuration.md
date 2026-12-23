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
| `ACS_RUST_IMAGE` | Container image for the build fallback | `rust:1-bookworm` | read by `scripts/build_agentic_cli_status.sh` |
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
