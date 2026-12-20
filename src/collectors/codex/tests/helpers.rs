//! Tests: helpers.
#![allow(unused_imports)]
use super::*;
use crate::collectors::codex::*;
use crate::test_support::{
    codex_token_count_event, codex_token_count_event_at, write_codex_auth, write_codex_rollout,
    Sandbox,
};
use serde_json::json;

    /// Wall clock used by the fixtures below: just after their rollout
    /// timestamps and before every `resets_at` they carry, so window
    /// selection is exercised without the readings counting as expired.
    pub const FIXTURE_NOW: f64 = 1_783_075_290.0;

    pub fn write_registry(home: &Path, instances: &Value, selected: i64) {
        let dir = crate::collectors::codex::tracker_state_dir(home);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join(crate::collectors::codex::CODEX_INSTANCES_FILE),
            serde_json::to_string(&json!({
                "version": 1,
                "selected": selected,
                "instances": instances
            }))
            .unwrap(),
        )
        .unwrap();
    }

    pub fn write_rollout_at(codex_home: &Path, day: &str, name: &str, events: &[Value]) {
        let day_dir = codex_home.join("sessions").join(day);
        std::fs::create_dir_all(&day_dir).unwrap();
        let mut text = String::new();
        for event in events {
            text.push_str(&serde_json::to_string(event).unwrap());
            text.push('\n');
        }
        std::fs::write(day_dir.join(name), text).unwrap();
    }

    /// Write an ACC session registry fixture for failover-target checks.
    /// Parameters: home - isolated home; sessions - the `sessions` object.
    /// Returns: None.
    pub fn write_session_registry(home: &Path, sessions: &Value) {
        println!("home={home:?}, sessions={sessions}");
        let dir = tracker_state_dir(home).join("sessions");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("registry.json"),
            serde_json::to_string(&json!({"sessions": sessions})).unwrap(),
        )
        .unwrap();
        println!("None");
    }
