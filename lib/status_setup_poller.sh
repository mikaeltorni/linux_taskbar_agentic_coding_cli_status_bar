#!/usr/bin/env bash
# status_setup_poller.sh - Poller-level components: polling rate, tmux debug console, service restart, and the systemd user startup service.
#
# Sourced by lib/status_setup.sh (which resolves this file through its own
# BASH_SOURCE directory), so every component function below stays available
# to installer/components.sh exactly as before the module split.

# ---------------------------------------------------------------------------
# Polling rate component
# ---------------------------------------------------------------------------

# acs_apply_polling_rate - Persist the current/default polling rate, or the
# optional non-interactive ACS_POLL_INTERVAL_SECONDS installer parameter.
acs_apply_polling_rate() {
  local value
  value="${ACS_POLL_INTERVAL_SECONDS:-$(acs_config_get poll_interval_seconds)}"
  if [[ ! "$value" =~ ^[0-9]+$ ]] || (( value < 5 || value > 3600 )); then
    msg "ACS_POLL_INTERVAL_SECONDS must be a whole number from 5 to 3600." >&2
    return 1
  fi
  acs_config_set "poll_interval_seconds" "$value"
  msg "Polling rate: every ${value} seconds."
}

# acs_configure_polling_rate - Prompt for how often the CLIs are checked,
# using the same prefilled typeable field as the other reconfigurable
# components. The value is ALWAYS in seconds (default 5); the range matches
# the poller's own validation (5-3600). Slow sources protect themselves: the
# Claude endpoint keeps its >=180s floor and tmux refreshes are rate-limited
# inside the poller regardless of this setting.
acs_configure_polling_rate() {
  local current value
  current="$(acs_config_get poll_interval_seconds)"
  while true; do
    value=""
    read -r -e -i "$current" \
      -p "Poll every N SECONDS (5-3600, default 5): " value </dev/tty || return 1
    if [[ "$value" =~ ^[0-9]+$ ]] && (( value >= 5 && value <= 3600 )); then
      acs_config_set "poll_interval_seconds" "$value"
      msg "Polling rate saved: every ${value} seconds (applies on the next tick, no restart needed)."
      return 0
    fi
    msg "Enter a whole number of seconds from 5 to 3600." >&2
  done
}

# acs_polling_rate_status - Menu-friendly current polling rate (in seconds).
acs_polling_rate_status() {
  printf 'every %s seconds\n' "$(acs_config_get poll_interval_seconds 2>/dev/null || echo 5)"
}

# ---------------------------------------------------------------------------
# tmux debug console component
# ---------------------------------------------------------------------------

# acs_install_tmux_console - Enable the background tmux console the poller
# maintains (one window per CLI). Requires tmux from linux_installations_setup.
acs_install_tmux_console() {
  if ! command -v tmux >/dev/null 2>&1; then
    msg "tmux is not installed (linux_installations_setup provides it); console stays enabled in config and activates once tmux exists."
  fi
  acs_config_set "tmux.enabled" "true"
  msg "tmux debug console enabled: attach with 'tmux attach -t $ACS_TMUX_SESSION'."
}

# acs_uninstall_tmux_console - Disable the console and kill its session.
acs_uninstall_tmux_console() {
  acs_config_set "tmux.enabled" "false"
  run_as_target tmux kill-session -t "$ACS_TMUX_SESSION" 2>/dev/null || true
  msg "tmux debug console disabled."
}

# acs_detect_tmux_console - Installed when the config has the console enabled.
acs_detect_tmux_console() {
  [ "$(acs_config_get tmux.enabled 2>/dev/null)" = "true" ]
}

# acs_restart_poller_service - Reload systemd and restart the poller when installed.
acs_restart_poller_service() {
  if [ ! -f "$TARGET_HOME/.config/systemd/user/$ACS_SERVICE_NAME" ]; then
    return 0
  fi
  if acs_systemctl_user daemon-reload && acs_systemctl_user restart "$ACS_SERVICE_NAME"; then
    msg "Poller service restarted ($ACS_SERVICE_NAME)."
    return 0
  fi
  msg "Could not restart $ACS_SERVICE_NAME; run: systemctl --user restart $ACS_SERVICE_NAME"
  return 1
}

# ---------------------------------------------------------------------------
# Startup service component
# ---------------------------------------------------------------------------

# acs_install_startup_service - Install and enable the systemd user service so
# polling starts at login and keeps running.
acs_install_startup_service() {
  local unit_dir="$TARGET_HOME/.config/systemd/user"
  run_as_target mkdir -p "$unit_dir"
  run_as_target cp "$SCRIPT_DIR/systemd/$ACS_SERVICE_NAME" "$unit_dir/$ACS_SERVICE_NAME"
  acs_log INFO "installed unit $unit_dir/$ACS_SERVICE_NAME"
  if acs_systemctl_user daemon-reload && \
     acs_systemctl_user enable --now "$ACS_SERVICE_NAME"; then
    acs_restart_poller_service || true
    msg "Poller service enabled and started ($ACS_SERVICE_NAME)."
  else
    msg "Poller service installed; enable it after login with: systemctl --user enable --now $ACS_SERVICE_NAME"
  fi
}

# acs_uninstall_startup_service - Stop and disable the poller service and
# remove its unit file.
acs_uninstall_startup_service() {
  acs_systemctl_user disable --now "$ACS_SERVICE_NAME" 2>/dev/null || true
  run_as_target rm -f "$TARGET_HOME/.config/systemd/user/$ACS_SERVICE_NAME"
  acs_systemctl_user daemon-reload 2>/dev/null || true
  msg "Poller service removed."
}

# acs_detect_startup_service - Installed when the unit file is present.
acs_detect_startup_service() {
  [ -f "$TARGET_HOME/.config/systemd/user/$ACS_SERVICE_NAME" ]
}

