#!/usr/bin/env bash
# status_setup.sh - The functions installer/components.sh names for the agentic
# CLI status bar.
#
# The installer framework calls shell functions, so each one here hands over to
# `agentic-cli-status setup` (src/setup). Two things stay in shell because they
# must work before a binary is built: detection, and removing files and units.
# Everything lands under the target user's home and uses run_as_target when
# invoked via sudo from the main chain.

# shellcheck source=lib/acs_bin.sh
source "$SCRIPT_DIR/lib/acs_bin.sh"

ACS_SERVICE_NAME="agentic-cli-status.service"

# Run one installer action, building the binary first when needed.
# Parameters: $@ - setup action and its arguments.
# Returns: the action's status.
acs_setup() {
  acs_bin setup --repo "$SCRIPT_DIR" "$@"
}

# Print one option summary without building anything.
# Parameters: $1 - summary shown while no usable binary exists; $@ - setup action.
# Returns: 0; the summary is on stdout.
acs_summary() {
  local fallback="$1" summary
  shift
  summary="$(acs_query setup --repo "$SCRIPT_DIR" "$@" 2>/dev/null)" || summary="$fallback"
  printf '%s\n' "$summary"
}

# Check whether one monitor is deployed and enabled.
# Parameters: $1 - monitor config identifier.
# Returns: 0 when enabled.
acs_detect_monitor() {
  [ -x "$TARGET_HOME/.local/bin/agentic-cli-status" ] || return 1
  [ "$(acs_query config-get "clis.$1.enabled" 2>/dev/null)" = "true" ]
}

# Run systemctl for the target user, tolerating a missing session bus.
# Parameters: $@ - systemctl arguments.
# Returns: 0 always; a failure is explained to the user.
acs_systemctl_user() {
  run_as_target env XDG_RUNTIME_DIR="$RUNTIME_DIR" \
    DBUS_SESSION_BUS_ADDRESS="$USER_BUS" systemctl --user "$@" || \
    msg "systemctl --user $* failed (no user session bus?); run it manually after login." >&2
}

# Deploy the poller, crs, the taskbar extension and the default config.
# Parameters: none.
# Returns: 0 when everything was deployed.
install_agentic_status_core() {
  ensure_acs_bin || {
    msg "Could not build agentic-cli-status; aborting deploy." >&2
    return 1
  }
  acs_setup core
}

# Monitors: each function forwards to the action it is named after.
# Parameters: none.
# Returns: the action's status.
acs_install_codex()         { acs_setup enable codex; }
acs_uninstall_codex()       { acs_setup disable codex; }
acs_detect_codex()          { acs_detect_monitor codex; }
acs_configure_codex()       { acs_setup configure codex; }
acs_codex_status()          { acs_summary "defaults" status codex; }

acs_install_claude_code()   { acs_setup enable claude_code; }
acs_uninstall_claude_code() { acs_setup disable claude_code; }
acs_detect_claude_code()    { acs_detect_monitor claude_code; }
acs_configure_claude_code() { acs_setup configure claude_code; }
acs_claude_code_status()    { acs_summary "defaults" status claude_code; }

acs_install_grok()          { acs_setup enable grok; }
acs_uninstall_grok()        { acs_setup disable grok; }
acs_detect_grok()           { acs_detect_monitor grok; }
acs_configure_grok()        { acs_setup configure grok; }
acs_grok_status()           { acs_summary "defaults" status grok; }

acs_install_opencode_go()   { acs_setup enable opencode_go; }
acs_uninstall_opencode_go() { acs_setup disable opencode_go; }
acs_detect_opencode_go()    { acs_detect_monitor opencode_go; }
acs_configure_opencode_go() { acs_setup configure opencode_go; }
acs_opencode_go_status()    { acs_summary "defaults, creds missing (press →)" status opencode_go; }

acs_install_openrouter()    { acs_setup enable openrouter; }
acs_uninstall_openrouter()  { acs_setup disable openrouter; }
acs_detect_openrouter()     { acs_detect_monitor openrouter; }
acs_configure_openrouter()  { acs_setup configure openrouter; }
acs_openrouter_status()     { acs_summary "defaults, management key missing" status openrouter; }

