//! Tests: tiles.
#![allow(unused_imports)]
use super::*;
use crate::failover_click::*;
use crate::test_support::Sandbox;
use serde_json::json;

    /// Cycle provider and Codex accounts through the public helper without changing unrelated rows.
    /// Parameters: none.
    /// Returns: None.
    #[test]
    pub fn quota_tile_sources_cycle_across_cli_kinds() {

        println!("parameters=none");
    let (sandbox, root, path, rows) = quota_tile_sandbox();
    let home = &sandbox.home;
    quota_tile_assertions(home, &root, &path, &rows);
    println!("None");
}

/// Create the sandbox with the session registry and published CLI status.
///
/// Returns: none.
fn quota_tile_sandbox() -> (crate::test_support::Sandbox, std::path::PathBuf, std::path::PathBuf, Value) {
        let sandbox = crate::test_support::Sandbox::new();
        let home = &sandbox.home;
        let root = tracker_state_dir(home);
        fs::create_dir_all(root.join("sessions")).unwrap();
        let path = root.join(REGISTRY_REL);
        let rows = json!({"sessions": {
            "cx": {"kind":"codex","tmux_name":"acc-cx","launch_env":{"ACC_CODEX_INSTANCE":"1"}},
            "vibe": {"kind":"vibe","tmux_name":"acc-vb"},
            "ag": {"kind":"antigravity","tmux_name":"acc-ag"},
            "second-ag": {"kind":"antigravity","tmux_name":"acc-ag-two"},
            "moved": {"kind":"antigravity","tmux_name":"acc-departed","session_tags":[TRANSFERRED_SOURCE_SESSION_TAG]},
            "inactive": {"kind":"vibe"},
            "unavailable": {"kind":"grok","tmux_name":"acc-gk"}
        }});
        write_state(home, &rows["sessions"]);
        let status_path = crate::poller::status_path(Some(home));
        fs::create_dir_all(status_path.parent().unwrap()).unwrap();
        let available = json!({"enabled":true,"available":true,"error":null});
        fs::write(
            &status_path,
            json!({"clis": {
                "codex": {"enabled":true,"instances":[
                    {"id":1,"available":true,"authenticated":true}, {"id":2,"available":false}
                ]},
                "vibe": available, "antigravity": available,
                "grok": {"enabled":true,"available":true,"stale":true},
                "cursor": available
            }})
            .to_string(),
        )
        .unwrap();
        (sandbox, root, path, rows)
}

/// Cycle failover targets and assert the records and untouched rows.
///
/// Returns: none.
fn quota_tile_assertions(home: &std::path::Path, root: &std::path::Path, path: &std::path::Path, rows: &Value) {
        for (source, destination) in [
            ("VB1", "CX1"),
            ("AG1", "CX1"),
            ("CX1", "VB1"),
            ("CX1", "AG1"),
        ] {
            let records = cycle_failover_targets("single", Some(source), home).unwrap();
            assert!(!records.is_empty(), "{source}");
            assert!(
                records
                    .iter()
                    .all(|row| row["from"] == source && row["target"] == destination),
                "{source} -> {destination}: {records:?}"
            );
        }
        let current: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        for (row, target) in [
            ("cx", "AG1"),
            ("vibe", "CX1"),
            ("ag", "CX1"),
            ("second-ag", "CX1"),
        ] {
            assert_eq!(
                current["sessions"][row][CLI_FAILOVER_FIELD], target,
                "{row}"
            );
        }
        let all = cycle_failover_targets("all", None, home).unwrap();
        assert_eq!(all.len(), 4);
        for (source, target) in [
            ("CX1", json!(0)),
            ("VB1", json!("AG1")),
            ("AG1", json!("VB1")),
        ] {
            assert!(
                all.iter()
                    .any(|row| row["from"] == source && row["target"] == target),
                "{source}: {all:?}"
            );
        }
        assert!(cycle_failover_targets("single", Some("CRS1"), home).is_err());
        assert!(cycle_failover_targets("single", Some("GK1"), home)
            .unwrap()
            .is_empty());
        let final_state: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        for row in ["moved", "inactive", "unavailable"] {
            assert_eq!(final_state["sessions"][row], rows["sessions"][row], "{row}");
        }
        // A primary-only installation can have verified usage before ACC writes
        // a numbered account registry. The normal CX1 tile still works.
        fs::remove_file(root.join(crate::collectors::codex::CODEX_INSTANCES_FILE)).unwrap();
        let primary = cycle_failover_targets("single", Some("1"), home).unwrap();
        assert_eq!(primary[0]["target"], "VB1");
}


    /// Exercise both click scopes with three verified CX accounts, VB and AG.
    /// Parameters: none.
    /// Returns: None.
    #[test]
    pub fn tile_click_modes_scope_the_source_and_destination() {

        println!("parameters=none");
    let (sandbox, rows) = tile_click_sandbox();
    let home = &sandbox.home;
    tile_click_assertions(home, &rows);
    println!("None");
}

