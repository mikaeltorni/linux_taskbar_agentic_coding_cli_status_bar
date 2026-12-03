#!/usr/bin/env bash
# OpenRouter reconfiguration applies through the poller, without desktop input.
set -euo pipefail

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
scratch="$(mktemp -d)"
trap 'rm -rf "$scratch"' EXIT
export PATH="$scratch:$PATH"
export XDG_SESSION_TYPE=x11
export TEST_CALLS="$scratch/calls"
cat > "$scratch/xdotool" <<'STUB'
#!/usr/bin/env bash
printf '%s\n' "xdotool $*" >>"$TEST_CALLS"
STUB
chmod +x "$scratch/xdotool"
SCRIPT_DIR="$repo"
source "$repo/lib/status_setup.sh"

# Simulate a valid management key already present in the checkout.
# Parameters: none. Returns: 0.
acs_import_openrouter_env_from_repo() {
  printf 'parameters=none\n0\n' >&2
  return 0
}

# Simulate the configured staleness.
# Parameters: $1 - config key. Returns: the value on stdout.
acs_config_get() {
  printf 'key=%s\n' "$1" >&2
  printf '600\n'
}

# Record the config key and value written by the installer.
# Parameters: $1 - config key; $2 - serialized value. Returns: 0.
acs_config_set() {
  printf 'key=%s value=%s\n' "$1" "$2" >&2
  printf 'config %s %s\n' "$1" "$2" >>"$TEST_CALLS"
  printf '0\n' >&2
  return 0
}

# Record that the monitoring poller was restarted.
# Parameters: none. Returns: 0.
acs_restart_poller_service() {
  printf 'parameters=none\n' >&2
  printf 'poller restart\n' >>"$TEST_CALLS"
  printf '0\n' >&2
  return 0
}

# Simulate the installed management key path.
# Parameters: none. Returns: the test path on stdout.
acs_openrouter_env_path() {
  printf 'parameters=none\n' >&2
  printf '%s\n' "$scratch/openrouter.env"
}

# Display installer output.
# Parameters: $* - message. Returns: 0.
msg() {
  printf 'message=%s\n' "$*" >&2
  printf '%s\n' "$*"
  printf '0\n' >&2
  return 0
}

acs_configure_openrouter </dev/null >"$scratch/out"
diff -u - "$TEST_CALLS" <<'EXPECTED'
config clis.openrouter.source "headless"
poller restart
EXPECTED
grep -q 'OpenRouter monitoring reconfigured' "$scratch/out"
printf 'OpenRouter config refresh touched only the poller.\n'
