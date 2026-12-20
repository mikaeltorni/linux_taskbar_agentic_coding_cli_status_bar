//! Codex account registry, instances, and per-account collection.
#![allow(unused_imports)]
use std::collections::{HashMap, HashSet};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use serde_json::{json, Value};
use super::super::util::{now_epoch, tail_lines, to_epoch, to_percent, TAIL_READ_BYTES};
use crate::logging;
use crate::snapshot::{carry_last_reading, carry_reset_metadata, snapshot, Window};
use crate::failover_click::{FailoverSchedule, FAILOVER_ON_5H_FIELD};
use super::*;

pub const CODEX_INSTANCES_FILE: &str = "codex-instances.json";

pub const CODEX_TRACKER_STATE_DIR: &str = "codex-agent-tracker";

/// Collect Codex rate limits from this account's newest observed rollout.
pub fn collect_codex(home: &Path, now: Option<f64>) -> Value {
    collect_codex_at(&home.join(".codex"), now)
}

/// Collect Codex rate limits from one isolated `CODEX_HOME`.
///
/// `codex_home` is the Codex directory itself (for example `~/.codex` or
/// `~/.codex-account-2`), not the user home.
pub fn collect_codex_at(codex_home: &Path, now: Option<f64>) -> Value {
    let now = now.unwrap_or_else(now_epoch);
    let sessions = codex_home.join("sessions");
    if !sessions.is_dir() {
        return snapshot(
            "codex_sessions",
            None,
            None,
            Vec::new(),
            Some(format!("no {}/sessions directory", codex_home.display())),
        );
    }
    let mut best: Option<Value> = None;
    for rollout in recent_rollouts(&sessions) {
        let observed = best
            .as_ref()
            .and_then(|snap| snap["observed_at"].as_f64())
            .unwrap_or(0.0);
        if file_mtime(&rollout) < observed {
            break;
        }
        // ACC can hard-link a resumed rollout into another CODEX_HOME. Its
        // inode then contains one login's events under multiple account names.
        let Ok(metadata) = rollout.symlink_metadata() else {
            continue;
        };
        if metadata.file_type().is_symlink() || metadata.nlink() > 1 {
            logging::debug(format!(
                "ignoring shared Codex rollout {}",
                rollout.display()
            ));
            continue;
        }
        if let Some(found) = codex_last_rate_limits(&rollout, now) {
            let found_at = found["observed_at"].as_f64().unwrap_or(0.0);
            if found_at > observed {
                best = Some(found);
            }
        }
    }
    if let Some(found) = best {
        return found;
    }
    snapshot(
        "codex_sessions",
        None,
        None,
        Vec::new(),
        Some("no rate_limits events found".into()),
    )
}

/// Return the ACC tracker state directory that owns `codex-instances.json`.
///
/// Matches Agent Command Center: `CODEX_AGENT_TRACKER_STATE_DIR`, then
/// `AGENT_COMMAND_CENTER_STATE_DIR`, then `~/.local/state/codex-agent-tracker`.
pub fn tracker_state_dir(home: &Path) -> PathBuf {
    if let Ok(dir) = std::env::var("CODEX_AGENT_TRACKER_STATE_DIR") {
        if !dir.is_empty() {
            return PathBuf::from(dir);
        }
    }
    if let Ok(dir) = std::env::var("AGENT_COMMAND_CENTER_STATE_DIR") {
        if !dir.is_empty() {
            return PathBuf::from(dir);
        }
    }
    if let Ok(xdg) = std::env::var("XDG_STATE_HOME") {
        if !xdg.is_empty() {
            return PathBuf::from(xdg).join(CODEX_TRACKER_STATE_DIR);
        }
    }
    home.join(".local")
        .join("state")
        .join(CODEX_TRACKER_STATE_DIR)
}

/// One ChatGPT Codex account instance from ACC's registry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodexAccountInstance {
    pub id: i64,
    pub home: PathBuf,
    pub label: String,
}

/// Return whether ``codex_home`` has finished ChatGPT login.
///
/// A missing ``auth.json`` means the home is still waiting on OAuth. The
/// poller must not start a ``codex`` TUI there: that TUI opens a browser
/// login every few seconds and keeps doing so after the dedicated ACC
/// login later writes this file.
pub fn codex_home_authenticated(codex_home: &Path) -> bool {
    let authenticated = codex_home.join("auth.json").is_file();
    if !authenticated {
        logging::debug(format!(
            "Codex home {} has no auth.json yet",
            codex_home.display()
        ));
    }
    authenticated
}

