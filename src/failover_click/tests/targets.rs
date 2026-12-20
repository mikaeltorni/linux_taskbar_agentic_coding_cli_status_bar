//! Tests: targets.
#![allow(unused_imports)]
use super::*;
use crate::failover_click::*;
use crate::test_support::Sandbox;
use serde_json::json;

    #[test]
    pub fn mixed_target_rows_move_together_and_none_sticks() {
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
            assert!(
                registry["sessions"][id].get(FAILOVER_FIELD).is_none(),
                "{id} int field removed"
            );
            assert!(
                registry["sessions"][id].get(CLI_FAILOVER_FIELD).is_none(),
                "{id} tag field removed"
            );
        }
        assert!(
            registry["sessions"]["cx2-a"].get(FAILOVER_FIELD).is_none(),
            "untouched"
        );
        // Clicking again cycles from off to the first choice on every row.
        let second = cycle_failover_targets("single", Some("1"), &sandbox.home).unwrap();
        assert_eq!(second.len(), 3);
        for record in &second {
            assert_eq!(
                record["target"],
                json!(2),
                "off -> first choice on all rows"
            );
        }
        let registry = read_registry(&sandbox.home);
        for id in ["cx1-main", "cx1-a", "cx1-b"] {
            assert_eq!(
                registry["sessions"][id][FAILOVER_FIELD],
                json!(2),
                "{id} back to CX2"
            );
        }
        println!("None");
    }

    #[test]
    pub fn displayed_target_ignores_rows_pointing_at_themselves() {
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
            assert_eq!(
                record["target"],
                json!(0),
                "displayed CX1 is last choice, so off"
            );
        }
        let registry = read_registry(&sandbox.home);
        for id in ["cx2-self", "cx2-a", "cx2-b"] {
            assert!(
                registry["sessions"][id].get(FAILOVER_FIELD).is_none(),
                "{id} off"
            );
        }
        println!("None");
    }
