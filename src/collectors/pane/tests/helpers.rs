//! Tests: helpers.
#![allow(unused_imports)]
use super::*;
use crate::collectors::pane::*;
use chrono::Local;

    pub fn local_ts(year: i32, month: u32, day: u32, hour: u32, min: u32) -> f64 {
        Local
            .with_ymd_and_hms(year, month, day, hour, min, 0)
            .single()
            .unwrap()
            .timestamp() as f64
    }

    pub fn local_ts_hms(year: i32, month: u32, day: u32, hour: u32, min: u32, sec: u32) -> i64 {
        Local
            .with_ymd_and_hms(year, month, day, hour, min, sec)
            .single()
            .unwrap()
            .timestamp()
    }

    pub fn percents(result: &Value) -> Vec<(String, f64)> {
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
