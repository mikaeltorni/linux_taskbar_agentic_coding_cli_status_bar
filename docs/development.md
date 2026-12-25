# Develop and test the status bar

[Back to the README](../README.md)

Source layout and the repository checks.

## Architecture

```
src/                         Rust poller crate (installed to ~/.local/bin/agentic-cli-status)
  logging.rs                 Centralized environment-aware logging (repo .log/ vs journald)
  config.rs                  Config schema/defaults/validation (~/.config/agentic-cli-status/config.json)
  http.rs                    HTTP opener used by Claude, OpenRouter, OpenCode Go, and Cursor collectors
  snapshot.rs                Shared status-window JSON shape
  collectors/                Headless collectors (codex/claude_code/grok/opencode_go/openrouter/cursor) + tmux pane parser
  tmux.rs                    Debug console: session/window management, slash-command refresh
  poller.rs                  Aggregating tick loop; writes status.json atomically
  harbor_main.rs             Independent Harbor process/artifact observer, historical ETA and speech claims
  setup/                     Installer actions: deploy, prompts, credentials, services (`agentic-cli-status setup`)
  crs.rs                     Entry point when started as `crs`
  installer_ops.rs           Installer config/credential helpers (config-get/set, OpenCode, OpenRouter)
  openrouter_client.rs       OpenRouter analytics query + management-key lookup
scripts/build_agentic_cli_status.sh  Shared release builder (--bin agentic-cli-status or harbor-taskbar)
lib/acs_bin.sh               Installer helper that builds and invokes the poller CLI
agentic-cli-status@local/    GNOME Shell extension (file-monitor + poll-rate-paced timer + renderer only)
acc-model-status@local/      Optional agent and Harbor taskbar extension
  harbor.js                  Harbor entries for shared workspace cells and workspace handoff
  icons/                     Symbolic provider marks (Claude, Codex, Grok, Qwen, … + generic fallback)
installer/components.sh      Component manifest (shared installer framework)
lib/status_setup.sh          Functions the installer framework calls; they hand over to `src/setup`
systemd/agentic-cli-status.service  Rate-limit user unit (WantedBy=default.target)
systemd/harbor-taskbar.service      Independent Harbor observer user unit
tests/                       cargo tests (collectors/config/poller/gjs/deploy) + installer test
```

## Testing

```bash
cargo test                   # Rust unit and integration tests
cargo test --test harbor     # isolated Harbor CLI, ETA, progress, workspace and mocked-speech checks
bash tests/test_install.sh   # sandboxed installer behavior test (no sudo, no desktop changes)
bash tests/check_build_target.sh # release builder output routing
bash scripts/check.sh        # fmt, clippy, tests, shell syntax, installer test
```

For local Cargo builds, `CARGO_TARGET_DIR` can point to a separate build volume.
A relative directory is resolved from the repository root. The builder
publishes `agentic-cli-status`, `harbor-taskbar`, and `acc-popup-clicks` in
`dist/`. The `model_status_bar` installer builds and installs
`acc-popup-clicks` with the extension for X11 click detection.

### Isolated GNOME Shell tests

Use the launcher for X11 smoke tests from a checkout. It requires a running
systemd user manager with cgroup v2 memory and swap accounting, plus
`xvfb-run`, `xauth`, and `dbus-run-session`. The GNOME/IBus regression also
uses `gnome-shell`, `ibus`, and `xprop`. The workspace-popup regression
uses `gnome-shell`, `xprop`, `xdotool`, and GJS with GTK 3.

```bash
bash scripts/run_nested_desktop_test.sh --help  # -h also prints usage
bash scripts/run_nested_desktop_test.sh -- xprop -root
bash tests/test_nested_desktop.sh              # real GNOME Shell and IBus regression
bash tests/test_workspace_popup.sh             # real X11 popup dismissal and click delivery
bash tests/test_super_prompt.sh                # real X11 Super holds, Super+Shift, release and focus changes
bash tests/test_panel_order.sh            # fixed panel item order across load orders
```

Pass a command and its arguments directly, with an optional `--` separator.
The launcher runs it on a fresh Xvfb display and private session bus and passes
its exit status back. Start GNOME Shell and the rest of the test from that
command. The test HOME and XDG directories are disposable. Write any retained
logs or screenshots to absolute paths outside those directories. The private
bus allows the test processes to register and use services they start, with
automatic desktop service activation disabled.

A short private cache path keeps the IBus socket below the Unix socket path
limit, avoiding a bind retry loop seen with deep worktree paths. The transient
user service allows 1 GiB of RAM, zero swap, and up to five minutes per run.
Systemd cleans up the service's descendants when the command exits.
