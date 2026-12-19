#!/usr/bin/env bash
# status_setup_cli_monitors.sh - Per-CLI monitoring components (codex / claude_code / grok): the generic enable/disable/detect/configure/status helpers and the thin per-CLI wrappers.
#
# Sourced by lib/status_setup.sh (which resolves this file through its own
# BASH_SOURCE directory), so every component function below stays available
# to installer/components.sh exactly as before the module split.

# ---------------------------------------------------------------------------
# Per-CLI monitoring components (codex / claude_code / grok)
# ---------------------------------------------------------------------------

# _acs_enable_cli CLI_ID - Enable monitoring for one CLI in the config.
_acs_enable_cli() {
  acs_config_set "clis.$1.enabled" "true"
  msg "Enabled $1 rate-limit monitoring."
}

# _acs_disable_cli CLI_ID - Disable monitoring for one CLI (uninstall action).
_acs_disable_cli() {
  acs_config_set "clis.$1.enabled" "false"
  msg "Disabled $1 rate-limit monitoring."
}

# _acs_detect_cli CLI_ID - Report installed when the poller binary is deployed
# and the CLI is enabled in the config.
_acs_detect_cli() {
  [ -x "$(acs_installed_bin)" ] || return 1
  [ "$(acs_config_get "clis.$1.enabled" 2>/dev/null)" = "true" ]
}

# _acs_configure_cli CLI_ID - Interactive per-CLI options: data source mode and
# staleness threshold. Every CLI exposes the same reconfigurable option set.
_acs_configure_cli() {
  local cli_id="$1" current_source current_stale source stale
  current_source="$(acs_config_get "clis.$cli_id.source")"
  current_stale="$(acs_config_get "clis.$cli_id.stale_after_seconds")"
  while true; do
    source=""
    read -r -e -i "$current_source" \
      -p "$cli_id data source [auto|headless|tmux]: " source </dev/tty || return 1
    case "$source" in
      auto|headless|tmux) break ;;
      *) msg "Enter auto, headless, or tmux." >&2 ;;
    esac
  done
  while true; do
    stale=""
    read -r -e -i "$current_stale" \
      -p "$cli_id staleness threshold in seconds (>=60): " stale </dev/tty || return 1
    if [[ "$stale" =~ ^[0-9]+$ ]] && (( stale >= 60 )); then
      break
    fi
    msg "Enter a whole number of seconds, 60 or more." >&2
  done
  acs_config_set "clis.$cli_id.source" "\"$source\""
  acs_config_set "clis.$cli_id.stale_after_seconds" "$stale"
  msg "$cli_id monitoring reconfigured: source=$source stale_after=${stale}s."
}

# _acs_cli_status CLI_ID - Menu-friendly one-line current option summary.
_acs_cli_status() {
  local enabled source stale
  enabled="$(acs_config_get "clis.$1.enabled" 2>/dev/null)" || { printf 'defaults\n'; return 0; }
  source="$(acs_config_get "clis.$1.source" 2>/dev/null)"
  stale="$(acs_config_get "clis.$1.stale_after_seconds" 2>/dev/null)"
  printf '%s, %s, stale %ss\n' "$enabled" "$source" "$stale"
}

# Component entry points (one thin wrapper per CLI so the manifest stays
# declarative and each CLI remains independently selectable/reconfigurable).
acs_install_codex()          { _acs_enable_cli codex; }
acs_uninstall_codex()        { _acs_disable_cli codex; }
acs_detect_codex()           { _acs_detect_cli codex; }
acs_configure_codex()        { _acs_configure_cli codex; }
acs_codex_status()           { _acs_cli_status codex; }

acs_install_claude_code()    { _acs_enable_cli claude_code; }
acs_uninstall_claude_code()  { _acs_disable_cli claude_code; }
acs_detect_claude_code()     { _acs_detect_cli claude_code; }

# acs_configure_claude_code - Claude options: the generic per-CLI set plus the
# usage-endpoint check interval. The endpoint grants only a small call budget
# (429 + multi-minute lockout when polled aggressively), so its interval is
# bounded to 60-3600 seconds independently of the main polling rate.
acs_configure_claude_code() {
  _acs_configure_cli claude_code || return 1
  local current value
  current="$(acs_config_get clis.claude_code.endpoint_min_interval_seconds)"
  while true; do
    value=""
    read -r -e -i "$current" \
      -p "Claude usage-endpoint check interval in SECONDS (60-3600, default 180; lower risks 429 lockouts): " \
      value </dev/tty || return 1
    if [[ "$value" =~ ^[0-9]+$ ]] && (( value >= 60 && value <= 3600 )); then
      acs_config_set "clis.claude_code.endpoint_min_interval_seconds" "$value"
      msg "Claude endpoint interval saved: every ${value}s (applies on the next tick)."
      return 0
    fi
    msg "Enter a whole number of seconds from 60 to 3600." >&2
  done
}

# acs_claude_code_status - Generic per-CLI summary plus the endpoint interval.
acs_claude_code_status() {
  local base interval
  base="$(_acs_cli_status claude_code)"
  interval="$(acs_config_get clis.claude_code.endpoint_min_interval_seconds 2>/dev/null || true)"
  if [ -n "$interval" ]; then
    printf '%s, endpoint %ss\n' "$base" "$interval"
  else
    printf '%s\n' "$base"
  fi
}

acs_install_grok()           { _acs_enable_cli grok; }
acs_uninstall_grok()         { _acs_disable_cli grok; }
acs_detect_grok()            { _acs_detect_cli grok; }
acs_configure_grok()         { _acs_configure_cli grok; }
acs_grok_status()            { _acs_cli_status grok; }
