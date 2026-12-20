//! Failover target parsing from live console rows and badge tags.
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

/// ACC registry tag marking a session row that was transferred away.
pub const TRANSFERRED_SOURCE_SESSION_TAG: &str = "trasfered";

/// Parse a stored failover destination into its published form.
///
/// Accepts the badge tag form (`CX2`, `VB1`) and the legacy numeric form.
/// CX destinations keep the numeric `failover_target` shape; targets pointing
/// at another provider publish the badge tag string so the taskbar can paint
/// e.g. `→VB1`.
/// Parameters: raw - raw `cli_failover_target` / `codex_failover_target` value.
/// Returns: the destination as an int (CX id) or a tag string, or None.
pub fn parse_failover_target(raw: &Value) -> Option<Value> {
    println!("raw={raw}");
    let result = match raw {
        Value::Number(number) => number.as_i64().filter(|id| *id > 0).map(Value::from),
        Value::String(tag) => {
            if let Some(digits) = tag.strip_prefix("CX") {
                digits
                    .parse::<i64>()
                    .ok()
                    .filter(|id| *id > 0)
                    .map(Value::from)
            } else if is_badge_tag(tag) {
                Some(Value::from(tag.as_str()))
            } else {
                None
            }
        }
        _ => None,
    };
    println!("{result:?}");
    result
}

/// Check whether a string is a two-letter-prefixed badge tag like `VB1`.
/// Parameters: tag - candidate string.
/// Returns: true for `XXn` shapes with a positive number.
pub fn is_badge_tag(tag: &str) -> bool {
    println!("tag={tag}");
    let bytes = tag.as_bytes();
    let result = bytes.len() >= 3
        && bytes[..2].iter().all(u8::is_ascii_uppercase)
        && bytes[2..].iter().all(u8::is_ascii_digit)
        && bytes[2] != b'0';
    println!("{result}");
    result
}

/// Resolve the Codex account recorded for a launch, matching ACC's tracker.
/// Parameters: row - registry row; accounts - registered Codex homes;
///   user_home - home used for the built-in CX1 fallback on a primary-only install.
/// Returns: the pinned or home-matched account, or None without a binding.
pub fn bound_codex_instance(
    row: &Value,
    accounts: &[CodexAccountInstance],
    user_home: &Path,
) -> Option<i64> {
    // This also runs under ACC's registry lock; keep it free of I/O.
    let env = &row["launch_env"];
    if let Some(raw) = env["ACC_CODEX_INSTANCE"].as_str().map(str::trim) {
        if !raw.is_empty() && raw.bytes().all(|byte| byte.is_ascii_digit()) {
            return raw.parse::<i64>().ok().filter(|id| *id > 0);
        }
    }
    let home = Path::new(env["CODEX_HOME"].as_str()?.trim());
    if accounts.is_empty() {
        return (home == user_home.join(".codex")).then_some(1);
    }
    accounts.iter().find(|account| account.home == home).map(|account| account.id)
}

/// Map each live Codex instance id to the failover target its consoles use.
///
/// Reads ACC's `sessions/registry.json`: every live Codex console row (one
/// with a tmux name that was not transferred away) contributes its stored
/// `cli_failover_target`/`codex_failover_target` for the instance it runs on
/// (the launch pin or recorded `CODEX_HOME`). This is
/// the mapping ACC applies automatically on quota exhaustion and that the
/// taskbar cycles with left-click / Alt+left-click.
/// Parameters: home - user home used to resolve the ACC tracker state dir.
/// Returns: source instance id mapped to its destination and optional 5h trigger.
pub fn codex_failover_targets(home: &Path) -> HashMap<i64, FailoverSchedule> {
    println!("home={home:?}");
    let path = tracker_state_dir(home)
        .join("sessions")
        .join("registry.json");
    let Ok(text) = std::fs::read_to_string(&path) else {
        println!("{{}}");
        return HashMap::new();
    };
    let Ok(document) = serde_json::from_str::<Value>(&text) else {
        println!("{{}}");
        return HashMap::new();
    };
    let accounts = load_codex_account_instances(home);
    let mut targets = HashMap::new();
    let Some(sessions) = document.get("sessions").and_then(Value::as_object) else {
        println!("{{}}");
        return targets;
    };
    for row in sessions.values() {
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
        let Some(current) = bound_codex_instance(row, &accounts, home) else {
            continue;
        };
        let target = ["cli_failover_target", "codex_failover_target"]
            .iter()
            .find_map(|field| row.get(field).and_then(parse_failover_target));
        if let Some(target) = target {
            if target != current {
                targets.entry(current).or_insert(FailoverSchedule {
                    on_5h: row[FAILOVER_ON_5H_FIELD] == true,
                    target,
                });
            }
        }
    }
    println!("{targets:?}");
    targets
}
