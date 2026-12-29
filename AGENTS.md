# Linux Taskbar Agentic Coding CLI Status Bar Instructions

This repository owns the `agentic-cli-status@local` GNOME Shell extension, the
`agentic-cli-status` Rust poller (headless rate-limit collectors for Codex,
Claude Code, Grok CLI, the opt-in OpenCode Go and OpenRouter, and the opt-in
Cursor spending-page scrape, plus the tmux debug console), and their installer
integration. Keep agentic CLI rate-limit monitoring in this repo; the CLIs
themselves are installed by `linux_codex_claude_code_setup`, and the in-TUI
status-bar rendering (statusline segments) stays in `linux_coding_agents_status_bar`.

Monitoring must never consume plan limits: collectors only read data the CLIs
already store locally (Codex session rollouts, Grok billing logs), the Codex
CLI's read-only `account/rateLimits/read` metadata method for per-account
manual-reset counts, their billing/metadata endpoint (Claude OAuth usage), a headless HTML scrape of
the OpenCode Go workspace page (same source as the `opencode-go-usage` plugin),
the OpenRouter analytics API (management API key from installer setup;
read-only, not chat/completions), or a headless scrape of the Cursor spending dashboard's usage endpoints
(`/api/usage-summary` and `/api/dashboard/get-sand-usage-status`; the HTML
`/dashboard/spending` URL 307-loops through a web bootstrap and is not
fetched) with a session cookie; included Pro pools only — Cursor Models,
Other Models, Grok Bot, usage-limit reset; on-demand usage is never collected),
and the tmux console only ever types rate-limit slash commands (`/status`,
`/usage`, `/ogc-usage`) — never a prompt. Cursor is not a CLI and has no tmux
window. Cline is deliberately unmonitored (no usage surface yet); do not add
it until it grows one.

## Clean Installation Compatibility

The `linux-configuration` skill owns the clean-install and root-optional
installer rules; they are not restated here. Repository-specific installer
facts:

tmux comes from `linux_installations_setup`; do not install it here. Verify the
clean-install path with `cargo test` and `bash tests/test_install.sh` before
committing.

## GNOME Shell extension reload

Editing `agentic-cli-status@local` or `acc-model-status@local` extension files
requires deploying them and reloading GNOME Shell before finishing so the live
panel loads the new code. Follow the `linux-configuration` skill: on X11, always
run `"$HOME/.local/bin/gnome-shell-reload"` (plays the audible warning beeps
before requesting an in-place restart; pre-approved without asking first) and
verify the Shell D-Bus owner change and `ACTIVE` extension state; on Wayland,
report that logout/login is required. Never skip the reload after deploying
extension edits and never bypass the warning script.

## Isolated GNOME Shell tests

Run Xvfb-based GNOME Shell checks through
`bash scripts/run_nested_desktop_test.sh -- COMMAND [ARG ...]`. Start GNOME
Shell from the command passed to the launcher so its children stay in the
bounded test service. The launcher's short private XDG cache avoids an IBus
socket bind loop with long worktree paths. Use absolute paths for any test
artifacts that need to survive teardown.

## ACC taskbar hover and console shortcuts

Keep the hovered tile as the common target for the inline rename, committed
review, Super prompt preview, and Linux Keyboard Workflows's console function keys.
The preview reads `agent-command-center prompt-history --session-id ID --json`
on demand and keeps full text and line breaks. Put the first and latest prompts
and the intervening count above the ordinary status details. Preserve wheel
scrolling and clear the preview and keyboard target when the pointer leaves both
the tile and the preview box. Clicks on the box or its tile keep it open (so
Ctrl/Alt tile interactions stay visible); any other click anywhere else on the
system dismisses it.

The extension owns its F2/F3 bindings. Linux Keyboard Workflows owns its console
key map and receives the same hovered identity through its local input
socket. When changing a shortcut, update the owner and exercise the real
hover dispatch in `tests/task_hover.js` and the Linux Keyboard Workflows router
checks. Include duplicate titles, hover cleanup, and a focused window
different from the hovered target when checking session-scoped actions.

## Installer performance

- On targeted updates, use the owner's detection checks to confirm the
  Rust poller and GNOME extensions
  are current before reuse. Run setup and recheck missing, stale or uncertain
  prerequisites. Honor explicit updates and reinstalls. Skip unrelated installers.
- Build compatible Rust targets together with one `cargo build --locked`
  per workspace and profile. Let Cargo schedule jobs and reuse its cache.
  Show progress and lock waits on stderr. Keep machine-readable stdout clean.
  Measure link-time optimization costs before changing release settings.
- Check clean, repeated and overlapping installs in isolation. Inspect shared
  build directories and final artifacts. Verify that failed detection or builds
  cannot report stale outputs as successful updates.
