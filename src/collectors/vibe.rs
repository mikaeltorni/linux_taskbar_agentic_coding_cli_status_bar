//! Mistral's monthly Vibe Code allowance, using the native metadata RPC.

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::collectors::to_epoch;
use crate::snapshot::{snapshot, Window};

const FETCH_INTERVAL: f64 = 300.0;
const RETRY_INTERVAL: f64 = 30.0;
// Vibe may renew its login during a read. The old login stops working before the
// new one is saved, so stopping Vibe early signs the user out for good. Together
// these limits stay below systemd's 90-second stop timeout.
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(60);
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(20);
const SOURCE: &str = "vibe_account_read";

const SIGN_IN_ERROR: &str = "Mistral sign-in expired - run `vibe --setup` to sign in again";

/// Why the monthly allowance could not be read.
#[derive(Clone, Copy, Debug, PartialEq)]
enum AllowanceError {
    SignedOut,
    Unavailable,
}

/// Wait for one RPC result while ignoring events and unrelated responses.
/// Parameters: messages - incoming responses; id - request ID; deadline - shared RPC timeout.
/// Returns: the matched result, or why it is missing.
fn response(messages: &Receiver<String>, id: u64, deadline: Instant) -> Result<Value, AllowanceError> {
    println!("messages={messages:p}, id={id}, deadline={deadline:?}");
    let result = loop {
        let Ok(line) = messages.recv_timeout(deadline.saturating_duration_since(Instant::now()))
        else {
            break Err(AllowanceError::Unavailable);
        };
        if let Ok(value) = serde_json::from_str::<Value>(&line) {
            if value["id"].as_u64() == Some(id) {
                break if value["error"]["code"] == "unauthorized" {
                    Err(AllowanceError::SignedOut)
                } else {
                    value
                        .get("result")
                        .cloned()
                        .ok_or(AllowanceError::Unavailable)
                };
            }
        }
        if Instant::now() >= deadline {
            break Err(AllowanceError::Unavailable);
        }
    };
    // The wire response can contain account information. Report only success.
    println!("response available={}", result.is_ok());
    result
}

/// Run the native app server's account read without starting a turn.
/// Parameters: home - Vibe user's home directory.
/// Returns: the monthly allowance and pay-as-you-go setting, or why they are missing.
fn read_allowance(home: &Path) -> Result<(Window, bool), AllowanceError> {
    println!("home={home:?}");
    let result = (|| {
        let preferred = home.join(".local/bin/vibe-app-server");
        let mut child = Command::new(if preferred.is_file() {
            preferred.as_os_str()
        } else {
            std::ffi::OsStr::new("vibe-app-server")
        })
        .current_dir(std::env::temp_dir())
        .env("HOME", home)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| AllowanceError::Unavailable)?;
        let mut input = child.stdin.take().expect("piped stdin");
        let output = child.stdout.take().expect("piped stdout");
        let (send, messages) = mpsc::sync_channel(32);
        let _reader = thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                if send.send(line).is_err() {
                    break;
                }
            }
        });
        let deadline = Instant::now() + RESPONSE_TIMEOUT;
        let result = vibe_rpc_exchange(&mut input, &messages, deadline);
        drop(input);
        drop(messages);
        shutdown_child(&mut child);
        result
    })();
    println!("{result:?}");
    result
}

/// Run the JSON-RPC allowance exchange with the vibe app server.
///
/// Parameters: input - server stdin; messages - response lines; deadline -
///   response deadline.
/// Returns: the allowance window and payg flag, or why they are missing.
fn vibe_rpc_exchange(
    input: &mut std::process::ChildStdin,
    messages: &mpsc::Receiver<String>,
    deadline: Instant,
) -> Result<(Window, bool), AllowanceError> {
    let mut send = |method: &str, params: Value, id: Option<u64>| {
        let mut request = json!({"jsonrpc": "2.0", "method": method, "params": params});
        if let Some(id) = id {
            request["id"] = json!(id);
        }
        writeln!(input, "{request}").map_err(|_| AllowanceError::Unavailable)
    };
    send(
        "initialize",
        // Vibe reads the stored browser sign-in only for declared CLI entrypoints.
        json!({"clientInfo": {
            "name": "agentic-cli-status",
            "version": env!("CARGO_PKG_VERSION"),
            "entrypoint": "programmatic",
        }}),
        Some(1),
    )?;
    response(messages, 1, deadline)?;
    send("initialized", json!({}), None)?;
    send(
        "session/start",
        json!({"kind": "ephemeral", "historyLimit": 1}),
        Some(2),
    )?;
    let state = response(messages, 2, deadline)?;
    let id = state
        .pointer("/state/session/id")
        .and_then(Value::as_str)
        .ok_or(AllowanceError::Unavailable)?;
    send("account/read", json!({"sessionId": id}), Some(3))?;
    let result = response(messages, 3, deadline)?;
    let budget = result
        .pointer("/account/budget")
        .ok_or(AllowanceError::Unavailable)?;
    let used_percent = budget["usagePercentage"]
        .as_f64()
        .filter(|v| v.is_finite() && *v >= 0.0)
        .ok_or(AllowanceError::Unavailable)?;
    Ok((
        Window {
            label: "month".into(),
            used_percent,
            resets_at: to_epoch(&budget["resetAt"]),
        },
        budget["paygEnabled"].as_bool().unwrap_or(false),
    ))
}

/// Shut down the vibe app server child, letting it save its login and discard its session on EOF.
///
/// Parameters: child - spawned child process mutated in place.
/// Returns: none.
fn shutdown_child(child: &mut std::process::Child) {
    println!("child={}", child.id());
    // EOF lets Vibe finish and exit by itself; killing it is only for a hung process.
    let shutdown = Instant::now() + SHUTDOWN_TIMEOUT;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < shutdown => thread::sleep(Duration::from_millis(10)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break;
            }
        }
    }
    println!("None");
}

/// Publish the Vibe quota without spending model usage.
/// Parameters: home - Vibe user's home; last - previous poll result for the read cadence; now - current epoch seconds.
/// Returns: shared CLI snapshot with the monthly window or a missing-data reason.
pub fn collect_vibe(home: &Path, last: Option<&Value>, now: f64) -> Value {
    println!("home={home:?}, has_last={}, now={now}", last.is_some());
    let reading = last
        .filter(|value| {
            // A startup network failure should not suppress the tile for an
            // entire successful-read interval after connectivity returns.
            let interval = if value["error"].is_null() {
                FETCH_INTERVAL
            } else {
                RETRY_INTERVAL
            };
            value["fetch_at"].as_f64().is_some_and(|at| {
                now >= at
                    && now - at < interval
                    && !value["windows"][0]["resets_at"]
                        .as_i64()
                        .is_some_and(|reset| at < reset as f64 && reset as f64 <= now)
            })
        })
        .cloned()
        .unwrap_or_else(|| {
            let mut result = match read_allowance(home) {
                Ok((window, payg)) => {
                    let mut result = snapshot(SOURCE, Some(now), None, vec![window], None);
                    result["payg_enabled"] = json!(payg);
                    result
                }
                Err(reason) => {
                let signed_out = reason == AllowanceError::SignedOut;
                let message = if signed_out {
                    SIGN_IN_ERROR
                } else {
                    "Vibe monthly allowance unavailable"
                };
                let mut result = snapshot(SOURCE, None, None, vec![], Some(message.into()));
                if signed_out {
                    result["authenticated"] = json!(false);
                }
                result
            }
            };
            result["fetch_at"] = json!(now);
            result
        });
    println!("{reading}");
    reading
}
