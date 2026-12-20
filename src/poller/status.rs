//! Status-file paths, staleness, and carry-over of previous readings.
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
use super::*;

pub const STATUS_FILE_NAME: &str = "status.json";

pub const PANE_DIR_NAME: &str = "panes";

pub const TMUX_REFRESH_MIN_INTERVAL_SECONDS: f64 = 60.0;

pub fn now_epoch() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

/// Return the aggregated status file path.
pub fn status_path(home: Option<&Path>) -> PathBuf {
    state_dir(home).join(STATUS_FILE_NAME)
}

pub fn is_stale(snapshot: &Value, stale_after: i64, now: f64) -> bool {
    let windows_empty = snapshot
        .get("windows")
        .and_then(Value::as_array)
        .map(|a| a.is_empty())
        .unwrap_or(true);
    let observed = snapshot.get("observed_at").and_then(Value::as_f64);
    if windows_empty || observed.is_none() {
        return true;
    }
    (now - observed.unwrap()) > stale_after as f64
}

/// Determine whether an enabled account has a current, parsed usage percentage.
/// Parameters: snapshot - poller reading with freshness and optional authentication state.
/// Returns: true only for usable live usage data.
pub fn has_verified_usage(snapshot: &Value) -> bool {
    println!("snapshot={snapshot}");
    let result = snapshot.get("enabled").and_then(Value::as_bool) != Some(false)
        && snapshot.get("authenticated").and_then(Value::as_bool) != Some(false)
        && snapshot.get("stale").and_then(Value::as_bool) != Some(true)
        && snapshot.get("error").map(Value::is_null).unwrap_or(true)
        && snapshot.get("observed_at").and_then(Value::as_f64).is_some_and(|value| value.is_finite() && value > 0.0)
        && snapshot.get("windows").and_then(Value::as_array).is_some_and(|windows| windows.iter().any(|window|
            window.get("used_percent").and_then(Value::as_f64).is_some_and(|value| value.is_finite() && (0.0..=100.0).contains(&value))));
    println!("{result}");
    result
}

pub fn carry_fresher_reading(snapshot: Value, last: Option<&Value>) -> Value {
    let Some(last) = last else {
        return snapshot;
    };
    if last
        .get("windows")
        .and_then(Value::as_array)
        .map(|a| a.is_empty())
        .unwrap_or(true)
    {
        return snapshot;
    }
    let last_obs = last
        .get("observed_at")
        .and_then(Value::as_f64)
        .unwrap_or(0.0);
    let snap_obs = snapshot
        .get("observed_at")
        .and_then(Value::as_f64)
        .unwrap_or(0.0);
    if last_obs <= snap_obs {
        return snapshot;
    }
    let mut carried = snapshot;
    for key in ["source", "observed_at", "windows"] {
        if let Some(value) = last.get(key) {
            carried[key] = value.clone();
        }
    }
    for key in ["resets_available", "resets_checked_at"] {
        if let Some(value) = last.get(key) {
            carried[key] = value.clone();
        }
    }
    if carried.get("plan").map(|p| p.is_null()).unwrap_or(true) {
        carried["plan"] = last.get("plan").cloned().unwrap_or(Value::Null);
    }
    carried
}

/// Return the previous snapshot only when it describes the same account.
///
/// Every non-Codex CLI is a single login, so its previous reading always
/// belongs to it. Codex can hold several ChatGPT logins, and the top-level
/// fields belong to the selected one; when the selection moved between ticks
/// the previous reading is another account's and carrying it would publish one
/// login's limits under another's name.
///
/// Args:
///     cli_id: Poller CLI id being collected.
///     snapshot: Snapshot built for this tick.
///     last: Previous tick's snapshot for the same CLI.
///
/// Returns:
///     `last` when it is safe to carry forward, otherwise None.
pub fn codex_same_account_last<'a>(
    cli_id: &str,
    snapshot: &Value,
    last: Option<&'a Value>,
) -> Option<&'a Value> {
    let last = last?;
    if cli_id != "codex" {
        return Some(last);
    }
    if snapshot.get("instances").is_none() {
        return Some(last);
    }
    let now_selected = snapshot.get("selected").and_then(Value::as_i64);
    let then_selected = last.get("selected").and_then(Value::as_i64);
    match (now_selected, then_selected) {
        (Some(now), Some(then)) if now != then => {
            logging::info(format!(
                "codex selection moved {then} -> {now}; not carrying the previous account's reading"
            ));
            None
        }
        _ => Some(last),
    }
}

