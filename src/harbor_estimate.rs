//! Job progress estimation from history samples.
#![allow(unused_imports)]
use chrono::TimeZone;
use clap::Parser;
use serde_json::{json, Value};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::ExitCode,
    time::Duration,
};
use super::*;

/// Forecast a running job from comparable history and its observed completion pace.
/// Parameters: path - current job identity; row - normalized job state; config - parsed configuration; data - parsed result; history - completed samples.
/// Returns: positive remaining seconds, projected total and historical sample count for running jobs; null for terminal jobs.
pub fn estimate_job(path: &str, row: &Value, config: &Value, data: &Value, history: &[Value]) -> Value {
    println!("path={path} row={row} config={config} data={data} history={history:?}");
    let signature = config["signature"].clone();
    let mut samples: Vec<f64> = history
        .iter()
        .filter(|sample| sample["path"] != path && sample["signature"] == signature)
        .take(20)
        .filter_map(|sample| sample["seconds_per_wave"].as_f64())
        .filter(|seconds| seconds.is_finite() && *seconds > 0.0)
        .collect();
    samples.sort_by(f64::total_cmp);
    let result = if row["status"] == "running" {
        let elapsed = timestamp(&data["started_at"])
            .map(|start| (chrono::Utc::now().timestamp_millis() as f64 / 1000.0 - start).max(0.0))
            .unwrap_or(0.0);
        let waves = concurrency_waves(config, data).unwrap_or(1.0);
        let median = if samples.is_empty() {
            None
        } else {
            let middle = samples.len() / 2;
            Some(if samples.len() % 2 == 0 {
                (samples[middle - 1] + samples[middle]) / 2.0
            } else {
                samples[middle]
            })
        };
        let historical_total = median.map(|seconds| seconds * waves).unwrap_or(0.0);
        let total = match trial_counts(data) {
            // Extrapolate wall-clock throughput; it already includes concurrent execution.
            Some((completed, total)) if completed > 0 && completed < total => historical_total
                .max(elapsed * total as f64 / completed as f64)
                .max(elapsed + 1.0),
            // All instances finished, but Harbor is still publishing its final job result.
            Some((completed, total)) if completed == total => elapsed + 1.0,
            _ if historical_total > elapsed => historical_total,
            // No completed instances yet: the first wave is taking at least this long.
            // Use a provisional minute per wave at startup until evidence replaces it.
            _ => elapsed + elapsed.max(median.unwrap_or(60.0)) * waves,
        };
        json!({"total_seconds": total, "remaining_seconds": total - elapsed, "samples": samples.len()})
    } else {
        Value::Null
    };
    println!("{result}");
    result
}

/// Accept consistent nonzero Harbor trial counts, including legacy result names.
/// Parameters: data - parsed Harbor result.
/// Returns: completed/total counts or None for unavailable or inconsistent progress.
pub fn trial_counts(data: &Value) -> Option<(u64, u64)> {
    println!("data={data}");
    let result = (|| {
        let total = data["n_total_trials"].as_u64()?;
        let completed = data["stats"]["n_completed_trials"]
            .as_u64()
            .or_else(|| data["stats"]["n_trials"].as_u64())?;
        if total == 0 || completed > total {
            return None;
        }
        Some((completed, total))
    })();
    println!("{result:?}");
    result
}

/// Classify finalization without presenting cancelled or incomplete runs as done.
/// Parameters: data - parsed result; counts - validated completed/total pair.
/// Returns: running, complete or interrupted.
pub fn job_status(data: &Value, counts: Option<(u64, u64)>) -> &'static str {
    println!("data={data} counts={counts:?}");
    let result = if !data["finished_at"].is_string() {
        "running"
    } else if counts.is_some_and(|(done, total)| done == total)
        && data["stats"]["n_cancelled_trials"].as_u64().unwrap_or(0) == 0
    {
        "complete"
    } else {
        "interrupted"
    };
    println!("{result}");
    result
}
