//! Launch record parsing.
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

/// Parse a Harbor process's raw command syntax and normalize its artifact search.
/// Parameters: args - raw process argv; cwd - process launch directory.
/// Returns: artifact container and optional exact job directory, or None for unrelated argv.
pub fn parse_launch(args: &[String], cwd: &Path) -> Option<(PathBuf, Option<PathBuf>)> {
    println!("args_count={} cwd={cwd:?}", args.len());
    // Print no raw argv: unrelated flags can contain provider credentials.
    let Some(offset) = launch_offset(args) else {
        println!("None");
        return None;
    };
    let tokens = split_tokens(args, offset);
    let resume = tokens.starts_with(&["jobs".to_owned(), "resume".to_owned()]);
    if !resume
        && tokens.first().is_none_or(|arg| arg != "run")
        && !tokens.starts_with(&["jobs".to_owned(), "start".to_owned()])
    {
        println!("None");
        return None;
    }
    let flag = |names: &[&str]| {
        tokens
            .windows(2)
            .rev()
            .find(|pair| names.contains(&pair[0].as_str()))
            .map(|pair| pair[1].clone())
    };
    let result = if resume {
        resume_target(&flag, cwd)
    } else {
        run_target(&flag, cwd)
    };
    println!("{result:?}");
    result
}

/// Determine the argv offset where the harbor command starts.
///
/// Parameters: args - raw argv.
/// Returns: the offset, or None when argv is not a harbor launch.
fn launch_offset(args: &[String]) -> Option<usize> {
    let base = |arg: &str| {
        Path::new(arg)
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    };
    if args.first().is_some_and(|arg| base(arg) == "harbor") {
        Some(1)
    } else if args
        .first()
        .is_some_and(|arg| base(arg).starts_with("python"))
        && args.get(1).is_some_and(|arg| base(arg) == "harbor")
    {
        Some(2)
    } else if args.get(1).is_some_and(|arg| arg == "-m")
        && args.get(2).is_some_and(|arg| arg == "harbor")
    {
        Some(3)
    } else {
        None
    }
}

/// Split the harbor args after the offset into flag/value tokens.
///
/// Parameters: args - raw argv; offset - harbor command offset.
/// Returns: the token list with `--flag=value` split in two.
fn split_tokens(args: &[String], offset: usize) -> Vec<String> {
    args[offset..]
        .iter()
        .flat_map(|arg| {
            if arg.starts_with('-') {
                arg.splitn(2, '=').map(str::to_owned).collect::<Vec<_>>()
            } else {
                vec![arg.clone()]
            }
        })
        .collect()
}

/// Resolve the parent dir and job path of a `jobs resume` launch.
///
/// Parameters: flag - flag value lookup; cwd - working directory.
/// Returns: (parent dir, job path) when a job path flag is present.
fn resume_target(
    flag: &dyn Fn(&[&str]) -> Option<String>,
    cwd: &Path,
) -> Option<(PathBuf, Option<PathBuf>)> {
    let resolve = |text: &str| {
        let path = PathBuf::from(text);
        if path.is_absolute() {
            path
        } else {
            cwd.join(path)
        }
    };
    flag(&["-p", "--job-path"]).map(|path| {
        let job = resolve(&path);
        (job.parent().unwrap_or(cwd).to_path_buf(), Some(job))
    })
}

/// Resolve the jobs dir and optional job path of a `run`/`jobs start` launch.
///
/// Parameters: flag - flag value lookup; cwd - working directory.
/// Returns: (jobs root, optional job path).
fn run_target(
    flag: &dyn Fn(&[&str]) -> Option<String>,
    cwd: &Path,
) -> Option<(PathBuf, Option<PathBuf>)> {
    let resolve = |text: &str| {
        let path = PathBuf::from(text);
        if path.is_absolute() {
            path
        } else {
            cwd.join(path)
        }
    };
    let config = flag(&["-c", "--config"])
        .and_then(|path| fs::read_to_string(resolve(&path)).ok())
        .and_then(|text| serde_yaml::from_str::<Value>(&text).ok())
        .unwrap_or(Value::Null);
    let root = resolve(
        &flag(&["-o", "--jobs-dir"])
            .or_else(|| config["jobs_dir"].as_str().map(str::to_owned))
            .unwrap_or_else(|| "jobs".into()),
    );
    let job = flag(&["--job-name"])
        .or_else(|| config["job_name"].as_str().map(str::to_owned))
        .map(|name| root.join(name));
    Some((root, job))
}
