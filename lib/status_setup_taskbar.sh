#!/usr/bin/env bash
# status_setup_taskbar.sh - Optional taskbar extensions: the ACC model status bar deploy (copy list, search hotkey, harbor watcher) plus the vibe and antigravity monitor toggles.
#
# Sourced by lib/status_setup.sh (which resolves this file through its own
# BASH_SOURCE directory), so every component function below stays available
# to installer/components.sh exactly as before the module split.

# ---------------------------------------------------------------------------
# Optional component: Agent Command Center model status bar
# ---------------------------------------------------------------------------
# acc-model-status@local is a standalone GNOME Shell extension, deliberately
# kept out of install_agentic_status_core so users who only want the rate-limit
# indicator never get it. It renders the model_status_bar.json document that the
# Agent Command Center monitor publishes; this repo ships no poller for it.

# The deployment copy list for the model status bar extension. Every provider
# icon must be listed: tests/deploy.rs asserts this array matches the files
# on disk, so a new provider mark can never ship half-installed.
ACS_MODEL_STATUS_FILES=(
  "acc_button.js"
  "acc_button_confirm.js"
  "acc_button_hover.js"
  "acc_button_panel.js"
  "acc_button_progress.js"
  "acc_button_rename.js"
  "acc_button_search.js"
  "acc_button_watch.js"
  "acc_completion.js"
  "acc_constants.js"
  "acc_format.js"
  "acc_guide.js"
  "acc_layout.js"
  "acc_panel_cell.js"
  "acc_payload.js"
  "acc_progress.js"
  "acc_separators.js"
  "acc_shortcuts.js"
  "acc_prompt_images.js"
  "acc_super_prompt.js"
  "acc_task_layer.js"
  "acc_trace.js"
  "acc_windows.js"
  "harbor.js"
  "extension.js"
  "metadata.json"
  "schemas/org.gnome.shell.extensions.acc-model-status.gschema.xml"
  "stylesheet.css"
  "icons/acc-provider-antigravity-symbolic.svg"
  "icons/acc-provider-api-symbolic.svg"
  "icons/acc-provider-claude-symbolic.svg"
  "icons/acc-provider-cline-symbolic.svg"
  "icons/acc-provider-codex-symbolic.svg"
  "icons/acc-provider-generic-symbolic.svg"
  "icons/acc-provider-grok-symbolic.svg"
  "icons/acc-provider-nvidia-symbolic.svg"
  "icons/acc-provider-opencode-symbolic.svg"
  "icons/acc-provider-openrouter-symbolic.svg"
  "icons/acc-provider-qwen-symbolic.svg"
  "icons/acc-provider-vibe-symbolic.svg"
  "icons/antigravity.svg"
  "icons/mistral.svg"
)

# acs_model_status_dir - Echo the installed extension directory in the target
# home. Returns: prints the absolute path.
acs_model_status_dir() {
  printf '%s\n' "$TARGET_HOME/.local/share/gnome-shell/extensions/$MODEL_STATUS_UUID"
}

