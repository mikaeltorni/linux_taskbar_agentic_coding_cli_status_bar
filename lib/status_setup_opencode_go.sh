#!/usr/bin/env bash
# status_setup_opencode_go.sh - OpenCode Go monitoring component: plugin registration, credential config flow, and the opencode_go_monitor entry points.
#
# Sourced by lib/status_setup.sh (which resolves this file through its own
# BASH_SOURCE directory), so every component function below stays available
# to installer/components.sh exactly as before the module split.

# ---------------------------------------------------------------------------
# OpenCode Go monitoring component
# ---------------------------------------------------------------------------

# acs_opencode_config_path - Echo the OpenCode config file in the target home.
acs_opencode_config_path() {
  printf '%s/.config/opencode/opencode.json\n' "$TARGET_HOME"
}

# acs_opencode_go_usage_config_path - Echo the shared credential config file.
acs_opencode_go_usage_config_path() {
  printf '%s/.config/opencode/opencode-go-usage.json\n' "$TARGET_HOME"
}

# acs_register_opencode_go_plugin - Add opencode-go-usage to opencode.json.
acs_register_opencode_go_plugin() {
  local config_path
  config_path="$(acs_opencode_config_path)"
  run_as_target mkdir -p "$(dirname "$config_path")"
  acs_bin register-opencode-plugin "$config_path"
  msg "Registered opencode-go-usage in $config_path (OpenCode installs it on next startup)."
}

# acs_opencode_go_cookie_help - Print how to copy the auth cookie from a browser.
# The cookie is NOT in the page HTML or Styles panel; it lives under Application
# → Cookies while logged in at opencode.ai.
acs_opencode_go_cookie_help() {
  msg "OpenCode Go auth cookie — how to find it in Chrome or Firefox:"
  msg "  1. Log in at https://opencode.ai (open your workspace /go page)."
  msg "  2. Open DevTools: F12 or Ctrl+Shift+I."
  msg "  3. Open the Application tab (Chrome) or Storage tab (Firefox)."
  msg "  4. Left sidebar: Cookies → https://opencode.ai"
  msg "  5. In the table, find the row named auth (not in Elements or Styles)."
  msg "  6. Double-click the Value column and copy the full string (Fe26.2…)."
  msg "Searching the page HTML for fe26 will not work — use Application → Cookies."
}

# acs_write_opencode_go_config - Write workspace + cookie into the shared config.
acs_write_opencode_go_config() {
  local config_path="$1" workspace="$2" cookie="$3"
  run_as_target mkdir -p "$(dirname "$config_path")"
  acs_bin write-opencode-creds "$config_path" "$workspace" "$cookie"
}

# acs_opencode_go_config_valid - Return 0 when workspace + auth cookie are set.
# Query current native configuration without triggering installation.
# Parameters: $1 - credentials config path. Returns: native query status/output or one when unavailable.
acs_opencode_go_config_valid() {
  printf '$1=%s\n' "$1" >&2
  local rc
  acs_query opencode-creds-valid "$1" 2>/dev/null; rc=$?
  printf '%s\n' "$rc" >&2
  return "$rc"
}

# acs_opencode_go_credential_status - One-line credential summary for the menu.
acs_opencode_go_credential_status() {
  local config_path
  config_path="$(acs_opencode_go_usage_config_path)"
  if [ -n "${ACS_OPENCODE_GO_WORKSPACE_ID:-}" ] && [ -n "${ACS_OPENCODE_GO_AUTH_COOKIE:-}" ]; then
    printf 'creds from env'
    return 0
  fi
  if acs_opencode_go_config_valid "$config_path"; then
    printf 'creds in file'
    return 0
  fi
  printf 'creds missing (press →)'
}

# _acs_opencode_current_workspace_id CONFIG_PATH - Echo the workspace ID
# already stored in the shared credentials config, if any.
# Parameters: $1 - credentials config path. Returns: 0; prints empty when unset.
_acs_opencode_current_workspace_id() {
  if [ -f "$1" ]; then
    acs_bin opencode-workspace-id "$1" 2>/dev/null || true
  fi
}

