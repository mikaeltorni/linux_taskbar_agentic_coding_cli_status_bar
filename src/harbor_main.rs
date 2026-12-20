//! Standalone Harbor job observer; no ACC runtime or launch hooks required.
#![allow(unused_imports)]

mod harbor_args;
mod harbor_state;
mod harbor_run;
mod harbor_launch;
mod harbor_proc;
mod harbor_estimate;
mod harbor_announce;
mod harbor_lock;

use harbor_args::{Options};
use harbor_state::{default_state_dir, desktop_run, read_job, read_object, require_interval, timestamp, write_object};
use harbor_run::{poll, watch};
use harbor_launch::{parse_launch};
use harbor_proc::{agent_launched, ancestors, compatible_launch_time, completed_sample, concurrency_waves, current_job, discover_processes, load_history, process_start, scan_history, select_generated_job, workload_signature};
use harbor_estimate::{estimate_job, job_status, trial_counts};
use harbor_announce::{announce_jobs, available_engine, default_tts_command, fresh_workspace, queue_completion, terminal_owners};
use harbor_lock::{require_observer_lock};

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

/// Parse once and route to the independent Harbor watch operation.
/// Parameters: none.
/// Returns: success or failure process exit code.
fn main() -> ExitCode {
    println!("parameters=none");
    let result = match watch(Options::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Harbor watcher: {error}");
            ExitCode::FAILURE
        }
    };
    println!("{result:?}");
    result
}

