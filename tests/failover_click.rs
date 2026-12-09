//! Exercise the taskbar helper with a caller that delays reading stdout.
use std::fs::{self, File};
use std::os::fd::AsRawFd;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

/// Apply a single-instance click even while stdout is an unread pipe.
/// Parameters: none.
/// Returns: None after the registry update and lock release are confirmed.
#[test]
fn single_click_releases_registry_lock_with_unread_stdout() {
    println!("parameters=none");
    let temp = tempfile::tempdir().unwrap();
    let state = temp.path();
    fs::create_dir(state.join("sessions")).unwrap();
    fs::write(
        state.join("codex-instances.json"),
        json!({"selected": 1, "instances": [
            {"id": 1, "home": state.join("codex")},
            {"id": 2, "home": state.join("codex-account-2")}
        ]})
        .to_string(),
    )
    .unwrap();
    let registry = state.join("sessions/registry.json");
    let fixture = json!({"sessions": {"abc": {
        "id": "abc", "kind": "codex", "tmux_name": "acc-codex-abc",
        "launch_env": {"ACC_CODEX_INSTANCE": "1"},
        "copy_prompt": "x".repeat(256 * 1024)
    }}});
    fs::write(&registry, fixture.to_string()).unwrap();

    let mut child = Command::new(env!("CARGO_BIN_EXE_agentic-cli-status"))
        .args(["codex-failover-click", "single", "1"])
        .env("CODEX_AGENT_TRACKER_STATE_DIR", state)
        .env("HOME", state)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break Some(status);
        }
        if Instant::now() >= deadline {
            break None;
        }
        thread::sleep(Duration::from_millis(10));
    };
    let lock = File::open(state.join("sessions/registry.lock")).unwrap();
    let unlocked = unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0;
    if status.is_none() {
        child.kill().unwrap();
        child.wait().unwrap();
    }
    assert!(unlocked, "an unread stdout pipe kept ACC's registry locked");
    assert!(
        status.is_some_and(|status| status.success()),
        "helper did not exit successfully"
    );
    let document: Value = serde_json::from_slice(&fs::read(registry).unwrap()).unwrap();
    let mut expected = fixture;
    expected["sessions"]["abc"]["codex_failover_target"] = json!(2);
    assert_eq!(document, expected);
    println!("None");
}

/// Skip floor-blocked destinations and ignore clicks sourced from those tiles.
/// Parameters: none.
/// Returns: None after the public click command has cycled and recovered at reset.
#[test]
fn weekly_floor_filters_click_sources_and_destinations_until_reset() {
    println!("parameters=none");
    let temp = tempfile::tempdir().unwrap();
    let state = temp.path();
    fs::create_dir(state.join("sessions")).unwrap();
    let instances = [1, 2, 3].map(|id| {
        json!({
            "id": id, "home": state.join(format!("codex-account-{id}"))
        })
    });
    fs::write(
        state.join("codex-instances.json"),
        json!({"selected": 1, "instances": instances}).to_string(),
    )
    .unwrap();
    let registry = state.join("sessions/registry.json");
    let rows = json!({"sessions": {
        "one": {"id": "one", "kind": "codex", "tmux_name": "acc-one",
                "launch_env": {"ACC_CODEX_INSTANCE": "1"}},
        "two": {"id": "two", "kind": "codex", "tmux_name": "acc-two",
                "launch_env": {"ACC_CODEX_INSTANCE": "2"}}
    }});
    let snapshot = state.join("agent_status_snapshot.json");
    for (deadline, id, expected) in [
        (i64::MAX / 2, "2", json!([])),
        (i64::MAX / 2, "1", json!([3])),
        (0, "1", json!([2])),
    ] {
        fs::write(&registry, rows.to_string()).unwrap();
        fs::write(
            &snapshot,
            json!({"codex_weekly_restricted": {"2": deadline}}).to_string(),
        )
        .unwrap();
        let result = Command::new(env!("CARGO_BIN_EXE_agentic-cli-status"))
            .args(["codex-failover-click", "single", id])
            .env("CODEX_AGENT_TRACKER_STATE_DIR", state)
            .env("XDG_STATE_HOME", state)
            .env("HOME", state)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let updates: Vec<Value> = serde_json::from_slice(&result.stdout).unwrap();
        let targets: Vec<_> = updates
            .into_iter()
            .map(|row| row["target"].clone())
            .collect();
        assert_eq!(json!(targets), expected, "account {id}, reset {deadline}");
    }
    println!("None");
}
