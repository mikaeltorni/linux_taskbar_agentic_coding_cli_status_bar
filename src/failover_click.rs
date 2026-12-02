//! Taskbar Alt+click failover: cycle ACC's persisted Codex failover targets.
//!
//! The GNOME Shell extension calls `agentic-cli-status codex-failover-click
//! single <id>` on an Alt+click of one `CXN` tile and `... all` on
//! Shift+Alt+click, mirroring the CLI-side banner group sync. The new target
//! is written into Agent Command Center's session registry
//! (`sessions/registry.json`, guarded by the same `sessions/registry.lock`
//! flock ACC's `locked_registry` takes), so ACC's own `auto_failover_once`
//! applies the simple 2->1 switch (CX2 -> CX1) when the ratelimit is hit.
//! Only the target field is touched; the row and every other field stay
//! byte-identical in meaning.

use std::fs::{self, OpenOptions};
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};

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
    println!("mode={mode}, instance_id={instance_id:?}");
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
    println!("{result:?}");
    result
}

/// Read the row's current failover destination as a badge tag.
/// Parameters: row - one ACC session registry entry.
/// Returns: `CXn` for a stored destination, or "" when failover is off.
fn target_tag(row: &Value) -> String {
    println!("row={row}");
    if let Some(tag) = row.get(CLI_FAILOVER_FIELD).and_then(Value::as_str) {
        if !tag.is_empty() {
            println!("{tag}");
            return tag.to_string();
        }
    }
    let result = match row.get(FAILOVER_FIELD).and_then(Value::as_i64) {
        Some(id) if id > 0 => format!("CX{id}"),
        _ => String::new(),
    };
    println!("{result:?}");
    result
}

/// Advance through ordered destinations without wrapping past the last one.
/// Parameters: target - current selection tag; choices - ordered alternatives.
/// Returns: the next choice, or None for off (matches ACC's `_next_choice`).
fn next_choice(target: &str, choices: &[String]) -> Option<String> {
    println!("target={target}, choices={choices:?}");
    if choices.is_empty() {
        println!("None");
        return None;
    }
    let position = choices
        .iter()
        .position(|choice| choice == target)
        .map(|index| index + 1)
        .unwrap_or(0);
    let result = if position < choices.len() {
        Some(choices[position].clone())
    } else {
        None
    };
    println!("{result:?}");
    result
}

/// The Codex instance a live console row runs on.
/// Parameters: row - one ACC session registry entry; selected - persisted selection id.
/// Returns: the `launch_env.ACC_CODEX_INSTANCE` pin, else the selection, else 0.
fn current_instance(row: &Value, selected: i64) -> i64 {
    println!("row={row}, selected={selected}");
    let pinned = row
        .get("launch_env")
        .and_then(Value::as_object)
        .and_then(|env| env.get("ACC_CODEX_INSTANCE"))
        .and_then(Value::as_str)
        .and_then(|raw| raw.parse::<i64>().ok())
        .filter(|id| *id > 0);
    let result = pinned.unwrap_or(selected);
    println!("{result}");
    result
}

/// Persist one destination on a row, mirroring ACC's `_store_failover_target`.
/// Parameters: row - mutable registry row; target - next instance id, None for off.
/// Returns: None.
fn store_target(row: &mut Value, target: Option<i64>) {
    println!("row={row}, target={target:?}");
    if let Some(map) = row.as_object_mut() {
        map.remove(CLI_FAILOVER_FIELD);
        map.remove(FAILOVER_FIELD);
        if let Some(id) = target.filter(|id| *id > 0) {
            map.insert(FAILOVER_FIELD.to_string(), json!(id));
        }
    }
    println!("None");
}

/// Cycle the failover target of the selected live Codex consoles under the lock.
/// Parameters: mode - `single` or `all`; instance_id - clicked id for `single`;
///   home - user home used to resolve the ACC tracker state dir.
/// Returns: one record per changed session, or a usage error.
pub fn cycle_failover_targets(
    mode: &str,
    instance_id: Option<&str>,
    home: &Path,
) -> Result<Vec<Value>, String> {
    println!("mode={mode}, instance_id={instance_id:?}, home={home:?}");
    let (all, wanted) = parse_mode(mode, instance_id)?;
    let state_dir = tracker_state_dir(home);
    let (accounts, selected) = load_codex_account_registry(home);
    let mut ids: Vec<i64> = accounts.iter().map(|row| row.id).collect();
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
        let mut records = Vec::new();
        for (key, row) in sessions.iter_mut() {
            if row.get("kind").and_then(Value::as_str) != Some("codex") {
                continue;
            }
            if row
                .get("tmux_name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .is_empty()
            {
                continue;
            }
            let tags = row.get("session_tags").and_then(Value::as_array);
            if tags.is_some_and(|tags| {
                tags.iter()
                    .any(|tag| tag.as_str() == Some(TRANSFERRED_SOURCE_SESSION_TAG))
            }) {
                continue;
            }
            let current = current_instance(row, selected);
            if current <= 0 || (!all && Some(current) != wanted) {
                continue;
            }
            let choices: Vec<String> = ids
                .iter()
                .filter(|id| **id != current)
                .map(|id| format!("CX{id}"))
                .collect();
            let next = next_choice(&target_tag(row), &choices).and_then(|tag| {
                tag.strip_prefix("CX")
                    .and_then(|digits| digits.parse::<i64>().ok())
            });
            store_target(row, next);
            records.push(json!({
                "session_id": row.get("id").cloned().unwrap_or(Value::String(key.clone())),
                "from": format!("CX{current}"),
                "target": next.unwrap_or(0),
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
    unsafe { libc::flock(fd, libc::LOCK_UN) };
    println!("{result:?}");
    result
}

/// Run the `codex-failover-click` subcommand and print the change records.
/// Parameters: mode - `single` or `all`; instance_id - clicked id for `single`;
///   home - user home used to resolve the ACC tracker state dir.
/// Returns: process exit status: 0 after applying, 2 for a usage error.
pub fn run(mode: &str, instance_id: Option<&str>, home: &Path) -> i32 {
    println!("mode={mode}, instance_id={instance_id:?}, home={home:?}");
    match cycle_failover_targets(mode, instance_id, home) {
        Ok(records) => {
            println!(
                "{}",
                serde_json::to_string(&records).unwrap_or_else(|_| "[]".to_string())
            );
            println!("0");
            0
        }
        Err(exc) => {
            eprintln!("codex-failover-click: {exc}");
            println!("2");
            2
        }
    }
}

/// Return the user home the poller resolves state directories against.
/// Parameters: none.
/// Returns: `$HOME`, or `/` when unset.
pub fn default_home() -> PathBuf {
    println!("parameters=none");
    let result = PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/".into()));
    println!("{}", result.display());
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
}
