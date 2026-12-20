//! Tests: windows.
#![allow(unused_imports)]
use super::*;
use crate::collectors::claude::*;
use crate::http::HttpResponse;
use crate::test_support::{write_claude_credentials, write_claude_credentials_full, Sandbox};
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

    #[test]
    pub fn fetches_windows_from_endpoint() {
        let sandbox = Sandbox::new();
        write_claude_credentials(&sandbox.home, "sk-test", 3_600_000);
        let opener = JsonOpener::ok(usage_payload());
        let result = collect_claude(
            &sandbox.home,
            None,
            Some(1000.0),
            None,
            Some(&opener),
            None,
            Some(&|| false),
        );
        assert!(result.get("error").unwrap().is_null());
        assert_eq!(result["windows"][0]["label"], json!("5h"));
        assert_eq!(result["windows"][0]["used_percent"], json!(12.0));
        assert_eq!(result["windows"][1]["used_percent"], json!(40.0));
        assert_eq!(result["plan"], json!("max"));
    }

    #[test]
    pub fn used_percentage_field_variant() {
        let sandbox = Sandbox::new();
        write_claude_credentials(&sandbox.home, "sk-test", 3_600_000);
        let opener = JsonOpener::ok(json!({
            "five_hour": {"used_percentage": 8.0},
            "seven_day": {"used_percentage": 20.0},
        }));
        let result = collect_claude(
            &sandbox.home,
            None,
            Some(1000.0),
            None,
            Some(&opener),
            None,
            Some(&|| false),
        );
        assert_eq!(result["windows"][0]["used_percent"], json!(8.0));
    }

    #[test]
    pub fn fetches_fable_scoped_weekly_limit() {
        let sandbox = Sandbox::new();
        write_claude_credentials(&sandbox.home, "sk-test", 3_600_000);
        let opener = JsonOpener::ok(json!({
            "five_hour": {"utilization": 12.0},
            "seven_day": {"utilization": 40.0},
            "limits": [{
                "kind": "weekly_scoped",
                "percent": 62.0,
                "resets_at": 1784000000_i64,
                "scope": {"model": {"display_name": "Fable"}},
            }],
        }));
        let result = collect_claude(
            &sandbox.home,
            None,
            Some(1000.0),
            None,
            Some(&opener),
            None,
            Some(&|| false),
        );
        let labels: Vec<_> = result["windows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|w| w["label"].as_str().unwrap())
            .collect();
        assert_eq!(labels, ["5h", "week", "fable"]);
        assert_eq!(result["windows"][2]["used_percent"], json!(62.0));
    }
