//! Tests: fakes.
#![allow(unused_imports)]
use super::*;
use crate::collectors::claude::*;
use crate::http::HttpResponse;
use crate::test_support::{write_claude_credentials, write_claude_credentials_full, Sandbox};
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

    pub struct JsonOpener {
        pub body: String,
        pub status: u16,
        pub headers: HashMap<String, String>,
        pub calls: AtomicUsize,
    }

    impl JsonOpener {
        pub fn ok(body: Value) -> Self {
            Self {
                body: body.to_string(),
                status: 200,
                headers: HashMap::new(),
                calls: AtomicUsize::new(0),
            }
        }
    }

    impl HttpOpener for JsonOpener {
        fn open(&self, _request: &HttpRequest) -> Result<HttpResponse, HttpError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            if self.status >= 400 {
                return Err(HttpError {
                    message: format!("HTTP {}", self.status),
                    status: Some(self.status),
                    body: self.body.as_bytes().to_vec(),
                    headers: self.headers.clone(),
                });
            }
            Ok(HttpResponse {
                status: self.status,
                body: self.body.as_bytes().to_vec(),
                headers: self.headers.clone(),
            })
        }
    }

    pub fn usage_payload() -> Value {
        json!({
            "five_hour": {"utilization": 12.0, "resets_at": 1783080000_i64},
            "seven_day": {"utilization": 40.0, "resets_at": 1783570000_i64},
        })
    }
