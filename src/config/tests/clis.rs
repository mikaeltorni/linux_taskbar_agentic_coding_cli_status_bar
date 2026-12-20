//! Tests: clis.
#![allow(unused_imports)]
use super::*;
use crate::config::*;
use crate::test_support::Sandbox;

    #[test]
    pub fn opencode_go_is_disabled_by_default() {
        let _sandbox = Sandbox::new();
        assert_eq!(
            load_config(None)["clis"]["opencode_go"]["enabled"],
            json!(false)
        );
    }

    #[test]
    pub fn opencode_free_is_enabled_by_default_with_auto_source() {
        let _sandbox = Sandbox::new();
        let cfg = load_config(None);
        assert_eq!(cfg["clis"]["opencode_free"]["enabled"], json!(true));
        assert_eq!(cfg["clis"]["opencode_free"]["source"], json!("auto"));
        assert_eq!(cfg["clis"]["opencode_free"]["stale_after_seconds"], json!(300));
    }

    #[test]
    pub fn openrouter_is_disabled_by_default() {
        let _sandbox = Sandbox::new();
        assert_eq!(
            load_config(None)["clis"]["openrouter"]["enabled"],
            json!(false)
        );
    }

    #[test]
    pub fn cursor_is_disabled_by_default_and_scrapes_on_its_own_interval() {
        let _sandbox = Sandbox::new();
        let cfg = load_config(None);
        assert_eq!(cfg["clis"]["cursor"]["enabled"], json!(false));
        assert_eq!(cfg["clis"]["cursor"]["source"], json!("headless"));
        assert_eq!(
            cfg["clis"]["cursor"]["fetch_min_interval_seconds"],
            json!(CURSOR_FETCH_MIN_INTERVAL_SECONDS)
        );
    }

    #[test]
    pub fn cursor_fetch_interval_clamps_below_minimum() {
        let _sandbox = Sandbox::new();
        let path = config_path(None);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
            &path,
            r#"{"clis": {"cursor": {"fetch_min_interval_seconds": 1}}}"#,
        )
        .unwrap();
        assert_eq!(
            load_config(None)["clis"]["cursor"]["fetch_min_interval_seconds"],
            json!(CURSOR_FETCH_MIN_INTERVAL_SECONDS)
        );
    }

    #[test]
    pub fn cursor_fetch_interval_keeps_a_non_default_value() {
        let _sandbox = Sandbox::new();
        let path = config_path(None);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
            &path,
            r#"{"clis": {"cursor": {"fetch_min_interval_seconds": 45}}}"#,
        )
        .unwrap();
        assert_eq!(
            load_config(None)["clis"]["cursor"]["fetch_min_interval_seconds"],
            json!(45)
        );
    }

    #[test]
    pub fn openrouter_opt_in_is_honored() {
        let _sandbox = Sandbox::new();
        let path = config_path(None);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, r#"{"clis": {"openrouter": {"enabled": true}}}"#).unwrap();
        assert_eq!(
            load_config(None)["clis"]["openrouter"]["enabled"],
            json!(true)
        );
    }

    #[test]
    pub fn opencode_go_fetch_interval_defaults_and_floor() {
        let _sandbox = Sandbox::new();
        assert_eq!(
            load_config(None)["clis"]["opencode_go"]["fetch_min_interval_seconds"],
            json!(300)
        );
        let path = config_path(None);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
            &path,
            r#"{"clis": {"opencode_go": {"fetch_min_interval_seconds": 60}}}"#,
        )
        .unwrap();
        assert_eq!(
            load_config(None)["clis"]["opencode_go"]["fetch_min_interval_seconds"],
            json!(300)
        );
    }

    #[test]
    pub fn openrouter_defaults_and_validation() {
        let _sandbox = Sandbox::new();
        let openrouter = &load_config(None)["clis"]["openrouter"];
        assert_eq!(openrouter["source"], json!("headless"));
        assert_eq!(
            openrouter["model_slug"],
            json!(OPENROUTER_MODEL_SLUG_DEFAULT)
        );
        assert_eq!(openrouter["daily_limit"], json!(1000));
        assert_eq!(openrouter["fetch_min_interval_seconds"], json!(60));
        let path = config_path(None);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
            &path,
            r#"{"clis": {"openrouter": {"fetch_min_interval_seconds": 30, "daily_limit": 0, "model_slug": "  "}}}"#,
        )
        .unwrap();
        let fixed = &load_config(None)["clis"]["openrouter"];
        assert_eq!(fixed["fetch_min_interval_seconds"], json!(60));
        assert_eq!(fixed["daily_limit"], json!(1000));
        assert_eq!(fixed["model_slug"], json!(OPENROUTER_MODEL_SLUG_DEFAULT));
    }

    #[test]
    pub fn claude_endpoint_interval_defaults_and_floor() {
        let _sandbox = Sandbox::new();
        assert_eq!(
            load_config(None)["clis"]["claude_code"]["endpoint_min_interval_seconds"],
            json!(180)
        );
        let path = config_path(None);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
            &path,
            r#"{"clis": {"claude_code": {"endpoint_min_interval_seconds": 5}}}"#,
        )
        .unwrap();
        assert_eq!(
            load_config(None)["clis"]["claude_code"]["endpoint_min_interval_seconds"],
            json!(180)
        );
        fs::write(
            &path,
            r#"{"clis": {"claude_code": {"endpoint_min_interval_seconds": 60}}}"#,
        )
        .unwrap();
        assert_eq!(
            load_config(None)["clis"]["claude_code"]["endpoint_min_interval_seconds"],
            json!(60)
        );
    }

    #[test]
    pub fn openrouter_source_always_headless() {
        let _sandbox = Sandbox::new();
        let path = config_path(None);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, r#"{"clis": {"openrouter": {"source": "auto"}}}"#).unwrap();
        assert_eq!(
            load_config(None)["clis"]["openrouter"]["source"],
            json!("headless")
        );
    }

    #[test]
    pub fn invalid_source_falls_back() {
        let _sandbox = Sandbox::new();
        let path = config_path(None);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
            &path,
            r#"{"clis": {"codex": {"source": "carrier-pigeon"}}}"#,
        )
        .unwrap();
        assert_eq!(load_config(None)["clis"]["codex"]["source"], json!("auto"));
    }
