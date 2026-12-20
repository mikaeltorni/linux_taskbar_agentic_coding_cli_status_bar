//! Tests: refresh.
#![allow(unused_imports)]
use super::*;
use crate::collectors::claude::*;
use crate::http::HttpResponse;
use crate::test_support::{write_claude_credentials, write_claude_credentials_full, Sandbox};
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

    #[test]
    pub fn refreshes_expired_token_then_fetches_usage() {
        let sandbox = Sandbox::new();
        write_claude_credentials_full(
            &sandbox.home,
            "old",
            -1_000,
            Some("refresh-1"),
            86_400_000 * 30,
            None,
        );
        struct RefreshThenUsage {
            calls: Mutex<Vec<String>>,
        }
        impl HttpOpener for RefreshThenUsage {
            fn open(&self, request: &HttpRequest) -> Result<HttpResponse, HttpError> {
                self.calls.lock().unwrap().push(request.url.clone());
                if request.url.contains("/oauth/token") {
                    return Ok(HttpResponse {
                        status: 200,
                        body: json!({
                            "access_token": "new-token",
                            "refresh_token": "refresh-2",
                            "expires_in": 3600,
                        })
                        .to_string()
                        .into_bytes(),
                        headers: HashMap::new(),
                    });
                }
                Ok(HttpResponse {
                    status: 200,
                    body: usage_payload().to_string().into_bytes(),
                    headers: HashMap::new(),
                })
            }
        }
        let opener = RefreshThenUsage {
            calls: Mutex::new(Vec::new()),
        };
        let result = collect_claude(
            &sandbox.home,
            None,
            Some(1000.0),
            Some(1.0),
            Some(&opener),
            Some(&opener),
            Some(&|| false),
        );
        assert!(result.get("error").unwrap().is_null());
        assert_eq!(result["windows"][0]["used_percent"], json!(12.0));
        let creds: Value = serde_json::from_str(
            &fs::read_to_string(sandbox.home.join(".claude").join(".credentials.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(creds["claudeAiOauth"]["accessToken"], json!("new-token"));
    }

    #[test]
    pub fn refreshes_expired_token_while_claude_is_running() {
        // ACC-launched Claude sessions authenticate with a long-lived token and
        // never rewrite .credentials.json, so the poller must refresh an expired
        // token itself even while Claude Code is running.
        let sandbox = Sandbox::new();
        write_claude_credentials_full(
            &sandbox.home,
            "old",
            -1_000,
            Some("refresh-1"),
            86_400_000 * 30,
            None,
        );
        struct RefreshThenUsage;
        impl HttpOpener for RefreshThenUsage {
            fn open(&self, request: &HttpRequest) -> Result<HttpResponse, HttpError> {
                if request.url.contains("oauth/token") {
                    return Ok(HttpResponse {
                        status: 200,
                        body: json!({"access_token": "new-token", "expires_in": 3600})
                            .to_string()
                            .into_bytes(),
                        headers: HashMap::new(),
                    });
                }
                Ok(HttpResponse {
                    status: 200,
                    body: usage_payload().to_string().into_bytes(),
                    headers: HashMap::new(),
                })
            }
        }
        let result = collect_claude(
            &sandbox.home,
            None,
            None,
            Some(1.0),
            Some(&RefreshThenUsage),
            Some(&RefreshThenUsage),
            Some(&|| true),
        );
        assert!(result.get("error").unwrap().is_null());
        assert_eq!(result["windows"][0]["used_percent"], json!(12.0));
        let creds: Value = serde_json::from_str(
            &fs::read_to_string(sandbox.home.join(".claude").join(".credentials.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(creds["claudeAiOauth"]["accessToken"], json!("new-token"));
    }

    #[test]
    pub fn keeps_valid_token_while_claude_is_running() {
        let sandbox = Sandbox::new();
        write_claude_credentials_full(
            &sandbox.home,
            "still-good",
            3_600_000,
            Some("refresh-1"),
            86_400_000 * 30,
            None,
        );
        struct Boom;
        impl HttpOpener for Boom {
            fn open(&self, _request: &HttpRequest) -> Result<HttpResponse, HttpError> {
                panic!("should not call network");
            }
        }
        let (token, subscription, error) =
            claude_refresh_oauth_token(&sandbox.home, None, Some(&Boom), Some(&|| true), Some(1.0));
        assert_eq!(token.as_deref(), Some("still-good"));
        assert_eq!(subscription, Some(json!("max")));
        assert!(error.is_none());
    }
