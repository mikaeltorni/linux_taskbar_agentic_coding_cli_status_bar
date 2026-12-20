//! Process discovery and launch tracking from /proc.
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

/// Read a process's parent chain without depending on ACC registry metadata.
/// Parameters: proc_root - process filesystem; pid - process identity.
/// Returns: process and ancestor ids, bounded against malformed cycles.
pub fn ancestors(proc_root: &Path, pid: u32) -> Vec<u32> {
    println!("proc_root={proc_root:?} pid={pid}");
    let mut result = Vec::new();
    let mut current = pid;
    while current > 1 && result.len() < 64 && !result.contains(&current) {
        result.push(current);
        current = fs::read_to_string(proc_root.join(current.to_string()).join("stat"))
            .ok()
            .and_then(|text| {
                text.rsplit_once(") ")
                    .and_then(|(_, rest)| rest.split_whitespace().nth(1))
                    .and_then(|value| value.parse().ok())
            })
            .unwrap_or(0);
    }
    println!("{result:?}");
    result
}

/// Identify native coding agents in a Harbor launch's actual parent chain.
/// Parameters: proc_root - process filesystem; chain - Harbor and its ancestor ids.
/// Returns: whether a supported coding runtime launched this process, without inspecting prompt text.
pub fn agent_launched(proc_root: &Path, chain: &[u32]) -> bool {
    println!("proc_root={proc_root:?} chain={chain:?}");
    let result = chain.iter().any(|pid| {
        let raw = fs::read(proc_root.join(pid.to_string()).join("cmdline")).unwrap_or_default();
        let mut argv = raw.split(|byte| *byte == 0).filter(|arg| !arg.is_empty());
        let executable = argv
            .next()
            .and_then(|arg| std::str::from_utf8(arg).ok())
            .unwrap_or_default();
        let name = Path::new(executable)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default();
        if [
            "codex",
            "claude",
            "grok",
            "qwen",
            "cline",
            "opencode",
            "openr",
            "openrouter",
            "nvidia",
        ]
        .contains(&name)
        {
            return true;
        }
        if name == "node" || name == "nodejs" {
            let script = argv
                .next()
                .and_then(|arg| std::str::from_utf8(arg).ok())
                .unwrap_or_default();
            return [
                "/@openai/codex/",
                "/@anthropic-ai/claude-code/",
                "/@qwen-code/qwen-code/",
            ]
            .iter()
            .any(|package| script.contains(package));
        }
        false
    });
    println!("{result}");
    result
}

/// Discover user-owned native Harbor processes and their artifact directories.
/// Parameters: proc_root - process filesystem.
/// Returns: canonical job paths mapped to process/terminal metadata only.
pub fn discover_processes(proc_root: &Path) -> BTreeMap<String, Value> {
    println!("proc_root={proc_root:?}");
    let mut result = BTreeMap::new();
    if let Ok(entries) = fs::read_dir(proc_root) {
        let mut entries: Vec<_> = entries.flatten().collect();
        entries.sort_by_key(|entry| {
            entry
                .file_name()
                .to_str()
                .and_then(|name| name.parse::<u32>().ok())
                .unwrap_or(u32::MAX)
        });
        for entry in entries {
            let process = entry.path();
            let Some(pid) = entry
                .file_name()
                .to_str()
                .and_then(|text| text.parse::<u32>().ok())
            else {
                continue;
            };
            if fs::metadata(&process)
                .ok()
                .is_none_or(|metadata| metadata.uid() != unsafe { libc::geteuid() })
            {
                continue;
            }
            let Ok(raw) = fs::read(process.join("cmdline")) else {
                continue;
            };
            let args: Vec<String> = raw
                .split(|byte| *byte == 0)
                .filter(|arg| !arg.is_empty())
                .map(|arg| String::from_utf8_lossy(arg).into_owned())
                .collect();
            // Filter before parsing so other users' argument data is never traced.
            if !args.iter().take(3).any(|arg| {
                Path::new(arg)
                    .file_name()
                    .is_some_and(|name| name == "harbor")
            }) {
                continue;
            }
            let Ok(cwd) = fs::read_link(process.join("cwd")) else {
                continue;
            };
            let Some((root, exact)) = parse_launch(&args, &cwd) else {
                continue;
            };
            let paths = exact.map(|path| vec![path]).unwrap_or_else(|| {
                process_start(proc_root, &process)
                    .and_then(|started| select_generated_job(&root, started, &result))
                    .into_iter()
                    .collect()
            });
            for path in paths {
                if let Ok(canonical) = path.canonicalize() {
                    let chain = ancestors(proc_root, pid);
                    result.insert(
                        canonical.to_string_lossy().into_owned(),
                        json!({"pid": pid,
                        "owner_pids": terminal_owners(proc_root, pid, &chain),
                        "agent_initiated": agent_launched(proc_root, &chain),
                        "cwd": cwd, "last_seen_at": chrono::Utc::now().to_rfc3339()}),
                    );
                }
            }
        }
    }
    println!("{result:?}");
    result
}