# _acs_prompt_opencode_workspace_id CURRENT OUT_VAR - Prompt until a valid
# wrk_… workspace ID is entered, storing it in OUT_VAR.
# Parameters: $1 - prefill value; $2 - nameref receiving the workspace ID.
# Returns: 0 with OUT_VAR set, or 1 when the terminal read fails.
_acs_prompt_opencode_workspace_id() {
  local current="$1"
  local -n out_workspace="$2"
  msg "Workspace ID: copy wrk_… from your browser URL:"
  msg "  https://opencode.ai/workspace/WORKSPACE_ID/go"
  while true; do
    out_workspace=""
    read -r -e -i "$current" \
      -p "OpenCode Go workspace ID: " out_workspace </dev/tty || return 1
    if [[ "$out_workspace" =~ ^wrk_[a-zA-Z0-9]+$ ]]; then
      break
    fi
    msg "Enter a workspace ID like wrk_abc123 from your OpenCode workspace URL." >&2
  done
}

# _acs_prompt_opencode_cookie_choice OUT_VAR - Print the cookie-input menu and
# prompt until choice 1, 2, or 3 is selected.
# Parameters: $1 - nameref receiving the chosen option. Returns: 0 with the
# choice stored, or 1 when the terminal read fails.
_acs_prompt_opencode_cookie_choice() {
  local -n out_choice="$1"
  acs_opencode_go_cookie_help
  msg "Auth cookie input — pick one:"
  msg "  [1] Paste here (visible — recommended if your terminal accepts paste)"
  msg "  [2] Edit config file (recommended for long cookies)"
  msg "  [3] Read cookie from a text file (one line, no quotes)"
  while true; do
    out_choice=""
    read -r -p "Choice [1/2/3] (default 2): " out_choice </dev/tty || return 1
    case "${out_choice:-2}" in
      1|2|3) break ;;
      *) msg "Enter 1, 2, or 3." >&2 ;;
    esac
  done
}

# _acs_opencode_cookie_from_paste CONFIG_PATH WORKSPACE - Choice 1: read the
# cookie directly from an interactive paste.
# Parameters: $1 - credentials config path; $2 - validated workspace ID.
# Returns: 0 after writing the config, 1 on empty input or read failure.
_acs_opencode_cookie_from_paste() {
  local config_path="$1" workspace="$2" cookie
  msg "Paste the full auth cookie value (input is visible, not hidden):"
  read -r -p "auth cookie: " cookie </dev/tty || return 1
  if [ -z "$cookie" ]; then
    msg "Auth cookie cannot be empty." >&2
    return 1
  fi
  acs_write_opencode_go_config "$config_path" "$workspace" "$cookie"
}

# _acs_opencode_cookie_from_editor CONFIG_PATH WORKSPACE - Choice 2: write a
# template, optionally open it in the user's editor, then validate.
# Parameters: $1 - credentials config path; $2 - validated workspace ID.
# Returns: 0 after the config validates, 1 on skip, invalid, or read failure.
_acs_opencode_cookie_from_editor() {
  local config_path="$1" workspace="$2" choice editor
  acs_write_opencode_go_config "$config_path" "$workspace" "PASTE_YOUR_AUTH_COOKIE_HERE"
  msg "Config template written to $config_path"
  msg "  1. Open that file in your editor."
  msg "  2. Replace PASTE_YOUR_AUTH_COOKIE_HERE with the auth cookie Value."
  msg "  3. Save the file and return here."
  editor="${EDITOR:-${VISUAL:-nano}}"
  read -r -p "Open in $editor now? [Y/n]: " choice </dev/tty || return 1
  case "${choice:-Y}" in
    [Yy]|"")
      run_as_target "$editor" "$config_path" </dev/tty || true
      ;;
  esac
  read -r -p "Press Enter when authCookie is saved (or type skip): " choice </dev/tty || return 1
  if [ "$choice" = "skip" ]; then
    msg "Skipped auth cookie; edit $config_path later." >&2
    return 1
  fi
  if ! acs_opencode_go_config_valid "$config_path"; then
    msg "authCookie still missing or invalid in $config_path." >&2
    return 1
  fi
  run_as_target chmod 600 "$config_path"
}

# _acs_prompt_opencode_cookie_file OUT_VAR - Ask for the cookie file path.
# Parameters: $1 - nameref receiving the file path. Returns: 0 with the path
# stored, or 1 when the terminal read fails.
_acs_prompt_opencode_cookie_file() {
  local -n out_cookie_file="$1"
  read -r -p "Path to file containing the auth cookie: " out_cookie_file </dev/tty || return 1
}

