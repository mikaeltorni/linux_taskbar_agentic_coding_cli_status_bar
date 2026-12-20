//! Tmux session helpers shared by CLI collection.
#![allow(unused_imports)]
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use serde_json::{json, Value};
use crate::collectors::codex::refresh_codex_reset_counts;
use crate::collectors::codex_reset_credits::read_codex_rate_limit_metadata;
use crate::collectors::openrouter::OpenRouterFetch;
use crate::collectors::{
    codex_home_authenticated, codex_status_send_failed, collect_claude, collect_codex_accounts,
    collect_codex_reset_forecast, collect_cursor, collect_grok, collect_opencode_go,
    collect_antigravity, collect_opencode_free, collect_openrouter, collect_vibe, load_codex_account_registry, parse_pane, selected_codex_home,
};
use crate::config::{
    load_config, slash_command, state_dir, CLI_IDS, CODEX_RESET_FORECAST_STALE_AFTER_SECONDS,
};
use crate::http::HttpOpener;
use crate::logging;
use crate::snapshot::{carry_last_reading, carry_reset_metadata};
use crate::tmux::{
    codex_console_window, console_codex_home, ensure_console, real_sleep, refresh_and_capture,
    resolve_cli_binary, take_codex_console_refresh, tmux_available, tmux_console_cli_ids,
    CodexConsole, RealTmux, TmuxRunner,
};
use super::super::*;
use super::*;

/// Return the configured tmux session name.
///
/// Parameters: tmux_config - tmux config object.
/// Returns: the session name, defaulting to agentic-cli-status.
pub fn tmux_session(tmux_config: &Value) -> &str {
    tmux_config
        .get("session")
        .and_then(Value::as_str)
        .unwrap_or("agentic-cli-status")
}

/// Return whether tmux collection is enabled.
///
/// Parameters: tmux_config - tmux config object.
/// Returns: the enabled flag, defaulting to true.
pub fn tmux_enabled(tmux_config: &Value) -> bool {
    tmux_config
        .get("enabled")
        .and_then(Value::as_bool)
        .unwrap_or(true)
}