/// Load ACC Codex homes and the persisted selected instance id.
///
/// Missing or unreadable registries yield an empty list so the poller keeps
/// the historical single-home `~/.codex` path. `selected` defaults to 1.
pub fn load_codex_account_registry(home: &Path) -> (Vec<CodexAccountInstance>, i64) {
    let instances = load_codex_account_instances(home);
    let path = tracker_state_dir(home).join(CODEX_INSTANCES_FILE);
    let selected = std::fs::read_to_string(&path)
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .and_then(|parsed| parsed.get("selected").and_then(Value::as_i64))
        .unwrap_or(1);
    let selected = if instances.iter().any(|row| row.id == selected) {
        selected
    } else {
        instances.first().map(|row| row.id).unwrap_or(1)
    };
    (instances, selected)
}

/// Return the ACC-selected Codex home, or ``~/.codex`` when none is registered.
pub fn selected_codex_home(user_home: &Path) -> PathBuf {
    let (rows, selected) = load_codex_account_registry(user_home);
    rows.iter()
        .find(|row| row.id == selected)
        .map(|row| row.home.clone())
        .unwrap_or_else(|| user_home.join(".codex"))
}

/// Load extra ChatGPT Codex homes registered by Agent Command Center.
///
/// Missing or unreadable registries yield an empty list so the poller keeps
/// the historical single-home `~/.codex` path.
pub fn load_codex_account_instances(home: &Path) -> Vec<CodexAccountInstance> {
    let path = tracker_state_dir(home).join(CODEX_INSTANCES_FILE);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(exc) if exc.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
        Err(exc) => {
            logging::error(format!(
                "cannot read ACC Codex instance registry {}: {exc}",
                path.display()
            ));
            return Vec::new();
        }
    };
    let parsed: Value = match serde_json::from_str(&text) {
        Ok(value) => value,
        Err(exc) => {
            logging::error(format!(
                "invalid ACC Codex instance registry {}: {exc}",
                path.display()
            ));
            return Vec::new();
        }
    };
    let Some(rows) = parsed.get("instances").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut instances = Vec::new();
    for row in rows {
        let Some(id) = row.get("id").and_then(Value::as_i64) else {
            continue;
        };
        let Some(home_value) = row.get("home").and_then(Value::as_str) else {
            continue;
        };
        if home_value.is_empty() {
            continue;
        }
        let label = row
            .get("label")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        instances.push(CodexAccountInstance {
            id,
            home: PathBuf::from(home_value),
            label,
        });
    }
    instances.sort_by_key(|row| row.id);
    instances
}

/// Build an account-specific snapshot, preserving its reset and timer metadata.
/// Parameters: row - registered Codex account; collected - collected snapshot; selected_id - selected account identifier; failover_target - destination when this account's consoles have one scheduled (CX id int or badge tag string).
/// Returns: the account snapshot.
pub fn instance_snapshot(
    row: &CodexAccountInstance,
    collected: Value,
    selected_id: i64,
    failover_target: Option<&FailoverSchedule>,
) -> Value {
    println!("row_id={}, row_home={:?}, row_label={}, collected={collected}, selected_id={selected_id}, failover_target={failover_target:?}", row.id, row.home, row.label);
    let mut snap = json!({
        "id": row.id,
        "label": row.label,
        "home": row.home.to_string_lossy(),
        "selected": row.id == selected_id,
        "failover_target": failover_target.map(|schedule| &schedule.target),
        "failover_on_5h": failover_target.is_some_and(|schedule| schedule.on_5h),
        "source": collected.get("source").cloned().unwrap_or(Value::Null),
        "observed_at": collected.get("observed_at").cloned().unwrap_or(Value::Null),
        "plan": collected.get("plan").cloned().unwrap_or(Value::Null),
        "windows": collected.get("windows").cloned().unwrap_or(json!([])),
        "credits": collected.get("credits").cloned().unwrap_or(Value::Null),
        "error": collected.get("error").cloned().unwrap_or(Value::Null),
    });
    for key in [
        "resets_available",
        "resets_checked_at",
        "reset_probe_at",
        "timer_windows",
        "timer_observed_at",
        "timer_home",
        "timer_confirm_after",
    ] {
        if let Some(value) = collected.get(key) {
            snap[key] = value.clone();
        }
    }
    println!("{snap}");
    snap
}