pub fn carry_codex_reset_metadata(snapshot: Value, last: Option<&Value>) -> Value {
    carry_reset_metadata(snapshot, last)
}

pub fn carry_window_resets(snapshot: Value, fallbacks: &[&Value]) -> Value {
    let Some(windows) = snapshot.get("windows").and_then(Value::as_array) else {
        return snapshot;
    };
    if windows.is_empty() {
        return snapshot;
    }
    let mut known: HashMap<String, Value> = HashMap::new();
    for source in fallbacks {
        if let Some(list) = source.get("windows").and_then(Value::as_array) {
            for window in list {
                if let Some(label) = window.get("label").and_then(Value::as_str) {
                    if let Some(reset) = window.get("resets_at") {
                        if !reset.is_null() && !known.contains_key(label) {
                            known.insert(label.to_string(), reset.clone());
                        }
                    }
                }
            }
        }
    }
    let mut filled = Vec::new();
    let mut changed = false;
    for window in windows {
        let mut window = window.clone();
        if window.get("resets_at").map(|v| v.is_null()).unwrap_or(true) {
            if let Some(label) = window.get("label").and_then(Value::as_str) {
                if let Some(reset) = known.get(label) {
                    window["resets_at"] = reset.clone();
                    changed = true;
                }
            }
        }
        filled.push(window);
    }
    if !changed {
        return snapshot;
    }
    let mut out = snapshot;
    out["windows"] = Value::Array(filled);
    out
}

pub fn load_pane_capture(home: &Path, cli_id: &str) -> (Option<String>, Option<f64>) {
    let pane = state_dir(Some(home))
        .join(PANE_DIR_NAME)
        .join(format!("{cli_id}.txt"));
    match pane.metadata() {
        Ok(meta) => {
            let text = fs::read_to_string(&pane).ok();
            let mtime = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs_f64());
            (text, mtime)
        }
        Err(_) => (None, None),
    }
}

pub fn save_pane_capture(home: &Path, cli_id: &str, text: &str) {
    let pane_dir = state_dir(Some(home)).join(PANE_DIR_NAME);
    if let Err(exc) = fs::create_dir_all(&pane_dir) {
        logging::warn(format!("cannot save pane capture for {cli_id}: {exc}"));
        return;
    }
    let target = pane_dir.join(format!("{cli_id}.txt"));
    let temporary = pane_dir.join(format!(".{cli_id}.txt.tmp"));
    if let Err(exc) = fs::write(&temporary, text) {
        logging::warn(format!("cannot save pane capture for {cli_id}: {exc}"));
        return;
    }
    if let Err(exc) = fs::rename(&temporary, &target) {
        logging::warn(format!("cannot save pane capture for {cli_id}: {exc}"));
    }
}

/// Largest L1 gap (used-percent points) still treated as the same Codex account.
pub const CODEX_PANE_MATCH_MAX: f64 = 15.0;

pub fn write_status(status: &Value, home: &Path) {
    let target = status_path(Some(home));
    if let Some(parent) = target.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp = target.with_extension("tmp");
    if let Ok(mut text) = serde_json::to_string_pretty(status) {
        text.push('\n');
        if fs::write(&tmp, text).is_ok() {
            let _ = fs::rename(&tmp, &target);
            logging::debug(format!("status written to {}", target.display()));
        }
    }
}

/// Load the last status snapshot so restart-only metadata survives.
pub fn load_previous_status(home: &Path) -> Option<Value> {
    let target = status_path(Some(home));
    match fs::read_to_string(&target) {
        Ok(text) => match serde_json::from_str::<Value>(&text) {
            Ok(previous)
                if previous.is_object()
                    && previous.get("clis").map(Value::is_object).unwrap_or(false) =>
            {
                logging::info(format!(
                    "reloaded previous status from {}",
                    target.display()
                ));
                Some(previous)
            }
            Ok(_) => {
                logging::warn(format!(
                    "ignoring invalid previous status shape in {}",
                    target.display()
                ));
                None
            }
            Err(exc) => {
                logging::warn(format!(
                    "cannot reload previous status from {}: {exc}",
                    target.display()
                ));
                None
            }
        },
        Err(exc) if exc.kind() == std::io::ErrorKind::NotFound => None,
        Err(exc) => {
            logging::warn(format!(
                "cannot reload previous status from {}: {exc}",
                target.display()
            ));
            None
        }
    }
}

