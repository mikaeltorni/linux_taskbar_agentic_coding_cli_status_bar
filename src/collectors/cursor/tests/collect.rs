//! Tests: collect.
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
    pub fn collect_cursor_uses_dashboard_json_not_spending_html() {
        let sandbox = Sandbox::new();
        write_cursor_credentials(&sandbox.home);
        let opener = DashboardOpener::new();
        let result = collect_cursor(&sandbox.home, None, Some(2000.0), None, Some(&opener));
        assert!(result.get("error").unwrap().is_null(), "{result}");
        assert_eq!(
            window_pairs(&result),
            vec![
                (POOL_CURSOR_MODELS.into(), 23.1),
                (POOL_OTHER_MODELS.into(), 45.0),
                (POOL_GROK_BOT.into(), 12.0),
            ]
        );
        assert_eq!(
            result["usage_limit_reset"],
            json!(CURSOR_SPENDING_RESET_EPOCH)
        );
        assert_eq!(result["plan"], json!("Pro"));
        assert!(!snapshot_has_on_demand(&result));
        let urls = opener.calls.lock().unwrap().clone();
        assert_eq!(urls.len(), 2);
        assert!(urls.iter().any(|u| u.contains(USAGE_SUMMARY_PATH)));
        assert!(urls.iter().any(|u| u.contains(SAND_USAGE_PATH)));
        assert!(urls.iter().all(|u| !u.contains("/dashboard/spending")));
    }
