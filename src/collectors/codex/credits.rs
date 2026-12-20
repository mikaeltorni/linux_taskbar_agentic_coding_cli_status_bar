//! Rollout-log scanning for reset credits and last rate limits.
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

pub const CODEX_SCAN_DAYS: usize = 7;

pub const CODEX_SAME_RESET_TOLERANCE_SECONDS: i64 = 60;

/// Minimum interval between read-only per-account reset-credit reads.
pub const CODEX_RESET_CREDITS_MIN_INTERVAL_SECONDS: f64 = 60.0;

/// Check for an account deadline or one requested follow-up before the regular cadence.
/// Parameters: row - verified metadata snapshot; codex_home - account directory; now - epoch seconds.
/// Returns: true when a rollover read is due.
pub fn codex_rollover_read_due(row: &Value, codex_home: &Path, now: f64) -> bool {
    eprintln!("row={row} codex_home={codex_home:?} now={now}");
    let result = row["timer_home"]
        .as_str()
        .is_some_and(|home| Path::new(home) == codex_home)
        && row["timer_observed_at"].as_f64().is_some_and(|observed| {
            row["timer_confirm_after"]
                .as_f64()
                .is_some_and(|due| due <= now)
                || row["timer_windows"].as_array().is_some_and(|windows| {
                    windows.iter().any(|window| {
                        window["resets_at"]
                            .as_f64()
                            .is_some_and(|reset| observed < reset && reset <= now)
                    })
                })
        });
    eprintln!("{result}");
    result
}

/// Read the registered login identifier from Codex's auth file.
/// Parameters: codex_home - account directory.
/// Returns: account ID, or None if unavailable.
fn codex_account_id(codex_home: &Path) -> Option<String> {
    eprintln!("codex_home={codex_home:?}");
    let result = std::fs::read_to_string(codex_home.join("auth.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .and_then(|auth| {
            auth.pointer("/tokens/account_id")?
                .as_str()
                .map(str::to_owned)
        });
    eprintln!("{result:?}");
    result
}


/// Refresh one account's cached reset availability when due.
/// Parameters: row - account status; codex_home - account directory; now - epoch seconds; read - verified count reader.
/// Returns: None.
fn refresh_one_reset_count(
    row: &mut Value,
    codex_home: &Path,
    now: f64,
    read: &dyn Fn(&Path, &str) -> Result<i64, String>,
) {
    eprintln!("row={row} codex_home={codex_home:?} now={now} read={read:p}");
    let Some(account_id) = codex_account_id(codex_home) else {
        eprintln!("None");
        return;
    };
    if row["reset_probe_at"]
        .as_f64()
        .is_some_and(|last| now - last < CODEX_RESET_CREDITS_MIN_INTERVAL_SECONDS)
        && !codex_rollover_read_due(row, codex_home, now)
    {
        eprintln!("None");
        return;
    }
    row["reset_probe_at"] = json!(now);
    match read(codex_home, &account_id) {
        Ok(count) if count >= 0 => {
            let old = row["resets_available"].as_i64();
            row["resets_available"] = json!(count);
            row["resets_checked_at"] = json!(now);
            if old != Some(count) {
                logging::info(format!(
                    "Codex reset allowance for {} changed from {old:?} to {count}",
                    codex_home.display()
                ));
            }
        }
        Ok(_) => {
            row["resets_available"] = Value::Null;
            row["resets_checked_at"] = Value::Null;
            logging::warn(format!(
                "Codex reset availability for {} was negative",
                codex_home.display()
            ));
        }
        Err(error) => {
            row["resets_available"] = Value::Null;
            row["resets_checked_at"] = Value::Null;
            logging::warn(format!(
                "Codex reset availability for {}: {error}",
                codex_home.display()
            ));
        }
    }
    eprintln!("None");
}


