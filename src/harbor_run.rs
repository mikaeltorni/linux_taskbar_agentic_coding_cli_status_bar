//! Poll and watch loops.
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

/// Collect current Harbor jobs and publish the taskbar snapshot.
/// Parameters: jobs_dirs - artifact containers; state_dir - output state directory; proc_root - process filesystem; tts_command - speech engine path.
/// Returns: filesystem success or error.
pub fn poll(
    jobs_dirs: &[PathBuf],
    state_dir: &Path,
    proc_root: &Path,
    tts_command: &Path,
) -> std::io::Result<()> {
    println!("jobs_dirs={jobs_dirs:?} state_dir={state_dir:?} proc_root={proc_root:?} tts_command={tts_command:?}");
    let live = discover_processes(proc_root);
    let saved = read_object(&state_dir.join("watched.json"));
    let mut watched: BTreeMap<String, Value> = saved
        .as_object()
        .map(|rows| rows.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
        .unwrap_or_default();
    for (path, metadata) in &live {
        let mut metadata = metadata.clone();
        metadata["agent_initiated"] = json!(
            metadata["agent_initiated"] == true
                || watched
                    .get(path)
                    .is_some_and(|saved| saved["agent_initiated"] == true)
        );
        watched.insert(path.clone(), metadata);
    }
    for metadata in watched.values_mut() {
        if metadata["last_seen_at"].is_null() {
            metadata["last_seen_at"] = json!(chrono::Utc::now().to_rfc3339());
        }
    }
    let mut paths: BTreeMap<String, Value> = watched.clone();
    for root in jobs_dirs {
        if let Ok(entries) = fs::read_dir(root) {
            for path in entries.flatten() {
                if path.path().join("config.json").is_file() {
                    paths
                        .entry(
                            path.path()
                                .canonicalize()
                                .unwrap_or(path.path())
                                .to_string_lossy()
                                .into_owned(),
                        )
                        .or_insert(Value::Null);
                }
            }
        }
    }
    let mut history_roots = jobs_dirs.to_vec();
    for metadata in live.values() {
        if let Some(cwd) = metadata["cwd"].as_str() {
            history_roots.push(PathBuf::from(cwd));
        }
    }
    let history = load_history(&history_roots, state_dir)?;
    let mut jobs = Vec::new();
    for (path, metadata) in paths {
        if let Some((mut row, config, data)) = read_job(Path::new(&path)) {
            if let Some(object) = metadata.as_object() {
                for (key, value) in object {
                    row[key] = value.clone();
                }
                if !live.contains_key(&path) && row["status"] == "running" {
                    row["status"] = json!("interrupted");
                }
            }
            row["estimate"] = estimate_job(&path, &row, &config, &data, &history);
            if desktop_run(&config, &metadata) && current_job(&row, &metadata) {
                jobs.push(row);
            }
        }
    }
    write_object(&state_dir.join("watched.json"), &json!(watched))?;
    jobs.sort_by_key(|row| row["id"].as_str().unwrap_or_default().to_owned());
    write_object(
        &state_dir.join("status.json"),
        &json!({"updated_at": chrono::Utc::now().to_rfc3339(), "jobs": jobs}),
    )?;
    announce_jobs(&jobs, state_dir, tts_command)?;
    println!("Ok(())");
    Ok(())
}

/// Run the selected polling operation without parsing raw input again.
/// Parameters: options - parsed watcher paths, delay and execution mode.
/// Returns: polling success or error.
pub fn watch(options: Options) -> std::io::Result<()> {
    println!("options={options:?}");
    let delay = require_interval(options.interval)?;
    let _observer_lock = require_observer_lock(&options.state_dir)?;
    let roots = if options.jobs_dirs.is_empty() {
        vec![PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join("jobs")]
    } else {
        options.jobs_dirs
    };
    loop {
        poll(
            &roots,
            &options.state_dir,
            &options.proc_root,
            &options.tts_command,
        )?;
        if options.once {
            break;
        }
        std::thread::sleep(delay);
    }
    println!("Ok(())");
    Ok(())
}
