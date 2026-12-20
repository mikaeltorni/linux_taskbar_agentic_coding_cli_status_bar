//! Tests: running.
#![allow(unused_imports)]
use super::*;
use crate::collectors::claude::*;
use crate::http::HttpResponse;
use crate::test_support::{write_claude_credentials, write_claude_credentials_full, Sandbox};
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

    #[test]
    pub fn is_running_detects_claude_binary() {
        let sandbox = Sandbox::new();
        let proc = sandbox.home.join("proc");
        fs::create_dir_all(proc.join("1")).unwrap();
        fs::write(proc.join("1").join("cmdline"), b"/usr/bin/claude\x00").unwrap();
        assert!(claude_is_running(&proc));
    }

    #[test]
    pub fn is_running_detects_node_launched_claude_code() {
        let sandbox = Sandbox::new();
        let proc = sandbox.home.join("proc");
        fs::create_dir_all(proc.join("2")).unwrap();
        fs::write(
            proc.join("2").join("cmdline"),
            b"/usr/bin/node\x00/home/u/.npm/claude-code/cli.js\x00",
        )
        .unwrap();
        assert!(claude_is_running(&proc));
    }

    #[test]
    pub fn is_running_false_when_no_claude() {
        let sandbox = Sandbox::new();
        let proc = sandbox.home.join("proc");
        fs::create_dir_all(proc.join("1")).unwrap();
        fs::write(
            proc.join("1").join("cmdline"),
            b"/usr/bin/python3\x00script.py\x00",
        )
        .unwrap();
        assert!(!claude_is_running(&proc));
    }