/// Create the sandbox with three codex accounts, VB and AG sessions, and status.
///
/// Returns: none.
fn tile_click_sandbox() -> (crate::test_support::Sandbox, Value) {
        let sandbox = crate::test_support::Sandbox::new();
        let home = &sandbox.home;
        let root = tracker_state_dir(home);
        let rows = json!({
            "cx": {"kind":"codex","tmux_name":"acc-cx","launch_env":{"CODEX_HOME":home.join(".codex")}},
            "unbound": {"kind":"codex","tmux_name":"acc-unknown","cli_failover_target":"AG1"},
            "cx2": {"kind":"codex","tmux_name":"acc-cx2","launch_env":{"ACC_CODEX_INSTANCE":"2"}},
            "vb": {"kind":"vibe","tmux_name":"acc-vb"},
            "ag": {"kind":"antigravity","tmux_name":"acc-ag"}
        });
        write_state(home, &rows);
        let accounts_file = root.join(crate::collectors::codex::CODEX_INSTANCES_FILE);
        let mut accounts: Value =
            serde_json::from_slice(&fs::read(&accounts_file).unwrap()).unwrap();
        accounts["instances"].as_array_mut().unwrap().push(json!({
            "id": 3, "home": home.join(".codex-account-3"), "label": "third",
        }));
        fs::write(accounts_file, accounts.to_string()).unwrap();
        let available = json!({"enabled":true,"available":true});
        write_status(
            home,
            &json!({
                "codex":{"enabled":true,"instances":[
                    {"id":1,"available":true,"authenticated":true},
                    {"id":2,"available":true,"authenticated":true},
                    {"id":3,"available":true,"authenticated":true},
                ]},
                "antigravity":available, "vibe":available
            }),
        );
        (sandbox, rows)
}

/// Exercise account and provider click modes and assert their targets and registry effects.
///
/// Returns: none.
fn tile_click_assertions(home: &std::path::Path, rows: &Value) {

    tile_click_account_mode_assertions(home, rows);
    tile_click_provider_mode_assertions(home, rows);
    println!("None");
}

/// Exercise the account-5h click mode and assert its records and registry effects.
///
/// Returns: none.
fn tile_click_account_mode_assertions(home: &std::path::Path, rows: &Value) {
        for enabled in [true, false] {
            let records = cycle_failover_targets("account-5h", Some("2"), home).unwrap();
            assert_eq!(records.len(), 1);
            assert_eq!(records[0]["target"], 1);
            assert_eq!(records[0]["on_5h"], enabled);
            let projection = crate::collectors::codex::codex_failover_targets(home);
            assert_eq!(projection[&2].on_5h, enabled);
            assert_eq!(read_registry(home)["sessions"]["cx"], rows["cx"]);
        }
        assert!(cycle_failover_targets("account-5h", Some("VB1"), home).is_err());
        assert_eq!(cycle_failover_targets("account", Some("2"), home).unwrap()[0]["target"], 3);
        assert_eq!(cycle_failover_targets("account-5h", Some("CX2"), home).unwrap()[0]["target"], 3);
        assert_eq!(cycle_failover_targets("account", Some("2"), home).unwrap()[0]["target"], 0);
}

