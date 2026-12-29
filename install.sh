#!/usr/bin/env bash
# install.sh - Install the agentic coding CLI rate-limit status bar.
#
# Deploys the Rust poller binary (`~/.local/bin/agentic-cli-status`) and the
# agentic-cli-status@local GNOME Shell extension into the target user's home
# (root-optional; nothing needs sudo), then routes the selectable behavior
# through the shared installer component framework: per-CLI monitoring for
# Codex, Claude Code, and Grok CLI (each with reconfigurable source/staleness
# options), the polling rate, the background tmux debug console, and the login
# startup service. The poller only reads data the CLIs already store locally
# (or their billing metadata endpoint) and only ever types rate-limit slash
# commands into its tmux console, so monitoring never consumes plan limits.
#
# Usage:
#   bash install.sh                   # interactive component menu (TTY), else defaults
#   bash install.sh --default         # core + every default-on component, no prompts
#   bash install.sh --all             # core + every component, no prompts
#   bash install.sh --select a,b,c    # core + only the listed component ids
#   ACS_POLL_INTERVAL_SECONDS=10 bash install.sh --select polling_rate
#   bash install.sh --list-components # machine-readable component list (no deploy)
#   bash install.sh --help            # usage
#   sudo bash install.sh              # also supported (clean-install chain)

set -euo pipefail

TARGET_USER="${SUDO_USER:-$USER}"
TARGET_UID="$(id -u "$TARGET_USER")"
TARGET_HOME="$(getent passwd "$TARGET_USER" | cut -d: -f6)"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
RUNTIME_DIR="/run/user/$TARGET_UID"
USER_BUS="unix:path=${RUNTIME_DIR}/bus"
DISPLAY_VAL="${DISPLAY:-:0}"
# Optional, separately installable Agent Command Center model status bar. It is
# its own GNOME Shell extension so it can be enabled/disabled independently of
# the rate-limit indicator above (component: model_status_bar).
MODEL_STATUS_UUID="acc-model-status@local"
export TARGET_USER TARGET_UID TARGET_HOME SCRIPT_DIR RUNTIME_DIR USER_BUS \
  DISPLAY_VAL MODEL_STATUS_UUID

# ACS_ENV_VARS - repo-owned (or installer-written) environment variables that
# get an already-exists notice on mutating installer runs.
ACS_ENV_VARS="ACS_LOG_DIR ACS_INSTALL_LOG ACS_LOGGING_SH_LOADED ACS_FRAMEWORK_LOADED ACS_BIN ACS_QUERY_BIN ACS_RUST_IMAGE ACS_POLL_INTERVAL_SECONDS ACS_CRS_AUTH_COOKIE ACS_CRS_FETCH_INTERVAL_SECONDS ACS_CRS_SPENDING_URL ACS_OPENCODE_GO_WORKSPACE_ID ACS_OPENCODE_GO_AUTH_COOKIE ACC_TRACKER_STATE_DIR ACC_STATE_DIR ACC_SKIP_TRACKER OPENROUTER_MANAGEMENT_API_KEY"

# Hide credentials in notices.
# Parameters: $1 - variable name; $2 - its value.
# Returns: 0; prints the value, or <redacted> for keys and cookies.
acs_notice_value() {
  case "$1" in
    *KEY|*COOKIE) printf '<redacted>\n' ;;
    *) printf '%s\n' "$2" ;;
  esac
}

# acs_env_notice VAR - Print a notice when a repo-owned (or installer-written)
# environment variable is already present in the current (exported)
# environment, a shell rc file, or /etc/environment, so a silent override is
# never surprising. Sets ACS_ENV_FOUND=1 when anything was found.
acs_env_notice() {
  local var="$1" rc value
  value="$(printenv "$var" 2>/dev/null || true)"
  if [ -n "$value" ]; then
    printf 'Notice: %s already exists in the current environment (%s) - the installer will honor it\n' "$var" "$(acs_notice_value "$var" "$value")" >&2
    ACS_ENV_FOUND=1
  fi
  for rc in "$TARGET_HOME/.bashrc" "$TARGET_HOME/.profile" "$TARGET_HOME/.zshrc" /etc/environment; do
    if [ -f "$rc" ] && grep -qE "^[[:space:]]*(export[[:space:]]+)?$var=" "$rc"; then
      value="$(grep -E "^[[:space:]]*(export[[:space:]]+)?$var=" "$rc" | tail -n1 | cut -d= -f2-)"
      printf 'Notice: %s already exists in %s (%s) - the installer will keep/honor the environment value\n' "$var" "$rc" "$(acs_notice_value "$var" "$value")" >&2
      ACS_ENV_FOUND=1
    fi
  done
}