pub fn last_instance_by_id(last: Option<&Value>, id: i64) -> Option<&Value> {
    last.and_then(|snapshot| snapshot.get("instances"))
        .and_then(Value::as_array)
        .and_then(|rows| {
            rows.iter()
                .find(|row| row.get("id").and_then(Value::as_i64) == Some(id))
        })
}

/// Recover account identity metadata from the last complete status snapshot.
///
/// The ACC registry can be briefly unavailable while the desktop session is
/// starting. Retaining these rows prevents a transient read failure from
/// collapsing a multi-account panel to the historical single-home shape.
pub fn last_account_registry(last: Option<&Value>) -> (Vec<CodexAccountInstance>, i64) {
    let selected = last
        .and_then(|snapshot| snapshot.get("selected"))
        .and_then(Value::as_i64)
        .unwrap_or(1);
    let mut rows: Vec<_> = last
        .and_then(|snapshot| snapshot.get("instances"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let id = row.get("id").and_then(Value::as_i64)?;
            let home = row.get("home").and_then(Value::as_str)?;
            if home.is_empty() {
                return None;
            }
            Some(CodexAccountInstance {
                id,
                home: PathBuf::from(home),
                label: row
                    .get("label")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
            })
        })
        .collect();
    rows.sort_by_key(|row| row.id);
    (rows, selected)
}

/// Collect every ACC-registered ChatGPT Codex account independently.
///
/// A missing registry returns the historical single-home `~/.codex` snapshot
/// tagged as selected instance 1. One or more registered homes add an
/// `instances` array and a `selected` id. Top-level windows belong to the
/// selected instance so the panel can render `CX2` with that account's usage.
pub fn collect_codex_accounts(home: &Path, now: Option<f64>, last: Option<&Value>) -> Value {
    let (mut rows, mut selected_id) = load_codex_account_registry(home);
    if rows.is_empty() {
        let (previous_rows, previous_selected) = last_account_registry(last);
        if !previous_rows.is_empty() {
            logging::debug(format!(
                "ACC Codex registry unavailable; retaining {} previously tracked instances",
                previous_rows.len()
            ));
            rows = previous_rows;
            selected_id = previous_selected;
        }
    }
    let failover_targets = codex_failover_targets(home);
    if rows.is_empty() {
        let mut snapshot = collect_codex(home, now);
        if let Some(schedule) = failover_targets.get(&1) {
            snapshot["failover_target"] = schedule.target.clone();
            snapshot["failover_on_5h"] = json!(schedule.on_5h);
        }
        snapshot["selected"] = json!(1);
        return snapshot;
    }
    if rows.len() > 1 {
        logging::info(format!(
            "collecting {} ACC Codex account instances (selected={selected_id})",
            rows.len()
        ));
    }
    let mut collected_rows = Vec::new();
    for row in &rows {
        let last_inst = last_instance_by_id(last, row.id);
        let mut snap = collect_codex_at(&row.home, now);
        snap = carry_last_reading(snap, last_inst);
        if let Some(previous) = last_inst {
            let previous_at = previous["observed_at"].as_f64().unwrap_or(0.0);
            let current_at = snap["observed_at"].as_f64().unwrap_or(0.0);
            if previous_at > current_at
                && previous["windows"]
                    .as_array()
                    .is_some_and(|w| !w.is_empty())
            {
                for key in [
                    "source",
                    "observed_at",
                    "windows",
                    "plan",
                    "credits",
                    "error",
                    "pane_checked_at",
                ] {
                    if let Some(value) = previous.get(key) {
                        snap[key] = value.clone();
                    }
                }
            }
        }
        snap = carry_reset_metadata(snap, last_inst);
        collected_rows.push(instance_snapshot(
            row,
            snap,
            selected_id,
            failover_targets.get(&row.id),
        ));
    }
    let mut combined = collected_rows
        .iter()
        .find(|row| row.get("id").and_then(Value::as_i64) == Some(selected_id))
        .cloned()
        .unwrap_or_else(|| collected_rows[0].clone());
    if let Some(map) = combined.as_object_mut() {
        map.remove("id");
        map.remove("label");
        map.remove("home");
        map.remove("selected");
    }
    combined["selected"] = json!(selected_id);
    combined["instances"] = Value::Array(collected_rows);
    combined
}
