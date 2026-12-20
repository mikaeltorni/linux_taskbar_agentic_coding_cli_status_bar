//! State directory helpers and JSON job artifacts.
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

/// Resolve the independent observer's default state directory.
/// Parameters: none.
/// Returns: the XDG state home plus harbor-taskbar.
pub fn default_state_dir() -> PathBuf {
    println!("parameters=none");
    let base = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/state")
        });
    let result = base.join("harbor-taskbar");
    println!("{result:?}");
    result
}

/// Read JSON, normalizing Harbor configs before they can enter tracing.
/// Parameters: path - artifact file.
/// Returns: parsed state or normalized public job config, or null when unavailable.
pub fn read_object(path: &Path) -> Value {
    println!("path={path:?}");
    let raw = fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .filter(Value::is_object)
        .unwrap_or(Value::Null);
    let result = if path.file_name().is_some_and(|name| name == "config.json") && raw.is_object() {
        json!({"job_name": raw["job_name"], "n_concurrent_trials": raw["n_concurrent_trials"],
            "signature": workload_signature(&raw), "quiet": raw["quiet"]})
    } else {
        raw
    };
    println!("{result}");
    result
}

/// Accept runs whose persisted Harbor configuration allows desktop status and speech.
/// Parameters: config - normalized public Harbor configuration; metadata - remembered process origin.
/// Returns: whether the run can enter the taskbar and announcement snapshot.
pub fn desktop_run(config: &Value, metadata: &Value) -> bool {
    println!("config={config} metadata={metadata}");
    let result = config["quiet"] != true && metadata["agent_initiated"] != true;
    println!("{result}");
    result
}

/// Read one Harbor job's current artifact status.
/// Parameters: path - Harbor job directory.
/// Returns: normalized job and parsed config/result, or None for unavailable artifacts.
pub fn read_job(path: &Path) -> Option<(Value, Value, Value)> {
    println!("path={path:?}");
    let config = read_object(&path.join("config.json"));
    let data = read_object(&path.join("result.json"));
    let result = if config["job_name"].is_string()
        && data["started_at"].is_string()
        && data["stats"].is_object()
    {
        let counts = trial_counts(&data);
        Some((
            json!({"id": path.canonicalize().unwrap_or_else(|_| path.to_path_buf()), "name": config["job_name"],
            "status": job_status(&data, counts),
            "completed": counts.map(|(completed,_)| completed), "total": counts.map(|(_,total)| total),
            "fraction": counts.map(|(completed,total)| completed as f64 / total as f64),
            "started_at": data["started_at"], "finished_at": data["finished_at"]}),
            config,
            data,
        ))
    } else {
        None
    };
    println!("{result:?}");
    result
}

/// Atomically replace the independent watcher's JSON state.
/// Parameters: path - destination; data - complete JSON value.
/// Returns: filesystem success or error.
pub fn write_object(path: &Path, data: &Value) -> std::io::Result<()> {
    println!("path={path:?} data={data}");
    fs::create_dir_all(path.parent().unwrap())?;
    let temporary = path.with_extension("tmp");
    fs::write(&temporary, data.to_string())?;
    fs::rename(temporary, path)?;
    println!("Ok(())");
    Ok(())
}

/// Accept a finite positive polling delay.
/// Parameters: interval - converted seconds.
/// Returns: accepted duration or an invalid-input error.
pub fn require_interval(interval: f64) -> std::io::Result<Duration> {
    println!("interval={interval}");
    let result = Duration::try_from_secs_f64(interval)
        .ok()
        .filter(|value| !value.is_zero())
        .ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "interval must be finite and positive",
            )
        });
    println!("{result:?}");
    result
}

/// Convert Harbor's offset-aware or local-naive timestamps into Unix seconds.
/// Parameters: value - timestamp JSON string.
/// Returns: Unix seconds or None for invalid or ambiguous local times.
pub fn timestamp(value: &Value) -> Option<f64> {
    println!("value={value}");
    let result = value.as_str().and_then(|text| {
        chrono::DateTime::parse_from_rfc3339(text)
            .ok()
            .map(|date| date.timestamp_millis() as f64 / 1000.0)
            .or_else(|| {
                chrono::NaiveDateTime::parse_from_str(text, "%Y-%m-%dT%H:%M:%S%.f")
                    .or_else(|_| chrono::NaiveDateTime::parse_from_str(text, "%Y-%m-%d__%H-%M-%S"))
                    .ok()
                    .and_then(|date| chrono::Local.from_local_datetime(&date).single())
                    .map(|date| date.timestamp_millis() as f64 / 1000.0)
            })
    });
    println!("{result:?}");
    result
}