acs_install_cursor()        { acs_setup enable cursor; }
acs_uninstall_cursor()      { acs_setup disable cursor; }
acs_detect_cursor()         { acs_detect_monitor cursor; }
acs_configure_cursor()      { acs_setup configure cursor; }
acs_cursor_status()         { acs_summary "defaults, scrape 30s, cookie missing (crs setup)" status cursor; }

acs_install_vibe()          { acs_setup enable vibe; }
acs_uninstall_vibe()        { acs_setup disable vibe; }
acs_detect_vibe()           { acs_detect_monitor vibe; }

acs_install_antigravity()   { acs_setup enable antigravity; }
acs_uninstall_antigravity() { acs_setup disable antigravity; }
acs_detect_antigravity()    { acs_detect_monitor antigravity; }

# Poller: polling rate, tmux console and login service.
# Parameters: none.
# Returns: the action's status.
acs_apply_polling_rate()     { acs_setup apply-polling-rate; }
acs_configure_polling_rate() { acs_setup configure-polling-rate; }
acs_polling_rate_status()    { acs_summary "every 5 seconds" polling-rate-status; }

acs_install_tmux_console()   { acs_setup enable-tmux-console; }
acs_uninstall_tmux_console() { acs_setup disable-tmux-console; }
acs_detect_tmux_console() {
  [ "$(acs_query config-get tmux.enabled 2>/dev/null)" = "true" ]
}

acs_install_startup_service() { acs_setup startup-service; }
acs_detect_startup_service() {
  [ -f "$TARGET_HOME/.config/systemd/user/$ACS_SERVICE_NAME" ]
}

# Stop the poller service and remove its unit.
# Parameters: none.
# Returns: 0 when the unit is gone.
acs_uninstall_startup_service() {
  acs_systemctl_user disable --now "$ACS_SERVICE_NAME" 2>/dev/null
  run_as_target rm -f "$TARGET_HOME/.config/systemd/user/$ACS_SERVICE_NAME"
  acs_systemctl_user daemon-reload 2>/dev/null
  msg "Poller service removed."
}

# Print the installed model status extension directory.
# Parameters: none.
# Returns: 0; the path is on stdout.
acs_model_status_dir() {
  printf '%s\n' "$TARGET_HOME/.local/share/gnome-shell/extensions/$MODEL_STATUS_UUID"
}

# Build both taskbar helpers, settle the search hotkey and deploy. The hotkey
# prompt belongs to the installer framework, which is a shell library.
# Parameters: none.
# Returns: 0 when everything was deployed.
acs_install_model_status_bar() {
  local build="$SCRIPT_DIR/scripts/build_agentic_cli_status.sh" clicks harbor accelerator
  clicks="$(bash "$build" --bin acc-popup-clicks --print)" || return 1
  harbor="$(bash "$build" --bin harbor-taskbar --print)" || return 1
  accelerator="$(isc_capture_hotkey "ACC_MODEL_STATUS_SEARCH_HOTKEY" "super+shift+f" \
    "open the taskbar agent search bar")" || accelerator=""
  acs_setup model-status-bar --clicks-bin "$clicks" --harbor-bin "$harbor" \
    --search-accelerator "$accelerator"
}

acs_detect_model_status_bar() {
  [ -f "$(acs_model_status_dir)/extension.js" ]
}

# Remove the model status extension and the Harbor watcher.
# Parameters: none.
# Returns: 0 when the files are gone.
acs_uninstall_model_status_bar() {
  acs_systemctl_user disable --now harbor-taskbar.service
  run_as_target rm -f "$TARGET_HOME/.config/systemd/user/harbor-taskbar.service" \
    "$TARGET_HOME/.local/bin/harbor-taskbar"
  acs_systemctl_user daemon-reload
  run_as_target env XDG_RUNTIME_DIR="$RUNTIME_DIR" \
    DBUS_SESSION_BUS_ADDRESS="$USER_BUS" DISPLAY="$DISPLAY_VAL" \
    gnome-extensions disable "$MODEL_STATUS_UUID" 2>/dev/null || true
  run_as_target rm -rf "$(acs_model_status_dir)"
  acs_log INFO "removed $MODEL_STATUS_UUID"
  msg "Model status bar removed (takes effect after the next Shell reload/login)."
}
