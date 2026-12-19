//! Taskbar click failover: cycle ACC's persisted failover targets.
//!
//! Plain left-click cycles accounts on the same CLI. Alt+left-click cycles
//! other providers for the selected tile. The helper
//! updates ACC's session registry under the same lock as its tracker so
//! ACC can apply the chosen destination when a quota is exhausted.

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

/// Session registry path relative to the ACC tracker state dir.
pub const REGISTRY_REL: &str = "sessions/registry.json";
/// Registry lock path relative to the ACC tracker state dir.
pub const REGISTRY_LOCK_REL: &str = "sessions/registry.lock";
/// Row field for a badge-tag target (string form).
pub const CLI_FAILOVER_FIELD: &str = "cli_failover_target";
/// Row field for a numeric Codex id target (legacy form ACC also writes).
pub const FAILOVER_FIELD: &str = "codex_failover_target";

/// Registry opt-in to a five-hour cross-provider handoff trigger.
pub const FAILOVER_ON_5H_FIELD: &str = "cli_failover_on_5h";

/// Destination and quota trigger published together from one registry row.
#[derive(Clone, Debug)]
pub struct FailoverSchedule {
    pub target: Value,
    pub on_5h: bool,
}

// Poller status key, ACC registry kind, and ACC identity badge. Keep the
// order aligned with KIND_TO_CLI in ACC's rate_limit_timer.py.
pub(crate) const PROVIDER_ACCOUNTS: [(&str, &str, &str); 6] = [
    ("vibe", "vibe", "VB1"),
    ("claude_code", "claude", "CC1"),
    ("grok", "grok", "GK1"),
    ("opencode_go", "opencode", "OC1"),
    ("openrouter", "openrouter", "OA1"),
    ("antigravity", "antigravity", "AG1"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DestinationScope {
    Account,
    Provider,
    Any,
}

/// Parse a click scope and source badge (or legacy numeric CX id).
/// Parameters: mode - click verb; instance_id - selected account operand.
/// Returns: scope, normalized source and five-hour opt-in, or a usage error.
fn parse_mode(
    mode: &str,
    instance_id: Option<&str>,
) -> Result<(DestinationScope, Option<String>, bool), String> {
    eprintln!("mode={mode}, instance_id={instance_id:?}");
    let result = match (mode, instance_id) {
        ("all", None) => Ok((DestinationScope::Any, None, false)),
        ("all", Some(_)) => Err("all mode takes no instance id".to_string()),
        ("account" | "account-5h" | "provider" | "provider-5h" | "single", Some(raw)) => {
            let scope = match mode {
                "account" | "account-5h" => DestinationScope::Account,
                "provider" | "provider-5h" => DestinationScope::Provider,
                _ => DestinationScope::Any,
            };
            let badge = if PROVIDER_ACCOUNTS.iter().any(|(_, _, badge)| *badge == raw) {
                Some(raw.to_string())
            } else {
                raw.strip_prefix("CX")
                    .unwrap_or(raw)
                    .parse::<i64>()
                    .ok()
                    .filter(|id| *id > 0)
                    .map(|id| format!("CX{id}"))
            };
            badge
                .filter(|badge| mode != "account-5h" || badge.starts_with("CX"))
                .map(|badge| (scope, Some(badge), matches!(mode, "provider-5h" | "account-5h")))
                .ok_or_else(|| format!("invalid account badge: {raw}"))
        }
        _ => Err(
            "usage: codex-failover-click account|account-5h|provider|provider-5h|single <badge or CX id> | all"
                .to_string(),
        ),
    };
    eprintln!("{result:?}");
    result
}

/// Collect destinations for one source and click scope.
/// Parameters: source - source badge; scope - requested destination scope;
///   tags - verified account badges in cycle order; selected - persisted CX account id.
/// Returns: ordered eligible destination badges.
fn scoped_choices(
    source: &str,
    scope: DestinationScope,
    tags: &[String],
    selected: i64,
) -> Vec<String> {
    eprintln!("source={source}, scope={scope:?}, tags={tags:?}, selected={selected}");
    let provider = &source[..2];
    let selected_tag = format!("CX{selected}");
    let cx_receiver = tags
        .iter()
        .find(|tag| **tag == selected_tag)
        .or_else(|| tags.iter().find(|tag| tag.starts_with("CX")));
    let result = tags
        .iter()
        .filter(|tag| {
            if tag.as_str() == source {
                return false;
            }
            match scope {
                DestinationScope::Account => tag.starts_with(provider),
                DestinationScope::Provider => {
                    !tag.starts_with(provider)
                        && (!tag.starts_with("CX") || cx_receiver == Some(*tag))
                }
                DestinationScope::Any => true,
            }
        })
        .cloned()
        .collect::<Vec<_>>();
    eprintln!("{result:?}");
    result
}

/// Read the row's current failover destination as a badge tag.
/// Parameters: row - one ACC session registry entry.
/// Returns: `CXn` for a stored destination, or "" when failover is off.
fn target_tag(row: &Value) -> String {
    if let Some(tag) = row.get(CLI_FAILOVER_FIELD).and_then(Value::as_str) {
        if !tag.is_empty() {
            return tag.to_string();
        }
    }
    match row.get(FAILOVER_FIELD).and_then(Value::as_i64) {
        Some(id) if id > 0 => format!("CX{id}"),
        _ => String::new(),
    }
}

/// Advance through ordered destinations without wrapping past the last one.
/// Parameters: target - current selection tag; choices - ordered alternatives.
/// Returns: the next choice, or None for off (matches ACC's `_next_choice`).
fn next_choice(target: &str, choices: &[String]) -> Option<String> {
    if choices.is_empty() {
        return None;
    }
    let position = choices
        .iter()
        .position(|choice| choice == target)
        .map(|index| index + 1)
        .unwrap_or(0);
    choices.get(position).cloned()
}

/// Persist one destination on a row, mirroring ACC's `_store_cli_target`:
/// a CX-to-CX destination keeps the legacy integer `codex_failover_target`
/// form, any other badge tag uses the string `cli_failover_target` form, and
/// off removes both fields.
/// Parameters: row - mutable registry row; current - source badge tag (`CXn`);
///   next - next destination tag, None for off; on_5h - five-hour opt-in for this cycle.
/// Returns: the persisted value (int, string tag, or 0) for the change record.
fn store_target(row: &mut Value, current: &str, next: Option<&str>, on_5h: bool) -> Value {
    // The caller holds registry.lock; report change records after unlocking.
    let result = match next {
        Some(tag)
            if current.starts_with("CX")
                && tag.starts_with("CX")
                && tag[2..].parse::<i64>().is_ok_and(|id| id > 0) =>
        {
            json!(tag[2..].parse::<i64>().unwrap())
        }
        Some(tag) if !tag.is_empty() => json!(tag),
        _ => json!(0),
    };
    if let Some(map) = row.as_object_mut() {
        map.remove(CLI_FAILOVER_FIELD);
        map.remove(FAILOVER_FIELD);
        map.remove(FAILOVER_ON_5H_FIELD);
        match &result {
            Value::Number(id) if id.as_i64().is_some_and(|id| id > 0) => {
                map.insert(FAILOVER_FIELD.to_string(), result.clone());
            }
            Value::String(tag) if !tag.is_empty() => {
                map.insert(CLI_FAILOVER_FIELD.to_string(), result.clone());
                if on_5h {
                    map.insert(FAILOVER_ON_5H_FIELD.to_string(), json!(true));
                }
            }
            _ => {}
        }
    }
    result
}

/// Check one poller CLI snapshot for usable live readings, mirroring ACC's
/// `usable_cli_account` in rate_limit_timer.py.
/// Parameters: snapshot - one entry under status.json's `clis`.
/// Returns: true when the account published usable, verified readings.
fn usable_cli_account(snapshot: &Value) -> bool {
    eprintln!("snapshot={snapshot}");
    let result = snapshot.get("available").and_then(Value::as_bool) == Some(true)
        && snapshot.get("enabled").and_then(Value::as_bool) != Some(false)
        && snapshot.get("authenticated").and_then(Value::as_bool) != Some(false)
        && snapshot.get("stale").and_then(Value::as_bool) != Some(true)
        && snapshot.get("error").is_none_or(Value::is_null);
    eprintln!("{result}");
    result
}

/// Check whether a Codex instance has reached its 5h failover limit for incoming transfers.
/// Parameters: row - one entry from status.json's `clis.codex.instances`; now - current epoch seconds.
/// Returns: true when the instance enables 5h failover and its 5h/rolling window is at or above 95% used with reset pending.
fn five_hour_limited_codex_destination(row: &Value, now: f64) -> bool {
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
fn available_cli_tags(home: &Path, codex_ids: &[i64]) -> Vec<String> {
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
fn weekly_restricted_accounts(state_dir: &Path, now: f64) -> HashSet<i64> {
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
fn live_source_tag(row: &Value, accounts: &[CodexAccountInstance], home: &Path) -> Option<String> {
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
pub(crate) fn provider_failover_targets(home: &Path) -> HashMap<String, FailoverSchedule> {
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
    let sources: HashSet<String> = ids
        .iter()
        .map(|id| format!("CX{id}"))
        .chain(tags.iter().filter(|tag| !tag.starts_with("CX")).cloned())
        .collect();
    if wanted
        .as_ref()
        .is_some_and(|badge| !sources.contains(badge))
    {
        eprintln!("[]");
        return Ok(Vec::new());
    }
    let choices_by_source: HashMap<_, _> = sources
        .iter()
        .filter(|badge| wanted.as_ref().is_none_or(|source| source == *badge))
        .filter_map(|badge| {
            let choices = scoped_choices(badge, scope, &tags, selected);
            // A scoped click with no alternative preserves any existing schedule.
            (toggle || scope == DestinationScope::Any || !choices.is_empty())
                .then_some((badge.clone(), choices))
        })
        .collect();
    if choices_by_source.is_empty() {
        eprintln!("[]");
        return Ok(Vec::new());
    }
    let registry_path = state_dir.join(REGISTRY_REL);
    let lock_path = state_dir.join(REGISTRY_LOCK_REL);
    fs::create_dir_all(lock_path.parent().unwrap_or(&state_dir))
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
    let result = (|| -> Result<Vec<Value>, String> {
        let mut document: Value = match fs::read_to_string(&registry_path) {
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
            live_source_tag(row, &accounts, home)
                .filter(|source| choices_by_source.contains_key(source))
        };
        // One next destination per source, using the same first non-self
        // target that the status poller publishes for its arrow.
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
        let next_by_source: HashMap<_, _> = displayed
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
            .collect();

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
        // Same temp name ACC's locked_registry uses: registry.json -> registry.tmp.
        let tmp = registry_path.with_extension("tmp");
        let text = serde_json::to_string_pretty(&document)
            .map_err(|exc| format!("cannot serialize registry: {exc}"))?;
        fs::write(&tmp, text + "\n")
            .map_err(|exc| format!("cannot write {}: {exc}", tmp.display()))?;
        fs::rename(&tmp, &registry_path)
            .map_err(|exc| format!("cannot replace {}: {exc}", registry_path.display()))?;
        Ok(records)
    })();
    drop(lock_file);
    eprintln!("{result:?}");
    result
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::Sandbox;
    use serde_json::json;

    /// Write an ACC instance registry and session registry fixture.
    /// Parameters: home - isolated home; sessions - the `sessions` object.
    /// Returns: None.
    fn write_state(home: &Path, sessions: &Value) {
        println!("home={home:?}, sessions={sessions}");
        let dir = tracker_state_dir(home);
        fs::create_dir_all(dir.join("sessions")).unwrap();
        fs::write(
            dir.join(crate::collectors::codex::CODEX_INSTANCES_FILE),
            json!({
                "version": 1,
                "selected": 2,
                "instances": [
                    {"id": 1, "home": home.join(".codex").display().to_string(), "label": ""},
                    {"id": 2, "home": home.join(".codex-account-2").display().to_string(), "label": "main"},
                ],
            })
            .to_string(),
        )
        .unwrap();
        fs::write(
            dir.join(REGISTRY_REL),
            json!({"sessions": sessions}).to_string(),
        )
        .unwrap();
        println!("None");
    }

    /// Read the session registry back from disk.
    /// Parameters: home - isolated home.
    /// Returns: the parsed registry document.
    fn read_registry(home: &Path) -> Value {
        println!("home={home:?}");
        let result: Value = serde_json::from_str(
            &fs::read_to_string(tracker_state_dir(home).join(REGISTRY_REL)).unwrap(),
        )
        .unwrap();
        println!("{result}");
        result
    }

    /// Write a poller status.json fixture with extra CLI entries.
    /// Parameters: home - isolated home; clis - the `clis` object to publish.
    /// Returns: None.
    fn write_status(home: &Path, clis: &Value) {
        println!("home={home:?}, clis={clis}");
        let path = crate::poller::status_path(Some(home));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, json!({"clis": clis}).to_string()).unwrap();
        println!("None");
    }

    fn fixture_sessions() -> Value {
        json!({
            "sess-cx2-a": {"id": "sess-cx2-a", "kind": "codex", "tmux_name": "acc-a",
                "launch_env": {"ACC_CODEX_INSTANCE": "2"}},
            "sess-cx2-b": {"id": "sess-cx2-b", "kind": "codex", "tmux_name": "acc-b",
                "launch_env": {"ACC_CODEX_INSTANCE": "2"}},
            "sess-cx1": {"id": "sess-cx1", "kind": "codex", "tmux_name": "acc-c",
                "launch_env": {"ACC_CODEX_INSTANCE": "1"}, "codex_failover_target": 2},
            "sess-moved": {"id": "sess-moved", "kind": "codex", "tmux_name": "acc-d",
                "launch_env": {"ACC_CODEX_INSTANCE": "2"}, "session_tags": ["trasfered"]},
            "sess-grok": {"id": "sess-grok", "kind": "grok", "tmux_name": "acc-e",
                "launch_env": {}}
        })
    }

    #[test]
    fn single_cycles_only_the_clicked_instance_two_to_one() {
        println!("parameters=none");
        let sandbox = Sandbox::new();
        write_state(&sandbox.home, &fixture_sessions());
        let records = cycle_failover_targets("single", Some("2"), &sandbox.home).unwrap();
        let ids: Vec<&str> = records
            .iter()
            .map(|record| record["session_id"].as_str().unwrap())
            .collect();
        assert_eq!(ids, ["sess-cx2-a", "sess-cx2-b"]);
        for record in &records {
            assert_eq!(record["from"], json!("CX2"));
            assert_eq!(record["target"], json!(1), "simple 2->1 mapping");
        }
        let registry = read_registry(&sandbox.home);
        let sessions = &registry["sessions"];
        assert_eq!(sessions["sess-cx2-a"][FAILOVER_FIELD], json!(1));
        assert_eq!(sessions["sess-cx2-b"][FAILOVER_FIELD], json!(1));
        assert_eq!(sessions["sess-cx1"][FAILOVER_FIELD], json!(2), "untouched");
        assert!(sessions["sess-moved"].get(FAILOVER_FIELD).is_none());
        println!("None");
    }

    #[test]
    fn cycling_twice_switches_off_after_the_last_choice() {
        println!("parameters=none");
        let sandbox = Sandbox::new();
        write_state(&sandbox.home, &fixture_sessions());
        let first = cycle_failover_targets("single", Some("2"), &sandbox.home).unwrap();
        assert_eq!(first[0]["target"], json!(1));
        let second = cycle_failover_targets("single", Some("2"), &sandbox.home).unwrap();
        assert_eq!(
            second[0]["target"],
            json!(0),
            "after the only alternative, failover turns off"
        );
        let registry = read_registry(&sandbox.home);
        assert!(registry["sessions"]["sess-cx2-a"]
            .get(FAILOVER_FIELD)
            .is_none());
        assert!(registry["sessions"]["sess-cx2-a"]
            .get(CLI_FAILOVER_FIELD)
            .is_none());
        println!("None");
    }

    #[test]
    fn all_cycles_every_live_codex_console() {
        println!("parameters=none");
        let sandbox = Sandbox::new();
        write_state(&sandbox.home, &fixture_sessions());
        let records = cycle_failover_targets("all", None, &sandbox.home).unwrap();
        let by_session: std::collections::HashMap<&str, &Value> = records
            .iter()
            .map(|record| (record["session_id"].as_str().unwrap(), record))
            .collect();
        assert_eq!(by_session.len(), 3);
        assert_eq!(by_session["sess-cx2-a"]["target"], json!(1));
        assert_eq!(
            by_session["sess-cx1"]["target"],
            json!(0),
            "CX1 already targets CX2, the last choice, so it turns off"
        );
        let registry = read_registry(&sandbox.home);
        assert!(registry["sessions"]["sess-grok"]
            .get(FAILOVER_FIELD)
            .is_none());
        assert!(registry["sessions"]["sess-moved"]
            .get(FAILOVER_FIELD)
            .is_none());
        println!("None");
    }

    #[test]
    fn single_cycles_past_codex_to_other_verified_cli_tags() {
        println!("parameters=none");
        let sandbox = Sandbox::new();
        write_state(&sandbox.home, &fixture_sessions());
        write_status(
            &sandbox.home,
            &json!({"codex": {"enabled": true},
                "vibe": {"enabled": true, "available": true, "authenticated": true}}),
        );
        // CX2 consoles: first click -> CX1, second -> VB1 (string tag), third -> off.
        let first = cycle_failover_targets("single", Some("2"), &sandbox.home).unwrap();
        assert_eq!(first[0]["target"], json!(1));
        let second = cycle_failover_targets("single", Some("2"), &sandbox.home).unwrap();
        assert_eq!(second[0]["target"], json!("VB1"));
        let registry = read_registry(&sandbox.home);
        assert_eq!(
            registry["sessions"]["sess-cx2-a"][CLI_FAILOVER_FIELD],
            json!("VB1"),
            "non-Codex destinations persist as a badge tag"
        );
        assert!(registry["sessions"]["sess-cx2-a"]
            .get(FAILOVER_FIELD)
            .is_none());
        let third = cycle_failover_targets("single", Some("2"), &sandbox.home).unwrap();
        assert_eq!(third[0]["target"], json!(0), "off after the last choice");
        let registry = read_registry(&sandbox.home);
        assert!(registry["sessions"]["sess-cx2-a"]
            .get(CLI_FAILOVER_FIELD)
            .is_none());
        assert_eq!(
            registry["sessions"]["sess-cx1"][FAILOVER_FIELD],
            json!(2),
            "untouched"
        );
        println!("None");
    }

    #[test]
    fn disabled_or_unverified_clis_are_not_choices() {
        println!("parameters=none");
        let sandbox = Sandbox::new();
        write_status(
            &sandbox.home,
            &json!({"vibe": {"enabled": false, "available": true, "authenticated": true},
                "grok": {"enabled": true, "available": true, "authenticated": true, "stale": true},
                "claude_code": {"enabled": true, "available": true, "authenticated": true}}),
        );
        let tags = available_cli_tags(&sandbox.home, &[1, 2]);
        assert_eq!(
            tags,
            vec!["CX1".to_string(), "CX2".to_string(), "CC1".to_string()],
            "only enabled, usable CLIs join the choices, in KIND_TO_CLI order"
        );
        println!("None");
    }

    #[test]
    fn usage_errors_change_nothing() {
        println!("parameters=none");
        let sandbox = Sandbox::new();
        write_state(&sandbox.home, &fixture_sessions());
        let before = read_registry(&sandbox.home);
        assert!(cycle_failover_targets("bogus", None, &sandbox.home).is_err());
        assert!(cycle_failover_targets("single", None, &sandbox.home).is_err());
        assert!(cycle_failover_targets("single", Some("x"), &sandbox.home).is_err());
        assert!(cycle_failover_targets("all", Some("2"), &sandbox.home).is_err());
        assert_eq!(read_registry(&sandbox.home), before);
        assert_eq!(run("bogus", None, &sandbox.home), 2);
        assert_eq!(run("all", None, &sandbox.home), 0);
        println!("None");
    }

    #[test]
    fn mixed_target_rows_move_together_and_none_sticks() {
        println!("parameters=none");
        let sandbox = Sandbox::new();
        // CX1 has one row targeting CX2 and two rows with failover off, like
        // the live registry after mixed clicks; the displayed arrow is CX2.
        let sessions = json!({
            "cx1-main": {"id": "cx1-main", "kind": "codex", "tmux_name": "acc-1",
                "launch_env": {"ACC_CODEX_INSTANCE": "1"}, "codex_failover_target": 2},
            "cx1-a": {"id": "cx1-a", "kind": "codex", "tmux_name": "acc-2",
                "launch_env": {"ACC_CODEX_INSTANCE": "1"}},
            "cx1-b": {"id": "cx1-b", "kind": "codex", "tmux_name": "acc-3",
                "launch_env": {"ACC_CODEX_INSTANCE": "1"}},
            "cx2-a": {"id": "cx2-a", "kind": "codex", "tmux_name": "acc-4",
                "launch_env": {"ACC_CODEX_INSTANCE": "2"}}
        });
        write_state(&sandbox.home, &sessions);
        // Clicking CX1 once: displayed target is CX2, the last choice, so NONE
        // is the next and it must be stored on ALL CX1 rows, not just the one
        // that carried the target.
        let first = cycle_failover_targets("single", Some("1"), &sandbox.home).unwrap();
        assert_eq!(first.len(), 3);
        for record in &first {
            assert_eq!(record["from"], json!("CX1"));
            assert_eq!(record["target"], json!(0), "displayed CX2 is last, so off");
        }
        let registry = read_registry(&sandbox.home);
        for id in ["cx1-main", "cx1-a", "cx1-b"] {
            assert!(
                registry["sessions"][id].get(FAILOVER_FIELD).is_none(),
                "{id} int field removed"
            );
            assert!(
                registry["sessions"][id].get(CLI_FAILOVER_FIELD).is_none(),
                "{id} tag field removed"
            );
        }
        assert!(
            registry["sessions"]["cx2-a"].get(FAILOVER_FIELD).is_none(),
            "untouched"
        );
        // Clicking again cycles from off to the first choice on every row.
        let second = cycle_failover_targets("single", Some("1"), &sandbox.home).unwrap();
        assert_eq!(second.len(), 3);
        for record in &second {
            assert_eq!(
                record["target"],
                json!(2),
                "off -> first choice on all rows"
            );
        }
        let registry = read_registry(&sandbox.home);
        for id in ["cx1-main", "cx1-a", "cx1-b"] {
            assert_eq!(
                registry["sessions"][id][FAILOVER_FIELD],
                json!(2),
                "{id} back to CX2"
            );
        }
        println!("None");
    }

    #[test]
    fn displayed_target_ignores_rows_pointing_at_themselves() {
        println!("parameters=none");
        let sandbox = Sandbox::new();
        // First CX2 row points at CX2 itself (stale), the second at CX1: the
        // poller skips the self-target, so the displayed target is CX1 and
        // the next click must turn failover off on every row.
        let sessions = json!({
            "cx2-self": {"id": "cx2-self", "kind": "codex", "tmux_name": "acc-1",
                "launch_env": {"ACC_CODEX_INSTANCE": "2"}, "codex_failover_target": 2},
            "cx2-a": {"id": "cx2-a", "kind": "codex", "tmux_name": "acc-2",
                "launch_env": {"ACC_CODEX_INSTANCE": "2"}, "codex_failover_target": 1},
            "cx2-b": {"id": "cx2-b", "kind": "codex", "tmux_name": "acc-3",
                "launch_env": {"ACC_CODEX_INSTANCE": "2"}}
        });
        write_state(&sandbox.home, &sessions);
        let records = cycle_failover_targets("single", Some("2"), &sandbox.home).unwrap();
        assert_eq!(records.len(), 3);
        for record in &records {
            assert_eq!(
                record["target"],
                json!(0),
                "displayed CX1 is last choice, so off"
            );
        }
        let registry = read_registry(&sandbox.home);
        for id in ["cx2-self", "cx2-a", "cx2-b"] {
            assert!(
                registry["sessions"][id].get(FAILOVER_FIELD).is_none(),
                "{id} off"
            );
        }
        println!("None");
    }

    /// Cycle provider and Codex accounts through the public helper without changing unrelated rows.
    /// Parameters: none.
    /// Returns: None.
    #[test]
    fn quota_tile_sources_cycle_across_cli_kinds() {
        println!("parameters=none");
        let sandbox = crate::test_support::Sandbox::new();
        let home = &sandbox.home;
        let root = tracker_state_dir(home);
        fs::create_dir_all(root.join("sessions")).unwrap();
        let path = root.join(REGISTRY_REL);
        let rows = json!({"sessions": {
            "cx": {"kind":"codex","tmux_name":"acc-cx","launch_env":{"ACC_CODEX_INSTANCE":"1"}},
            "vibe": {"kind":"vibe","tmux_name":"acc-vb"},
            "ag": {"kind":"antigravity","tmux_name":"acc-ag"},
            "second-ag": {"kind":"antigravity","tmux_name":"acc-ag-two"},
            "moved": {"kind":"antigravity","tmux_name":"acc-departed","session_tags":[TRANSFERRED_SOURCE_SESSION_TAG]},
            "inactive": {"kind":"vibe"},
            "unavailable": {"kind":"grok","tmux_name":"acc-gk"}
        }});
        write_state(home, &rows["sessions"]);
        let status_path = crate::poller::status_path(Some(home));
        fs::create_dir_all(status_path.parent().unwrap()).unwrap();
        let available = json!({"enabled":true,"available":true,"error":null});
        fs::write(
            &status_path,
            json!({"clis": {
                "codex": {"enabled":true,"instances":[
                    {"id":1,"available":true,"authenticated":true}, {"id":2,"available":false}
                ]},
                "vibe": available, "antigravity": available,
                "grok": {"enabled":true,"available":true,"stale":true},
                "cursor": available
            }})
            .to_string(),
        )
        .unwrap();

        for (source, destination) in [
            ("VB1", "CX1"),
            ("AG1", "CX1"),
            ("CX1", "VB1"),
            ("CX1", "AG1"),
        ] {
            let records = cycle_failover_targets("single", Some(source), home).unwrap();
            assert!(!records.is_empty(), "{source}");
            assert!(
                records
                    .iter()
                    .all(|row| row["from"] == source && row["target"] == destination),
                "{source} -> {destination}: {records:?}"
            );
        }
        let current: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        for (row, target) in [
            ("cx", "AG1"),
            ("vibe", "CX1"),
            ("ag", "CX1"),
            ("second-ag", "CX1"),
        ] {
            assert_eq!(
                current["sessions"][row][CLI_FAILOVER_FIELD], target,
                "{row}"
            );
        }
        let all = cycle_failover_targets("all", None, home).unwrap();
        assert_eq!(all.len(), 4);
        for (source, target) in [
            ("CX1", json!(0)),
            ("VB1", json!("AG1")),
            ("AG1", json!("VB1")),
        ] {
            assert!(
                all.iter()
                    .any(|row| row["from"] == source && row["target"] == target),
                "{source}: {all:?}"
            );
        }
        assert!(cycle_failover_targets("single", Some("CRS1"), home).is_err());
        assert!(cycle_failover_targets("single", Some("GK1"), home)
            .unwrap()
            .is_empty());
        let final_state: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        for row in ["moved", "inactive", "unavailable"] {
            assert_eq!(final_state["sessions"][row], rows["sessions"][row], "{row}");
        }
        // A primary-only installation can have verified usage before ACC writes
        // a numbered account registry. The normal CX1 tile still works.
        fs::remove_file(root.join(crate::collectors::codex::CODEX_INSTANCES_FILE)).unwrap();
        let primary = cycle_failover_targets("single", Some("1"), home).unwrap();
        assert_eq!(primary[0]["target"], "VB1");
        println!("None");
    }
    /// Exercise both click scopes with three verified CX accounts, VB and AG.
    /// Parameters: none.
    /// Returns: None.
    #[test]
    fn tile_click_modes_scope_the_source_and_destination() {
        println!("parameters=none");
        let sandbox = crate::test_support::Sandbox::new();
        let home = &sandbox.home;
        let root = tracker_state_dir(home);
        let rows = json!({
            "cx": {"kind":"codex","tmux_name":"acc-cx","launch_env":{"CODEX_HOME":home.join(".codex")}},
            "unbound": {"kind":"codex","tmux_name":"acc-unknown","cli_failover_target":"AG1"},
            "cx2": {"kind":"codex","tmux_name":"acc-cx2","launch_env":{"ACC_CODEX_INSTANCE":"2"}},
            "vb": {"kind":"vibe","tmux_name":"acc-vb"},
            "ag": {"kind":"antigravity","tmux_name":"acc-ag"}
        });
        write_state(home, &rows);
        let accounts_file = root.join(crate::collectors::codex::CODEX_INSTANCES_FILE);
        let mut accounts: Value =
            serde_json::from_slice(&fs::read(&accounts_file).unwrap()).unwrap();
        accounts["instances"].as_array_mut().unwrap().push(json!({
            "id": 3, "home": home.join(".codex-account-3"), "label": "third",
        }));
        fs::write(accounts_file, accounts.to_string()).unwrap();
        let available = json!({"enabled":true,"available":true});
        write_status(
            home,
            &json!({
                "codex":{"enabled":true,"instances":[
                    {"id":1,"available":true,"authenticated":true},
                    {"id":2,"available":true,"authenticated":true},
                    {"id":3,"available":true,"authenticated":true},
                ]},
                "antigravity":available, "vibe":available
            }),
        );
        for enabled in [true, false] {
            let records = cycle_failover_targets("account-5h", Some("2"), home).unwrap();
            assert_eq!(records.len(), 1);
            assert_eq!(records[0]["target"], 1);
            assert_eq!(records[0]["on_5h"], enabled);
            let projection = crate::collectors::codex::codex_failover_targets(home);
            assert_eq!(projection[&2].on_5h, enabled);
            assert_eq!(read_registry(home)["sessions"]["cx"], rows["cx"]);
        }
        assert!(cycle_failover_targets("account-5h", Some("VB1"), home).is_err());
        assert_eq!(cycle_failover_targets("account", Some("2"), home).unwrap()[0]["target"], 3);
        assert_eq!(cycle_failover_targets("account-5h", Some("CX2"), home).unwrap()[0]["target"], 3);
        assert_eq!(cycle_failover_targets("account", Some("2"), home).unwrap()[0]["target"], 0);
        for (mode, source, target) in [
            ("account", "CX1", json!(2)),
            ("account", "CX1", json!(3)),
            ("account", "CX1", json!(0)),
            ("account", "CX1", json!(2)),
            ("provider", "CX1", json!("VB1")),
            ("provider", "CX1", json!("AG1")),
            ("provider", "CX1", json!(0)),
            ("provider", "VB1", json!("CX2")),
            ("provider", "AG1", json!("CX2")),
        ] {
            let records = cycle_failover_targets(mode, Some(source), home).unwrap();
            assert_eq!(records.len(), 1, "{mode} {source}: {records:?}");
            assert_eq!(records[0]["from"], source);
            assert_eq!(records[0]["target"], target);
        }
        let projection = crate::collectors::codex::codex_failover_targets(home);
        assert!(
            projection.is_empty(),
            "unbound rows must not show an arrow: {projection:?}"
        );
        assert_eq!(
            cycle_failover_targets("provider", Some("CX1"), home).unwrap()[0]["target"],
            "VB1"
        );
        let projection = crate::collectors::codex::codex_failover_targets(home);
        assert_eq!(projection.len(), 1);
        assert_eq!(projection[&1].target, "VB1");
        let before = read_registry(home);
        assert!(before["sessions"]["cx2"].get(CLI_FAILOVER_FIELD).is_none());
        assert_eq!(before["sessions"]["unbound"], rows["unbound"]);
        for source in ["VB1", "AG1"] {
            assert!(cycle_failover_targets("account", Some(source), home)
                .unwrap()
                .is_empty());
        }
        assert!(cycle_failover_targets("provider", None, home).is_err());
        assert_eq!(read_registry(home), before);
        assert_eq!(
            cycle_failover_targets("provider", Some("VB1"), home).unwrap()[0]["target"],
            "AG1"
        );
        let records = cycle_failover_targets("provider-5h", Some("CX1"), home).unwrap();
        assert_eq!(records[0]["target"], "AG1");
        assert_eq!(records[0]["on_5h"], true);
        let registry = read_registry(home);
        assert_eq!(registry["sessions"]["cx"]["cli_failover_on_5h"], true);
        assert!(registry["sessions"]["cx2"]
            .get("cli_failover_on_5h")
            .is_none());
        let projection = crate::collectors::codex::codex_failover_targets(home);
        assert_eq!(projection[&1].target, "AG1");
        assert!(projection[&1].on_5h);
        let next = cycle_failover_targets("provider-5h", Some("CX1"), home).unwrap();
        assert_eq!(next[0]["target"], 0);
        assert_eq!(next[0]["on_5h"], false);
        assert!(read_registry(home)["sessions"]["cx"]
            .get("cli_failover_on_5h")
            .is_none());
        assert_eq!(
            cycle_failover_targets("provider-5h", Some("CX1"), home).unwrap()[0]["target"],
            "VB1"
        );
        let weekly = cycle_failover_targets("provider", Some("CX1"), home).unwrap();
        assert_eq!(weekly[0]["target"], "AG1");
        assert_eq!(weekly[0]["on_5h"], false);
        assert!(read_registry(home)["sessions"]["cx"]
            .get("cli_failover_on_5h")
            .is_none());
        println!("None");
    }

    /// Verify 5h-limited Codex instances are skipped as click destinations while remaining clickable sources.
    /// Parameters: none.
    /// Returns: None.
    #[test]
    fn five_hour_limited_codex_instance_is_skipped_as_destination_but_stays_clickable_source() {
        println!("parameters=none");
        let sandbox = Sandbox::new();
        let home = &sandbox.home;
        let dir = tracker_state_dir(home);
        fs::create_dir_all(dir.join("sessions")).unwrap();
        fs::write(
            dir.join(crate::collectors::codex::CODEX_INSTANCES_FILE),
            json!({
                "version": 1,
                "selected": 3,
                "instances": [
                    {"id": 1, "home": home.join(".codex").display().to_string(), "label": ""},
                    {"id": 2, "home": home.join(".codex-account-2").display().to_string(), "label": "main"},
                    {"id": 3, "home": home.join(".codex-account-3").display().to_string(), "label": ""},
                ],
            })
            .to_string(),
        )
        .unwrap();
        let sessions = json!({
            "cx1": {"id": "cx1", "kind": "codex", "tmux_name": "acc-1",
                "launch_env": {"ACC_CODEX_INSTANCE": "1"}, "codex_failover_target": 2},
            "cx2": {"id": "cx2", "kind": "codex", "tmux_name": "acc-2",
                "launch_env": {"ACC_CODEX_INSTANCE": "2"}, "codex_failover_target": 1, "cli_failover_on_5h": true},
            "cx3": {"id": "cx3", "kind": "codex", "tmux_name": "acc-3",
                "launch_env": {"ACC_CODEX_INSTANCE": "3"}, "codex_failover_target": 1},
        });
        fs::write(dir.join(REGISTRY_REL), json!({"sessions": sessions}).to_string()).unwrap();
        let future_reset = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs_f64()
            + 3600.0;
        let past_reset = future_reset - 7200.0;
        let make_status = |cx2_used: f64, cx2_reset: f64, cx2_on_5h: bool| {
            json!({
                "codex": {
                    "enabled": true,
                    "instances": [
                        {"id": 1, "available": true, "authenticated": true, "failover_on_5h": false,
                         "windows": [{"label": "5h", "used_percent": 81.0, "resets_at": future_reset}]},
                        {"id": 2, "available": true, "authenticated": true, "failover_on_5h": cx2_on_5h,
                         "windows": [{"label": "5h", "used_percent": cx2_used, "resets_at": cx2_reset}]},
                        {"id": 3, "available": true, "authenticated": true, "failover_on_5h": false,
                         "windows": [{"label": "5h", "used_percent": 86.0, "resets_at": future_reset}]},
                    ]
                }
            })
        };
        // CX2 is at 97% used (3% left) with failover_on_5h=true: must be skipped as destination.
        write_status(home, &make_status(97.0, future_reset, true));
        // CX3 currently targets CX1; clicking CX3 must skip CX2 and turn off, then back to CX1.
        assert_eq!(cycle_failover_targets("account", Some("CX3"), home).unwrap()[0]["target"], json!(0));
        assert_eq!(cycle_failover_targets("account", Some("CX3"), home).unwrap()[0]["target"], json!(1));
        // CX1 currently targets CX2; clicking CX1 skips CX2 and selects CX3.
        assert_eq!(cycle_failover_targets("account", Some("CX1"), home).unwrap()[0]["target"], json!(3));
        // CX2 itself stays clickable as a source (currently targets CX1 -> CX3).
        assert_eq!(cycle_failover_targets("account", Some("CX2"), home).unwrap()[0]["target"], json!(3));
        // Boundary: 95% used (5% left) with failover_on_5h=true is also skipped as destination.
        write_status(home, &make_status(95.0, future_reset, true));
        assert_eq!(cycle_failover_targets("account", Some("CX3"), home).unwrap()[0]["target"], json!(0));
        // Once CX2 drops to 94% or its reset passes, CX2 becomes selectable again.
        write_status(home, &make_status(94.0, future_reset, true));
        assert_eq!(cycle_failover_targets("account", Some("CX3"), home).unwrap()[0]["target"], json!(1));
        assert_eq!(cycle_failover_targets("account", Some("CX3"), home).unwrap()[0]["target"], json!(2));
        write_status(home, &make_status(97.0, past_reset, true));
        assert_eq!(cycle_failover_targets("account", Some("CX3"), home).unwrap()[0]["target"], json!(0));
        assert_eq!(cycle_failover_targets("account", Some("CX3"), home).unwrap()[0]["target"], json!(1));
        assert_eq!(cycle_failover_targets("account", Some("CX3"), home).unwrap()[0]["target"], json!(2));
        println!("None");
    }
}
