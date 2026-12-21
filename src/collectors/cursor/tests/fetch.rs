//! Tests: fetch.
#![allow(unused_imports)]
use super::*;
use crate::collectors::cursor::*;
use crate::http::{HttpError, HttpResponse};
use crate::test_support::{
    write_cursor_credentials, write_cursor_credentials_at, Sandbox, CURSOR_SAND_USAGE_FIXTURE,
    CURSOR_SPENDING_HTML_FIXTURE, CURSOR_SPENDING_RESET_EPOCH, CURSOR_USAGE_SUMMARY_FIXTURE,
};
use std::collections::HashMap;
use std::sync::Mutex;

    #[test]
    pub fn cookie_percent_encoding_is_decoded_before_the_request() {
        let sandbox = Sandbox::new();
        write_cursor_credentials_at(&sandbox.home, "user_01TEST%3A%3AeyJhbGciOi");
        let opener = DashboardOpener::new();
        collect_cursor(&sandbox.home, None, Some(2000.0), None, Some(&opener));
        let cookies = opener.cookies.lock().unwrap().clone();
        assert!(cookies.iter().any(|c| c.contains("::")));
        assert!(cookies.iter().all(|c| !c.contains("%3A")));
    }

    #[test]
    pub fn throttles_within_fetch_interval() {
        let sandbox = Sandbox::new();
        write_cursor_credentials(&sandbox.home);
        let opener = DashboardOpener::new();
        let first = collect_cursor(&sandbox.home, None, Some(2000.0), None, Some(&opener));
        let second = collect_cursor(
            &sandbox.home,
            Some(&first),
            Some(2010.0),
            None,
            Some(&opener),
        );
        assert_eq!(second["windows"][0]["used_percent"], json!(23.1));
        assert_eq!(opener.calls.lock().unwrap().len(), 2);
    }

    #[test]
    pub fn throttles_errors_so_redirect_loops_are_not_hammered() {
        let sandbox = Sandbox::new();
        write_cursor_credentials(&sandbox.home);
        struct Fail {
            calls: Mutex<u32>,
        }
        impl HttpOpener for Fail {
            fn open(&self, _request: &HttpRequest) -> Result<HttpResponse, HttpError> {
                *self.calls.lock().unwrap() += 1;
                Err(HttpError::transport(
                    "Too Many Redirects: reached max redirects (5)",
                ))
            }
        }
        let opener = Fail {
            calls: Mutex::new(0),
        };
        let first = collect_cursor(&sandbox.home, None, Some(2000.0), None, Some(&opener));
        assert!(first["error"].as_str().unwrap().contains("Redirect"));
        let _second = collect_cursor(
            &sandbox.home,
            Some(&first),
            Some(2010.0),
            None,
            Some(&opener),
        );
        assert_eq!(*opener.calls.lock().unwrap(), 1);
    }

    #[test]
    pub fn custom_spending_url_still_scrapes_html() {
        let sandbox = Sandbox::new();
        write_cursor_credentials(&sandbox.home);
        unsafe { std::env::set_var("ACS_CRS_SPENDING_URL", "http://127.0.0.1:8765/fixture.html") };
        let opener = HtmlOpener {
            html: CURSOR_SPENDING_HTML_FIXTURE.into(),
            calls: Mutex::new(Vec::new()),
        };
        let result = collect_cursor(&sandbox.home, None, Some(2000.0), None, Some(&opener));
        unsafe { std::env::remove_var("ACS_CRS_SPENDING_URL") };
        assert_eq!(window_pairs(&result)[0].1, 23.1);
        assert_eq!(opener.calls.lock().unwrap().len(), 1);
        assert!(opener.calls.lock().unwrap()[0].contains("127.0.0.1"));
    }

    #[test]
    pub fn env_interval_overrides_config_floor() {
        let sandbox = Sandbox::new();
        write_cursor_credentials(&sandbox.home);
        let opener = DashboardOpener::new();
        unsafe { std::env::set_var("ACS_CRS_FETCH_INTERVAL_SECONDS", "5") };
        let first = collect_cursor(&sandbox.home, None, Some(2000.0), Some(30.0), Some(&opener));
        let second = collect_cursor(
            &sandbox.home,
            Some(&first),
            Some(2008.0),
            Some(30.0),
            Some(&opener),
        );
        unsafe { std::env::remove_var("ACS_CRS_FETCH_INTERVAL_SECONDS") };
        assert_eq!(opener.calls.lock().unwrap().len(), 4);
        assert_eq!(second["windows"][1]["used_percent"], json!(45.0));
    }

    #[test]
    pub fn missing_credentials_reports_error() {
        let sandbox = Sandbox::new();
        let result = collect_cursor(&sandbox.home, None, Some(1.0), None, None);
        assert!(result["error"].as_str().unwrap().contains("credentials"));
    }

    #[test]
    pub fn failed_fetch_keeps_last_reading() {
        let sandbox = Sandbox::new();
        write_cursor_credentials(&sandbox.home);
        struct Fail;
        impl HttpOpener for Fail {
            fn open(&self, _request: &HttpRequest) -> Result<HttpResponse, HttpError> {
                Err(HttpError {
                    message: "HTTP 500".into(),
                    status: Some(500),
                    body: Vec::new(),
                    headers: HashMap::new(),
                })
            }
        }
        let last = json!({
            "windows": [{"label": "cursor_models", "used_percent": 23.1, "resets_at": null}],
            "observed_at": 1.0,
            "plan": "Pro",
            "usage_limit_reset": CURSOR_SPENDING_RESET_EPOCH,
            "included_fields": [{"label": "cursor_models remaining", "text": "$15.38"}],
        });
        let result = collect_cursor(
            &sandbox.home,
            Some(&last),
            Some(400.0),
            Some(1.0),
            Some(&Fail),
        );
        assert_eq!(result["windows"][0]["used_percent"], json!(23.1));
        assert!(
            result["error"].as_str().unwrap().contains("500"),
            "{}",
            result["error"]
        );
        assert_eq!(
            result["usage_limit_reset"],
            json!(CURSOR_SPENDING_RESET_EPOCH)
        );
        assert!(!snapshot_has_on_demand(&result));
    }
