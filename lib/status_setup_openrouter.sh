#!/usr/bin/env bash
# status_setup_openrouter.sh - OpenRouter monitoring component: management-key import/prompt, model slug, and the openrouter_monitor entry points.
#
# Sourced by lib/status_setup.sh (which resolves this file through its own
# BASH_SOURCE directory), so every component function below stays available
# to installer/components.sh exactly as before the module split.

# ---------------------------------------------------------------------------
# OpenRouter monitoring component
# ---------------------------------------------------------------------------

# acs_openrouter_env_path - Echo the OpenRouter management-key .env file.
acs_openrouter_env_path() {
  printf '%s/.config/agentic-cli-status/.env\n' "$TARGET_HOME"
}

# acs_openrouter_key_configured - Return 0 when a management API key is present.
# Query current native configuration without triggering installation.
# Parameters: none. Returns: native query status/output or one when unavailable.
acs_openrouter_key_configured() {
  printf 'parameters=none\n' >&2
  local rc
  acs_query has-openrouter-key 2>/dev/null; rc=$?
  printf '%s\n' "$rc" >&2
  return "$rc"
}

# acs_write_openrouter_management_key - Persist OPENROUTER_MANAGEMENT_API_KEY.
# Before writing, check whether the variable already exists in the user's
# system (the target .env file loaded by the systemd unit, the current
# environment, shell rc files, /etc/environment, or the systemd user
# environment) and print a clear notice that the installer will overwrite it.
acs_write_openrouter_management_key() {
  local key="$1" env_path
  env_path="$(acs_openrouter_env_path)"
  if [ -z "$key" ]; then
    msg "OpenRouter management API key cannot be empty." >&2
    return 1
  fi
  local var=OPENROUTER_MANAGEMENT_API_KEY rc value found=0
  value="$(printenv "$var" 2>/dev/null || true)"
  if [ -n "$value" ]; then
    printf 'Notice: %s already exists in the current environment (%s) - the installer will overwrite the .env file value\n' "$var" "$value" >&2
    found=1
  fi
  if [ -f "$env_path" ] && grep -qE "^$var=" "$env_path"; then
    value="$(grep -E "^$var=" "$env_path" | tail -n1 | cut -d= -f2-)"
    printf 'Notice: %s already exists in %s (%s) - the installer will overwrite it\n' "$var" "$env_path" "$value" >&2
    found=1
  fi
  for rc in "$TARGET_HOME/.bashrc" "$TARGET_HOME/.profile" "$TARGET_HOME/.zshrc" /etc/environment; do
    if [ -f "$rc" ] && grep -qE "^[[:space:]]*(export[[:space:]]+)?$var=" "$rc"; then
      value="$(grep -E "^[[:space:]]*(export[[:space:]]+)?$var=" "$rc" | tail -n1 | cut -d= -f2-)"
      printf 'Notice: %s already exists in %s (%s) - the installer will keep the .env file value\n' "$var" "$rc" "$value" >&2
      found=1
    fi
  done
  if [ "$found" -eq 1 ] && command -v systemctl >/dev/null 2>&1; then
    if systemctl --user show-environment 2>/dev/null | grep -qE "^$var="; then
      value="$(systemctl --user show-environment 2>/dev/null | grep -E "^$var=" | tail -n1 | cut -d= -f2- || true)"
      printf 'Notice: %s already exists in the systemd user environment (%s) - the installer will keep the .env file value\n' "$var" "$value" >&2
    fi
  fi
  run_as_target mkdir -p "$(dirname "$env_path")"
  printf '%s=%s\n' "OPENROUTER_MANAGEMENT_API_KEY" "$key" | run_as_target tee "$env_path" >/dev/null
  run_as_target chmod 600 "$env_path"
  msg "OpenRouter management API key saved to $env_path (mode 600)."
}

# acs_import_openrouter_env_from_repo - Copy key from checkout .env when present.
acs_import_openrouter_env_from_repo() {
  local repo_env key
  repo_env="$SCRIPT_DIR/.env"
  if [ ! -f "$repo_env" ]; then
    return 1
  fi
  key="$(grep -E '^OPENROUTER_MANAGEMENT_API_KEY=' "$repo_env" | head -n1 | cut -d= -f2- | tr -d '\r' | sed -e 's/^["'\'']//' -e 's/["'\'']$//')"
  if [ -z "$key" ]; then
    return 1
  fi
  acs_write_openrouter_management_key "$key"
}

# acs_configure_openrouter_management_key - Prompt for or import the management key.
acs_configure_openrouter_management_key() {
  local key key_file env_path choice
  env_path="$(acs_openrouter_env_path)"
  if acs_import_openrouter_env_from_repo; then
    return 0
  fi
  if [ ! -t 0 ]; then
    msg "OpenRouter key setup requires an interactive terminal or a repo .env file." >&2
    return 1
  fi
  msg "OpenRouter management API key — create one at https://openrouter.ai/settings/management-keys"
  msg "Key input — pick one:"
  msg "  [1] Paste key here"
  msg "  [2] Read key from a text file (one line, no quotes)"
  while true; do
    choice=""
    read -r -p "Choice [1]: " choice </dev/tty || return 1
    case "${choice:-1}" in
      1)
        read -r -p "management API key: " key </dev/tty || return 1
        if [ -z "$key" ]; then
          msg "Key cannot be empty." >&2
          continue
        fi
        acs_write_openrouter_management_key "$key" || return 1
        return 0
        ;;
      2)
        read -r -p "Path to file containing the management API key: " key_file </dev/tty || return 1
        if [ ! -f "$key_file" ]; then
          msg "File not found: $key_file" >&2
          continue
        fi
        key="$(tr -d '\r\n' <"$key_file")"
        if [ -z "$key" ]; then
          msg "File is empty." >&2
          continue
        fi
        acs_write_openrouter_management_key "$key" || return 1
        return 0
        ;;
      *)
        msg "Enter 1 or 2." >&2
        ;;
    esac
  done
}

