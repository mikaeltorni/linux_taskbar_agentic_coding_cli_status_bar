//! Tests: collect.
#![allow(unused_imports)]
use super::*;
use crate::collectors::claude::*;
use crate::http::HttpResponse;
use crate::test_support::{write_claude_credentials, write_claude_credentials_full, Sandbox};
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

    #[test]
    pub fn missing_credentials_reports_error() {
        let sandbox = Sandbox::new();
        let result = collect_claude(
            &sandbox.home,
            None,
            Some(1.0),
            None,
            None,
            None,
            Some(&|| false),
        );
        assert!(result["error"].as_str().unwrap().contains("credentials"));
    }

    #[test]
    pub fn expired_token_keeps_last_reading_without_alarming() {
        let sandbox = Sandbox::new();
        write_claude_credentials(&sandbox.home, "sk-test", -1_000);
        let last = json!({
            "windows": [{"label": "5h", "used_percent": 12.0, "resets_at": null}],
            "observed_at": 1.0,
            "plan": "max",
        });
        let result = collect_claude(
            &sandbox.home,
            Some(&last),
            Some(1000.0),
            Some(1.0),
            None,
            None,
            Some(&|| true),
        );
        assert_eq!(result["windows"][0]["used_percent"], json!(12.0));
        assert!(result.get("error").unwrap().is_null());
    }
