//! Taskbar click failover: cycle ACC's persisted failover targets.
//!
//! The GNOME Shell extension calls `agentic-cli-status codex-failover-click
//! single <id>` on a left-click of one `CXN` tile and `... all` on
//! Alt+left-click, mirroring the CLI-side banner (left-click cycles the
//! clicked console, Alt+left-click applies it to every same-state console).
//! Destinations cycle through every verified CLI account — `CX1`, `CX2`,
//! then e.g. `VB1` — the same choice list ACC's `available_cli_instances`
//! builds from this poller's status.json, so a taskbar click can fail over
//! past Codex to another provider exactly like the CLI banner. The new target
//! is written into Agent Command Center's session registry
//! (`sessions/registry.json`, guarded by the same `sessions/registry.lock`
//! flock ACC's `locked_registry` takes), so ACC's own `auto_failover_once`
//! applies the switch (CX-to-CX retarget, or a regular ACC transfer for
//! another provider) when the ratelimit is hit. Only the target field is
//! touched; the row and every other field stay byte-identical in meaning.

use std::collections::{HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use crate::collectors::codex::{
    load_codex_account_registry, tracker_state_dir, TRANSFERRED_SOURCE_SESSION_TAG,
};

/// Session registry path relative to the ACC tracker state dir.
pub const REGISTRY_REL: &str = "sessions/registry.json";
/// Registry lock path relative to the ACC tracker state dir.
pub const REGISTRY_LOCK_REL: &str = "sessions/registry.lock";
/// Row field for a badge-tag target (string form).
pub const CLI_FAILOVER_FIELD: &str = "cli_failover_target";
/// Row field for a numeric Codex id target (legacy form ACC also writes).
pub const FAILOVER_FIELD: &str = "codex_failover_target";

/// Parse the public mode arguments into an all-instances flag and instance id.
/// Parameters: mode - `single` or `all`; instance_id - clicked id for `single`.
/// Returns: Ok((all, Some(id))) for `single`, Ok((true, None)) for `all`.
/// Err: usage message for anything else.
fn parse_mode(mode: &str, instance_id: Option<&str>) -> Result<(bool, Option<i64>), String> {
    eprintln!("mode={mode}, instance_id={instance_id:?}");
    let result = match mode {
        "all" => {
            if instance_id.is_some() {
                return Err("all mode takes no instance id".to_string());
            }
            Ok((true, None))
        }
        "single" => {
            let raw = instance_id.ok_or_else(|| {
                "single mode requires one positive instance id, e.g. single 2".to_string()
            })?;
            let id: i64 = raw
                .parse()
                .ok()
                .filter(|id| *id > 0)
                .ok_or_else(|| format!("invalid instance id: {raw}"))?;
            Ok((false, Some(id)))
        }
        other => Err(format!(
            "unknown mode '{other}'; usage: codex-failover-click single <id> | all"
        )),
    };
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

/// The Codex instance a live console row runs on.
/// Parameters: row - one ACC session registry entry; selected - persisted selection id.
/// Returns: the `launch_env.ACC_CODEX_INSTANCE` pin, else the selection, else 0.
fn current_instance(row: &Value, selected: i64) -> i64 {
    let pinned = row
        .get("launch_env")
        .and_then(Value::as_object)
        .and_then(|env| env.get("ACC_CODEX_INSTANCE"))
        .and_then(Value::as_str)
        .and_then(|raw| raw.parse::<i64>().ok())
        .filter(|id| *id > 0);
    pinned.unwrap_or(selected)
}

/// Persist one destination on a row, mirroring ACC's `_store_cli_target`:
/// a CX-to-CX destination keeps the legacy integer `codex_failover_target`
/// form, any other badge tag uses the string `cli_failover_target` form, and
/// off removes both fields.
/// Parameters: row - mutable registry row; current - source badge tag (`CXn`);
///   next - next destination tag, None for off.
/// Returns: the persisted value (int, string tag, or 0) for the change record.
fn store_target(row: &mut Value, current: &str, next: Option<&str>) -> Value {
    eprintln!("row={row}, current={current}, next={next:?}");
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
        match &result {
            Value::Number(id) if id.as_i64().is_some_and(|id| id > 0) => {
                map.insert(FAILOVER_FIELD.to_string(), result.clone());
            }
            Value::String(tag) if !tag.is_empty() => {
                map.insert(CLI_FAILOVER_FIELD.to_string(), result.clone());
            }
            _ => {}
        }
    }
    eprintln!("{result}");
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
        && snapshot.get("error").is_none();
    eprintln!("{result}");
    result
}

/// Build the ordered failover destination tags, mirroring ACC's
/// `available_cli_instances`: every registered Codex account id first
/// (`CX1`, `CX2`, …), then one tag per other enabled, verified CLI from this
/// poller's own status.json (`VB1`, `CC1`, `GK1`, `OC1`, `OA1`).
/// Parameters: home - user home used to resolve state dirs; codex_ids -
///   sorted registered Codex account ids.
/// Returns: the ordered destination tags.
fn available_cli_tags(home: &Path, codex_ids: &[i64]) -> Vec<String> {
    eprintln!("home={home:?}, codex_ids={codex_ids:?}");
    let mut tags: Vec<String> = codex_ids.iter().map(|id| format!("CX{id}")).collect();
    if let Ok(text) = fs::read_to_string(crate::poller::status_path(Some(home))) {
        if let Ok(status) = serde_json::from_str::<Value>(&text) {
            if let Some(clis) = status.get("clis").and_then(Value::as_object) {
                // Order mirrors ACC's KIND_TO_CLI (codex first, handled above).
                for (cli, prefix) in [
                    ("vibe", "VB"),
                    ("claude_code", "CC"),
                    ("grok", "GK"),
                    ("opencode_go", "OC"),
                    ("openrouter", "OA"),
                ] {
                    let Some(snapshot) = clis.get(cli) else {
                        continue;
                    };
                    if snapshot.get("enabled").and_then(Value::as_bool) != Some(true) {
                        continue;
                    }
                    if usable_cli_account(snapshot) {
                        tags.push(format!("{prefix}1"));
                    }
                }
            }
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

/// Decide whether a registry row is a clickable live Codex console.
/// Parameters: row - one ACC session registry entry; selected - persisted
///   selection id; all - cycle every instance; wanted - clicked instance id.
/// Returns: the row's current instance id when it matches the click, else None.
fn matched_instance(row: &Value, selected: i64, all: bool, wanted: Option<i64>) -> Option<i64> {
    if row.get("kind").and_then(Value::as_str) != Some("codex") {
        return None;
    }
    if row
        .get("tmux_name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .is_empty()
    {
        return None;
    }
    let row_tags = row.get("session_tags").and_then(Value::as_array);
    if row_tags.is_some_and(|tags| {
        tags.iter()
            .any(|tag| tag.as_str() == Some(TRANSFERRED_SOURCE_SESSION_TAG))
    }) {
        return None;
    }
    let current = current_instance(row, selected);
    if current <= 0 || (!all && Some(current) != wanted) {
        return None;
    }
    Some(current)
}

/// Cycle the failover target of the selected live Codex consoles under the lock.
/// One next destination is computed per source instance from that instance's
/// displayed target — the first matched row carrying a target, mirroring the
/// poller's first-wins arrow — and the same next is stored on every row of the
/// instance, so rows that disagree still move together and NONE sticks.
/// Parameters: mode - `single` or `all`; instance_id - clicked id for `single`;
///   home - user home used to resolve the ACC tracker state dir.
/// Returns: one record per changed session, or a usage error.
pub fn cycle_failover_targets(
    mode: &str,
    instance_id: Option<&str>,
    home: &Path,
) -> Result<Vec<Value>, String> {
    eprintln!("mode={mode}, instance_id={instance_id:?}, home={home:?}");
    let (all, wanted) = parse_mode(mode, instance_id)?;
    let state_dir = tracker_state_dir(home);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64();
    let restricted = weekly_restricted_accounts(&state_dir, now);
    if wanted.is_some_and(|id| restricted.contains(&id)) {
        eprintln!("[]");
        return Ok(Vec::new());
    }
    let (accounts, selected) = load_codex_account_registry(home);
    let mut ids: Vec<i64> = accounts
        .iter()
        .map(|row| row.id)
        .filter(|id| !restricted.contains(id))
        .collect();
    ids.sort_unstable();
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
        let tags = available_cli_tags(home, &ids);
        // Pass 1: collect the displayed target per source instance — the first
        // matched row carrying a target other than the instance itself, exactly
        // what the poller's first-wins `codex_failover_targets` shows on the
        // tile — and derive one next destination per instance from it.
        let mut displayed: HashMap<i64, String> = HashMap::new();
        let mut matched: Vec<i64> = Vec::new();
        for row in sessions.values() {
            let Some(current) = matched_instance(row, selected, all, wanted) else {
                continue;
            };
            if restricted.contains(&current) {
                continue;
            }
            if !matched.contains(&current) {
                matched.push(current);
            }
            let current_tag = format!("CX{current}");
            let target = target_tag(row);
            if !target.is_empty() && target != current_tag {
                displayed.entry(current).or_insert(target);
            }
        }
        let mut next_by_instance: HashMap<i64, Option<String>> = HashMap::new();
        for current in &matched {
            let current_tag = format!("CX{current}");
            let choices: Vec<String> = tags
                .iter()
                .filter(|tag| **tag != current_tag)
                .cloned()
                .collect();
            let previous = displayed.get(current).map(String::as_str).unwrap_or("");
            next_by_instance.insert(*current, next_choice(previous, &choices));
        }
        // Pass 2: store the instance's single next destination on every one of
        // its matched rows, so the arrow the poller shows cannot oscillate.
        let mut records = Vec::new();
        for (key, row) in sessions.iter_mut() {
            let Some(current) = matched_instance(row, selected, all, wanted) else {
                continue;
            };
            let current_tag = format!("CX{current}");
            let Some(next) = next_by_instance.get(&current) else {
                continue;
            };
            let target = store_target(row, &current_tag, next.as_deref());
            records.push(json!({
                "session_id": row.get("id").cloned().unwrap_or(Value::String(key.clone())),
                "from": current_tag,
                "target": target,
            }));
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
/// Parameters: mode - `single` or `all`; instance_id - clicked id for `single`;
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
            assert!(registry["sessions"][id].get(FAILOVER_FIELD).is_none(), "{id} int field removed");
            assert!(registry["sessions"][id].get(CLI_FAILOVER_FIELD).is_none(), "{id} tag field removed");
        }
        assert!(registry["sessions"]["cx2-a"].get(FAILOVER_FIELD).is_none(), "untouched");
        // Clicking again cycles from off to the first choice on every row.
        let second = cycle_failover_targets("single", Some("1"), &sandbox.home).unwrap();
        assert_eq!(second.len(), 3);
        for record in &second {
            assert_eq!(record["target"], json!(2), "off -> first choice on all rows");
        }
        let registry = read_registry(&sandbox.home);
        for id in ["cx1-main", "cx1-a", "cx1-b"] {
            assert_eq!(registry["sessions"][id][FAILOVER_FIELD], json!(2), "{id} back to CX2");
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
            assert_eq!(record["target"], json!(0), "displayed CX1 is last choice, so off");
        }
        let registry = read_registry(&sandbox.home);
        for id in ["cx2-self", "cx2-a", "cx2-b"] {
            assert!(registry["sessions"][id].get(FAILOVER_FIELD).is_none(), "{id} off");
        }
        println!("None");
    }
}
