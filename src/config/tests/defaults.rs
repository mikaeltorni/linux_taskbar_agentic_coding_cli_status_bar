//! Tests: defaults.
#![allow(unused_imports)]
use super::*;
use crate::config::*;
use crate::test_support::Sandbox;

    #[test]
    /// Use the default config when the sandbox has no config file.
    ///
    /// Parameters: none.
    /// Returns: None.
    pub fn defaults_when_missing() {
        println!("parameters=none");
        let _sandbox = Sandbox::new();
        let cfg = load_config(None);
        assert_eq!(cfg["poll_interval_seconds"], json!(5));
        let default_on = ["codex", "antigravity", "opencode_free"];
        for cli in CLI_IDS {
            let enabled = cfg["clis"][cli]["enabled"].as_bool().unwrap();
            assert_eq!(enabled, default_on.contains(cli), "{cli}");
            let expected_source = if matches!(*cli, "openrouter" | "cursor" | "vibe" | "antigravity") {
                "headless"
            } else {
                "auto"
            };
            assert_eq!(cfg["clis"][cli]["source"], json!(expected_source));
        }
        println!("()");
    }

    /// Write a config file into the sandbox and load it back.
    pub fn load_with(forecast: Value) -> Value {
        let path = config_path(None);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
            &path,
            serde_json::to_string(&json!({"codex_reset_forecast": forecast})).unwrap(),
        )
        .unwrap();
        load_config(None)["codex_reset_forecast"].clone()
    }

    #[test]
    pub fn cline_is_not_monitored() {
        assert!(!CLI_IDS.contains(&"cline"));
    }

    #[test]
    pub fn partial_config_merges_over_defaults() {
        let sandbox = Sandbox::new();
        let path = config_path(None);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
            &path,
            r#"{"poll_interval_seconds": 120, "clis": {"grok": {"enabled": false}}}"#,
        )
        .unwrap();
        let cfg = load_config(None);
        assert_eq!(cfg["poll_interval_seconds"], json!(120));
        assert_eq!(cfg["clis"]["grok"]["enabled"], json!(false));
        assert_eq!(cfg["clis"]["grok"]["source"], json!("auto"));
        assert_eq!(cfg["clis"]["codex"]["enabled"], json!(true));
        drop(sandbox);
    }

    #[test]
    pub fn out_of_range_interval_falls_back() {
        let _sandbox = Sandbox::new();
        let path = config_path(None);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, r#"{"poll_interval_seconds": 2}"#).unwrap();
        assert_eq!(load_config(None)["poll_interval_seconds"], json!(5));
    }

    #[test]
    pub fn corrupt_file_yields_defaults() {
        let _sandbox = Sandbox::new();
        let path = config_path(None);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "{nope").unwrap();
        assert_eq!(load_config(None)["poll_interval_seconds"], json!(5));
    }

    #[test]
    pub fn round_trip() {
        let _sandbox = Sandbox::new();
        let mut cfg = load_config(None);
        cfg["poll_interval_seconds"] = json!(240);
        cfg["clis"]["claude_code"]["source"] = json!("headless");
        save_config(&cfg, None).unwrap();
        let loaded = load_config(None);
        assert_eq!(loaded["poll_interval_seconds"], json!(240));
        assert_eq!(loaded["clis"]["claude_code"]["source"], json!("headless"));
    }

    #[test]
    pub fn write_is_atomic() {
        let _sandbox = Sandbox::new();
        save_config(&load_config(None), None).unwrap();
        let leftovers: Vec<_> = fs::read_dir(config_path(None).parent().unwrap())
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.path().extension().and_then(|s| s.to_str()) == Some("tmp"))
            .collect();
        assert!(leftovers.is_empty());
    }
