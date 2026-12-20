//! Tests: cycle.
#![allow(unused_imports)]
use super::*;
use crate::failover_click::*;
use crate::test_support::Sandbox;
use serde_json::json;

    #[test]
    pub fn single_cycles_only_the_clicked_instance_two_to_one() {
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
    pub fn cycling_twice_switches_off_after_the_last_choice() {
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
    pub fn all_cycles_every_live_codex_console() {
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
    pub fn single_cycles_past_codex_to_other_verified_cli_tags() {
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
    pub fn disabled_or_unverified_clis_are_not_choices() {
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
    pub fn usage_errors_change_nothing() {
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
