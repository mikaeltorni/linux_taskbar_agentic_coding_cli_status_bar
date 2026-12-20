//! Failover schedule state, registry fields, and per-mode choice parsing.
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

/// Parse a click scope and source badge (or legacy numeric CX id).
/// Parameters: mode - click verb; instance_id - selected account operand.
/// Returns: scope, normalized source and five-hour opt-in, or a usage error.
pub fn parse_mode(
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
pub fn scoped_choices(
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
pub fn target_tag(row: &Value) -> String {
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
pub fn next_choice(target: &str, choices: &[String]) -> Option<String> {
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
pub fn store_target(row: &mut Value, current: &str, next: Option<&str>, on_5h: bool) -> Value {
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
pub fn usable_cli_account(snapshot: &Value) -> bool {
    eprintln!("snapshot={snapshot}");
    let result = snapshot.get("available").and_then(Value::as_bool) == Some(true)
        && snapshot.get("enabled").and_then(Value::as_bool) != Some(false)
        && snapshot.get("authenticated").and_then(Value::as_bool) != Some(false)
        && snapshot.get("stale").and_then(Value::as_bool) != Some(true)
        && snapshot.get("error").is_none_or(Value::is_null);
    eprintln!("{result}");
    result
}
