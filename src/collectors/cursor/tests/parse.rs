//! Tests: parse.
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

    pub fn snapshot_has_on_demand(result: &Value) -> bool {
        let blob = result.to_string().to_ascii_lowercase();
        blob.contains("ondemand")
            || blob.contains("on-demand")
            || blob.contains("on demand")
            || blob.contains("spendlimit")
            || blob.contains("spend-limit")
            || blob.contains("pay-as-you-go")
            || blob.contains("999.00")
            || blob.contains("99.9")
    }

    #[test]
    pub fn parse_spending_page_reads_included_pools_and_reset() {
        let page = parse_spending_page(CURSOR_SPENDING_HTML_FIXTURE, 2000.0);
        let pairs: Vec<_> = page
            .windows
            .iter()
            .map(|w| (w.label.as_str(), w.used_percent))
            .collect();
        assert_eq!(
            pairs,
            vec![
                (POOL_CURSOR_MODELS, 23.1),
                (POOL_OTHER_MODELS, 45.0),
                (POOL_GROK_BOT, 12.0),
            ]
        );
        assert_eq!(page.usage_limit_reset, Some(CURSOR_SPENDING_RESET_EPOCH));
        assert_eq!(page.plan.as_deref(), Some("Pro"));
        let cursor_reset = page
            .windows
            .iter()
            .find(|w| w.label == POOL_CURSOR_MODELS)
            .unwrap()
            .resets_at;
        assert_eq!(cursor_reset, Some(CURSOR_SPENDING_RESET_EPOCH));
        let grok_reset = page
            .windows
            .iter()
            .find(|w| w.label == POOL_GROK_BOT)
            .unwrap()
            .resets_at;
        assert_eq!(grok_reset, Some(2000 + 259_200));
        let blob = format!("{:?}{:?}", page.windows, page.included_fields);
        let lower = blob.to_ascii_lowercase();
        assert!(!lower.contains("ondemand"));
        assert!(!lower.contains("99.9"));
        assert!(!lower.contains("999"));
        assert!(page
            .included_fields
            .iter()
            .any(|f| f.label.contains("cursor_models") && f.text.contains("$15.38")));
    }

    #[test]
    pub fn parse_spending_page_html_only_fixture() {
        let html = concat!(
            "<html><body>",
            "<h2>Included Usage</h2>",
            "<h3>Cursor Models</h3><p>10% used</p><p>$9.00 remaining of $20.00</p>",
            "<h3>Other Models</h3><p>20% used</p>",
            "<h3>Grok Bot</h3><p>30% used</p>",
            "<p>Usage limit reset Oct 12, 2026</p>",
            "<h2>On-demand usage</h2><p>99.9% used</p><p>$999.00 spent</p>",
            "</body></html>"
        );
        let page = parse_spending_page(html, 1.0);
        let pairs: Vec<_> = page
            .windows
            .iter()
            .map(|w| (w.label.as_str(), w.used_percent))
            .collect();
        assert_eq!(
            pairs,
            vec![
                (POOL_CURSOR_MODELS, 10.0),
                (POOL_OTHER_MODELS, 20.0),
                (POOL_GROK_BOT, 30.0),
            ]
        );
        assert_eq!(page.usage_limit_reset, Some(CURSOR_SPENDING_RESET_EPOCH));
        let blob = format!("{:?}{:?}", page.windows, page.included_fields);
        assert!(!blob.contains("99.9"));
        assert!(!blob.contains("999"));
    }

    #[test]
    pub fn parse_dashboard_payloads_reads_included_pools_and_skips_on_demand() {
        let page = parse_dashboard_payloads(
            CURSOR_USAGE_SUMMARY_FIXTURE,
            CURSOR_SAND_USAGE_FIXTURE,
            2000.0,
        );
        let pairs: Vec<_> = page
            .windows
            .iter()
            .map(|w| (w.label.as_str(), w.used_percent))
            .collect();
        assert_eq!(
            pairs,
            vec![
                (POOL_CURSOR_MODELS, 23.1),
                (POOL_OTHER_MODELS, 45.0),
                (POOL_GROK_BOT, 12.0),
            ]
        );
        assert_eq!(page.usage_limit_reset, Some(CURSOR_SPENDING_RESET_EPOCH));
        assert_eq!(page.plan.as_deref(), Some("Pro"));
        let blob = format!("{:?}{:?}", page.windows, page.included_fields);
        let lower = blob.to_ascii_lowercase();
        assert!(!lower.contains("ondemand"));
        assert!(!lower.contains("99.9"));
    }
