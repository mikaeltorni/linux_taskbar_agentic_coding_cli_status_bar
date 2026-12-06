#!/usr/bin/env bash
# Drive the installed workspace popup with real X11 pointer events.
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
if [[ ${1:-} != --nested ]]; then
  observer="$(bash "$repo_root/scripts/build_agentic_cli_status.sh" --bin acc-popup-clicks --print)"
  exec bash "$repo_root/scripts/run_nested_desktop_test.sh" -- \
    bash "$repo_root/tests/test_workspace_popup.sh" --nested "$observer"
fi

[[ ${GSETTINGS_BACKEND:-} == keyfile && ${XDG_SESSION_TYPE:-} == x11 &&
    ${HOME:-} == "${RUNTIME_DIRECTORY:?}/home" ]]

extension="$XDG_DATA_HOME/gnome-shell/extensions/acc-model-status@local"
mkdir -p "$extension" "$CODEX_AGENT_TRACKER_STATE_DIR"
cp -r "$repo_root/acc-model-status@local/." "$extension/"
install -m 0755 "$2" "$extension/acc-popup-clicks"
mv "$extension/extension.js" "$extension/implementation.js"
glib-compile-schemas "$extension/schemas"

# Export only geometry and visibility. Clicks still go through Clutter and X11.
cat > "$extension/extension.js" <<'GJS'
import GLib from 'gi://GLib';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import StatusExtension from './implementation.js';

export default class TestStatusExtension extends StatusExtension {
    /** Expose the real popup's geometry to the isolated pointer driver.
     * Parameters: this - test wrapper of the installed status extension.
     * Returns: undefined.
     */
    enable() {
        print(`this=${this}`);
        super.enable();
        Main.overview.hide();
        this._geometryTimer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 50, () => {
            const group = this._button._panelProgress?.get_first_child();
            const tile = group?.get_first_child();
            const popup = this._button._panelRecoveryPopup;
            const center = actor => {
                if (!actor?.mapped)
                    return '';
                const [x, y] = actor.get_transformed_position();
                const [width, height] = actor.get_transformed_size();
                return `${Math.floor(x + width / 2)} ${Math.floor(y + height / 2)}`;
            };
            GLib.file_set_contents(`${GLib.getenv('TMPDIR')}/geometry`,
                `${tile?.reactive ? center(tile) : ''}\n${center(popup)}\n`);
            return GLib.SOURCE_CONTINUE;
        });
        print(undefined);
    }

    /** Release the test timer before disabling the real extension.
     * Parameters: this - test wrapper of the installed status extension.
     * Returns: undefined.
     */
    disable() {
        print(`this=${this}`);
        GLib.source_remove(this._geometryTimer);
        super.disable();
        print(undefined);
    }
}
GJS

cat > "$TMPDIR/client.js" <<'GJS'
imports.gi.versions.Gtk = '3.0';
const {GLib, Gtk} = imports.gi;
Gtk.init(null);
const hidden = new Gtk.Window({title: 'hidden-fixture', default_width: 150, default_height: 100});
hidden.show_all();
const outside = new Gtk.Window({title: 'outside-fixture', default_width: 250, default_height: 180});
const button = new Gtk.Button({label: 'Record click'});
button.connect('clicked', () => GLib.file_set_contents(`${GLib.getenv('TMPDIR')}/clicked`, 'yes'));
outside.add(button);
outside.show_all();
Gtk.main();
GJS

printf '%s\n' '["hidden-fixture"]' > "$CODEX_AGENT_TRACKER_STATE_DIR/model-status-hidden-instances.json"
printf '{"updated_at":"%s","providers":[{"kind":"codex","agents":[{"session_id":"hidden-fixture","title":"Hidden task for outside click","phase":"DONE"}]}]}\n' \
  "$(date -u +%FT%TZ)" > "$CODEX_AGENT_TRACKER_STATE_DIR/model_status_bar.json"
gsettings set org.gnome.shell enabled-extensions "['acc-model-status@local']"
gsettings set org.gnome.shell disable-user-extensions false
gsettings set org.gnome.desktop.interface enable-animations false
gnome-shell --x11 --sm-disable > "$TMPDIR/shell.log" 2>&1 &
shell_pid=$!
for ((attempt = 0; attempt < 100; attempt++)); do
  if xprop -root _NET_SUPPORTING_WM_CHECK | grep -q "window id #"; then break; fi
  sleep .05
done
gjs "$TMPDIR/client.js" > "$TMPDIR/client.log" 2>&1 &

# Wait for observable state and print targeted diagnostics if it never appears.
# Parameters: $1 - failure description; remaining arguments - polling command.
# Returns: zero when the polling command succeeds, one after timeout.
wait_for() {
  printf 'description=%s command=%s\n' "$1" "${*:2}"
  local description="$1" attempt result=1
  shift
  for ((attempt = 0; attempt < 100; attempt++)); do
    if "$@"; then
      result=0
      break
    fi
    kill -0 "$shell_pid" || break
    sleep .05
  done
  if ((result)); then
    printf '%s\n' "$description" >&2
    cat "$TMPDIR/client.log" >&2
    gnome-extensions info acc-model-status@local >&2 || true
    awk '/JS ERROR|CRITICAL|Error:/{print substr($0,1,300)}' "$TMPDIR/shell.log" | tail -15 >&2
  fi
  printf '%s\n' "$result"
  return "$result"
}

wait_for 'Hidden task workspace label did not appear' grep -sEq '^[0-9]+ [0-9]+$' "$TMPDIR/geometry"
sleep .3
read -r label_x label_y < "$TMPDIR/geometry"
xdotool mousemove --sync "$label_x" "$label_y" sleep .1 click 1
wait_for 'Workspace label click did not open the popup' sed -n '2{/[0-9]/q0;q1;}' "$TMPDIR/geometry"
read -r popup_x popup_y < <(sed -n '2p' "$TMPDIR/geometry")
xdotool mousemove "$popup_x" "$popup_y" click 1
sleep .2
test -n "$(sed -n '2p' "$TMPDIR/geometry")"

outside_id="$(xdotool search --onlyvisible --name '^outside-fixture$')"
xdotool mousemove --sync --window "$outside_id" 120 90 sleep .1 click 1
wait_for 'The application did not receive the outside click' test -s "$TMPDIR/clicked"
wait_for 'Application click left the workspace popup open' sed -n '2{/[0-9]/q1;q0;}' "$TMPDIR/geometry"

xdotool mousemove --sync "$label_x" "$label_y" sleep .1 click 1
wait_for 'Workspace label did not reopen the popup' sed -n '2{/[0-9]/q0;q1;}' "$TMPDIR/geometry"
xdotool mousemove 10 5 click 1
wait_for 'A click on unrelated Shell chrome left the popup open' sed -n '2{/[0-9]/q1;q0;}' "$TMPDIR/geometry"
printf '%s\n' 'Workspace popup dismissed outside presses on X11 and preserved inside and application clicks.'
