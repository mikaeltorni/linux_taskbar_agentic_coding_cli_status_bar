//! Merging live tmux pane readings into CLI snapshots.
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

/// Copy the reset-metadata keys of a snapshot into a fresh object.
///
/// Parameters: snapshot - current CLI snapshot.
/// Returns: an object holding only the reset-metadata keys present in snapshot.
pub fn collect_prior_reset_metadata(snapshot: &Value) -> Value {
    let mut prior_reset_metadata = json!({});
    for key in [
        "resets_available",
        "resets_checked_at",
        "reset_probe_at",
        "timer_windows",
        "timer_observed_at",
        "timer_home",
        "timer_confirm_after",
    ] {
        if let Some(value) = snapshot.get(key) {
            prior_reset_metadata[key] = value.clone();
        }
    }
    prior_reset_metadata
}

/// Decide whether the captured pane should replace the headless snapshot.
///
/// Parameters: source_mode - configured source; cli_id - provider; snapshot -
///   headless snapshot; pane_is_newer - pane is newer than the snapshot;
///   stale_after - freshness interval; now - current time.
/// Returns: true when the pane reading should be applied.
pub fn pane_should_apply(
    source_mode: &str,
    cli_id: &str,
    snapshot: &Value,
    pane_is_newer: bool,
    stale_after: i64,
    now: f64,
) -> bool {
    source_mode == "tmux"
        || snapshot
            .get("windows")
            .and_then(Value::as_array)
            .map(|a| a.is_empty())
            .unwrap_or(true)
        || is_stale(snapshot, stale_after, now)
        || (cli_id == "codex" && source_mode == "auto" && pane_is_newer)
}

/// Return whether a parsed pane snapshot carries non-empty windows.
///
/// Parameters: pane_snapshot - parsed pane snapshot.
/// Returns: true when the pane has at least one window.
pub fn pane_has_windows(pane_snapshot: &Value) -> bool {
    pane_snapshot
        .get("windows")
        .and_then(Value::as_array)
        .map(|a| !a.is_empty())
        .unwrap_or(false)
}

/// Apply the pane's reset-credit counts onto the snapshot.
///
/// Parameters: snapshot - current snapshot; last - previous snapshot; pane_snapshot -
///   parsed pane; pane_observed_at - capture timestamp.
/// Returns: the snapshot with resets_available/resets_checked_at set.
pub fn apply_pane_reset_counts(
    mut snapshot: Value,
    last: Option<&Value>,
    pane_snapshot: &Value,
    pane_observed_at: f64,
) -> Value {
    let previous_count = last
        .and_then(|l| l.get("resets_available").and_then(Value::as_i64))
        .unwrap_or(0);
    let current_count = pane_snapshot
        .get("resets_available")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    // Zero is an authoritative reading. Removing it lets per-account
    // carry-forward restore the previously positive allowance.
    snapshot["resets_available"] = json!(current_count);
    snapshot["resets_checked_at"] = json!(pane_observed_at);
    if previous_count != current_count {
        logging::info(format!(
            "codex reset allowance changed from {previous_count} to {current_count}"
        ));
    }
    snapshot
}

