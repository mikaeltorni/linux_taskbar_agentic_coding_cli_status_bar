//! Tests: fakes.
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

    pub struct DashboardOpener {
        pub calls: Mutex<Vec<String>>,
        pub cookies: Mutex<Vec<String>>,
    }

    impl DashboardOpener {
        pub fn new() -> Self {
            Self {
                calls: Mutex::new(Vec::new()),
                cookies: Mutex::new(Vec::new()),
            }
        }
    }

    impl HttpOpener for DashboardOpener {
        fn open(&self, request: &HttpRequest) -> Result<HttpResponse, HttpError> {
            self.calls.lock().unwrap().push(request.url.clone());
            if let Some((_, cookie)) = request.headers.iter().find(|(n, _)| n == "Cookie") {
                self.cookies.lock().unwrap().push(cookie.clone());
            }
            let body = if request.url.contains(USAGE_SUMMARY_PATH) {
                CURSOR_USAGE_SUMMARY_FIXTURE.as_bytes().to_vec()
            } else if request.url.contains(SAND_USAGE_PATH) {
                assert_eq!(request.method, "POST");
                CURSOR_SAND_USAGE_FIXTURE.as_bytes().to_vec()
            } else {
                panic!("unexpected dashboard URL {}", request.url);
            };
            Ok(HttpResponse {
                status: 200,
                body,
                headers: HashMap::new(),
            })
        }
    }

    pub struct HtmlOpener {
        pub html: String,
        pub calls: Mutex<Vec<String>>,
    }

    pub fn window_pairs(result: &Value) -> Vec<(String, f64)> {
        result["windows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|w| {
                (
                    w["label"].as_str().unwrap().to_string(),
                    w["used_percent"].as_f64().unwrap(),
                )
            })
            .collect()
    }
