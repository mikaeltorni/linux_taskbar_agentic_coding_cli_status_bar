//! Polling daemon that aggregates agentic CLI rate limits into a status file.
#![allow(unused_imports)]

mod status;
mod daemon;
mod cli;
mod pane;
mod console;
mod forecast;
mod usage_history;
#[cfg(test)]
mod tests;

pub use status::{PANE_DIR_NAME, STATUS_FILE_NAME, TMUX_REFRESH_MIN_INTERVAL_SECONDS, load_previous_status, next_tick_delay, status_path};
pub use daemon::{CODEX_RESET_FORECAST_JOB_ID, HeadlessRefreshWorker, PollHooks, REMOTE_HEADLESS_CLI_IDS, REMOTE_HEADLESS_JOB_IDS, TmuxRefreshWorker, poll_once, run_daemon};
pub use cli::{resolve_grok_snapshot};
use status::{CODEX_PANE_MATCH_MAX, attach_codex_timer_metadata, carry_codex_reset_metadata, carry_fresher_reading, carry_window_resets, codex_same_account_last, has_verified_usage, is_stale, load_pane_capture, needs_codex_rollover_confirmation, now_epoch, save_pane_capture, write_status};
use daemon::{HeadlessJob, TmuxJob, install_stop_handler};
use cli::{collect_cli, collect_grok_cli, collect_headless, headless_fetch_interval, merge_cli_pane};
use pane::{apply_codex_live_pane, codex_instance_for_home, codex_pane_distance, config_seconds, match_codex_pane_instance, promote_codex_selected_instance, window_used_percents};
use console::{ConsoleTarget, codex_console_plan, console_home_of, console_pane_checked_at, console_targets, do_refresh_and_capture};
use usage_history::{FORECAST_HISTORY_MAX_AGE, FORECAST_HISTORY_MAX_SAMPLES, join_usage_history, parse_usage_history, retain_usage_history};
use forecast::{CLAUDE_FORECAST_READ_GRACE, claude_forecast_activity, forecast_claude_limits, FORECAST_ACTIVITY_MAX_AGE, FORECAST_CHANGE_RATIO, FORECAST_EWMA_ALPHA_CALM, FORECAST_EWMA_ALPHA_CHANGE, FORECAST_MIN_RECENT_INTERVALS, FORECAST_RESET_MATCH_TOLERANCE, FORECAST_SAMPLE_MAX_AGE, VIBE_FORECAST_SAMPLE_MAX_AGE, adaptive_burn_rate, antigravity_forecast_activity, codex_forecast_activity, forecast_account_limits, forecast_activity, forecast_antigravity_limits, forecast_codex_limits, forecast_vibe_limits, interval_rates, poll_codex_reset_forecast, same_reset_window, span_rate, vibe_forecast_activity};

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