/// Return seconds remaining until a start-to-start polling deadline.
pub fn next_tick_delay(started_at: f64, interval: i64, now: f64) -> f64 {
    (started_at + interval as f64 - now).max(0.0)
}

/// Detect a transition from an expired window to an ambiguous full window.
/// Parameters: row - prior account metadata; fresh - latest timer windows; now - epoch seconds.
/// Returns: true when a short follow-up can establish whether the timer is sliding.
pub fn needs_codex_rollover_confirmation(row: &Value, fresh: &Value, now: f64) -> bool {
    eprintln!("row={row} fresh={fresh} now={now}");
    let result = row["timer_windows"].as_array().zip(fresh.as_array()).is_some_and(|(old, new)| {
        new.iter().any(|window| {
            window["used_percent"].as_f64() == Some(0.0)
                && window["resets_at"].as_f64().is_some_and(|reset| reset > now)
                && old.iter().any(|previous| {
                    previous["label"] == window["label"]
                        && previous["resets_at"].as_f64().is_some_and(|reset| reset <= now)
                })
        })
    });
    eprintln!("{result}");
    result
}

/// Attach verified timer observations to the corresponding Codex account only.
/// Parameters: snapshot - collected Codex accounts; records - per-home metadata results; home - user home; now - observation time.
/// Returns: the snapshot with fresh account-specific metadata.
pub fn attach_codex_timer_metadata(mut snapshot: Value, records: &HashMap<PathBuf, Option<Value>>, home: &Path, now: f64) -> Value {
    println!("snapshot={snapshot}, records={records:?}, home={home:?}, now={now}");
    let apply = |row: &mut Value, path: &Path| {
        if let Some(metadata) = records.get(path) {
            let windows = metadata.as_ref().and_then(|data| data.get("timer_windows")).cloned().unwrap_or(json!([]));
            let same_home = row["timer_home"].as_str().is_some_and(|home| Path::new(home) == path);
            row["timer_confirm_after"] = if same_home && needs_codex_rollover_confirmation(row, &windows, now) {
                json!(now + 5.0)
            } else {
                Value::Null
            };
            row["timer_windows"] = windows;
            row["timer_observed_at"] = if metadata.is_some() { json!(now) } else { Value::Null };
            row["timer_home"] = json!(path);
        }
        let observed = row["timer_observed_at"].as_f64().unwrap_or(0.0);
        if row["timer_home"].as_str().is_some_and(|value| Path::new(value) == path)
            && observed <= now && now - observed <= 120.0 {
            if let Some(windows) = row.get("timer_windows").and_then(Value::as_array).filter(|windows| !windows.is_empty()) {
                let mut combined = windows.clone();
                if let Some(previous) = row.get("windows").and_then(Value::as_array) {
                    combined.extend(previous.iter().filter(|window| !windows.iter().any(|fresh| fresh["label"] == window["label"])).cloned());
                }
                row["windows"] = Value::Array(combined);
                row["observed_at"] = json!(observed);
                row["source"] = json!("codex_metadata");
                row["error"] = Value::Null;
                row["stale"] = json!(false);
            }
        }
    };
    if let Some(rows) = snapshot.get_mut("instances").and_then(Value::as_array_mut) {
        for row in rows {
            if let Some(path) = row.get("home").and_then(Value::as_str).map(PathBuf::from) {
                apply(row, &path);
            }
        }
        let selected = snapshot["selected"].as_i64();
        if let Some(row) = snapshot["instances"].as_array().and_then(|rows| rows.iter().find(|row| row["id"].as_i64() == selected)).cloned() {
            for key in ["timer_windows", "timer_observed_at", "timer_home", "timer_confirm_after", "windows", "observed_at", "source", "error", "stale"] {
                if let Some(value) = row.get(key) { snapshot[key] = value.clone(); }
            }
        }
    } else {
        apply(&mut snapshot, &home.join(".codex"));
    }
    println!("{snapshot}");
    snapshot
}