/// Match comparable task sets, agent models/efforts and environment types.
/// Parameters: config - parsed Harbor job configuration.
/// Returns: stable workload identity, excluding private provider configuration.
pub fn workload_signature(config: &Value) -> Value {
    println!(
        "config_keys={:?}",
        config
            .as_object()
            .map(|value| value.keys().collect::<Vec<_>>())
    );
    let mut tasks: Vec<_> = config["tasks"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|task| {
            task["path"]
                .as_str()
                .and_then(|path| Path::new(path).file_name())
                .map(|name| name.to_string_lossy().into_owned())
        })
        .collect();
    tasks.sort();
    let agents: Vec<_> = config["agents"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|agent| {
            json!({
        "model": agent["model_name"], "name": agent["name"], "import": agent["import_path"],
        "effort": agent["kwargs"]["reasoning_effort"]})
        })
        .collect();
    let datasets: Vec<_> = config["datasets"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|dataset| {
            json!({
        "name": dataset["name"], "version": dataset["version"], "path": dataset["path"]})
        })
        .collect();
    let result = json!({"tasks": tasks, "datasets": datasets, "agents": agents, "environment": config["environment"]["type"]});
    println!("{result}");
    result
}

/// Calculate scheduler waves from the configured trial capacity.
/// Parameters: config - parsed job configuration; data - Harbor result.
/// Returns: number of occupied concurrency waves, or None without a trial total.
pub fn concurrency_waves(config: &Value, data: &Value) -> Option<f64> {
    println!(
        "concurrency={} total={}",
        config["n_concurrent_trials"], data["n_total_trials"]
    );
    let result = data["n_total_trials"]
        .as_u64()
        .filter(|total| *total > 0)
        .map(|total| {
            let capacity = config["n_concurrent_trials"].as_u64().unwrap_or(1).max(1);
            total.div_ceil(capacity) as f64
        });
    println!("{result:?}");
    result
}

/// Accept only fully completed runs with usable positive wall-clock duration.
/// Parameters: config - parsed configuration; data - Harbor job result.
/// Returns: seconds per occupied concurrency wave, or None for incomplete history.
pub fn completed_sample(config: &Value, data: &Value) -> Option<f64> {
    println!(
        "job_name={} started={} finished={}",
        config["job_name"], data["started_at"], data["finished_at"]
    );
    let result = (|| {
        if job_status(data, trial_counts(data)) != "complete" {
            return None;
        }
        let duration = timestamp(&data["finished_at"])? - timestamp(&data["started_at"])?;
        if duration <= 0.0 {
            return None;
        }
        Some(duration / concurrency_waves(config, data)?)
    })();
    println!("{result:?}");
    result
}

/// Scan a bounded local directory tree for genuine completed Harbor jobs.
/// Parameters: root - current directory; depth - remaining directory levels; budget - remaining visits; samples - collected history.
/// Returns: None after extending the sample list.
pub fn scan_history(root: &Path, depth: u8, budget: &mut usize, samples: &mut Vec<Value>) {
    println!("root={root:?} depth={depth} budget={budget} samples={samples:?}");
    if *budget == 0 {
        println!("None");
        return;
    }
    *budget -= 1;
    if root.join("config.json").is_file() && root.join("result.json").is_file() {
        if let Some((_, config, data)) = read_job(root) {
            if let Some(seconds) = completed_sample(&config, &data) {
                samples.push(json!({"path": root.canonicalize().unwrap_or_else(|_| root.to_path_buf()),
                    "signature": config["signature"], "seconds_per_wave": seconds, "finished_at": data["finished_at"]}));
            }
        }
    } else if depth > 0 {
        let mut directories: Vec<_> = fs::read_dir(root)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| {
                entry.file_type().is_ok_and(|kind| kind.is_dir())
                    && !entry.file_name().to_string_lossy().starts_with('.')
                    && !["node_modules", "target", "venv", "__pycache__"]
                        .contains(&entry.file_name().to_string_lossy().as_ref())
            })
            .map(|entry| entry.path())
            .collect();
        directories.sort_by_key(|path| {
            std::cmp::Reverse(fs::metadata(path).and_then(|m| m.modified()).ok())
        });
        for directory in directories {
            scan_history(&directory, depth - 1, budget, samples);
            if *budget == 0 {
                break;
            }
        }
    }
    println!("None");
}

