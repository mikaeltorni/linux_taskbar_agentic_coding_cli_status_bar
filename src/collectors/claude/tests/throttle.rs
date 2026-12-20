//! Tests: throttle.
#![allow(unused_imports)]
use super::*;
use crate::collectors::claude::*;
use crate::http::HttpResponse;
use crate::test_support::{write_claude_credentials, write_claude_credentials_full, Sandbox};
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

    #[test]
    pub fn endpoint_throttled_by_min_interval() {
        let sandbox = Sandbox::new();
        write_claude_credentials(&sandbox.home, "sk-test", 3_600_000);
        let opener = JsonOpener::ok(usage_payload());
        let first = collect_claude(
            &sandbox.home,
            None,
            Some(1000.0),
            Some(180.0),
            Some(&opener),
            None,
            Some(&|| false),
        );
        let _second = collect_claude(
            &sandbox.home,
            Some(&first),
            Some(1100.0),
            Some(180.0),
            Some(&opener),
            None,
            Some(&|| false),
        );
        assert_eq!(opener.calls.load(Ordering::SeqCst), 1);
    }

    #[test]
    pub fn error_preserves_previous_windows() {
        let sandbox = Sandbox::new();
        write_claude_credentials(&sandbox.home, "sk-test", 3_600_000);
        let last = json!({
            "windows": [{"label": "5h", "used_percent": 12.0, "resets_at": null}],
            "observed_at": 1.0,
            "plan": "max",
        });
        let opener = JsonOpener {
            body: String::new(),
            status: 500,
            headers: HashMap::new(),
            calls: AtomicUsize::new(0),
        };
        let result = collect_claude(
            &sandbox.home,
            Some(&last),
            Some(1000.0),
            Some(1.0),
            Some(&opener),
            None,
            Some(&|| false),
        );
        assert_eq!(result["windows"][0]["used_percent"], json!(12.0));
        assert_eq!(result["error"], json!("HTTP 500"));
    }

    #[test]
    pub fn honors_429_retry_after() {
        let sandbox = Sandbox::new();
        write_claude_credentials(&sandbox.home, "sk-test", 3_600_000);
        let mut headers = HashMap::new();
        headers.insert("Retry-After".into(), "300".into());
        let opener = JsonOpener {
            body: String::new(),
            status: 429,
            headers,
            calls: AtomicUsize::new(0),
        };
        let last = json!({
            "windows": [{"label": "5h", "used_percent": 12.0, "resets_at": null}],
            "observed_at": 1.0,
        });
        let result = collect_claude(
            &sandbox.home,
            Some(&last),
            Some(1000.0),
            Some(60.0),
            Some(&opener),
            None,
            Some(&|| false),
        );
        assert_eq!(result["retry_after_until"], json!(1300.0));
        assert_eq!(result["windows"][0]["used_percent"], json!(12.0));
    }
