#!/usr/bin/env bash
# status_setup_core.sh - Core deploy: shared installer variables, binary/config helpers, and the unconditional poller + extension deploy.
#
# Sourced by lib/status_setup.sh (which resolves this file through its own
# BASH_SOURCE directory), so every component function below stays available
# to installer/components.sh exactly as before the module split.

ACS_BIN_INSTALL_REL=".local/bin/agentic-cli-status"
ACS_SERVICE_NAME="agentic-cli-status.service"
ACS_TMUX_SESSION="agentic-cli-status"

# acs_installed_bin - Echo the installed poller binary path in the target home.
acs_installed_bin() {
  printf '%s/%s\n' "$TARGET_HOME" "$ACS_BIN_INSTALL_REL"
}

# acs_config_set KEY_PATH VALUE_JSON - Set one dotted config key (e.g.
# "clis.codex.enabled" true) through the Rust poller's validated config-set
# subcommand. Runs as the target user.
acs_config_set() {
  local key_path="$1" value_json="$2"
  acs_log INFO "config set $key_path=$value_json"
  acs_bin config-set "$key_path" "$value_json"
}

# acs_config_get KEY_PATH - Print one dotted config key's effective value.
# Query current native configuration without triggering installation.
# Parameters: $1 - config key path. Returns: native query status/output or one when unavailable.
acs_config_get() {
  printf '$1=%s\n' "$1" >&2
  local rc
  acs_query config-get "$1"; rc=$?
  printf '%s\n' "$rc" >&2
  return "$rc"
}

# acs_systemctl_user ARGS... - Run systemctl --user for the target user with
# the session bus, tolerating environments without a user manager (containers,
# CI) by reporting instead of failing the install.
acs_systemctl_user() {
  if ! run_as_target env XDG_RUNTIME_DIR="$RUNTIME_DIR" \
      DBUS_SESSION_BUS_ADDRESS="$USER_BUS" systemctl --user "$@"; then
    msg "systemctl --user $* failed (no user session bus?); run it manually after login." >&2
    return 1
  fi
}

# ---------------------------------------------------------------------------
# Core deploy (always runs): poller binary, extension, default config
# ---------------------------------------------------------------------------

# install_agentic_status_core - Deploy the Rust poller binary and the GNOME
# Shell extension, and seed the default config when none exists. Idempotent:
# re-running refreshes the installed copies without touching user settings.
install_agentic_status_core() {
  local dest ext_dst
  dest="$(acs_installed_bin)"
  ensure_acs_bin || {
    msg "Could not build agentic-cli-status; aborting deploy." >&2
    return 1
  }
  msg "Deploying agentic-cli-status poller to $dest"
  run_as_target mkdir -p "$(dirname "$dest")"
  run_as_target install -m 0755 "$ACS_BIN" "$dest"
  # The poller answers to the name crs, so the shorthand is a symlink to it.
  run_as_target ln -sfn "$(basename "$dest")" "$TARGET_HOME/.local/bin/crs"
  msg "Deploying crs setup shorthand to $TARGET_HOME/.local/bin/crs"
  # Drop leftover Python package/venv so they cannot be mistaken for the poller.
  run_as_target rm -rf "$TARGET_HOME/.local/share/agentic-cli-status/agentic_cli_status"
  run_as_target rm -rf "$TARGET_HOME/.local/share/agentic-cli-status/venv"

  ext_dst="$TARGET_HOME/.local/share/gnome-shell/extensions/$EXTENSION_UUID"
  msg "Deploying extension $EXTENSION_UUID"
  run_as_target mkdir -p "$ext_dst"
  # extension.js is a thin entry that imports its sibling modules, so every
  # top-level .js file in the extension source must be deployed with it.
  run_as_target cp "$EXTENSION_SRC"/*.js "$EXTENSION_SRC/metadata.json" \
    "$EXTENSION_SRC/stylesheet.css" "$ext_dst/"
  run_as_target cp "$SCRIPT_DIR/acc-model-status@local/icons/mistral.svg" "$ext_dst/"

  # Seed the default config only when absent so reinstalls never clobber the
  # user's tuned polling rate or per-CLI options.
  acs_bin config-init

  if run_as_target env XDG_RUNTIME_DIR="$RUNTIME_DIR" \
      DBUS_SESSION_BUS_ADDRESS="$USER_BUS" DISPLAY="$DISPLAY_VAL" \
      gnome-extensions enable "$EXTENSION_UUID" 2>/dev/null; then
    msg "Extension enabled: $EXTENSION_UUID"
  else
    msg "Could not enable $EXTENSION_UUID now (no Shell session?); it activates on next login."
  fi
  msg "Core deploy complete. New extension code loads after the next Shell reload/login."
}
