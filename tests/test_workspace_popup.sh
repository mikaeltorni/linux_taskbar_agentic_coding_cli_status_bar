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
quota="$XDG_DATA_HOME/gnome-shell/extensions/agentic-cli-status@local"
cp -r "$repo_root/agentic-cli-status@local" "$quota"
cp "$extension/icons/mistral.svg" "$quota/"
mkdir -p "$XDG_STATE_HOME/agentic-cli-status"
printf '{"generated_at":%s,"clis":{"codex":{"enabled":true,"available":true,"instances":[{"id":1,"available":true},{"id":2,"available":true}]}}}\n' \
  "$(date +%s)" > "$XDG_STATE_HOME/agentic-cli-status/status.json"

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
            const actions = this._button._taskConfirmation?.popup.bin.get_child().get_last_child();
            const first = this._button._panelProgressBars.get('hidden-fixture')?.get_parent();
            const guide = this._shortcutLabel;
            const anchor = first?.hover ? first : tile;
            const placed = guide?.mapped && anchor?.mapped &&
                guide.x >= 0 && guide.x + guide.width <= global.stage.width &&
                (guide.y + guide.height <= anchor.get_transformed_position()[1] ||
                 guide.y >= anchor.get_transformed_position()[1] + anchor.height);
            GLib.file_set_contents(`${GLib.getenv('TMPDIR')}/guide`,
                guide?.mapped ? (placed && !guide.reactive ? guide.text : 'misplaced') : '');
            const second = this._button._panelProgressBars.get('hidden-second')?.get_parent();
            const center = actor => {
                if (!actor?.mapped)
                    return '';
                const [x, y] = actor.get_transformed_position();
                const [width, height] = actor.get_transformed_size();
                if (width <= 0 || height <= 0)
                    return '';
                return `${Math.floor(x + width / 2)} ${Math.floor(y + height / 2)}`;
            };
            GLib.file_set_contents(`${GLib.getenv('TMPDIR')}/geometry`,
                [tile?.reactive ? center(tile) : '', center(popup),
                    first && popup?.contains(first) ? center(first) : '',
                    second && popup?.contains(second) ? center(second) : '',
                    center(actions?.get_last_child()), center(actions?.get_first_child()),
                    center(Main.panel.statusArea['agentic-cli-status']?._codexTiles.get('1'))].join('\n') + '\n');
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
const second = new Gtk.Window({title: 'hidden-second', default_width: 150, default_height: 100});
second.show_all();
const outside = new Gtk.Window({title: 'outside-fixture', default_width: 250, default_height: 180});
const button = new Gtk.Button({label: 'Record click'});
button.connect('clicked', () => GLib.file_set_contents(`${GLib.getenv('TMPDIR')}/clicked`, 'yes'));
outside.add(button);
outside.show_all();
Gtk.main();
GJS

printf '%s\n' '["hidden-fixture","hidden-second"]' > "$CODEX_AGENT_TRACKER_STATE_DIR/model-status-hidden-instances.json"
printf '{"updated_at":"%s","providers":[{"kind":"codex","agents":[{"session_id":"hidden-fixture","title":"hidden-fixture","phase":"DONE"},{"session_id":"hidden-second","title":"hidden-second","phase":"DONE"}]}]}\n' \
  "$(date -u +%FT%TZ)" > "$CODEX_AGENT_TRACKER_STATE_DIR/model_status_bar.json"
mkdir "$TMPDIR/bin"
cat > "$TMPDIR/bin/pa" <<'BASH'
#!/usr/bin/env bash
set -euo pipefail
[[ $# == 3 && $1 == mark-in-progress-done && $2 == --close-session ]]
case "$3" in hidden-fixture|hidden-second) ;; *) exit 1 ;; esac
state="$CODEX_AGENT_TRACKER_STATE_DIR/model_status_bar.json"
jq --arg session "$3" '.providers[0].agents |= map(select(.session_id != $session))' "$state" > "$state.next"
mv "$state.next" "$state"
printf '%s\n' "$3" >> "$TMPDIR/completed"
BASH
chmod +x "$TMPDIR/bin/pa"
export PATH="$TMPDIR/bin:$PATH"
gsettings set org.gnome.shell enabled-extensions "['acc-model-status@local','agentic-cli-status@local']"
gsettings set org.gnome.shell disable-user-extensions false
gsettings set org.gnome.desktop.interface enable-animations false
gnome-shell --x11 --sm-disable > "$TMPDIR/shell.log" 2>&1 &
shell_pid=$!
for ((attempt = 0; attempt < 100; attempt++)); do
  if xprop -root _NET_SUPPORTING_WM_CHECK | grep -q "window id #"; then break; fi
  sleep .05
