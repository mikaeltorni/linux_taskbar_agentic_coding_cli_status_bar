//! Tests: helpers.
#![allow(unused_imports)]
use super::*;
use crate::poller::*;
use crate::config::save_config;
use crate::http::{HttpError, HttpResponse};
use crate::test_support::{
    codex_token_count_event, grok_billing_record, write_codex_auth, write_codex_rollout,
    write_cursor_credentials, write_grok_log, Sandbox, CURSOR_SAND_USAGE_FIXTURE,
    CURSOR_SPENDING_RESET_EPOCH, CURSOR_USAGE_SUMMARY_FIXTURE, NOW,
};

    pub fn configure(tmux_enabled: bool) {
        let mut cfg = load_config(None);
        cfg["tmux"]["enabled"] = json!(tmux_enabled);
        cfg["codex_reset_forecast"]["enabled"] = json!(false);
        save_config(&cfg, None).unwrap();
    }

    /// tmux fake that answers a different `CODEX_HOME` per console window.
    pub struct PerWindowTmux {
        pub homes: std::collections::HashMap<String, String>,
    }

    impl crate::tmux::TmuxRunner for PerWindowTmux {
        fn run(&self, args: &[String]) -> (i32, String, String) {
            match args.first().map(String::as_str) {
                // The pane "pid" is the window name so each console can be
                // told apart without a real process.
                Some("list-panes") => {
                    let target = args.get(2).cloned().unwrap_or_default();
                    let window = target.split(':').next_back().unwrap_or("").to_string();
                    (0, format!("{window}\n"), String::new())
                }
                _ => (0, String::new(), String::new()),
            }
        }

        fn process_codex_home(&self, pid: &str) -> Option<String> {
            self.homes.get(pid).cloned()
        }
    }

    pub fn write_instance_registry(home: &Path, homes: &[(i64, PathBuf)], selected: i64) {
        let dir = crate::collectors::codex::tracker_state_dir(home);
        fs::create_dir_all(&dir).unwrap();
        let rows: Vec<Value> = homes
            .iter()
            .map(|(id, path)| json!({"id": id, "home": path.display().to_string()}))
            .collect();
        fs::write(
            dir.join(crate::collectors::codex::CODEX_INSTANCES_FILE),
            json!({"version": 1, "selected": selected, "instances": rows}).to_string(),
        )
        .unwrap();
    }

    /// Publish a tracker lifecycle sample for the public polling tests.
    /// Parameters: home - isolated home; updated - publication epoch; entries - tracker rows.
    /// Returns: None.
    pub fn write_forecast_activity(home: &Path, updated: f64, entries: Value) {
        println!("home={home:?}, updated={updated}, entries={entries}");
        let dir = crate::collectors::codex::tracker_state_dir(home);
        fs::create_dir_all(&dir).unwrap();
        let updated = chrono::DateTime::from_timestamp(updated as i64, 0).unwrap().to_rfc3339();
        fs::write(
            dir.join("agent_status_snapshot.json"),
            json!({"updated_at": updated, "entries": entries}).to_string(),
        ).unwrap();
        println!("None");
    }
