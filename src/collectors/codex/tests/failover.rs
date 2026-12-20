//! Tests: failover.
#![allow(unused_imports)]
use super::*;
use crate::collectors::codex::*;
use crate::test_support::{
    codex_token_count_event, codex_token_count_event_at, write_codex_auth, write_codex_rollout,
    Sandbox,
};
use serde_json::json;

    #[test]
    pub fn failover_targets_follow_live_console_rows_only() {
        println!("parameters=none");
        let sandbox = Sandbox::new();
        let primary = sandbox.home.join(".codex");
        let extra = sandbox.home.join(".codex-account-2");
        write_registry(
            &sandbox.home,
            &json!([
                {"id": 1, "home": primary.to_string_lossy(), "label": ""},
                {"id": 2, "home": extra.to_string_lossy(), "label": "main"},
            ]),
            2,
        );
        write_session_registry(
            &sandbox.home,
            &json!({
                "on-two": {"id": "on-two", "kind": "codex", "tmux_name": "acc-a",
                    "launch_env": {"ACC_CODEX_INSTANCE": "2"}, "cli_failover_target": "CX1"},
                "on-one-legacy-int": {"id": "on-one-legacy-int", "kind": "codex", "tmux_name": "acc-b",
                    "launch_env": {"ACC_CODEX_INSTANCE": "1"}, "codex_failover_target": 2},
                "moved-away": {"id": "moved-away", "kind": "codex", "tmux_name": "acc-c",
                    "launch_env": {"ACC_CODEX_INSTANCE": "2"}, "cli_failover_target": "CX1",
                    "session_tags": ["trasfered"]},
                "no-console": {"id": "no-console", "kind": "codex",
                    "launch_env": {"ACC_CODEX_INSTANCE": "2"}, "cli_failover_target": "CX1"},
                "other-cli": {"id": "other-cli", "kind": "grok", "tmux_name": "acc-d",
                    "launch_env": {}, "cli_failover_target": "CX1"},
                "self-target": {"id": "self-target", "kind": "codex", "tmux_name": "acc-e",
                    "launch_env": {"ACC_CODEX_INSTANCE": "1"}, "cli_failover_target": "CX1"},
                "fallback-selected": {"id": "fallback-selected", "kind": "codex", "tmux_name": "acc-f",
                    "launch_env": {}, "cli_failover_target": "CX1"}
            }),
        );
        let targets = codex_failover_targets(&sandbox.home);
        // Pinned CX2 consoles fail over 2->1;
        // the CX1 legacy int target 1->2 is kept; self-targets and moved-away
        // rows contribute nothing.
        assert_eq!(targets.get(&2).map(|row| &row.target), Some(&json!(1)));
        assert_eq!(targets.get(&1).map(|row| &row.target), Some(&json!(2)));
        assert_eq!(targets.len(), 2);
    }

    #[test]
    pub fn failover_targets_keep_non_codex_badge_tags() {
        println!("parameters=none");
        let sandbox = Sandbox::new();
        write_registry(
            &sandbox.home,
            &json!([
                {"id": 1, "home": sandbox.home.join(".codex").to_string_lossy()},
                {"id": 2, "home": sandbox.home.join(".codex-account-2").to_string_lossy()},
            ]),
            2,
        );
        write_session_registry(
            &sandbox.home,
            &json!({
                "to-vibe": {"id": "to-vibe", "kind": "codex", "tmux_name": "acc-v",
                    "launch_env": {"ACC_CODEX_INSTANCE": "2"}, "cli_failover_target": "VB1"},
            }),
        );
        let targets = codex_failover_targets(&sandbox.home);
        assert_eq!(
            targets.get(&2).map(|row| &row.target),
            Some(&json!("VB1")),
            "a provider tag publishes as a string so the bar can paint ->VB1"
        );
        println!("None");
    }

    #[test]
    pub fn instance_snapshots_carry_failover_target() {
        println!("parameters=none");
        let sandbox = Sandbox::new();
        let primary = sandbox.home.join(".codex");
        let extra = sandbox.home.join(".codex-account-2");
        write_registry(
            &sandbox.home,
            &json!([
                {"id": 1, "home": primary.to_string_lossy(), "label": ""},
                {"id": 2, "home": extra.to_string_lossy(), "label": "main"},
            ]),
            2,
        );
        write_session_registry(
            &sandbox.home,
            &json!({
                "on-two": {"id": "on-two", "kind": "codex", "tmux_name": "acc-a",
                    "launch_env": {"ACC_CODEX_INSTANCE": "2"}, "cli_failover_target": "CX1"}
            }),
        );
        let result = collect_codex_accounts(&sandbox.home, Some(FIXTURE_NOW), None);
        let instances = result["instances"].as_array().unwrap();
        assert_eq!(instances[0]["id"], json!(1));
        assert!(instances[0]["failover_target"].is_null());
        assert_eq!(instances[1]["id"], json!(2));
        assert_eq!(instances[1]["failover_target"], json!(1));
        // The combined top-level snapshot mirrors the selected instance (2).
        assert_eq!(result["selected"], json!(2));
        assert_eq!(result["failover_target"], json!(1));
        let mut registry: Value = serde_json::from_slice(
            &std::fs::read(tracker_state_dir(&sandbox.home).join("sessions/registry.json")).unwrap()
        ).unwrap();
        registry["sessions"]["on-two"]["cli_failover_target"] = json!("VB1");
        registry["sessions"]["on-two"]["cli_failover_on_5h"] = json!(true);
        write_session_registry(&sandbox.home, &registry["sessions"]);
        let result = collect_codex_accounts(&sandbox.home, Some(FIXTURE_NOW), None);
        assert_eq!(result["instances"][1]["failover_target"], "VB1");
        assert_eq!(result["instances"][1]["failover_on_5h"], true);
        assert_eq!(result["instances"][0]["failover_on_5h"], false);
        println!("None");
    }
