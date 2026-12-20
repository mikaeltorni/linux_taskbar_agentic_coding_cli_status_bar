//! Headless (non-tmux) per-CLI collectors.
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

/// Read a numeric fetch/endpoint interval from a CLI config object.
///
/// Parameters: cli_config - CLI config object; key - interval field name.
/// Returns: the interval as f64, or None when absent.
pub fn headless_fetch_interval(cli_config: &Value, key: &str) -> Option<f64> {
    cli_config
        .get(key)
        .and_then(Value::as_f64)
        .or_else(|| cli_config.get(key).and_then(Value::as_i64).map(|v| v as f64))
}

/// Collect the Claude Code headless snapshot with its endpoint interval and hooks.
///
/// Parameters: home - account home; last - previous snapshot; cli_config - CLI
///   config; now - current time; hooks - test/production hooks.
/// Returns: the collected Claude Code snapshot.
pub fn collect_claude_headless(
    home: &Path,
    last: Option<&Value>,
    cli_config: &Value,
    now: f64,
    hooks: &PollHooks,
) -> Value {
    collect_claude(
        home,
        last,
        Some(now),
        headless_fetch_interval(cli_config, "endpoint_min_interval_seconds"),
        hooks.http.as_deref(),
        hooks.refresh_http.as_deref(),
        hooks
            .claude_running
            .as_ref()
            .map(|f| f.as_ref() as &dyn Fn() -> bool),
    )
}

pub fn collect_headless(
    cli_id: &str,
    home: &Path,
    last: Option<&Value>,
    cli_config: &Value,
    now: f64,
    hooks: &PollHooks,
) -> Value {
    match cli_id {
        "codex" => collect_codex_accounts(home, Some(now), last),
        "claude_code" => collect_claude_headless(home, last, cli_config, now, hooks),
        "grok" => collect_grok(home),
        "opencode_go" => collect_opencode_go(
            home,
            last,
            Some(now),
            headless_fetch_interval(cli_config, "fetch_min_interval_seconds"),
            hooks.http.as_deref(),
        ),
        "opencode_free" => collect_opencode_free(
            home,
            last,
            Some(now),
            config_seconds(cli_config, "read_min_interval_seconds"),
        ),
        "openrouter" => collect_openrouter(
            home,
            last,
            Some(now),
            headless_fetch_interval(cli_config, "fetch_min_interval_seconds"),
            cli_config.get("model_slug").and_then(Value::as_str),
            cli_config.get("daily_limit").and_then(Value::as_i64),
            hooks.openrouter_fetch.clone(),
        ),
        "antigravity" => collect_antigravity(home, last, now),
        "vibe" => collect_vibe(home, last, now),
        "cursor" => collect_cursor(
            home,
            last,
            Some(now),
            headless_fetch_interval(cli_config, "fetch_min_interval_seconds"),
            hooks.http.as_deref(),
        ),
        CODEX_RESET_FORECAST_JOB_ID => collect_codex_reset_forecast(
            last,
            Some(now),
            config_seconds(cli_config, "fetch_min_interval_seconds"),
            cli_config.get("horizon").and_then(Value::as_str),
            cli_config.get("sites"),
            hooks.http.as_deref(),
        ),
        _ => json!({"windows": []}),
    }
}

/// Collect the headless snapshot for a CLI unless one was supplied.
///
/// Parameters: cli_id - provider; source_mode - configured source;
///   headless_snapshot - precomputed snapshot; home - account home; last -
///   previous snapshot; cli_config - CLI config; now - current time; hooks -
///   test/production hooks.
/// Returns: the headless snapshot for the CLI.
pub fn collect_cli_headless_snapshot(
    cli_id: &str,
    source_mode: &str,
    headless_snapshot: Option<Value>,
    home: &Path,
    last: Option<&Value>,
    cli_config: &Value,
    now: f64,
    hooks: &PollHooks,
) -> Value {
    let mut snapshot = json!({"windows": []});
    if source_mode == "auto" || source_mode == "headless" {
        snapshot = headless_snapshot
            .unwrap_or_else(|| collect_headless(cli_id, home, last, cli_config, now, hooks));
    }
    snapshot
}