# acs_env_notice_all - Print already-exists notices for every repo-owned
# variable; when one is already present, also probe the systemd user
# environment once. Only called on mutating runs (after the read-only argument
# routing) so read-only queries stay side-effect free.
acs_env_notice_all() {
  local var value sysenv
  ACS_ENV_FOUND=0
  for var in $ACS_ENV_VARS; do
    acs_env_notice "$var"
  done
  if [ "$ACS_ENV_FOUND" -eq 1 ] && command -v systemctl >/dev/null 2>&1; then
    sysenv="$(systemctl --user show-environment 2>/dev/null || true)"
    for var in $ACS_ENV_VARS; do
      value="$(printf '%s\n' "$sysenv" | grep -E "^$var=" | tail -n1 | cut -d= -f2- || true)"
      if [ -n "$value" ]; then
        printf 'Notice: %s already exists in the systemd user environment (%s) - the installer will keep/honor it\n' "$var" "$(acs_notice_value "$var" "$value")" >&2
      fi
    done
  fi
}

source "$SCRIPT_DIR/lib/logging.sh"

# msg: Print a highlighted progress message to stdout and mirror it to the
# centralized installer log. Defined before the framework helpers load so this
# logging-aware version (not the framework's plain printf) is used throughout.
# Arguments: $* - the message text to display.
# Returns: 0 always.
msg() {
  printf "\n==> %s\n" "$*"
  acs_log INFO "$*"
}

# Load the shared framework from the maintained offline support package.
# Parameters: none.
# Returns: zero after activation; a failing command aborts setup.
load_component_framework() {
  # Load licensed, generated support without requiring a private checkout.
  [[ ${MT_STACK_VERBOSE:-0} != 1 ]] || printf 'parameters=none\n' >&2
  if [[ -n "${ACS_FRAMEWORK_LOADED:-}" ]]; then
    [[ ${MT_STACK_VERBOSE:-0} != 1 ]] || printf '0\n' >&2
    return 0
  fi
  ACS_FRAMEWORK_LOADED=1
  source "$SCRIPT_DIR/.installer-support/bootstrap.sh"
  isc_activate_components
  # Shared install-time helpers (run_as_target, need_cmd, …). They ship a plain
  # msg; redefine the logging-aware version afterwards so it wins repo-wide.
  isc_load_helpers
  # Print a component status message using this owner's diagnostics.
  # Parameters: positional arguments - message words.
  # Returns: zero after the message is displayed.
  msg() {
    [[ ${MT_STACK_VERBOSE:-0} != 1 ]] || printf 'parameters=%s\n' "$*" >&2
    printf "\n==> %s\n" "$*"
    acs_log INFO "$*"
    [[ ${MT_STACK_VERBOSE:-0} != 1 ]] || printf '0\n' >&2
  }
  [[ ${MT_STACK_VERBOSE:-0} != 1 ]] || printf '0\n' >&2
}

# Apply a prepared selection after acceptance, preserving core failure propagation.
# Parameters: $@ - already parsed installer arguments. Returns: zero on completion.
main() {
  [[ ${MT_STACK_VERBOSE:-0} != 1 ]] || printf 'arguments=%s\n' "$*" >&2
  isc_plan_install
  if [[ "$ISC_PLAN_ACTION" == cancel ]]; then [[ ${MT_STACK_VERBOSE:-0} != 1 ]] || printf '0\n' >&2; return 0; fi
  if [[ "$ISC_PLAN_ACTION" == install ]]; then
    msg "=== Agentic Coding CLI Status Bar Setup ==="
    install_agentic_status_core
  fi
  _isc_apply_plan "$ISC_ARGUMENT_ORIGIN"
  [[ ${MT_STACK_VERBOSE:-0} != 1 ]] || printf '0\n' >&2
  return 0
}

# Listing/help/configure must print only their own output and must not deploy
# the core (the master installer parses --list-components,
# --list-configurable-components, and --list-component-config-values).
#
# Route them through the framework's shared helper rather than a hand-maintained
# flag list: the local list omitted --list-configurable-components,
# --list-select-configure-components, --list-component-config-values, and
# --configure-component, so the master's _cs_repo_exposes_flag could not detect
# them and this repository's six nested configure screens (per-CLI monitors and
# the polling rate) were unreachable from the aggregate menu. The helper also
# matches the flag anywhere in argv, not just argv[1].
if [[ "${BASH_SOURCE[0]}" == "${0}" ]]; then
  load_component_framework
  source "$SCRIPT_DIR/lib/status_setup.sh"
  source "$SCRIPT_DIR/installer/components.sh"
  if isc_route_readonly_args "$@"; then exit $?; fi
  acs_env_notice_all
  main "$@"
fi