/// Replace the headless snapshot with the parsed pane windows.
///
/// Parameters: snapshot - current snapshot; pane_snapshot - parsed pane;
///   cli_id - provider; source_mode - configured source; pane_is_newer - pane is
///   newer; metadata_read_started - reset metadata reads already started;
///   pane_has_reset_metadata - pane carries its own reset metadata;
///   prior_reset_metadata - reset metadata carried on the headless snapshot;
///   pane_observed_at - capture timestamp.
/// Returns: the snapshot with the pane reading applied.
#[allow(clippy::too_many_arguments)]
pub fn apply_pane_windows(
    snapshot: Value,
    pane_snapshot: &Value,
    cli_id: &str,
    source_mode: &str,
    pane_is_newer: bool,
    metadata_read_started: bool,
    pane_has_reset_metadata: bool,
    prior_reset_metadata: &Value,
    pane_observed_at: f64,
) -> Value {
    if cli_id == "codex"
        && source_mode == "auto"
        && snapshot
            .get("windows")
            .and_then(Value::as_array)
            .map(|a| !a.is_empty())
            .unwrap_or(false)
        && pane_is_newer
    {
        logging::debug("codex pane reading superseded rollout snapshot");
    }
    let mut pane_snapshot = pane_snapshot.clone();
    if metadata_read_started {
        // A legacy pane may still contain a count from before a reset was
        // redeemed. Once metadata reads start, only that source can set it.
        pane_snapshot
            .as_object_mut()
            .unwrap()
            .remove("resets_available");
    }
    pane_snapshot["plan"] = pane_snapshot
        .get("plan")
        .cloned()
        .filter(|p| !p.is_null())
        .or_else(|| snapshot.get("plan").cloned().filter(|p| !p.is_null()))
        .unwrap_or(Value::Null);
    pane_snapshot["observed_at"] = json!(pane_observed_at);
    // `/status` prints windows only. Dropping the rollout's credit state
    // here would hide a credit block behind a window countdown that will
    // not unblock the account.
    if let Some(credits) = snapshot.get("credits") {
        if !credits.is_null() {
            pane_snapshot["credits"] = credits.clone();
        }
    }
    if cli_id == "codex" && !pane_has_reset_metadata {
        if let Some(obj) = prior_reset_metadata.as_object() {
            for (key, value) in obj {
                pane_snapshot[key] = value.clone();
            }
        }
    }
    pane_snapshot
}

/// Merge an observed pane into its account snapshot.
/// Parameters: snapshot - current data; cli_id - provider; pane_text - captured status; pane_observed_at - capture time; source_mode - source preference; stale_after - freshness interval; last - previous snapshot; now - current time.
/// Returns: the merged snapshot.
pub fn merge_cli_pane(
    mut snapshot: Value,
    cli_id: &str,
    pane_text: &str,
    pane_observed_at: f64,
    source_mode: &str,
    stale_after: i64,
    last: Option<&Value>,
    now: f64,
) -> Value {
    print!("snapshot={snapshot}, cli_id={cli_id}, pane_text={pane_text}, pane_observed_at={pane_observed_at}, source_mode={source_mode}, stale_after={stale_after}, last={last:?}, now={now}");
    let pane_snapshot = parse_pane(cli_id, pane_text, Some(pane_observed_at));
    let metadata_read_started = cli_id == "codex" && snapshot.get("reset_probe_at").is_some();
    let pane_has_reset_metadata =
        !metadata_read_started && pane_snapshot.get("resets_available").is_some();
    let pane_is_newer = pane_observed_at
        >= snapshot
            .get("observed_at")
            .and_then(Value::as_f64)
            .unwrap_or(0.0);
    let prior_reset_metadata = collect_prior_reset_metadata(&snapshot);
    let use_pane = pane_should_apply(source_mode, cli_id, &snapshot, pane_is_newer, stale_after, now);
    let status_send_failed = cli_id == "codex" && codex_status_send_failed(pane_text);
    if status_send_failed {
        logging::debug(
            "codex pane /status send failed; keeping headless windows instead of leftover /status text",
        );
    }
    let pane_windows_ok = pane_has_windows(&pane_snapshot) && !status_send_failed;
    if pane_windows_ok && use_pane {
        snapshot = apply_pane_windows(
            snapshot,
            &pane_snapshot,
            cli_id,
            source_mode,
            pane_is_newer,
            metadata_read_started,
            pane_has_reset_metadata,
            &prior_reset_metadata,
            pane_observed_at,
        );
    }
    if cli_id == "codex" && pane_has_reset_metadata {
        snapshot = apply_pane_reset_counts(snapshot, last, &pane_snapshot, pane_observed_at);
    }
    snapshot["pane_checked_at"] = json!(pane_observed_at);
    print!("{snapshot}");
    snapshot
}
