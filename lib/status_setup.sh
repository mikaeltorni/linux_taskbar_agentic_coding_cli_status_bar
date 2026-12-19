#!/usr/bin/env bash
# status_setup.sh - Install functions for the agentic CLI status bar.
#
# Thin entry: resolves this file's own directory and sources the focused
# sibling modules that own each component group, so every function referenced
# by installer/components.sh keeps working unchanged. All functions are
# root-optional: everything lands under the target user's home and uses
# run_as_target when invoked via sudo from the master chain.

# shellcheck source=acs_bin.sh
source "$SCRIPT_DIR/lib/acs_bin.sh"

# ACS_LIB_DIR - directory holding this file and its sibling modules.
ACS_LIB_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

# shellcheck source=status_setup_core.sh
source "$ACS_LIB_DIR/status_setup_core.sh"
# shellcheck source=status_setup_cli_monitors.sh
source "$ACS_LIB_DIR/status_setup_cli_monitors.sh"
# shellcheck source=status_setup_opencode_go.sh
source "$ACS_LIB_DIR/status_setup_opencode_go.sh"
# shellcheck source=status_setup_openrouter.sh
source "$ACS_LIB_DIR/status_setup_openrouter.sh"
# shellcheck source=status_setup_cursor.sh
source "$ACS_LIB_DIR/status_setup_cursor.sh"
# shellcheck source=status_setup_poller.sh
source "$ACS_LIB_DIR/status_setup_poller.sh"
# shellcheck source=status_setup_taskbar.sh
source "$ACS_LIB_DIR/status_setup_taskbar.sh"
