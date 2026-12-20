//! Tests: misc.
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

    impl HttpOpener for HtmlOpener {
        fn open(&self, request: &HttpRequest) -> Result<HttpResponse, HttpError> {
            self.calls.lock().unwrap().push(request.url.clone());
            Ok(HttpResponse {
                status: 200,
                body: self.html.as_bytes().to_vec(),
                headers: HashMap::new(),
            })
        }
    }