/// Cache a bounded historical scan outside the Shell rendering process.
/// Parameters: roots - known artifact containers and Harbor launch directories; state_dir - observer state.
/// Returns: cached completed-run sample list, or filesystem error.
pub fn load_history(roots: &[PathBuf], state_dir: &Path) -> std::io::Result<Vec<Value>> {
    println!("roots={roots:?} state_dir={state_dir:?}");
    let saved = read_object(&state_dir.join("history.json"));
    let now = chrono::Utc::now().timestamp() as f64;
    let mut samples = saved["samples"].as_array().cloned().unwrap_or_default();
    if timestamp(&saved["updated_at"]).is_none_or(|at| now - at > 60.0) {
        samples.clear();
        let mut budget = 20000;
        for root in roots {
            scan_history(root, 5, &mut budget, &mut samples);
        }
        samples.sort_by(|a, b| b["finished_at"].as_str().cmp(&a["finished_at"].as_str()));
        let mut seen = std::collections::BTreeSet::new();
        samples.retain(|sample| seen.insert(sample["path"].to_string()));
        samples.truncate(1000);
        write_object(
            &state_dir.join("history.json"),
            &json!({"updated_at": chrono::Utc::now().to_rfc3339(), "samples": samples}),
        )?;
    }
    println!("{samples:?}");
    Ok(samples)
}

/// Read a process's actual start clock from Linux boot time and scheduler ticks.
/// Parameters: proc_root - process filesystem; process - pid directory.
/// Returns: Unix process start seconds or None when unavailable.
pub fn process_start(proc_root: &Path, process: &Path) -> Option<f64> {
    println!("proc_root={proc_root:?} process={process:?}");
    let result = (|| {
        let system = fs::read_to_string(proc_root.join("stat")).ok()?;
        let boot = system.lines().find_map(|line| {
            line.strip_prefix("btime ")
                .and_then(|value| value.parse::<f64>().ok())
        })?;
        let stat = fs::read_to_string(process.join("stat")).ok()?;
        let start = stat
            .rsplit_once(") ")?
            .1
            .split_whitespace()
            .nth(19)?
            .parse::<f64>()
            .ok()?;
        let ticks = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
        if ticks <= 0 {
            return None;
        }
        Some(boot + start / ticks as f64)
    })();
    println!("{result:?}");
    result
}

/// Accept artifact creation times compatible with the owning process lifetime.
/// Parameters: created - generated job creation seconds; started - process start seconds.
/// Returns: whether this job can belong to this live process.
pub fn compatible_launch_time(created: f64, started: f64) -> bool {
    println!("created={created} started={started}");
    let result = created >= started - 2.0 && created <= chrono::Utc::now().timestamp() as f64 + 2.0;
    println!("{result}");
    result
}

/// Match an unnamed launch to its own generated job rather than the newest sibling.
/// Parameters: root - job container; started - process creation time; assigned - already identified jobs.
/// Returns: the closest compatible unassigned job directory, or None before artifact creation.
pub fn select_generated_job(
    root: &Path,
    started: f64,
    assigned: &BTreeMap<String, Value>,
) -> Option<PathBuf> {
    println!("root={root:?} started={started} assigned={assigned:?}");
    let mut candidates = Vec::new();
    if let Ok(entries) = fs::read_dir(root) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.join("config.json").is_file() {
                continue;
            }
            let Ok(canonical) = path.canonicalize() else {
                continue;
            };
            if assigned.contains_key(canonical.to_string_lossy().as_ref()) {
                continue;
            }
            let data = read_object(&path.join("result.json"));
            let created = timestamp(&json!(entry.file_name().to_string_lossy()))
                .or_else(|| timestamp(&data["started_at"]));
            if let Some(created) = created {
                if compatible_launch_time(created, started) {
                    candidates.push(((created - started).abs(), canonical));
                }
            }
        }
    }
    candidates.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    let result = candidates.into_iter().next().map(|(_, path)| path);
    println!("{result:?}");
    result
}

/// Keep active runs and a five-minute tail for finished or vanished owners.
/// Parameters: row - normalized job state; metadata - last observed owner metadata.
/// Returns: whether the taskbar should retain this job.
pub fn current_job(row: &Value, metadata: &Value) -> bool {
    println!("row={row} metadata={metadata}");
    let ended = timestamp(&row["finished_at"]).or_else(|| {
        if row["status"] == "interrupted" {
            timestamp(&metadata["last_seen_at"])
        } else {
            None
        }
    });
    let result = ended.is_none_or(|at| chrono::Utc::now().timestamp() as f64 - at < 300.0);
    println!("{result}");
    result
}