/// Refresh manual-reset availability from Codex's read-only account metadata.
/// The account ID from each home's auth file is checked against the response by
/// `read`, so a selected-login change cannot attach one account's credits to
/// another. Failed reads hide old counts until the next retry.
/// Parameters: snapshot - current status; user_home - user directory; now - epoch seconds; read - verified count reader.
/// Returns: snapshot with the latest reset availability.
pub fn refresh_codex_reset_counts(
    mut snapshot: Value,
    user_home: &Path,
    now: f64,
    read: &dyn Fn(&Path, &str) -> Result<i64, String>,
) -> Value {
    eprintln!("snapshot={snapshot} user_home={user_home:?} now={now} read={read:p}");
    if snapshot.get("instances").and_then(Value::as_array).is_some() {
        refresh_instance_rows(&mut snapshot, now, read);
    } else {
        refresh_one_reset_count(&mut snapshot, &user_home.join(".codex"), now, read);
    }
    eprintln!("{snapshot}");
    snapshot
}

/// Refresh the reset counts of every registered instance row.
///
/// Parameters: snapshot - codex snapshot mutated in place; now - epoch seconds;
///   read - verified count reader.
/// Returns: none.
fn refresh_instance_rows(snapshot: &mut Value, now: f64, read: &dyn Fn(&Path, &str) -> Result<i64, String>) {
    if let Some(rows) = snapshot.get_mut("instances").and_then(Value::as_array_mut) {
        for row in rows {
            if let Some(home) = row.get("home").and_then(Value::as_str).map(PathBuf::from) {
                refresh_one_reset_count(row, &home, now, read);
            }
        }
    }
    let selected = snapshot["selected"].as_i64();
    if let Some(row) = snapshot["instances"].as_array().and_then(|rows| {
        rows.iter()
            .find(|row| row["id"].as_i64() == selected)
            .cloned()
    }) {
        for key in ["resets_available", "resets_checked_at", "reset_probe_at"] {
            if let Some(value) = row.get(key) {
                snapshot[key] = value.clone();
            }
        }
    }
}

/// Return a file's modification time in epoch seconds, or 0 when unknown.
pub fn file_mtime(path: &Path) -> f64 {
    path.metadata()
        .ok()
        .and_then(|meta| meta.modified().ok())
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|delta| delta.as_secs_f64())
        .unwrap_or(0.0)
}

/// Return rollout files worth reading, most recently written first.
///
/// Codex names a rollout after the moment the session *started*, but keeps
/// appending to it while the session is resumed. Ordering by file name
/// therefore hands the newest limits of a long-lived `ca1` console to a dead
/// session that merely started later, which freezes one account's percentages
/// (and makes two accounts look like they share one reading). Ranking by
/// modification time instead always reaches the session that is actually
/// running. `CODEX_SCAN_DAYS` still bounds the work: only the day directories
/// holding the most recently written rollouts are considered.
///
/// Args:
///     sessions: `CODEX_HOME/sessions` directory for one account.
///
/// Returns:
///     Rollout paths ordered newest modification first.
pub fn recent_rollouts(sessions: &Path) -> Vec<PathBuf> {
    let mut newest_by_day: HashMap<PathBuf, f64> = HashMap::new();
    let mut files: Vec<(f64, PathBuf, PathBuf)> = Vec::new();
    for day_dir in walk_day_dirs(sessions) {
        let Ok(entries) = std::fs::read_dir(&day_dir) else {
            continue;
        };
        for entry in entries.filter_map(|e| e.ok()) {
            let path = entry.path();
            let is_rollout = path
                .file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.starts_with("rollout-") && n.ends_with(".jsonl"))
                .unwrap_or(false);
            if !is_rollout {
                continue;
            }
            let mtime = file_mtime(&path);
            newest_by_day
                .entry(day_dir.clone())
                .and_modify(|best| {
                    if mtime > *best {
                        *best = mtime;
                    }
                })
                .or_insert(mtime);
            files.push((mtime, day_dir.clone(), path));
        }
    }
    let mut days: Vec<(f64, PathBuf)> = newest_by_day
        .into_iter()
        .map(|(day, mtime)| (mtime, day))
        .collect();
    days.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    let kept: HashSet<PathBuf> = days
        .into_iter()
        .take(CODEX_SCAN_DAYS)
        .map(|(_, day)| day)
        .collect();
    files.retain(|(_, day, _)| kept.contains(day));
    files.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| b.2.cmp(&a.2)));
    files.into_iter().map(|(_, _, path)| path).collect()
}

