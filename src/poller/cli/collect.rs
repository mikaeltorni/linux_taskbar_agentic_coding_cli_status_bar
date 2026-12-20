//! Top-level per-CLI collection orchestration.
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

/// Apply the carry-forward and bookkeeping tail of a CLI collection tick.
///
/// Parameters: snapshot - merged snapshot; headless_snapshot - headless
///   snapshot; account_last - same-account previous snapshot; endpoint_marks -
///   endpoint throttling marks; last_tmux_attempt - last tmux attempt; last -
///   previous snapshot; cli_id - provider; stale_after - freshness interval;
///   now - current time.
/// Returns: the finalized snapshot.
#[allow(clippy::too_many_arguments)]
pub fn finalize_cli_snapshot(
    mut snapshot: Value,
    headless_snapshot: &Value,
    account_last: Option<&Value>,
    endpoint_marks: &Value,
    last_tmux_attempt: Option<f64>,
    last: Option<&Value>,
    cli_id: &str,
    stale_after: i64,
    now: f64,
) -> Value {
    snapshot = carry_window_resets(
        snapshot,
        &[headless_snapshot, account_last.unwrap_or(&json!({}))],
    );
    if let Some(obj) = endpoint_marks.as_object() {
        for (key, value) in obj {
            snapshot[key] = value.clone();
        }
    }
    if let Some(attempt) = last_tmux_attempt {
        snapshot["tmux_attempt_at"] = json!(attempt);
    }
    if let Some(last) = last {
        if last.get("pane_checked_at").is_some() && snapshot.get("pane_checked_at").is_none() {
            snapshot["pane_checked_at"] = last["pane_checked_at"].clone();
        }
    }
    snapshot["stale"] = json!(is_stale(&snapshot, stale_after, now));
    if cli_id == "codex" {
        snapshot = promote_codex_selected_instance(snapshot);
    }
    snapshot
}

/// Build the headless CLI snapshot and carry the same-account reading forward.
///
/// Parameters: cli_id - provider; cli_config - CLI config; headless_snapshot -
///   precomputed snapshot; home - account home; last - previous snapshot; now -
///   current time; hooks - test/production hooks.
/// Returns: the carried snapshot, its same-account previous reading, and the
///   headless snapshot copy used for later carry-forward.
pub fn prepare_cli_snapshot<'a>(
    cli_id: &str,
    cli_config: &Value,
    headless_snapshot: Option<Value>,
    home: &Path,
    last: Option<&'a Value>,
    now: f64,
    hooks: &PollHooks,
) -> (Value, Option<&'a Value>, Value) {
    let source_mode = cli_config
        .get("source")
        .and_then(Value::as_str)
        .unwrap_or("auto");
    let mut snapshot = collect_cli_headless_snapshot(
        cli_id,
        source_mode,
        headless_snapshot,
        home,
        last,
        cli_config,
        now,
        hooks,
    );
    // Carrying a previous reading forward is only ever valid inside one
    // account. The top-level Codex snapshot is a projection of whichever
    // instance ACC has selected, so once `caN` moves the selection the previous
    // tick describes a *different* ChatGPT login and must not be carried onto
    // the new one.
    let account_last = if matches!(cli_id, "vibe" | "antigravity") {
        None
    } else {
        codex_same_account_last(cli_id, &snapshot, last)
    };
    snapshot = carry_fresher_reading(snapshot, account_last);
    if cli_id == "codex" {
        snapshot = carry_codex_reset_metadata(snapshot, account_last);
    }
    let headless_snapshot = snapshot.clone();
    (snapshot, account_last, headless_snapshot)
}

pub fn collect_cli(
    cli_id: &str,
    cli_config: &Value,
    tmux_config: &Value,
    home: &Path,
    last: Option<&Value>,
    now: f64,
    tmux_refresh_request: Option<&dyn Fn(&str, &str, &str) -> bool>,
    headless_snapshot: Option<Value>,
    hooks: &PollHooks,
) -> Value {
    if cli_id == "grok" {
        return collect_grok_cli(
            cli_config,
            tmux_config,
            home,
            last,
            now,
            tmux_refresh_request,
            hooks,
        );
    }
    let (mut snapshot, account_last, headless_snapshot) =
        prepare_cli_snapshot(cli_id, cli_config, headless_snapshot, home, last, now, hooks);
    let source_mode = cli_config
        .get("source")
        .and_then(Value::as_str)
        .unwrap_or("auto");
    let stale_after = cli_config
        .get("stale_after_seconds")
        .and_then(Value::as_i64)
        .unwrap_or(1800);
    let mut last_tmux_attempt = last.and_then(|l| l.get("tmux_attempt_at").and_then(Value::as_f64));
    let tmux_wanted = console_tmux_plan(cli_id, home, tmux_config, &snapshot, source_mode, stale_after, now, last_tmux_attempt);
    let endpoint_marks = collect_endpoint_marks(&snapshot);
    let session = tmux_session(tmux_config);
    let tmux_enabled = tmux_enabled(tmux_config);
    // Every CLI owns one console window, and Codex owns one per ACC account,
    // so an idle login keeps reporting its own limits instead of waiting for
    // the selected account's window to be pointed at it.
    let (merged, attempt) = refresh_all_consoles(
        snapshot,
        cli_id,
        home,
        session,
        source_mode,
        tmux_enabled,
        tmux_wanted,
        tmux_refresh_request,
        stale_after,
        last,
        now,
        hooks,
    );
    snapshot = merged;
    if attempt.is_some() {
        last_tmux_attempt = attempt;
    }
    finalize_cli_snapshot(
        snapshot,
        &headless_snapshot,
        account_last,
        &endpoint_marks,
        last_tmux_attempt,
        last,
        cli_id,
        stale_after,
        now,
    )
}
