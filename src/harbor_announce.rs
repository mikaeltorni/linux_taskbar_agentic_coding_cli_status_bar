//! Completion announcements and TTS queueing.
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

/// Resolve attached tmux clients rather than a pane's stale original window.
/// Parameters: proc_root - process filesystem; pid - Harbor pid; parents - direct process ancestors.
/// Returns: terminal/client ancestry, or direct ancestry outside tmux; empty for detached tmux.
pub fn terminal_owners(proc_root: &Path, pid: u32, parents: &[u32]) -> Vec<u32> {
    println!("proc_root={proc_root:?} pid={pid} parents={parents:?}");
    let socket = fs::read(proc_root.join(pid.to_string()).join("environ"))
        .ok()
        .and_then(|bytes| {
            bytes
                .split(|byte| *byte == 0)
                .find_map(|part| {
                    part.strip_prefix(b"TMUX=")
                        .and_then(|value| String::from_utf8(value.to_vec()).ok())
                })
                .map(|value| value.split(',').next().unwrap_or_default().to_owned())
        });
    let result = if let Some(socket) = socket {
        let query = |args: &[&str]| {
            std::process::Command::new("timeout")
                .args(["1", "tmux", "-S", &socket])
                .args(args)
                .output()
                .ok()
                .filter(|output| output.status.success())
                .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
                .unwrap_or_default()
        };
        let panes = query(&["list-panes", "-a", "-F", "#{pane_pid}\t#{session_id}"]);
        let session = panes
            .lines()
            .filter_map(|line| line.split_once('\t'))
            .find(|(pane, _)| pane.parse::<u32>().is_ok_and(|pid| parents.contains(&pid)))
            .map(|(_, session)| session.to_owned());
        let clients = query(&["list-clients", "-F", "#{session_id}\t#{client_pid}"]);
        clients
            .lines()
            .filter_map(|line| line.split_once('\t'))
            .filter(|(candidate, _)| session.as_deref() == Some(candidate))
            .filter_map(|(_, pid)| pid.parse::<u32>().ok())
            .flat_map(|pid| ancestors(proc_root, pid))
            .collect()
    } else {
        parents.to_vec()
    };
    println!("{result:?}");
    result
}

/// Resolve the native speech engine without depending on ACC launch wrappers.
/// Parameters: none.
/// Returns: the per-user agent-tts command path.
pub fn default_tts_command() -> PathBuf {
    println!("parameters=none");
    let result =
        PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/bin/agent-tts");
    println!("{result:?}");
    result
}

/// Accept only fresh, one-based workspace identities from the Shell handoff.
/// Parameters: id - job identity; placements - current Shell placement document.
/// Returns: workspace number or zero when unavailable, stale or ambiguous.
pub fn fresh_workspace(id: &str, placements: &Value) -> u64 {
    println!("id={id} placements={placements}");
    let age = timestamp(&placements["updated_at"])
        .map(|at| chrono::Utc::now().timestamp_millis() as f64 / 1000.0 - at);
    let result = if age.is_some_and(|age| (0.0..15.0).contains(&age)) {
        placements["jobs"][id].as_u64().unwrap_or(0)
    } else {
        0
    };
    println!("{result}");
    result
}

/// Check whether the optional installed speech engine exists.
/// Parameters: command - speech executable path.
/// Returns: whether the file can be submitted to the process launcher.
pub fn available_engine(command: &Path) -> bool {
    println!("command={command:?}");
    let result = command.is_file();
    println!("{result}");
    result
}

/// Queue the native finish announcement without blocking Harbor polling.
/// Parameters: command - speech engine; workspace - resolved one-based workspace or zero.
/// Returns: whether the announcement process was launched.
pub fn queue_completion(command: &Path, workspace: u64) -> bool {
    println!("command={command:?} workspace={workspace}");
    let location = if workspace > 0 {
        format!("workspace {workspace}")
    } else {
        "an unknown workspace".to_owned()
    };
    let message = format!("Harbor run on {location} is done.");
    let result = match std::process::Command::new(command)
        .args([
            "announce",
            "--event",
            "finish",
            "--completion-message",
            &message,
            "--voice",
            "af_nicole",
        ])
        .env("ATTS_ANNOUNCE_WORKSPACE", "0")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .spawn()
    {
        Ok(mut child) => {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
            true
        }
        Err(error) => {
            eprintln!("Harbor completion announcement could not start: {error}");
            false
        }
    };
    println!("{result}");
    result
}

/// Persist once-only completion claims and suppress old jobs at initial discovery.
/// Parameters: jobs - current measured job states; state_dir - observer state; tts_command - optional speech executable.
/// Returns: ledger persistence success or error.
pub fn announce_jobs(jobs: &[Value], state_dir: &Path, tts_command: &Path) -> std::io::Result<()> {
    println!("jobs={jobs:?} state_dir={state_dir:?} tts_command={tts_command:?}");
    let placements = read_object(&state_dir.join("placements.json"));
    let mut ledger = read_object(&state_dir.join("announcements.json"));
    if !ledger.is_object() {
        ledger = json!({});
    }
    for job in jobs {
        let Some(id) = job["id"].as_str() else {
            continue;
        };
        let previous = ledger[id].clone();
        if job["status"] == "running" {
            ledger[id] = json!({"armed": true, "announced": previous["announced"]});
        } else if job["status"] == "complete" {
            if previous["armed"] == true
                && previous["announced"] != job["finished_at"]
                && available_engine(tts_command)
            {
                // Claim before dispatch: restarting the service cannot replay an enqueued finish.
                ledger[id] = json!({"armed": false, "announced": job["finished_at"]});
                write_object(&state_dir.join("announcements.json"), &ledger)?;
                if !queue_completion(tts_command, fresh_workspace(id, &placements)) {
                    ledger[id] = previous;
                }
            } else if previous.is_null() {
                ledger[id] = json!({"armed": false, "announced": job["finished_at"]});
            }
        }
    }
    write_object(&state_dir.join("announcements.json"), &ledger)?;
    println!("Ok(())");
    Ok(())
}