done
gjs "$TMPDIR/client.js" > "$TMPDIR/client.log" 2>&1 &
# Match ACC's login launch flags on a real Kitty window.
kitty --config NONE --override linux_display_server=x11 --title hidden-fixture \
  --start-as=minimized --name acc-hidden-startup:hidden-fixture sleep 300 > "$TMPDIR/kitty.log" 2>&1 &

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
    cat "$TMPDIR/kitty.log" >&2
    nl -ba "$TMPDIR/geometry" >&2
    rg "target=|codexInstanceCount=|confirmed-close" "$TMPDIR/shell.log" | tail -25 >&2 || true
    gnome-extensions info acc-model-status@local >&2 || true
    awk '/JS ERROR|CRITICAL|Error:/{print substr($0,1,300)}' "$TMPDIR/shell.log" | tail -15 >&2
  fi
  printf '%s\n' "$result"
  return "$result"
}

wait_for 'Hidden task workspace label did not appear' grep -sEq '^[0-9]+ [0-9]+$' "$TMPDIR/geometry"
sleep .3
read -r label_x label_y < "$TMPDIR/geometry"
wait_for 'Missing quota tile' sed -n '7{/[0-9]/q0;q1;}' "$TMPDIR/geometry"
read -r quota_x quota_y < <(sed -n '7p' "$TMPDIR/geometry")
xdotool mousemove "$quota_x" "$quota_y" keydown Control_R
wait_for 'Quota actions missing' grep -q 'Cycle account' "$TMPDIR/guide"
grep -q 'Super+Alt+Click' "$TMPDIR/guide"
grep -q 'priority' "$TMPDIR/guide"
xdotool keyup Control_R
wait_for 'Quota guide survived release' test ! -s "$TMPDIR/guide"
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
xdotool mousemove --sync 400 10 sleep .1 click 1
wait_for 'A click on unrelated Shell chrome left the popup open' sed -n '2{/[0-9]/q1;q0;}' "$TMPDIR/geometry"

xdotool mousemove --sync "$label_x" "$label_y" click 1
wait_for 'First hidden task tile did not appear' sed -n '3{/[0-9]/q0;q1;}' "$TMPDIR/geometry"
read -r task_x task_y < <(sed -n '3p' "$TMPDIR/geometry")
xdotool mousemove "$task_x" "$task_y" keydown Control_L sleep .2
test ! -s "$TMPDIR/guide"
xdotool keydown Control_R
wait_for 'Missing recovery guide' grep -q Restore "$TMPDIR/guide"
xdotool mousemove "$label_x" "$label_y"
wait_for 'Guide did not follow hover' grep -q 'hidden tasks' "$TMPDIR/guide"
xdotool mousemove 400 300
wait_for 'Guide survived hover exit' test ! -s "$TMPDIR/guide"
xdotool mousemove "$task_x" "$task_y"
wait_for 'Held key did not restore guide' grep -q F12 "$TMPDIR/guide"
xdotool keyup Control_R
wait_for 'Guide survived release with left Ctrl held' test ! -s "$TMPDIR/guide"
xdotool keyup Control_L mousemove 400 300 keydown Control_R mousemove "$task_x" "$task_y"
wait_for 'Right Ctrl alone did not open guide' grep -q Restore "$TMPDIR/guide"
xdotool keyup Control_R mousemove 400 300
wait_for 'Guide survived release' test ! -s "$TMPDIR/guide"
hidden_id="$(xdotool search --classname '^acc-hidden-startup:hidden-fixture$')"
wait_for 'The login terminal did not start minimized' bash -c \
  'xprop -id "$1" WM_STATE | grep -q Iconic' _ "$hidden_id"
