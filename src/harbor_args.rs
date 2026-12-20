//! Command-line options for the standalone Harbor observer.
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

#[derive(Parser, Debug)]
#[command(about = "Independently track Harbor jobs in the taskbar")]
pub struct Options {
    /// Job container directories (repeatable; default ~/jobs).
    #[arg(long = "jobs-dir")]
    pub jobs_dirs: Vec<PathBuf>,
    /// Snapshot directory (default $XDG_STATE_HOME/harbor-taskbar).
    #[arg(long, default_value_os_t = default_state_dir())]
    pub state_dir: PathBuf,
    /// Process filesystem (default /proc; override for isolated diagnostics).
    #[arg(long, default_value = "/proc")]
    pub proc_root: PathBuf,
    /// Speech engine (default ~/.local/bin/agent-tts; missing engine keeps monitoring silent).
    #[arg(long, default_value_os_t = default_tts_command())]
    pub tts_command: PathBuf,
    /// Polling delay in seconds.
    #[arg(long, default_value_t = 2.0)]
    pub interval: f64,
    /// Publish one snapshot and exit.
    #[arg(long)]
    pub once: bool,
}