# acs_configure_model_status_search_hotkey - Resolve the taskbar agent search
# bar hotkey and persist it on the extension's search-accelerator schema key.
# ACC_MODEL_STATUS_SEARCH_HOTKEY wins for automated/master runs; an interactive
# press-to-capture UI runs only when ISC_HOTKEY_INTERACTIVE=1 on a real TTY;
# otherwise the default super+shift+f applies. The --schemadir form targets the
# just-compiled installed schema so the key resolves before the Shell reloads.
# Parameters: $1 - installed extension directory holding schemas/.
# Returns: 0 always; a gsettings failure is reported but never aborts the deploy.
acs_configure_model_status_search_hotkey() {
  printf 'parameters=%s\n' "$1"
  local ext_dst="$1" search_accel
  if ! declare -F isc_capture_hotkey >/dev/null 2>&1; then
    msg "hotkey capture helper unavailable; keeping the schema default Super+Shift+F."
    printf 'None\n'
    return 0
  fi
  search_accel="$(isc_capture_hotkey "ACC_MODEL_STATUS_SEARCH_HOTKEY" "super+shift+f" \
    "open the taskbar agent search bar")"
  if [[ -z "$search_accel" ]]; then
    msg "No search hotkey captured; keeping the schema default Super+Shift+F."
    printf 'None\n'
    return 0
  fi
  if run_as_target gsettings --schemadir "$ext_dst/schemas" set \
      org.gnome.shell.extensions.acc-model-status search-accelerator \
      "['${search_accel//\'/\\\'}']" 2>/dev/null; then
    msg "Agent search bar hotkey set to $search_accel (org.gnome.shell.extensions.acc-model-status search-accelerator)."
  else
    run_as_target gsettings set org.gnome.shell.extensions.acc-model-status \
      search-accelerator "['${search_accel//\'/\\\'}']" 2>/dev/null || true
    msg "Agent search bar hotkey recorded as $search_accel; it applies once the extension schema is installed."
  fi
  printf 'None\n'
}

# acs_install_model_status_bar - Deploy and enable the model status bar
# extension. Idempotent: re-running refreshes the installed copies. Missing
# source files abort the component instead of installing a broken extension.
# Parameters: none.
# Returns: successful deployment status.
acs_install_model_status_bar() {
  printf 'parameters=none\n'
  local ext_dst file click_observer
  click_observer="$(bash "$SCRIPT_DIR/scripts/build_agentic_cli_status.sh" --bin acc-popup-clicks --print)" || {
    printf '1\n' >&2
    return 1
  }
  acs_install_harbor_watch
  ext_dst="$(acs_model_status_dir)"
  msg "Deploying model status bar extension $MODEL_STATUS_UUID"
  acs_log INFO "installing $MODEL_STATUS_UUID from $MODEL_STATUS_SRC"
  run_as_target mkdir -p "$ext_dst/icons" "$ext_dst/schemas"
  run_as_target install -m 0755 "$click_observer" "$ext_dst/acc-popup-clicks"
  for file in "${ACS_MODEL_STATUS_FILES[@]}"; do
    if [ ! -f "$MODEL_STATUS_SRC/$file" ]; then
      msg "Missing extension file $MODEL_STATUS_UUID/$file; aborting deploy." >&2
      acs_log ERROR "missing source file $MODEL_STATUS_SRC/$file"
      return 1
    fi
    run_as_target cp "$MODEL_STATUS_SRC/$file" "$ext_dst/$file"
  done
  if command -v glib-compile-schemas >/dev/null 2>&1; then
    run_as_target glib-compile-schemas "$ext_dst/schemas"
  else
    msg "glib-compile-schemas unavailable; model status keybinding may activate after package installation." >&2
  fi

  acs_configure_model_status_search_hotkey "$ext_dst"

  if run_as_target env XDG_RUNTIME_DIR="$RUNTIME_DIR" \
      DBUS_SESSION_BUS_ADDRESS="$USER_BUS" DISPLAY="$DISPLAY_VAL" \
      gnome-extensions enable "$MODEL_STATUS_UUID" 2>/dev/null; then
    msg "Model status bar enabled: $MODEL_STATUS_UUID"
  else
    msg "Could not enable $MODEL_STATUS_UUID now (no Shell session?); it activates on next login."
  fi
  msg "Model status bar deployed. New extension code loads after the next Shell reload/login."
  printf 'None\n'
}