/// Exercise account/provider click modes and assert their targets and registry effects.
///
/// Returns: none.
fn tile_click_provider_mode_assertions(home: &std::path::Path, rows: &Value) {
        for (mode, source, target) in [
            ("account", "CX1", json!(2)),
            ("account", "CX1", json!(3)),
            ("account", "CX1", json!(0)),
            ("account", "CX1", json!(2)),
            ("provider", "CX1", json!("VB1")),
            ("provider", "CX1", json!("AG1")),
            ("provider", "CX1", json!(0)),
            ("provider", "VB1", json!("CX2")),
            ("provider", "AG1", json!("CX2")),
        ] {
            let records = cycle_failover_targets(mode, Some(source), home).unwrap();
            assert_eq!(records.len(), 1, "{mode} {source}: {records:?}");
            assert_eq!(records[0]["from"], source);
            assert_eq!(records[0]["target"], target);
        }
        let projection = crate::collectors::codex::codex_failover_targets(home);
        assert!(
            projection.is_empty(),
            "unbound rows must not show an arrow: {projection:?}"
        );
        assert_eq!(
            cycle_failover_targets("provider", Some("CX1"), home).unwrap()[0]["target"],
            "VB1"
        );
        let projection = crate::collectors::codex::codex_failover_targets(home);
        assert_eq!(projection.len(), 1);
        assert_eq!(projection[&1].target, "VB1");
        let before = read_registry(home);
        assert!(before["sessions"]["cx2"].get(CLI_FAILOVER_FIELD).is_none());
        assert_eq!(before["sessions"]["unbound"], rows["unbound"]);
        for source in ["VB1", "AG1"] {
            assert!(cycle_failover_targets("account", Some(source), home)
                .unwrap()
                .is_empty());
        }
        assert!(cycle_failover_targets("provider", None, home).is_err());
        assert_eq!(read_registry(home), before);
        assert_eq!(
            cycle_failover_targets("provider", Some("VB1"), home).unwrap()[0]["target"],
            "AG1"
        );
        let records = cycle_failover_targets("provider-5h", Some("CX1"), home).unwrap();
        assert_eq!(records[0]["target"], "AG1");
        assert_eq!(records[0]["on_5h"], true);
        let registry = read_registry(home);
        assert_eq!(registry["sessions"]["cx"]["cli_failover_on_5h"], true);
        assert!(registry["sessions"]["cx2"]
            .get("cli_failover_on_5h")
            .is_none());
        let projection = crate::collectors::codex::codex_failover_targets(home);
        assert_eq!(projection[&1].target, "AG1");
        assert!(projection[&1].on_5h);
        let next = cycle_failover_targets("provider-5h", Some("CX1"), home).unwrap();
        assert_eq!(next[0]["target"], 0);
        assert_eq!(next[0]["on_5h"], false);
        assert!(read_registry(home)["sessions"]["cx"]
            .get("cli_failover_on_5h")
            .is_none());
        assert_eq!(
            cycle_failover_targets("provider-5h", Some("CX1"), home).unwrap()[0]["target"],
            "VB1"
        );
        let weekly = cycle_failover_targets("provider", Some("CX1"), home).unwrap();
        assert_eq!(weekly[0]["target"], "AG1");
        assert_eq!(weekly[0]["on_5h"], false);
        assert!(read_registry(home)["sessions"]["cx"]
            .get("cli_failover_on_5h")
            .is_none());
}



    /// Verify 5h-limited Codex instances are skipped as click destinations while remaining clickable sources.
    /// Parameters: none.
    /// Returns: None.
    #[test]
    pub fn five_hour_limited_codex_instance_is_skipped_as_destination_but_stays_clickable_source() {
        println!("parameters=none");
        let sandbox = Sandbox::new();
        let home = &sandbox.home;
        let dir = tracker_state_dir(home);
        fs::create_dir_all(dir.join("sessions")).unwrap();
        fs::write(
            dir.join(crate::collectors::codex::CODEX_INSTANCES_FILE),
            json!({
                "version": 1,
                "selected": 3,
                "instances": [
                    {"id": 1, "home": home.join(".codex").display().to_string(), "label": ""},
                    {"id": 2, "home": home.join(".codex-account-2").display().to_string(), "label": "main"},
                    {"id": 3, "home": home.join(".codex-account-3").display().to_string(), "label": ""},
                ],
            })
            .to_string(),
        )
        .unwrap();
        let sessions = json!({
            "cx1": {"id": "cx1", "kind": "codex", "tmux_name": "acc-1",
                "launch_env": {"ACC_CODEX_INSTANCE": "1"}, "codex_failover_target": 2},
            "cx2": {"id": "cx2", "kind": "codex", "tmux_name": "acc-2",
                "launch_env": {"ACC_CODEX_INSTANCE": "2"}, "codex_failover_target": 1, "cli_failover_on_5h": true},
            "cx3": {"id": "cx3", "kind": "codex", "tmux_name": "acc-3",
                "launch_env": {"ACC_CODEX_INSTANCE": "3"}, "codex_failover_target": 1},
        });
        fs::write(dir.join(REGISTRY_REL), json!({"sessions": sessions}).to_string()).unwrap();
        let future_reset = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs_f64()
            + 3600.0;
        let past_reset = future_reset - 7200.0;
        let make_status = |cx2_used: f64, cx2_reset: f64, cx2_on_5h: bool| {
            json!({
                "codex": {
                    "enabled": true,
                    "instances": [
                        {"id": 1, "available": true, "authenticated": true, "failover_on_5h": false,
                         "windows": [{"label": "5h", "used_percent": 81.0, "resets_at": future_reset}]},
                        {"id": 2, "available": true, "authenticated": true, "failover_on_5h": cx2_on_5h,
                         "windows": [{"label": "5h", "used_percent": cx2_used, "resets_at": cx2_reset}]},
                        {"id": 3, "available": true, "authenticated": true, "failover_on_5h": false,
                         "windows": [{"label": "5h", "used_percent": 86.0, "resets_at": future_reset}]},
                    ]
                }
            })
        };
        // CX2 is at 97% used (3% left) with failover_on_5h=true: must be skipped as destination.
        write_status(home, &make_status(97.0, future_reset, true));
        // CX3 currently targets CX1; clicking CX3 must skip CX2 and turn off, then back to CX1.
        assert_eq!(cycle_failover_targets("account", Some("CX3"), home).unwrap()[0]["target"], json!(0));
        assert_eq!(cycle_failover_targets("account", Some("CX3"), home).unwrap()[0]["target"], json!(1));
        // CX1 currently targets CX2; clicking CX1 skips CX2 and selects CX3.
        assert_eq!(cycle_failover_targets("account", Some("CX1"), home).unwrap()[0]["target"], json!(3));
        // CX2 itself stays clickable as a source (currently targets CX1 -> CX3).
        assert_eq!(cycle_failover_targets("account", Some("CX2"), home).unwrap()[0]["target"], json!(3));
        // Boundary: 95% used (5% left) with failover_on_5h=true is also skipped as destination.
        write_status(home, &make_status(95.0, future_reset, true));
        assert_eq!(cycle_failover_targets("account", Some("CX3"), home).unwrap()[0]["target"], json!(0));
        // Once CX2 drops to 94% or its reset passes, CX2 becomes selectable again.
        write_status(home, &make_status(94.0, future_reset, true));
        assert_eq!(cycle_failover_targets("account", Some("CX3"), home).unwrap()[0]["target"], json!(1));
        assert_eq!(cycle_failover_targets("account", Some("CX3"), home).unwrap()[0]["target"], json!(2));
        write_status(home, &make_status(97.0, past_reset, true));
        assert_eq!(cycle_failover_targets("account", Some("CX3"), home).unwrap()[0]["target"], json!(0));
        assert_eq!(cycle_failover_targets("account", Some("CX3"), home).unwrap()[0]["target"], json!(1));
        assert_eq!(cycle_failover_targets("account", Some("CX3"), home).unwrap()[0]["target"], json!(2));
        println!("None");
    }
