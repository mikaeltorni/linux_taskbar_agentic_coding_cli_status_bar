//! Tests: agent.
#![allow(unused_imports)]
use super::*;
use crate::collectors::claude::*;
use crate::http::HttpResponse;
use crate::test_support::{write_claude_credentials, write_claude_credentials_full, Sandbox};
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

    #[test]
    pub fn user_agent_follows_installed_claude_symlink_version() {
        let sandbox = Sandbox::new();
        let versions = sandbox
            .home
            .join(".local")
            .join("share")
            .join("claude")
            .join("versions");
        fs::create_dir_all(&versions).unwrap();
        let target = versions.join("2.1.4");
        fs::write(&target, "").unwrap();
        let bin_dir = sandbox.home.join(".local").join("bin");
        fs::create_dir_all(&bin_dir).unwrap();
        std::os::unix::fs::symlink(&target, bin_dir.join("claude")).unwrap();
        assert_eq!(claude_user_agent(&sandbox.home), "claude-code/2.1.4");
    }
