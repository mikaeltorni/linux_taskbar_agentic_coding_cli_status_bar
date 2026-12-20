//! Codex live-pane matching and application onto collected status.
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

/// Read a seconds-valued config key that may be stored as an int or a float.
pub fn config_seconds(config: &Value, key: &str) -> Option<f64> {
    config.get(key).and_then(|value| {
        value
            .as_f64()
            .or_else(|| value.as_i64().map(|seconds| seconds as f64))
    })
}

pub fn window_used_percents(snapshot: &Value) -> Vec<(String, f64)> {
    snapshot
        .get("windows")
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter()
                .filter_map(|window| {
                    Some((
                        window.get("label")?.as_str()?.to_string(),
                        window.get("used_percent")?.as_f64()?,
                    ))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Distance between pane windows and one instance's headless reading.
///
/// Sums absolute used-percent gaps on labels both sides share. `None` means
/// there is no overlapping window to compare.
pub fn codex_pane_distance(instance: &Value, pane: &Value) -> Option<f64> {
    let pane_windows = window_used_percents(pane);
    if pane_windows.is_empty() {
        return None;
    }
    let instance_windows = window_used_percents(instance);
    let mut total = 0.0;
    let mut matched = 0;
    for (label, used) in &pane_windows {
        if let Some((_, other)) = instance_windows.iter().find(|(name, _)| name == label) {
            total += (used - other).abs();
            matched += 1;
        }
    }
    (matched > 0).then_some(total)
}

/// Return the ACC instance registered at `home`, if any.
///
/// Identity beats inference: when the debug console's `CODEX_HOME` names a
/// registered account, its `/status` capture belongs to that account with no
/// guessing, so two logins at similar usage can never be handed each other's
/// numbers.
///
/// Args:
///     snapshot: Combined Codex snapshot carrying the `instances` array.
///     home: `CODEX_HOME` read from the console pane process, if known.
///
/// Returns:
///     The matching instance id, or None when `home` is unknown or
///     unregistered.
pub fn codex_instance_for_home(snapshot: &Value, home: Option<&str>) -> Option<i64> {
    let home = Path::new(home?);
    snapshot
        .get("instances")?
        .as_array()?
        .iter()
        .find(|row| {
            row.get("home")
                .and_then(Value::as_str)
                .is_some_and(|registered| Path::new(registered) == home)
        })
        .and_then(|row| row.get("id").and_then(Value::as_i64))
}

/// Return the ACC instance whose usage matches a captured `/status` pane.
///
/// The debug console is a single Codex login (usually `~/.codex`). Applying
/// that pane to the last `caN` selection copies one account onto another.
pub fn match_codex_pane_instance(snapshot: &Value, pane: &Value) -> Option<i64> {
    let rows = snapshot.get("instances")?.as_array()?;
    if rows.len() == 1 {
        return rows[0].get("id").and_then(Value::as_i64);
    }
    let mut scored: Vec<(i64, f64)> = rows
        .iter()
        .filter_map(|row| {
            let id = row.get("id").and_then(Value::as_i64)?;
            Some((id, codex_pane_distance(row, pane)?))
        })
        .collect();
    scored.sort_by(|left, right| left.1.total_cmp(&right.1));
    let (best_id, best_dist) = scored.first()?;
    if *best_dist > CODEX_PANE_MATCH_MAX {
        return None;
    }
    if scored
        .get(1)
        .is_some_and(|(_, second)| *second - *best_dist < 5.0)
    {
        return None;
    }
    Some(*best_id)
}

/// Copy the selected instance's live fields onto the top-level Codex snapshot.
pub fn promote_codex_selected_instance(mut snapshot: Value) -> Value {
    let selected_id = snapshot
        .get("selected")
        .and_then(Value::as_i64)
        .unwrap_or(1);
    let Some(chosen) = snapshot
        .get("instances")
        .and_then(Value::as_array)
        .and_then(|rows| {
            rows.iter()
                .find(|row| row.get("id").and_then(Value::as_i64) == Some(selected_id))
                .cloned()
        })
    else {
        return snapshot;
    };
    for key in [
        "windows",
        "plan",
        "credits",
        "observed_at",
        "error",
        "source",
        "resets_available",
        "resets_checked_at",
        "stale",
    ] {
        if let Some(value) = chosen.get(key) {
            snapshot[key] = value.clone();
        }
    }
    snapshot
}

/// Merge a Codex `/status` pane into the instance it belongs to.
///
/// Extra registered logins keep their own headless readings. The compact bar
/// then shows the selected instance, not whichever login the debug console
/// happens to be.
pub fn apply_codex_live_pane(
    mut snapshot: Value,
    pane_text: &str,
    pane_observed_at: f64,
    source_mode: &str,
    stale_after: i64,
    last: Option<&Value>,
    now: f64,
    console_home: Option<&str>,
) -> Value {
    let selected_id = snapshot
        .get("selected")
        .and_then(Value::as_i64)
        .unwrap_or(1);
    let Some(owner_id) = resolve_pane_owner(&snapshot, console_home, pane_text, pane_observed_at, selected_id) else {
        snapshot["pane_checked_at"] = json!(pane_observed_at);
        return promote_codex_selected_instance(snapshot);
    };
    let console_owner = codex_instance_for_home(&snapshot, console_home);
    let Some(Value::Array(mut rows)) = snapshot.get("instances").cloned() else {
        return merge_cli_pane(
            snapshot,
            "codex",
            pane_text,
            pane_observed_at,
            source_mode,
            stale_after,
            last,
            now,
        );
    };
    let Some(index) = rows
        .iter()
        .position(|row| row.get("id").and_then(Value::as_i64) == Some(owner_id))
    else {
        snapshot["pane_checked_at"] = json!(pane_observed_at);
        return promote_codex_selected_instance(snapshot);
    };
    let owner = rows[index].clone();
    let mut base = strip_instance_identity(owner.clone());
    let instance_last = find_instance_last(last, owner_id);
    base = carry_reset_metadata(base, instance_last);
    // A capture whose account is known from the console process environment is
    // authoritative for that account, even when its percentages look older
    // than the rollout reading.
    let merge_mode = if console_owner.is_some() {
        "tmux"
    } else {
        source_mode
    };
    let merged = merge_cli_pane(
        base,
        "codex",
        pane_text,
        pane_observed_at,
        merge_mode,
        stale_after,
        instance_last.or(last),
        now,
    );
    copy_merged_into_row(&mut rows, index, &owner, &merged);
    snapshot["instances"] = Value::Array(rows);
    if let Some(value) = merged.get("pane_checked_at") {
        snapshot["pane_checked_at"] = value.clone();
    }
    promote_codex_selected_instance(snapshot)
}

/// Resolve which ACC instance a captured codex pane belongs to.
///
/// Parameters: snapshot - codex snapshot; console_home - console CODEX_HOME;
///   pane_text - captured pane text; pane_observed_at - capture time; selected_id -
///   currently selected instance id.
/// Returns: the owning instance id, or None when no instance matches.
fn resolve_pane_owner(
    snapshot: &Value,
    console_home: Option<&str>,
    pane_text: &str,
    pane_observed_at: f64,
    selected_id: i64,
) -> Option<i64> {
    let console_owner = codex_instance_for_home(snapshot, console_home);
    if let Some(owner_id) = console_owner {
        logging::debug(format!(
            "codex pane /status applied to instance {owner_id} (console CODEX_HOME={})",
            console_home.unwrap_or("unset")
        ));
        return Some(owner_id);
    }
    if let Some(home) = console_home {
        logging::warn(format!(
            "codex console CODEX_HOME={home} is not a registered ACC instance; falling back to usage matching"
        ));
    }
    let pane = parse_pane("codex", pane_text, Some(pane_observed_at));
    let Some(owner_id) = match_codex_pane_instance(snapshot, &pane) else {
        logging::warn(
            "codex pane /status did not match any ACC instance; keeping independent headless readings",
        );
        return None;
    };
    if owner_id != selected_id {
        logging::info(format!(
            "codex pane /status matched instance {owner_id}, not selected {selected_id}; leaving the selected account's limits unchanged"
        ));
    } else {
        logging::debug(format!(
            "codex pane /status matched selected instance {owner_id}"
        ));
    }
    Some(owner_id)
}

/// Remove the identity keys from an instance row copy used as merge base.
///
/// Parameters: owner - instance row clone.
/// Returns: the row without id/label/home/selected keys.
fn strip_instance_identity(mut owner: Value) -> Value {
    if let Some(map) = owner.as_object_mut() {
        for key in ["id", "label", "home", "selected"] {
            map.remove(key);
        }
    }
    owner
}

/// Find the previous snapshot entry of one instance.
///
/// Parameters: last - previous top-level snapshot; owner_id - instance id.
/// Returns: the instance's previous row, if present.
fn find_instance_last<'a>(last: Option<&'a Value>, owner_id: i64) -> Option<&'a Value> {
    last.and_then(|snapshot| {
        snapshot
            .get("instances")
            .and_then(Value::as_array)
            .and_then(|rows| {
                rows.iter()
                    .find(|row| row.get("id").and_then(Value::as_i64) == Some(owner_id))
            })
    })
}

/// Copy the merged pane keys and identity keys back into an instance row.
///
/// Parameters: rows - instance rows mutated in place; index - row index; owner -
///   original row; merged - merged pane snapshot.
/// Returns: none.
fn copy_merged_into_row(rows: &mut Vec<Value>, index: usize, owner: &Value, merged: &Value) {
    if let Some(target) = rows.get_mut(index) {
        for key in [
            "windows",
            "plan",
            "credits",
            "observed_at",
            "error",
            "source",
            "resets_available",
            "resets_checked_at",
            "stale",
            "pane_checked_at",
        ] {
            if let Some(value) = merged.get(key) {
                target[key] = value.clone();
            }
        }
        for key in ["id", "label", "home", "selected"] {
            if let Some(value) = owner.get(key) {
                target[key] = value.clone();
            }
        }
    }
}