# _acs_opencode_cookie_from_file CONFIG_PATH WORKSPACE COOKIE_FILE - Choice 3:
# read the cookie from a one-line text file.
# Parameters: $1 - credentials config path; $2 - validated workspace ID;
# $3 - path to the cookie file. Returns: 0 after writing, 1 on any failure.
_acs_opencode_cookie_from_file() {
  local config_path="$1" workspace="$2" cookie_file="$3" cookie
  if [ ! -f "$cookie_file" ]; then
    msg "File not found: $cookie_file" >&2
    return 1
  fi
  cookie="$(tr -d '\r\n' <"$cookie_file")"
  if [ -z "$cookie" ]; then
    msg "Cookie file is empty." >&2
    return 1
  fi
  acs_write_opencode_go_config "$config_path" "$workspace" "$cookie"
}

# acs_configure_opencode_go_credentials - Prompt for workspace ID and auth
# cookie, writing them to the shared config file the collector reads.
# Parameters: none. Returns: 0 after saving, 1 on any prompt/write failure.
acs_configure_opencode_go_credentials() {
  local config_path workspace current choice cookie_file
  config_path="$(acs_opencode_go_usage_config_path)"
  current="$(_acs_opencode_current_workspace_id "$config_path")"
  _acs_prompt_opencode_workspace_id "$current" workspace || return 1
  _acs_prompt_opencode_cookie_choice choice || return 1
  case "$choice" in
    1) _acs_opencode_cookie_from_paste "$config_path" "$workspace" ;;
    2) _acs_opencode_cookie_from_editor "$config_path" "$workspace" ;;
    3)
      _acs_prompt_opencode_cookie_file cookie_file || return 1
      _acs_opencode_cookie_from_file "$config_path" "$workspace" "$cookie_file"
      ;;
  esac || return 1
  msg "OpenCode Go credentials saved to $config_path (mode 600)."
}
# credential setup when none are configured yet (including placeholder files).
acs_install_opencode_go() {
  local config_path cred_status update
  config_path="$(acs_opencode_go_usage_config_path)"
  _acs_enable_cli opencode_go
  acs_register_opencode_go_plugin
  if [ -n "${ACS_OPENCODE_GO_WORKSPACE_ID:-}" ] && [ -n "${ACS_OPENCODE_GO_AUTH_COOKIE:-}" ]; then
    return 0
  fi
  cred_status="$(acs_opencode_go_credential_status)"
  if ! acs_opencode_go_config_valid "$config_path"; then
    msg "OpenCode Go needs a workspace ID and auth cookie ($cred_status)."
    if [ -t 0 ]; then
      acs_configure_opencode_go_credentials || \
        msg "Skipped credential setup; select opencode_go_monitor and press → in the installer menu."
    else
      msg "Non-interactive install: set ACS_OPENCODE_GO_WORKSPACE_ID/ACS_OPENCODE_GO_AUTH_COOKIE or run: bash install.sh --configure-component opencode_go_monitor"
    fi
    return 0
  fi
  if [ -t 0 ]; then
    msg "OpenCode Go credentials: $cred_status."
    update=""
    read -r -p "Update credentials now? [y/N]: " update </dev/tty || return 0
    case "$update" in
      [Yy]*) acs_configure_opencode_go_credentials || return 1 ;;
    esac
  fi
}

acs_uninstall_opencode_go() { _acs_disable_cli opencode_go; }
acs_detect_opencode_go()    { _acs_detect_cli opencode_go; }

# acs_configure_opencode_go - Credentials and/or per-CLI monitoring options.
acs_configure_opencode_go() {
  local choice
  if [ ! -t 0 ]; then
    _acs_configure_cli opencode_go
    return $?
  fi
  msg "OpenCode Go configure — in the installer menu, highlight opencode_go_monitor and:"
  msg "  • press → (right arrow) to open this screen anytime"
  msg "  • or press space on an installed [✓] row, then Enter to re-run install"
  msg ""
  msg "What to configure?"
  msg "  [1] Credentials only (workspace ID + auth cookie)"
  msg "  [2] Monitoring options only (source + staleness)"
  msg "  [3] Both"
  while true; do
    choice=""
    read -r -p "Choice [1/2/3] (default 1): " choice </dev/tty || return 1
    case "${choice:-1}" in
      1|2|3) break ;;
      *) msg "Enter 1, 2, or 3." >&2 ;;
    esac
  done
  case "$choice" in
    1) acs_configure_opencode_go_credentials ;;
    2) _acs_configure_cli opencode_go ;;
    3)
      _acs_configure_cli opencode_go || return 1
      acs_configure_opencode_go_credentials || return 1
      ;;
    *)
      acs_configure_opencode_go_credentials
      ;;
  esac
}

acs_opencode_go_status() {
  local base cred
  base="$(_acs_cli_status opencode_go)"
  cred="$(acs_opencode_go_credential_status)"
  printf '%s, %s\n' "$base" "$cred"
}
