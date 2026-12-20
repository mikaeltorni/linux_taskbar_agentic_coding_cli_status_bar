//! Single-observer lock.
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

/// Require sole ownership of the observer state before publishing or claiming speech.
/// Parameters: state_dir - watcher-owned state directory.
/// Returns: a held advisory-lock file, or an error while another observer owns it.
pub fn require_observer_lock(state_dir: &Path) -> std::io::Result<fs::File> {
    println!("state_dir={state_dir:?}");
    fs::create_dir_all(state_dir)?;
    let file = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .mode(0o600)
        .open(state_dir.join("observer.lock"))?;
    if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::WouldBlock,
            "another Harbor observer already owns this state directory",
        ));
    }
    println!("{file:?}");
    Ok(file)
}
