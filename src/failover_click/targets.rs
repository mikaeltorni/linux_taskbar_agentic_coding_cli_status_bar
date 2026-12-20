//! Failover target computation (codex accounts, CLI tags, providers) and the public run entrypoint.
#![allow(unused_imports)]
use std::collections::{HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use serde_json::{json, Value};
use crate::collectors::codex::{
    bound_codex_instance, load_codex_account_registry, tracker_state_dir, CodexAccountInstance,
    TRANSFERRED_SOURCE_SESSION_TAG,
};
use super::*;

pub const PROVIDER_ACCOUNTS: [(&str, &str, &str); 6] = [
    ("vibe", "vibe", "VB1"),
    ("claude_code", "claude", "CC1"),
    ("grok", "grok", "GK1"),
    ("opencode_go", "opencode", "OC1"),
    ("openrouter", "openrouter", "OA1"),
    ("antigravity", "antigravity", "AG1"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DestinationScope {
    Account,
    Provider,
    Any,
}

/// Check whether a Codex instance has reached its 5h failover limit for incoming transfers.
/// Parameters: row - one entry from status.json's `clis.codex.instances`; now - current epoch seconds.
/// Returns: true when the instance enables 5h failover and its 5h/rolling window is at or above 95% used with reset pending.
pub fn five_hour_limited_codex_destination(row: &Value, now: f64) -> bool {
    eprintln!("row={row}, now={now}");
    let result = row.get("failover_on_5h").and_then(Value::as_bool) == Some(true)
        && row
            .get("windows")
            .and_then(Value::as_array)
            .is_some_and(|windows| {
                windows.iter().any(|window| {
                    let label = window.get("label").and_then(Value::as_str);
                    let used = window.get("used_percent").and_then(Value::as_f64);
                    let resets_at = window.get("resets_at").and_then(Value::as_f64);
                    matches!(label, Some("5h" | "rolling"))
                        && used.is_some_and(|pct| (95.0..=100.0).contains(&pct))
                        && resets_at.is_some_and(|deadline| deadline > now)
                })
            });
    eprintln!("{result}");
    result
}

/// Build the ordered failover destination tags, mirroring ACC's
/// `available_cli_instances`: every registered Codex account id first
/// (`CX1`, `CX2`, …) that is not currently protected by its 5h failover limit,
/// then one tag per other enabled, verified CLI from this
/// poller's own status.json (`VB1`, `CC1`, `GK1`, `OC1`, `OA1`).
/// Parameters: home - user home used to resolve state dirs; codex_ids -
///   sorted registered Codex account ids.
/// Returns: the ordered destination tags.
pub fn available_cli_tags(home: &Path, codex_ids: &[i64]) -> Vec<String> {
    eprintln!("home={home:?}, codex_ids={codex_ids:?}");
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64();
    let status = fs::read_to_string(crate::poller::status_path(Some(home)))
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .unwrap_or(Value::Null);
    let clis = &status["clis"];
    let codex = &clis["codex"];
    let instances = codex["instances"]
        .as_array()
        .filter(|rows| !rows.is_empty());
    let mut tags: Vec<String> = codex_ids
        .iter()
        .copied()
        .filter(|id| {
            if let Some(rows) = instances {
                codex["enabled"] == true
                    && rows.iter().any(|row| {
                        row["id"] == *id
                            && row["authenticated"] == true
                            && usable_cli_account(row)
                            && !five_hour_limited_codex_destination(row, now)
                    })
            } else if codex.get("available").is_some() {
                *id == 1
                    && codex["enabled"] == true
                    && codex["authenticated"] == true
                    && usable_cli_account(codex)
                    && !five_hour_limited_codex_destination(codex, now)
            } else {
                // Older callers and status snapshots can only supply the registry.
                codex["enabled"] != false
            }
        })
        .map(|id| format!("CX{id}"))
        .collect();
    for (cli, _, badge) in PROVIDER_ACCOUNTS {
        let snapshot = &clis[cli];
        if snapshot["enabled"] == true && usable_cli_account(snapshot) {
            tags.push(badge.to_string());
        }
    }
    eprintln!("{tags:?}");
    tags
}

/// Read ACC's active weekly restriction deadlines for Codex tile input.
/// Parameters: state_dir - ACC state directory; now - current epoch seconds.
/// Returns: accounts disallowed as click sources and cycle destinations.
pub fn weekly_restricted_accounts(state_dir: &Path, now: f64) -> HashSet<i64> {
    eprintln!("state_dir={state_dir:?}, now={now}");
    let snapshot = fs::read_to_string(state_dir.join("agent_status_snapshot.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok());
    let result = snapshot
        .as_ref()
        .and_then(|value| value["codex_weekly_restricted"].as_object())
        .into_iter()
        .flatten()
        .filter_map(|(id, reset)| {
            (reset.is_null() || reset.as_f64().is_some_and(|deadline| deadline > now))
                .then(|| id.parse::<i64>().ok())
                .flatten()
        })
        .collect();
    eprintln!("{result:?}");
    result
}

/// Resolve an active registry row's source account badge.
/// Parameters: row - registry row; accounts - registered CX accounts; home - user home.
/// Returns: the source badge, or None for an unsupported or detached row.
pub fn live_source_tag(row: &Value, accounts: &[CodexAccountInstance], home: &Path) -> Option<String> {
    // Also called under registry.lock, where printing could block the tracker.
    let tmux = row["tmux_name"].as_str().unwrap_or("");
    let moved = row["session_tags"]
        .as_array()
        .is_some_and(|tags| tags.iter().any(|tag| tag == TRANSFERRED_SOURCE_SESSION_TAG));
    if tmux.is_empty() || moved {
        return None;
    }
    let kind = row["kind"].as_str()?;
    if kind == "codex" {
        return bound_codex_instance(row, accounts, home).map(|id| format!("CX{id}"));
    }
    PROVIDER_ACCOUNTS
        .iter()
        .find(|(_, runtime, _)| *runtime == kind)
        .map(|(_, _, badge)| badge.to_string())
}

/// Read the first scheduled destination for each supported non-Codex tile.
/// Parameters: home - user home used to resolve the ACC registry.
/// Returns: schedules keyed by source badge.
pub fn provider_failover_targets(home: &Path) -> HashMap<String, FailoverSchedule> {
    eprintln!("home={home:?}");
    let document = fs::read_to_string(tracker_state_dir(home).join(REGISTRY_REL))
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .unwrap_or(Value::Null);
    let mut targets = HashMap::new();
    if let Some(rows) = document["sessions"].as_object() {
        for row in rows.values().filter(|row| row["kind"] != "codex") {
            if let Some(source) = live_source_tag(row, &[], home) {
                let target = target_tag(row);
                if !target.is_empty() && target != source {
                    targets.entry(source).or_insert(FailoverSchedule {
                        target: json!(target),
                        on_5h: row[FAILOVER_ON_5H_FIELD] == true,
                    });
                }
            }
        }
    }
    eprintln!("{targets:?}");
    targets
}

/// Advance the chosen accounts' schedules under ACC's registry lock.
/// Parameters: mode - account, account-5h, provider, provider-5h, single or all; instance_id - selected badge or legacy CX id;
///   home - user home used to resolve ACC and poller state.
/// Returns: one record per affected console, or an error.
pub fn cycle_failover_targets(
    mode: &str,
    instance_id: Option<&str>,
    home: &Path,
) -> Result<Vec<Value>, String> {
    eprintln!("mode={mode}, instance_id={instance_id:?}, home={home:?}");
    let (scope, wanted, on_5h) = parse_mode(mode, instance_id)?;
    let toggle = scope == DestinationScope::Account && on_5h;
    let state_dir = tracker_state_dir(home);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64();
    let restricted = weekly_restricted_accounts(&state_dir, now);
    let (accounts, selected) = load_codex_account_registry(home);
    let mut ids: Vec<i64> = if accounts.is_empty() {
        vec![1]
    } else {
        accounts.iter().map(|row| row.id).collect()
    };
    ids.retain(|id| !restricted.contains(id));
    ids.sort_unstable();
    let tags = available_cli_tags(home, &ids);
    let sources = build_source_set(&ids, &tags);
    if wanted
        .as_ref()
        .is_some_and(|badge| !sources.contains(badge))
    {
        eprintln!("[]");
        return Ok(Vec::new());
    }
    let Some(choices_by_source) = collect_choices(&sources, &wanted, scope, &tags, selected, toggle) else {
        eprintln!("[]");
        return Ok(Vec::new());
    };
    let registry_path = state_dir.join(REGISTRY_REL);
    let result = with_registry_lock(&state_dir, || {
        apply_failover_cycles(&registry_path, &choices_by_source, &accounts, home, scope, toggle, on_5h)
    });
    eprintln!("{result:?}");
    result
}

/// Build the set of clickable source badges from account ids and CLI tags.
///
/// Parameters: ids - eligible codex instance ids; tags - available CLI tags.
/// Returns: the source badge set.
fn build_source_set(ids: &[i64], tags: &[String]) -> HashSet<String> {
    ids.iter()
        .map(|id| format!("CX{id}"))
        .chain(tags.iter().filter(|tag| !tag.starts_with("CX")).cloned())
        .collect()
}

/// Collect each source's scoped choices, keeping sources with alternatives.
///
/// Parameters: sources - source badges; wanted - requested source filter; scope -
///   destination scope; tags - available CLI tags; selected - selected account;
///   toggle - 5h toggle mode.
/// Returns: the choices per source, or None when nothing is clickable.
#[allow(clippy::too_many_arguments)]
fn collect_choices(
    sources: &HashSet<String>,
    wanted: &Option<String>,
    scope: DestinationScope,
    tags: &[String],
    selected: i64,
    toggle: bool,
) -> Option<HashMap<String, Vec<String>>> {
    let choices_by_source: HashMap<_, _> = sources
        .iter()
        .filter(|badge| wanted.as_ref().is_none_or(|source| source == *badge))
        .filter_map(|badge| {
            let choices = scoped_choices(badge, scope, tags, selected);
            // A scoped click with no alternative preserves any existing schedule.
            (toggle || scope == DestinationScope::Any || !choices.is_empty())
                .then_some((badge.clone(), choices))
        })
        .collect();
    if choices_by_source.is_empty() {
        return None;
    }
    Some(choices_by_source)
}

/// Run a registry mutation under ACC's exclusive registry lock.
///
/// Parameters: state_dir - tracker state dir; body - mutation to run while locked.
/// Returns: the mutation's result.
fn with_registry_lock<T>(
    state_dir: &Path,
    body: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    let registry_path = state_dir.join(REGISTRY_REL);
    let lock_path = state_dir.join(REGISTRY_LOCK_REL);
    fs::create_dir_all(lock_path.parent().unwrap_or(state_dir))
        .map_err(|exc| format!("cannot create {}: {exc}", lock_path.display()))?;
    let lock_file = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .open(&lock_path)
        .map_err(|exc| format!("cannot open {}: {exc}", lock_path.display()))?;
    let fd = lock_file.as_raw_fd();
    let locked = unsafe { libc::flock(fd, libc::LOCK_EX) } == 0;
    if !locked {
        return Err(format!("cannot lock {}", lock_path.display()));
    }
    // Never write to stdout or stderr while holding ACC's registry lock.
    // Even a small write can block when the caller has stopped reading.
    let result = body();
    drop(lock_file);
    let _ = registry_path;
    result
}

/// Apply the failover cycle to every matching registry session.
///
/// Parameters: registry_path - registry file; choices_by_source - per-source
///   choices; accounts - registered accounts; home - account home; scope -
///   destination scope; toggle - 5h toggle mode; on_5h - 5h flag.
/// Returns: the cycle records for updated sessions.
#[allow(clippy::too_many_arguments)]
fn apply_failover_cycles(
    registry_path: &Path,
    choices_by_source: &HashMap<String, Vec<String>>,
    accounts: &[CodexAccountInstance],
    home: &Path,
    scope: DestinationScope,
    toggle: bool,
    on_5h: bool,
) -> Result<Vec<Value>, String> {
    let mut document: Value = match fs::read_to_string(registry_path) {
        Ok(text) => serde_json::from_str(&text)
            .map_err(|exc| format!("invalid {}: {exc}", registry_path.display()))?,
        Err(exc) if exc.kind() == std::io::ErrorKind::NotFound => json!({"sessions": {}}),
        Err(exc) => return Err(format!("cannot read {}: {exc}", registry_path.display())),
    };
    if !document.is_object() {
        document = json!({"sessions": {}});
    }
    let sessions = document
        .get_mut("sessions")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| format!("{} has no sessions object", registry_path.display()))?;
    let matching_source = |row: &Value| {
        live_source_tag(row, accounts, home)
            .filter(|source| choices_by_source.contains_key(source))
    };
    // One next destination per source, using the same first non-self
    // target that the status poller publishes for its arrow.
    let (displayed, enabled) = displayed_targets(sessions, &matching_source);
    let next_by_source = next_targets(displayed, scope, toggle, choices_by_source);

    let mut records = Vec::new();
    for (key, row) in sessions.iter_mut() {
        let Some(source) = matching_source(row) else {
            continue;
        };
        let next = next_by_source[&source].as_deref();
        if toggle && next.is_none() {
            continue;
        }
        let target = store_target(row, &source, next, on_5h);
        if toggle && !enabled {
            row[FAILOVER_ON_5H_FIELD] = json!(true);
        }
        records.push(json!({
            "session_id": row.get("id").cloned().unwrap_or(Value::String(key.clone())),
            "from": source,
            "target": target,
            "on_5h": row[FAILOVER_ON_5H_FIELD] == true,
        }));
    }
    if records.is_empty() {
        return Ok(records);
    }
    write_registry_document(registry_path, &document)?;
    Ok(records)
}

/// Compute each source's displayed target and whether 5h failover is enabled.
///
/// Parameters: sessions - registry sessions; matching_source - source matcher.
/// Returns: the displayed target per source and the enabled flag.
fn displayed_targets<'a>(
    sessions: &'a serde_json::Map<String, Value>,
    matching_source: &dyn Fn(&Value) -> Option<String>,
) -> (HashMap<String, String>, bool) {
    let mut displayed = HashMap::new();
    let mut enabled = false;
    for row in sessions.values() {
        let Some(source) = matching_source(row) else {
            continue;
        };
        let target = target_tag(row);
        let current = displayed.entry(source.clone()).or_insert_with(String::new);
        if current.is_empty() && target != source {
            enabled = target.starts_with("CX") && row[FAILOVER_ON_5H_FIELD] == true;
            *current = target;
        }
    }
    (displayed, enabled)
}

/// Compute the next target per source from the displayed targets.
///
/// Parameters: displayed - displayed target per source; scope - destination
///   scope; toggle - 5h toggle mode; choices_by_source - per-source choices.
/// Returns: the next target per source.
fn next_targets(
    displayed: HashMap<String, String>,
    scope: DestinationScope,
    toggle: bool,
    choices_by_source: &HashMap<String, Vec<String>>,
) -> HashMap<String, Option<String>> {
    displayed
        .into_iter()
        .map(|(source, previous)| {
            let choices = &choices_by_source[&source];
            let previous = if scope == DestinationScope::Provider {
                choices
                    .iter()
                    .find(|choice| previous.starts_with(&choice[..2]))
                    .map_or("", String::as_str)
            } else {
                previous.as_str()
            };
            let next = if toggle && previous.starts_with("CX") {
                Some(previous.to_owned())
            } else {
                next_choice(previous, choices)
            };
            (source, next)
        })
        .collect()
}

/// Atomically write the updated registry document.
///
/// Parameters: registry_path - registry file; document - updated document.
/// Returns: the records written, or the io error message.
fn write_registry_document(registry_path: &Path, document: &Value) -> Result<(), String> {
    // Same temp name ACC's locked_registry uses: registry.json -> registry.tmp.
    let tmp = registry_path.with_extension("tmp");
    let text = serde_json::to_string_pretty(document)
        .map_err(|exc| format!("cannot serialize registry: {exc}"))?;
    fs::write(&tmp, text + "\n")
        .map_err(|exc| format!("cannot write {}: {exc}", tmp.display()))?;
    fs::rename(&tmp, registry_path)
        .map_err(|exc| format!("cannot replace {}: {exc}", registry_path.display()))?;
    Ok(())
}


/// Run the `codex-failover-click` subcommand and print the change records.
/// Parameters: mode - click verb; instance_id - source badge or numeric CX id.
///   home - user home used to resolve the ACC tracker state dir.
/// Returns: process exit status: 0 after applying, 2 for a usage error.
pub fn run(mode: &str, instance_id: Option<&str>, home: &Path) -> i32 {
    eprintln!("mode={mode}, instance_id={instance_id:?}, home={home:?}");
    match cycle_failover_targets(mode, instance_id, home) {
        Ok(records) => {
            println!(
                "{}",
                serde_json::to_string(&records).unwrap_or_else(|_| "[]".to_string())
            );
            eprintln!("0");
            0
        }
        Err(exc) => {
            eprintln!("codex-failover-click: {exc}");
            eprintln!("2");
            2
        }
    }
}

/// Return the user home the poller resolves state directories against.
/// Parameters: none.
/// Returns: `$HOME`, or `/` when unset.
pub fn default_home() -> PathBuf {
    eprintln!("parameters=none");
    let result = PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/".into()));
    eprintln!("{}", result.display());
    result
}
