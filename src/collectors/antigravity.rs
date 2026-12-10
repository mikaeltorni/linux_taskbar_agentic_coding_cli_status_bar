//! Read account quotas through the managed Antigravity CLI.

use std::{
    path::Path,
    process::{Command, Stdio},
};

use serde_json::Value;

use crate::{
    collectors::to_epoch,
    snapshot::{snapshot, Window},
};

const SOURCE: &str = "antigravity_usage";
const QUOTA_REFRESH_SECONDS: f64 = 60.0;
const QUOTA_RETRY_SECONDS: f64 = 10.0;

/// Normalize known quota buckets into ordered bar windows.
/// Parameters: document - decoded native usage response.
/// Returns: valid quota windows from a successful response.
fn usage_windows(document: &Value) -> Vec<Window> {
    println!("successful={}", document["status"] == "SUCCESS");
    let mut windows = Vec::new();
    if document["status"] == "SUCCESS" && document["command"]["name"] == "usage" {
        let groups = document["command"]["data"]["groups"]
            .as_array()
            .into_iter()
            .flatten();
        let buckets: Vec<_> = groups
            .flat_map(|group| group["buckets"].as_array().into_iter().flatten())
            .collect();
        for (id, label) in [
            ("gemini-5h", "5h"),
            ("gemini-weekly", "week"),
            ("3p-5h", "Claude/GPT 5h"),
            ("3p-weekly", "Claude/GPT week"),
        ] {
            if let Some(bucket) = buckets.iter().find(|bucket| bucket["id"] == id) {
                if let Some(remaining) = bucket["remaining_fraction"]
                    .as_f64()
                    .filter(|n| (0.0..=1.0).contains(n))
                {
                    windows.push(Window {
                        label: label.into(),
                        used_percent: (1.0 - remaining) * 100.0,
                        resets_at: to_epoch(&bucket["reset_time"]).filter(|epoch| *epoch > 0),
                    });
                }
            }
        }
    }
    println!("{windows:?}");
    windows
}

/// Query native quotas, retrying unavailable readings before the regular refresh.
/// Parameters: home - target account home; last - prior snapshot; now - current epoch.
/// Returns: shared status snapshot for the Antigravity bar segment.
pub fn collect_antigravity(home: &Path, last: Option<&Value>, now: f64) -> Value {
    println!("home={home:?} last_present={} now={now}", last.is_some());
    if let Some(previous) = last.filter(|entry| entry["source"] == SOURCE) {
        let delay = if previous["error"].is_string() {
            QUOTA_RETRY_SECONDS
        } else {
            QUOTA_REFRESH_SECONDS
        };
        if previous["attempted_at"]
            .as_f64()
            .is_some_and(|at| (0.0..delay).contains(&(now - at)))
        {
            println!("{previous}");
            return previous.clone();
        }
    }
    let binary = home.join(".local/share/linux_codex_claude_code_setup/antigravity/agy");
    let output = Command::new("timeout")
        .arg("12")
        .arg(binary)
        .args(["usage", "--json"])
        .env("HOME", home)
        .env("AGY_CLI_DISABLE_AUTO_UPDATE", "true")
        .current_dir(std::env::temp_dir())
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    let document = output
        .ok()
        .filter(|result| result.status.success())
        .and_then(|result| serde_json::from_slice::<Value>(&result.stdout).ok());
    let windows = document.as_ref().map(usage_windows).unwrap_or_default();
    let observed = !windows.is_empty();
    let mut result = snapshot(
        SOURCE,
        observed.then_some(now),
        None,
        windows,
        (!observed).then(|| "Antigravity quota unavailable".into()),
    );
    result["attempted_at"] = Value::from(now);
    println!("{result}");
    result
}
