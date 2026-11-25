#!/usr/bin/env bash
# Exercise the launcher with real GNOME Shell and IBus in a disposable session.
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
launcher="$repo_root/scripts/run_nested_desktop_test.sh"
bash "$launcher" --help | grep -Fq 'COMMAND'
if bash "$launcher" > /dev/null 2>&1 || bash "$launcher" -- > /dev/null 2>&1; then
  echo 'Expected a missing command to be rejected' >&2
  exit 1
fi

desktop_ibus="$(systemctl --user show org.freedesktop.IBus.session.GNOME.service -p MainPID --value)"
scratch="$(mktemp -d)"
trap 'rm -rf -- "$scratch"' EXIT
NESTED_TEST_DESKTOP_BUS="${DBUS_SESSION_BUS_ADDRESS:-}"
NESTED_TEST_DESKTOP_DISPLAY="${DISPLAY:-}"
NESTED_TEST_CGROUP="$scratch/cgroup"
NESTED_TEST_SHELL_LOG="$scratch/shell.log"
NESTED_TEST_RUNTIME="$scratch/runtime"

set +e
bash "$launcher" -- bash -eu -c '
  [[ "$1" == "payload with spaces" && "$2" == "\$LITERAL" ]]
  [[ "$DISPLAY" != "$3" && "$DBUS_SESSION_BUS_ADDRESS" != "$4" ]]
  [[ "$HOME" != "$5" && "$GSETTINGS_BACKEND" == keyfile ]]
  cgroup="/sys/fs/cgroup$(cut -d: -f3 /proc/self/cgroup)"
  printf "%s\n" "$cgroup" > "$6"
  printf "%s\n" "$RUNTIME_DIRECTORY" > "$7"
  [[ $(cat "$cgroup/memory.max") == 1073741824 ]]
  [[ $(cat "$cgroup/memory.swap.max") == 0 ]]

  gnome-shell --x11 --sm-disable > "$8" 2>&1 &
  shell_pid=$!
  for ((attempt = 0; attempt < 100; attempt++)); do
    kill -0 "$shell_pid"
    if address=$(ibus address 2>/dev/null) && [[ "$address" == "unix:path=$XDG_CACHE_HOME/ibus/"* ]] &&
      xprop -root _NET_SUPPORTING_WM_CHECK | grep -Fq "window id #"; then
      # Validate the server, rather than just a stale address file.
      ibus list-engine | grep -F "xkb:us::eng" >/dev/null
      exit 23
    fi
    sleep .1
  done
  echo "Nested GNOME Shell or IBus failed to start" >&2
  exit 1
' nested-test 'payload with spaces' '$LITERAL' "$NESTED_TEST_DESKTOP_DISPLAY" "$NESTED_TEST_DESKTOP_BUS" "$HOME" "$NESTED_TEST_CGROUP" "$NESTED_TEST_RUNTIME" "$NESTED_TEST_SHELL_LOG"
status=$?
set -e
if [[ "$status" != 23 ]]; then
  if [[ -f "$NESTED_TEST_SHELL_LOG" ]]; then tail -50 "$NESTED_TEST_SHELL_LOG" >&2; fi
  printf 'Expected callback exit 23, got %s\n' "$status" >&2
  exit 1
fi

cgroup="$(cat "$NESTED_TEST_CGROUP")"
runtime="$(cat "$NESTED_TEST_RUNTIME")"
# The user manager can finish collecting the stopped unit after reporting its result.
for ((attempt = 0; attempt < 50; attempt++)); do
  if [[ ! -e "$cgroup" && ! -e "$runtime" ]]; then break; fi
  sleep .1
done
if [[ -e "$cgroup" || -e "$runtime" ]]; then
  printf 'Nested desktop teardown left %s or %s behind.\n' "$cgroup" "$runtime" >&2
  exit 1
fi
bash "$launcher" bash -ec 'test -n "$DISPLAY" && test -n "$DBUS_SESSION_BUS_ADDRESS"'
test "$(systemctl --user show org.freedesktop.IBus.session.GNOME.service -p MainPID --value)" = "$desktop_ibus"
echo 'Nested desktop isolated GNOME and IBus, propagated status, and cleaned up the service.'
