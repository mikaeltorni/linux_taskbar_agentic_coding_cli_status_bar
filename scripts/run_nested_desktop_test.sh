#!/usr/bin/env bash
# Run a GNOME desktop test in a disposable X11 and D-Bus session.
set -euo pipefail

usage='Usage: run_nested_desktop_test.sh [--] COMMAND [ARG ...]'
case "${1:-}" in
  -h|--help) printf '%s\n' "$usage"; exit 0 ;;
  --) shift ;;
esac
if (( $# == 0 )); then
  printf '%s\n' "$usage" >&2
  exit 2
fi

# systemd owns every descendant, including IBus after GNOME Shell exits.
# A short runtime directory keeps IBus's Unix socket within sun_path.
unit="agentic-status-smoke-$BASHPID"
exec systemd-run --user --quiet --wait --pipe --collect --service-type=exec \
  --expand-environment=no --unit="$unit" --working-directory="$PWD" --setenv="PATH=$PATH" \
  --property="RuntimeDirectory=$unit" --property=RuntimeDirectoryMode=0700 \
  --property=KillMode=control-group --property=OOMPolicy=kill \
  --property=MemoryMax=1G --property=MemorySwapMax=0 \
  --property=RuntimeMaxSec=5min --property=TimeoutStopSec=3s \
  -- bash -eu -c '
    read -r cgroup < /proc/self/cgroup
    cgroup="/sys/fs/cgroup${cgroup#0::}"
    if [[ ! -r "$cgroup/memory.max" || ! -r "$cgroup/memory.swap.max" ||
      $(<"$cgroup/memory.max") != 1073741824 || $(<"$cgroup/memory.swap.max") != 0 ]]; then
      echo "The nested desktop requires systemd-enforced cgroup v2 memory and swap limits." >&2
      exit 1
    fi

    unset DISPLAY WAYLAND_DISPLAY XAUTHORITY TMUX TMUX_PANE SESSION_MANAGER GNOME_SHELL_SESSION_MODE
    unset IBUS_ADDRESS IBUS_ADDRESS_FILE DBUS_SESSION_BUS_ADDRESS DBUS_STARTER_ADDRESS DBUS_STARTER_BUS_TYPE
    export HOME="$RUNTIME_DIRECTORY/home" TMPDIR="$RUNTIME_DIRECTORY/tmp"
    export XDG_CONFIG_HOME="$RUNTIME_DIRECTORY/config" XDG_CACHE_HOME="$RUNTIME_DIRECTORY/cache"
    export XDG_DATA_HOME="$RUNTIME_DIRECTORY/data" XDG_STATE_HOME="$RUNTIME_DIRECTORY/state"
    export XDG_RUNTIME_DIR="$RUNTIME_DIRECTORY/run" TMUX_TMPDIR="$TMPDIR"
    export CODEX_AGENT_TRACKER_STATE_DIR="$XDG_STATE_HOME/codex-agent-tracker"
    export XDG_SESSION_TYPE=x11 XDG_CURRENT_DESKTOP=GNOME XDG_SESSION_DESKTOP=gnome
    export GSETTINGS_BACKEND=keyfile LIBGL_ALWAYS_SOFTWARE=1
    mkdir -m 700 -- "$HOME" "$TMPDIR" "$XDG_CONFIG_HOME" "$XDG_CACHE_HOME" \
      "$XDG_DATA_HOME" "$XDG_STATE_HOME" "$XDG_RUNTIME_DIR"
    # Session portals can leave FUSE mounts after the service exits. Keep
    # this bus local to the test processes without host service activation.
    cat > "$TMPDIR/session.conf" <<EOF
<busconfig>
  <type>session</type>
  <listen>unix:tmpdir=$TMPDIR</listen>
  <policy context="default">
    <allow own="*"/>
    <allow send_destination="*"/>
    <allow receive_sender="*"/>
  </policy>
</busconfig>
EOF
    exec xvfb-run -a -s "-screen 0 1280x720x24 -nolisten tcp" -- \
      dbus-run-session --config-file="$TMPDIR/session.conf" -- "$@"
  ' agentic-status-smoke "$@"
