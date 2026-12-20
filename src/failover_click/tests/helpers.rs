//! Tests: helpers.
#![allow(unused_imports)]
use super::*;
use crate::failover_click::*;
use crate::test_support::Sandbox;
use serde_json::json;

    /// Write an ACC instance registry and session registry fixture.
    /// Parameters: home - isolated home; sessions - the `sessions` object.
    /// Returns: None.
    pub fn write_state(home: &Path, sessions: &Value) {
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
    pub fn read_registry(home: &Path) -> Value {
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
    pub fn write_status(home: &Path, clis: &Value) {
        println!("home={home:?}, clis={clis}");
        let path = crate::poller::status_path(Some(home));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, json!({"clis": clis}).to_string()).unwrap();
        println!("None");
    }

    pub fn fixture_sessions() -> Value {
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