# acs_uninstall_model_status_bar - Disable and remove the extension, leaving the
# Agent Command Center payload and the rate-limit indicator untouched.
# Parameters: none.
# Returns: successful removal status.
acs_uninstall_model_status_bar() {
  printf 'parameters=none\n'
  acs_systemctl_user disable --now harbor-taskbar.service
  run_as_target rm -f "$TARGET_HOME/.config/systemd/user/harbor-taskbar.service"
  run_as_target rm -f "$TARGET_HOME/.local/bin/harbor-taskbar"
  acs_systemctl_user daemon-reload
  run_as_target env XDG_RUNTIME_DIR="$RUNTIME_DIR" \
    DBUS_SESSION_BUS_ADDRESS="$USER_BUS" DISPLAY="$DISPLAY_VAL" \
    gnome-extensions disable "$MODEL_STATUS_UUID" 2>/dev/null || true
  run_as_target rm -rf "$(acs_model_status_dir)"
  acs_log INFO "removed $MODEL_STATUS_UUID"
  msg "Model status bar removed (takes effect after the next Shell reload/login)."
  printf 'None\n'
}

# acs_detect_model_status_bar - Installed when the extension's entry point is
# deployed in the target home.
acs_detect_model_status_bar() {
  [ -f "$(acs_model_status_dir)/extension.js" ]
}

# Install the independent Harbor watcher with the optional progress taskbar.
# Parameters: none.
# Returns: successful deployment status.
acs_install_harbor_watch() {
  printf 'parameters=none\n'
  local harbor_bin
  harbor_bin="$(bash "$SCRIPT_DIR/scripts/build_agentic_cli_status.sh" --bin harbor-taskbar --print)" || return 1
  run_as_target mkdir -p "$TARGET_HOME/.local/bin" "$TARGET_HOME/.config/systemd/user"
  run_as_target install -m 0755 "$harbor_bin" "$TARGET_HOME/.local/bin/harbor-taskbar"
  run_as_target install -m 0644 "$SCRIPT_DIR/systemd/harbor-taskbar.service" "$TARGET_HOME/.config/systemd/user/harbor-taskbar.service"
  acs_systemctl_user daemon-reload
  acs_systemctl_user enable --now harbor-taskbar.service
  acs_systemctl_user restart harbor-taskbar.service
  if [ ! -x "$TARGET_HOME/.local/bin/agent-tts" ]; then
    msg "Harbor progress is ready. Completion speech requires agent-tts from linux_codex_claude_code_tts_announcements (bash install.sh)."
  fi
  printf 'None\n'
}

# Enable the Vibe usage monitor.
# Parameters: none.
# Returns: config write status.
acs_install_vibe() {
  printf 'parameters=none\n' >&2
  local status=0
  _acs_enable_cli vibe || status=$?
  printf '%s\n' "$status" >&2
  return "$status"
}

# Disable the Vibe usage monitor.
# Parameters: none.
# Returns: config write status.
acs_uninstall_vibe() {
  printf 'parameters=none\n' >&2
  local status=0
  _acs_disable_cli vibe || status=$?
  printf '%s\n' "$status" >&2
  return "$status"
}

# Check whether Vibe usage monitoring is enabled.
# Parameters: none.
# Returns: monitor detection status.
acs_detect_vibe() {
  printf 'parameters=none\n' >&2
  local status=0
  _acs_detect_cli vibe || status=$?
  printf '%s\n' "$status" >&2
  return "$status"
}
# Enable the Antigravity usage monitor.
# Parameters: none.
# Returns: config write status.
acs_install_antigravity() {
  printf 'parameters=none\n' >&2
  local status=0
  _acs_enable_cli antigravity || status=$?
  printf '%s\n' "$status" >&2
  return "$status"
}

# Disable the Antigravity usage monitor.
# Parameters: none.
# Returns: config write status.
acs_uninstall_antigravity() {
  printf 'parameters=none\n' >&2
  local status=0
  _acs_disable_cli antigravity || status=$?
  printf '%s\n' "$status" >&2
  return "$status"
}

# Check whether Antigravity usage monitoring is enabled.
# Parameters: none.
# Returns: monitor detection status.
acs_detect_antigravity() {
  printf 'parameters=none\n' >&2
  local status=0
  _acs_detect_cli antigravity || status=$?
  printf '%s\n' "$status" >&2
  return "$status"
}