pub fn walk_day_dirs(sessions: &Path) -> Vec<std::path::PathBuf> {
    let mut days = Vec::new();
    let Ok(years) = std::fs::read_dir(sessions) else {
        return days;
    };
    for year in years.filter_map(|e| e.ok()) {
        let year_path = year.path();
        if !year_path.is_dir() {
            continue;
        }
        let Ok(months) = std::fs::read_dir(&year_path) else {
            continue;
        };
        for month in months.filter_map(|e| e.ok()) {
            let month_path = month.path();
            if !month_path.is_dir() {
                continue;
            }
            let Ok(day_entries) = std::fs::read_dir(&month_path) else {
                continue;
            };
            for day in day_entries.filter_map(|e| e.ok()) {
                let day_path = day.path();
                if day_path.is_dir() {
                    days.push(day_path);
                }
            }
        }
    }
    days
}

#[derive(Clone)]
pub struct Candidate {
    pub used_percent: f64,
    pub resets_at: Option<i64>,
    pub observed_at: f64,
    pub order: usize,
}

/// Human-readable reason Codex refused a turn for credit reasons.
///
/// Args:
///     reached_type: Raw `rate_limit_reached_type` from a rollout event.
///
/// Returns:
///     A short phrase, or None when the value is not a credit block.
pub fn credit_block_phrase(reached_type: &str) -> Option<String> {
    match reached_type.trim() {
        "" => None,
        "workspace_member_credits_depleted" => Some("team credits out".into()),
        other if other.contains("credit") => Some("credits out".into()),
        _ => None,
    }
}

/// Read the credit half of one `rate_limits` event.
///
/// Codex reports two limit families per turn: `limit_id: "codex"` carries the
/// 5h/weekly windows, while `limit_id: "premium"` carries the pay-as-you-go
/// credit balance and, when a turn was actually refused,
/// `rate_limit_reached_type`. A window countdown says nothing about a credit
/// block — the window can reset without unblocking the account — so the credit
/// state is published alongside the windows instead of being dropped.
///
/// Args:
///     limits: The `rate_limits` object from one rollout event.
///     observed_at: Epoch seconds the event was written.
///
/// Returns:
///     A publishable credit snapshot, or None when the event carries no
///     credit information at all.
pub fn credit_state(limits: &serde_json::Map<String, Value>, observed_at: f64) -> Option<Value> {
    let credits = limits.get("credits").and_then(Value::as_object);
    let reached = limits
        .get("rate_limit_reached_type")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty());
    if credits.is_none() && reached.is_none() {
        return None;
    }
    let get = |key: &str| credits.and_then(|map| map.get(key)).cloned();
    // A team subscription without a credit facility emits this premium-family
    // reason when its included allowance runs out. Use its ordinary usage
    // windows, just like a personal subscription; it is not a billing block.
    let reached = if reached == Some("workspace_member_credits_depleted")
        && get("has_credits") == Some(Value::Bool(false))
    {
        None
    } else {
        reached
    };
    Some(json!({
        "has_credits": get("has_credits").unwrap_or(Value::Null),
        "unlimited": get("unlimited").unwrap_or(Value::Null),
        "balance": get("balance").unwrap_or(Value::Null),
        "reached_type": reached.map(Value::from).unwrap_or(Value::Null),
        "blocked": reached.and_then(credit_block_phrase).is_some(),
        "observed_at": observed_at,
    }))
}

