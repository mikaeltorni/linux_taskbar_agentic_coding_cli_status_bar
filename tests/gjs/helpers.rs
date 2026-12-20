//! GJS harness helpers: source extraction and probe execution.
#![allow(unused_imports)]
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use serde_json::Value;
use super::*;

pub fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Concatenate every extension module in sorted order: extension.js is a thin
/// entry importing its sibling modules, so source extraction and substring
/// contracts must search all of them (harbor.js stays separately loadable).
/// Parameters: uuid_dir - extension directory name, e.g. "acc-model-status@local".
/// Returns: the joined module sources.
/// Concatenate every shipped lib/*.sh module: lib/status_setup.sh is a thin
/// entry sourcing its focused siblings, so installer contracts search them all.
/// Parameters: none.
/// Returns: the joined lib module sources.
pub fn lib_sources() -> String {
    println!("parameters=none");
    let lib = repo_root().join("lib");
    let mut names: Vec<String> = fs::read_dir(&lib)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".sh"))
        .collect();
    names.sort();
    let joined = names
        .iter()
        .map(|name| fs::read_to_string(lib.join(name)).unwrap())
        .collect::<Vec<_>>()
        .join("\n");
    println!("{}", joined.len());
    joined
}

pub fn extension_source(uuid_dir: &str) -> String {
    println!("uuid_dir={uuid_dir}");
    let dir = repo_root().join(uuid_dir);
    let mut names: Vec<String> = fs::read_dir(&dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".js") && name.as_str() != "harbor.js")
        .collect();
    names.sort();
    let joined = names
        .iter()
        .map(|name| fs::read_to_string(dir.join(name)).unwrap())
        .collect::<Vec<_>>()
        .join("\n");
    println!("{}", joined.len());
    joined
}

pub fn extract_function(source: &str, name: &str) -> String {
    let needle = format!("function {name}(");
    let start = source
        .find(&format!("\n{needle}"))
        .map(|i| i + 1)
        .or_else(|| source.starts_with(&needle).then_some(0))
        .unwrap_or_else(|| panic!("function {name} not found"));
    let mut depth = 0i32;
    for (offset, ch) in source[start..].char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return source[start..=start + offset].to_string();
                }
            }
            _ => {}
        }
    }
    panic!("unbalanced braces extracting {name}");
}

pub fn extract_method(source: &str, name: &str) -> String {
    let needle = format!("\n    {name}(");
    let start = source
        .find(&needle)
        .map(|i| i + 1)
        .unwrap_or_else(|| panic!("method {name} not found"));
    let mut depth = 0i32;
    for (offset, ch) in source[start..].char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return source[start..=start + offset].to_string();
                }
            }
            _ => {}
        }
    }
    panic!("unbalanced braces extracting method {name}");
}

/// Style-class tokens of `segment.add_child(...)` widgets, in source order.
pub fn segment_add_child_classes(body: &str) -> Vec<String> {
    let mut classes = Vec::new();
    let mut rest = body;
    while let Some(idx) = rest.find("segment.add_child(") {
        rest = &rest[idx + "segment.add_child(".len()..];
        let Some(cls_idx) = rest.find("style_class:") else {
            continue;
        };
        let after = rest[cls_idx + "style_class:".len()..].trim_start();
        let Some(quote) = after
            .chars()
            .next()
            .filter(|c| matches!(c, '\'' | '"' | '`'))
        else {
            continue;
        };
        let inner = &after[1..];
        let Some(end) = inner.find(quote) else {
            continue;
        };
        let token = inner[..end]
            .split_whitespace()
            .next()
            .unwrap_or(&inner[..end]);
        classes.push(token.to_string());
    }
    classes
}

pub fn extract_constant(source: &str, name: &str) -> String {
    for line in source.lines() {
        if line.starts_with(&format!("const {name} = ")) && line.ends_with(';') {
            return line.to_string();
        }
    }
    panic!("const {name} not found");
}

pub fn extract_const_block(source: &str, name: &str) -> String {
    let needle = format!("const {name} = ");
    let start = source
        .find(&needle)
        .unwrap_or_else(|| panic!("const {name} not found"));
    let rest = &source[start..];
    if !rest.contains('{') {
        return extract_constant(source, name);
    }
    let mut depth = 0i32;
    for (offset, ch) in rest.char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    let mut end = offset + 1;
                    if rest[end..].starts_with(';') {
                        end += 1;
                    }
                    return rest[..end].to_string();
                }
            }
            _ => {}
        }
    }
    panic!("unbalanced braces extracting const {name}");
}

/// Run extracted helpers and read the final JSON line after function traces.
/// Parameters: snippets - JavaScript helpers; probe - fixture program.
/// Returns: Parsed JSON probe results.
pub fn run_gjs(snippets: &[String], probe: &str) -> Value {
    println!("snippets={snippets:?}, probe={probe}");
    let gjs = which("gjs").unwrap_or_else(|| {
        panic!("skip: gjs not installed");
    });
    let script = format!("{}\n{probe}", snippets.join("\n"));
    let output = Command::new(gjs)
        .args(["-c", &script])
        .env("TZ", "UTC")
        .output()
        .expect("spawn gjs");
    assert!(
        output.status.success(),
        "gjs failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).expect("gjs UTF-8 output");
    let result =
        serde_json::from_str(stdout.lines().last().expect("gjs output")).expect("gjs JSON");
    println!("{result}");
    result
}

pub fn which(name: &str) -> Option<PathBuf> {
    std::env::var_os("PATH").and_then(|path| {
        std::env::split_paths(&path).find_map(|dir| {
            let candidate = dir.join(name);
            candidate.is_file().then_some(candidate)
        })
    })
}

pub fn gjs_available() -> bool {
    which("gjs").is_some()
}

pub fn lerp_color(left: f64) -> String {
    let full = (0x8F, 0xF0, 0xA4);
    let mid = (0xF8, 0xE4, 0x5C);
    let low = (0xFF, 0x7B, 0x63);
    let midpoint = (1.0 + 100.0) / 2.0;
    let (start, end, t) = if left <= midpoint {
        (low, mid, (left - 1.0) / (midpoint - 1.0))
    } else {
        (mid, full, (left - midpoint) / (100.0 - midpoint))
    };
    let channels = [
        (start.0 as f64 + (end.0 as f64 - start.0 as f64) * t).round() as i32,
        (start.1 as f64 + (end.1 as f64 - start.1 as f64) * t).round() as i32,
        (start.2 as f64 + (end.2 as f64 - start.2 as f64) * t).round() as i32,
    ];
    format!("#{:02x}{:02x}{:02x}", channels[0], channels[1], channels[2])
}
