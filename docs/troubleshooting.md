# Troubleshoot the rate-limit monitor

[Back to the README](../README.md)

Symptoms and fixes for missing, stale or failing usage segments.

## Usage segment problems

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

## Agent tile problems

- **Agent tiles turn blank but still take up space** — GNOME Shell was
  interrupted while arranging the taskbar. The tiles repair themselves on the
  next status refresh. If they stay blank, update the taskbar with
  `bash install.sh --select model_status_bar`, then log out and back in.