pub fn codex_last_rate_limits(rollout: &Path, now: f64) -> Option<Value> {
    let Some((lines, mtime)) = read_rollout_lines(rollout) else {
        return None;
    };
    let scan = scan_rollout_lines(&lines, mtime);
    let mut selected = select_window_candidates(&scan.candidates, now)?;
    if selected.is_empty() {
        return None;
    }
    build_rate_limit_snapshot(rollout, &mut selected, scan.plan_type, scan.credits)
}

/// Intermediate scan result of one rollout file.
struct RolloutScan {
    candidates: std::collections::BTreeMap<String, Vec<Candidate>>,
    plan_type: Option<Value>,
    credits: Option<(f64, usize, Value)>,
}

/// Read the tail of a rollout file and its modification time.
///
/// Parameters: rollout - rollout file path.
/// Returns: the tail lines and mtime, or None when unreadable.
fn read_rollout_lines(rollout: &Path) -> Option<(Vec<String>, f64)> {
    let lines = match tail_lines(rollout, TAIL_READ_BYTES) {
        Ok(lines) => lines,
        Err(exc) => {
            logging::error(format!(
                "cannot read codex rollout {}: {exc}",
                rollout.display()
            ));
            return None;
        }
    };
    let mtime = rollout
        .metadata()
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0);
    Some((lines, mtime))
}

/// Scan rollout lines for rate-limit events, plan type, and credit state.
///
/// Parameters: lines - rollout tail lines; mtime - file modification time.
/// Returns: the collected scan result.
fn scan_rollout_lines(lines: &[String], mtime: f64) -> RolloutScan {
    let mut scan = RolloutScan {
        candidates: std::collections::BTreeMap::new(),
        plan_type: None,
        credits: None,
    };
    for (order, line) in lines.iter().enumerate() {
        if !line.contains("\"rate_limits\"") {
            continue;
        }
        let event: Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(_) => continue,
        };
        let payload = event.get("payload").cloned().unwrap_or(json!({}));
        let limits = match payload.get("rate_limits") {
            Some(Value::Object(map)) => map,
            _ => continue,
        };
        let ts = event.get("timestamp").and_then(to_epoch);
        let observed_at = ts.map(|t| t as f64).unwrap_or(mtime);
        for key in ["primary", "secondary"] {
            let window = match limits.get(key) {
                Some(Value::Object(w)) => w,
                _ => continue,
            };
            let Some(used) = to_percent(window.get("used_percent").unwrap_or(&Value::Null)) else {
                continue;
            };
            let minutes = window.get("window_minutes").and_then(Value::as_f64);
            let label = codex_window_label(minutes, key);
            let reset = window.get("resets_at").and_then(to_epoch);
            let candidate = Candidate {
                used_percent: used,
                resets_at: reset,
                observed_at,
                order,
            };
            merge_window_candidate(scan.candidates.entry(label).or_default(), candidate, reset);
        }
        if let Some(plan) = limits.get("plan_type") {
            if !plan.is_null() && plan != &json!("") {
                scan.plan_type = Some(plan.clone());
            }
        }
        if let Some(state) = credit_state(limits, observed_at) {
            let newer = scan
                .credits
                .as_ref()
                .map(|(seen_at, seen_order, _)| (observed_at, order) >= (*seen_at, *seen_order))
                .unwrap_or(true);
            if newer {
                scan.credits = Some((observed_at, order, state));
            }
        }
    }
    scan
}

/// Merge one window reading into its label bucket, replacing a same-reset duplicate.
///
/// Parameters: label_candidates - bucket for the window label; candidate - new
///   reading; reset - reset epoch of the reading, used for duplicate detection.
/// Returns: none.
fn merge_window_candidate(label_candidates: &mut Vec<Candidate>, candidate: Candidate, reset: Option<i64>) {
    let same_index = label_candidates.iter().position(|existing| {
        reset.is_some()
            && existing.resets_at.is_some()
            && (reset.unwrap() - existing.resets_at.unwrap()).abs()
                <= CODEX_SAME_RESET_TOLERANCE_SECONDS
    });
    match same_index {
        None => label_candidates.push(candidate),
        Some(idx) => {
            let existing = &label_candidates[idx];
            if (candidate.observed_at, candidate.order) >= (existing.observed_at, existing.order)
            {
                label_candidates[idx] = candidate;
            }
        }
    }
}