# acs_configure_openrouter_model - Prompt for the monitored model slug + limit.
acs_configure_openrouter_model() {
  local current_slug current_limit slug limit
  current_slug="$(acs_config_get clis.openrouter.model_slug 2>/dev/null || echo stealth/ox-alpha)"
  current_limit="$(acs_config_get clis.openrouter.daily_limit 2>/dev/null || echo 1000)"
  while true; do
    slug=""
    read -r -e -i "$current_slug" \
      -p "OpenRouter model slug to monitor (e.g. stealth/ox-alpha): " slug </dev/tty || return 1
    if [ -n "$slug" ]; then
      break
    fi
    msg "Model slug cannot be empty." >&2
  done
  while true; do
    limit=""
    read -r -e -i "$current_limit" \
      -p "Daily free-request limit for that model (default 1000): " limit </dev/tty || return 1
    if [[ "$limit" =~ ^[0-9]+$ ]] && (( limit >= 1 && limit <= 100000 )); then
      break
    fi
    msg "Enter a whole number from 1 to 100000." >&2
  done
  acs_config_set "clis.openrouter.model_slug" "\"$slug\""
  acs_config_set "clis.openrouter.daily_limit" "$limit"
  msg "OpenRouter model saved: $slug (daily limit $limit requests, UTC midnight reset)."
}

# acs_install_openrouter - Enable monitoring and import or prompt for the key.
acs_install_openrouter() {
  _acs_enable_cli openrouter
  if ! acs_openrouter_key_configured; then
    msg "OpenRouter headless monitoring needs a management API key."
    acs_import_openrouter_env_from_repo || true
    if ! acs_openrouter_key_configured; then
      if [ -t 0 ]; then
        acs_configure_openrouter_management_key || \
          msg "Skipped key setup; configure later via the installer menu."
      else
        msg "Non-interactive install: add OPENROUTER_MANAGEMENT_API_KEY to repo .env or configure later."
      fi
    fi
    if [ -t 0 ]; then
      acs_configure_openrouter_model || \
        msg "Skipped model slug setup; configure later via the installer menu."
    fi
  fi
  acs_restart_poller_service || true
}

acs_uninstall_openrouter() { _acs_disable_cli openrouter; }
acs_detect_openrouter()     { _acs_detect_cli openrouter; }

# Configure the OpenRouter monitor and refresh its poller.
# Parameters: none. Returns: zero after applying the configuration.
acs_configure_openrouter() {
  printf 'parameters=none\n' >&2
  local current_stale stale
  if [ ! -t 0 ]; then
    if acs_import_openrouter_env_from_repo; then
      :
    else
      msg "OpenRouter configure requires an interactive terminal or a repo .env file." >&2
      return 1
    fi
  fi
  current_stale="$(acs_config_get clis.openrouter.stale_after_seconds)"
  if [ -t 0 ]; then
    while true; do
      stale=""
      read -r -e -i "$current_stale" \
        -p "openrouter staleness threshold in seconds (>=60): " stale </dev/tty || return 1
      if [[ "$stale" =~ ^[0-9]+$ ]] && (( stale >= 60 )); then
        break
      fi
      msg "Enter a whole number of seconds, 60 or more." >&2
    done
    acs_config_set "clis.openrouter.stale_after_seconds" "$stale"
  fi
  acs_config_set "clis.openrouter.source" "\"headless\""
  if [ -t 0 ]; then
    acs_configure_openrouter_management_key || return 1
    acs_configure_openrouter_model || return 1
  fi
  acs_restart_poller_service || true
  msg "OpenRouter monitoring reconfigured: source=headless management key at $(acs_openrouter_env_path)."
  printf '0\n' >&2
  return 0
}

# acs_openrouter_status - Per-CLI summary plus key, model slug, and daily limit.
acs_openrouter_status() {
  local base slug limit key_state
  base="$(_acs_cli_status openrouter)"
  slug="$(acs_config_get clis.openrouter.model_slug 2>/dev/null || true)"
  limit="$(acs_config_get clis.openrouter.daily_limit 2>/dev/null || true)"
  if acs_openrouter_key_configured; then
    key_state="management key configured"
  else
    key_state="management key missing"
  fi
  if [ -n "$slug" ] && [ -n "$limit" ]; then
    printf '%s, %s, %s, limit %s/day UTC\n' "$base" "$key_state" "$slug" "$limit"
  else
    printf '%s, %s\n' "$base" "$key_state"
  fi
}
