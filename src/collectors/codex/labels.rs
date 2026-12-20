//! Human-readable labels for Codex limit windows by duration.
#![allow(unused_imports)]
use std::collections::{HashMap, HashSet};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use serde_json::{json, Value};
use super::super::util::{now_epoch, tail_lines, to_epoch, to_percent, TAIL_READ_BYTES};
use crate::logging;
use crate::snapshot::{carry_last_reading, carry_reset_metadata, snapshot, Window};
use crate::failover_click::{FailoverSchedule, FAILOVER_ON_5H_FIELD};
use super::*;

pub const WINDOW_DURATION_LABELS: [(f64, &str); 3] =
    [(300.0, "5h"), (10080.0, "week"), (43200.0, "month")];

/// Map a Codex rate-limit window duration to a status-bar label.
pub fn codex_window_label(window_minutes: Option<f64>, key: &str) -> String {
    if let Some(minutes) = window_minutes {
        if minutes > 0.0 {
            let label = WINDOW_DURATION_LABELS
                .iter()
                .min_by(|a, b| {
                    (a.0 - minutes)
                        .abs()
                        .partial_cmp(&(b.0 - minutes).abs())
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .map(|item| item.1)
                .unwrap_or("5h");
            return label.to_string();
        }
    }
    if key == "primary" {
        "5h".into()
    } else {
        "week".into()
    }
}
