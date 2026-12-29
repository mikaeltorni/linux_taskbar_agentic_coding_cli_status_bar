#!/usr/bin/env bash
# build_agentic_cli_status.sh — Build the agentic-cli-status Rust binary for installers and CI.
#
# Preference order:
#   1. Local cargo/rustc (PATH or ~/.cargo/bin) — always run incremental
#      `cargo build --release --locked` then install into dist/agentic-cli-status. Cargo's own
#      fingerprinting decides whether work is needed; never reuse a dist binary
#      that can be older-by-content than sources.
#   2. Existing fresh dist/agentic-cli-status only when cargo is unavailable and sources
#      are not newer than the binary (offline / no-toolchain fallback).
#   3. Docker/Podman rust:1-bookworm image when cargo is missing.
#
# Usage:
#   bash scripts/build_agentic_cli_status.sh           # build into dist/agentic-cli-status
#   bash scripts/build_agentic_cli_status.sh --print   # print path to binary (build if needed)
#
# Exit codes: 0 on success, 1 on failure. Logs to stderr; --print emits only the
# absolute binary path on stdout when successful.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
DIST_DIR="$REPO_ROOT/dist"
BUILD_NAME=agentic-cli-status
PRINT_ONLY=0
RUST_IMAGE="${ACS_RUST_IMAGE:-rust:1-bookworm}"

log() { printf '[build_agentic_cli_status] %s\n' "$*" >&2; }

# Describe the shared release builder.
# Parameters: none.
# Returns: successful help output status.
usage() {
  [[ ${MT_STACK_VERBOSE:-0} != 1 ]] || printf 'parameters=none\n' >&2
  cat >&2 <<'EOF'
Usage: bash scripts/build_agentic_cli_status.sh [--print] [--bin agentic-cli-status|harbor-taskbar|acc-popup-clicks]

Build the agentic-cli-status release binary into dist/agentic-cli-status.
With --print, also write the absolute binary path to stdout.
--bin selects the native binary; default agentic-cli-status.
EOF
  [[ ${MT_STACK_VERBOSE:-0} != 1 ]] || printf 'None\n' >&2
}

while [ $# -gt 0 ]; do
  case "$1" in
    --print) PRINT_ONLY=1; shift ;;
    --bin)
      case "${2:-}" in agentic-cli-status|harbor-taskbar|acc-popup-clicks) BUILD_NAME="$2";; *) log "Invalid binary"; exit 1;; esac
      shift 2 ;;
    -h|--help) usage; exit 0 ;;
    *) log "Unknown argument: $1"; usage; exit 1 ;;
  esac
done
DIST_BIN="$DIST_DIR/$BUILD_NAME"
TARGET_BIN="$REPO_ROOT/target/release/$BUILD_NAME"

# reclaim_build_artifacts_for_invoker — When this script runs under sudo, cargo
# writes root-owned dist/ and target/. Hand them back to SUDO_USER so a later
# non-root `bash install.sh` can rebuild without permission errors. Fail hard
# if chown fails: a soft WARNING leaves root-owned trees that break the next
# non-root build with a confusing permission error far from this script.
reclaim_build_artifacts_for_invoker() {
  local owner
  [ "$(id -u)" -eq 0 ] || return 0
  owner="${SUDO_USER:-}"
  [ -n "$owner" ] && [ "$owner" != root ] || return 0
  for path in "$DIST_DIR" "$REPO_ROOT/target" "$REPO_ROOT/.cargo-container"; do
    [ -e "$path" ] || continue
    if ! chown -R "$owner:$owner" "$path"; then
      log "ERROR: could not chown $path to $owner (sudo-built artifacts would block later non-root rebuilds)"
      return 1
    fi
  done
}

# have_binary PATH — True when PATH is an executable file.
have_binary() { [ -x "$1" ]; }

# sources_newer_than_dist — True when Cargo.toml, Cargo.lock, or any src/*.rs
# is newer than dist/agentic-cli-status. Used only for the no-cargo fallback path.
sources_newer_than_dist() {
  local bin="$DIST_BIN" newest
  [ -f "$bin" ] || return 0
  newest="$(find "$REPO_ROOT/src" "$REPO_ROOT/Cargo.toml" "$REPO_ROOT/Cargo.lock" \
    -type f -newer "$bin" 2>/dev/null | head -1 || true)"
  [ -n "$newest" ]
}

# dist_is_fresh — True when dist/agentic-cli-status exists and is not older than sources.
dist_is_fresh() {
  have_binary "$DIST_BIN" && ! sources_newer_than_dist
}