xdotool mousemove --sync "$task_x" "$task_y" sleep .1 click 1
wait_for 'Plain click did not focus the hidden login terminal' bash -c \
  '[[ $(xdotool getactivewindow) = "$1" ]]' _ "$hidden_id"
touch "$CODEX_AGENT_TRACKER_STATE_DIR/model_status_bar.json"
sleep 1
test "$(xdotool getactivewindow)" = "$hidden_id"
test -n "$(sed -n '3p' "$TMPDIR/geometry")"
xdotool mousemove --sync "$task_x" "$task_y" sleep .1 click 1
wait_for 'Clicking the focused hidden terminal did not minimize it' bash -c \
  'xprop -id "$1" WM_STATE | grep -q Iconic' _ "$hidden_id"
xdotool mousemove "$task_x" "$task_y" sleep .1 keydown Alt_L click 1 keyup Alt_L
wait_for 'Alt-click did not open completion from the Hidden popup' sed -n '5{/[0-9]/q0;q1;}' "$TMPDIR/geometry"
read -r confirm_x confirm_y < <(sed -n '5p' "$TMPDIR/geometry")
xdotool mousemove --sync "$confirm_x" "$confirm_y" sleep .1 click 1
wait_for 'The confirmation click did not complete the exact hidden task' grep -sxq hidden-fixture "$TMPDIR/completed"
wait_for 'Completing one task dismissed the Hidden popup' sed -n '4{/[0-9]/q0;q1;}' "$TMPDIR/geometry"
wait_for 'The completed task remained in the Hidden popup' sed -n '3{/[0-9]/q1;q0;}' "$TMPDIR/geometry"

# Let the rebuilt one-row popup finish layout before reading its new coordinates.
sleep .2
read -r task_x task_y < <(sed -n '4p' "$TMPDIR/geometry")
xdotool mousemove --sync "$task_x" "$task_y" sleep .1 keydown Alt_L click 1 keyup Alt_L
wait_for 'The remaining task could not be selected' sed -n '6{/[0-9]/q0;q1;}' "$TMPDIR/geometry"
read -r cancel_x cancel_y < <(sed -n '6p' "$TMPDIR/geometry")
xdotool mousemove --sync "$cancel_x" "$cancel_y" sleep .1 click 1
wait_for 'Cancel did not dismiss its confirmation' sed -n '5{/[0-9]/q1;q0;}' "$TMPDIR/geometry"
test "$(cat "$TMPDIR/completed")" = hidden-fixture
wait_for 'Cancel dismissed the Hidden popup' sed -n '4{/[0-9]/q0;q1;}' "$TMPDIR/geometry"

read -r task_x task_y < <(sed -n '4p' "$TMPDIR/geometry")
xdotool mousemove --sync "$task_x" "$task_y" sleep .1 keydown Alt_L click 1 keyup Alt_L
wait_for 'The remaining task could not be confirmed after Cancel' sed -n '5{/[0-9]/q0;q1;}' "$TMPDIR/geometry"
xdotool key Return
wait_for 'Enter did not complete the remaining hidden task' grep -sxq hidden-second "$TMPDIR/completed"
test "$(cat "$TMPDIR/completed")" = $'hidden-fixture\nhidden-second'
wait_for 'The last completed task remained in the Hidden popup' sed -n '4{/[0-9]/q1;q0;}' "$TMPDIR/geometry"
wait_for 'Completing the last task dismissed the Hidden popup' sed -n '2{/[0-9]/q0;q1;}' "$TMPDIR/geometry"
rm "$TMPDIR/clicked"
xdotool mousemove --sync --window "$outside_id" 120 90 sleep .1 click 1
wait_for 'Outside click after completion did not reach the application' test -s "$TMPDIR/clicked"
wait_for 'Outside click after completion did not dismiss the Hidden popup' sed -n '2{/[0-9]/q1;q0;}' "$TMPDIR/geometry"
printf '%s\n' 'Hidden login terminal opened, stayed open through refresh and minimized on the next click. Popup confirmation and dismissal passed.'