/// Select the winning candidate per window label.
///
/// Parameters: candidates - label buckets; now - current time.
/// Returns: the selected (label, candidate) pairs, or None when nothing wins.
fn select_window_candidates(
    candidates: &std::collections::BTreeMap<String, Vec<Candidate>>,
    now: f64,
) -> Option<Vec<(String, Candidate)>> {
    let mut selected: Vec<(String, Candidate)> = Vec::new();
    for (label, label_candidates) in candidates {
        let active: Vec<&Candidate> = label_candidates
            .iter()
            .filter(|c| c.resets_at.map(|r| r as f64 > now).unwrap_or(true))
            .collect();
        if active.is_empty() {
            // Every reading for this window expired before `now` — typically an
            // idle account whose newest rollout predates a reboot. The window
            // has since rolled over, so the recorded percentage no longer
            // describes it. Publish the reset instead of a stale usage bar with
            // a countdown that already elapsed.
            let expired_at = label_candidates
                .iter()
                .filter_map(|c| c.resets_at)
                .max()
                .map(|r| r as f64);
            if let Some(expired_at) = expired_at {
                logging::debug(format!(
                    "codex window {label} expired at {expired_at}; reporting it as reset"
                ));
                selected.push((
                    label.clone(),
                    Candidate {
                        used_percent: 0.0,
                        resets_at: None,
                        observed_at: label_candidates
                            .iter()
                            .map(|c| c.observed_at)
                            .fold(0.0, f64::max),
                        order: 0,
                    },
                ));
                continue;
            }
        }
        let selectable: Vec<&Candidate> = if active.is_empty() {
            label_candidates.iter().collect()
        } else {
            active
        };
        let winner = selectable.into_iter().max_by(|a, b| {
            a.used_percent
                .partial_cmp(&b.used_percent)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(
                    a.observed_at
                        .partial_cmp(&b.observed_at)
                        .unwrap_or(std::cmp::Ordering::Equal),
                )
                .then(a.order.cmp(&b.order))
        })?;
        selected.push((label.clone(), winner.clone()));
    }
    Some(selected)
}

/// Build the final rate-limit snapshot from the selected candidates.
///
/// Parameters: rollout - rollout file path; selected - selected candidates;
///   plan_type - detected plan type; credits - newest credit state.
/// Returns: the snapshot, or None when nothing was selected.
fn build_rate_limit_snapshot(
    rollout: &Path,
    selected: &mut Vec<(String, Candidate)>,
    plan_type: Option<Value>,
    credits: Option<(f64, usize, Value)>,
) -> Option<Value> {
    if selected.is_empty() {
        return None;
    }
    let newest_observed = selected
        .iter()
        .map(|(_, c)| c.observed_at)
        .fold(f64::NEG_INFINITY, f64::max);
    let windows: Vec<Window> = selected
        .iter()
        .map(|(label, candidate)| Window {
            label: label.clone(),
            used_percent: candidate.used_percent,
            resets_at: candidate.resets_at,
        })
        .collect();
    let labels: Vec<_> = windows.iter().map(|w| w.label.as_str()).collect();
    logging::debug(format!(
        "codex rate_limits from {} plan={:?} labels={labels:?}",
        rollout.file_name().and_then(|n| n.to_str()).unwrap_or("?"),
        plan_type
    ));
    let mut result = snapshot(
        "codex_sessions",
        Some(newest_observed),
        plan_type,
        windows,
        None,
    );
    if let Some((_, _, state)) = credits {
        result["credits"] = state;
    }
    Some(result)
}

