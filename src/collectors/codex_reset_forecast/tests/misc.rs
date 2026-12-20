//! Tests: misc.
#![allow(unused_imports)]
use super::*;
use crate::collectors::codex_reset_forecast::*;
use std::sync::{Arc, Mutex};
use crate::http::{HttpError, HttpResponse};

    impl HttpOpener for FakeOpener {
        fn open(&self, request: &HttpRequest) -> Result<HttpResponse, HttpError> {
            self.calls.lock().unwrap().push(request.url.clone());
            for (fragment, body) in &self.bodies {
                if request.url.contains(fragment.as_str()) {
                    return match body {
                        Ok(text) => Ok(HttpResponse {
                            status: 200,
                            body: text.clone().into_bytes(),
                            headers: Default::default(),
                        }),
                        Err(message) => Err(HttpError::transport(message.clone())),
                    };
                }
            }
            Err(HttpError::transport("unexpected url"))
        }
    }