# ensure_cargo_on_path — Prefer rustup cargo when present. When HOME is a
# sandbox (installer tests) or /root (sudo), the rustup proxy on PATH still
# needs the real user's CARGO_HOME/RUSTUP_HOME or it reports "no default
# toolchain".
ensure_cargo_on_path() {
  if [ -x "$HOME/.cargo/bin/cargo" ]; then
    # shellcheck disable=SC1091
    [ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
    export PATH="$HOME/.cargo/bin:$PATH"
  fi
  if ! command -v cargo >/dev/null 2>&1; then
    return 1
  fi
  if [ -z "${RUSTUP_HOME:-}" ] && [ ! -d "$HOME/.rustup" ]; then
    local cargo_bin cargo_root rustup_dir
    cargo_bin="$(command -v cargo)"
    cargo_root="$(cd "$(dirname "$cargo_bin")/.." && pwd)"
    rustup_dir="$(cd "$cargo_root/../.rustup" 2>/dev/null && pwd || true)"
    if [ -d "$rustup_dir" ]; then
      export CARGO_HOME="${CARGO_HOME:-$cargo_root}"
      export RUSTUP_HOME="$rustup_dir"
      log "Using rustup toolchain at $RUSTUP_HOME (HOME has no .rustup)"
    fi
  fi
  command -v cargo >/dev/null 2>&1
}

# Replace the published binary only after the complete copy succeeds.
# Parameters: $1 - executable supplied by the selected provider.
# Returns: success after the atomic rename, failure without replacing dist.
publish_binary() {
  [[ ${MT_STACK_VERBOSE:-0} != 1 ]] || printf 'source=%s\n' "$1" >&2
  local staged
  mkdir -p "$DIST_DIR" || return 1
  staged="$(mktemp "$DIST_DIR/.$BUILD_NAME.XXXXXXXX")" || return 1
  if ! install -m 0755 "$1" "$staged" || ! mv -fT -- "$staged" "$DIST_BIN"; then
    rm -f -- "$staged"
    return 1
  fi
  [[ ${MT_STACK_VERBOSE:-0} != 1 ]] || printf 'None\n' >&2
}

# build_with_cargo — Compile the release binary with the local toolchain and
# install it into dist/. Cargo skips work when fingerprints are current.
# Parameters: none.
# Returns: successful build status.
build_with_cargo() {
  [[ ${MT_STACK_VERBOSE:-0} != 1 ]] || printf 'parameters=none\n' >&2
  local target_dir="${CARGO_TARGET_DIR:-target}"
  log "Building with local cargo…"
  (
    cd "$REPO_ROOT"
    cargo build --release --locked --bin "$BUILD_NAME"
    publish_binary "$target_dir/release/$BUILD_NAME"
  )
  [[ ${MT_STACK_VERBOSE:-0} != 1 ]] || printf 'None\n' >&2
}

# container_engine — Prefer docker, then podman.
container_engine() {
  if command -v docker >/dev/null 2>&1; then
    printf '%s\n' docker
  elif command -v podman >/dev/null 2>&1; then
    printf '%s\n' podman
  else
    return 1
  fi
}

# build_with_container — Compile inside an official Rust container image.
# Parameters: $1 - available Docker or Podman command.
# Returns: success after the container build and publication both succeed.
build_with_container() {
  [[ ${MT_STACK_VERBOSE:-0} != 1 ]] || printf 'engine=%s\n' "$1" >&2
  local engine="$1"
  log "Building with $engine ($RUST_IMAGE)…"
  mkdir -p "$REPO_ROOT/target" || return 1
  # Mount the repo read-write so cargo can write target/; copy the binary out to dist/.
  "$engine" run --rm \
    --user "$(id -u):$(id -g)" \
    -e CARGO_HOME=/src/.cargo-container \
    -e CARGO_TARGET_DIR=/src/target \
    -v "$REPO_ROOT:/src:rw" \
    -w /src \
    "$RUST_IMAGE" \
    cargo build --release --locked --bin "$BUILD_NAME" || return 1
  publish_binary "$TARGET_BIN" || return 1
  [[ ${MT_STACK_VERBOSE:-0} != 1 ]] || printf 'None\n' >&2
}

# Select the release build provider and report the published binary.
# Parameters: none.
# Returns: success after publishing an executable.
main() {
  [[ ${MT_STACK_VERBOSE:-0} != 1 ]] || printf 'parameters=none\n' >&2
  local engine
  if ensure_cargo_on_path; then
    # Always let cargo decide freshness, then refresh dist/ from target/release.
    build_with_cargo
  elif dist_is_fresh; then
    log "Using existing $DIST_BIN (cargo unavailable; sources not newer)"
  elif engine="$(container_engine)"; then
    build_with_container "$engine" || exit 1
  elif have_binary "$TARGET_BIN"; then
    # Only promote target/ when it is at least as new as sources (same freshness
    # rule as the no-cargo dist fallback).
    if find "$REPO_ROOT/src" "$REPO_ROOT/Cargo.toml" "$REPO_ROOT/Cargo.lock" \
         -type f -newer "$TARGET_BIN" 2>/dev/null | head -1 | grep -q .; then
      log "Cannot promote stale $TARGET_BIN (sources are newer; install cargo or docker/podman)."
      exit 1
    fi
    log "WARNING: promoting existing $TARGET_BIN without rebuild (no cargo/container)"
    publish_binary "$TARGET_BIN" || exit 1
  else
    log "Cannot build agentic-cli-status: install cargo (rustup or apt install cargo) or docker/podman."
    exit 1
  fi

  if ! have_binary "$DIST_BIN"; then
    log "Build finished but $DIST_BIN is missing or not executable."
    exit 1
  fi

  reclaim_build_artifacts_for_invoker || exit 1

  if [ "$PRINT_ONLY" -eq 1 ]; then
    printf '%s\n' "$DIST_BIN"
  else
    log "Ready: $DIST_BIN"
  fi
  [[ ${MT_STACK_VERBOSE:-0} != 1 ]] || printf 'None\n' >&2
}

main "$@"
