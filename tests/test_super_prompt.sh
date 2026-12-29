#!/usr/bin/env bash
# Hold real X11 Super presses against the shipped focused-window prompt preview.
set -euo pipefail
repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
if [[ ${1:-} != --nested ]]; then
  exec bash "$repo_root/scripts/run_nested_desktop_test.sh" -- \
    bash "$repo_root/tests/test_super_prompt.sh" --nested
fi
[[ ${GSETTINGS_BACKEND:-} == keyfile && ${HOME:-} == "${RUNTIME_DIRECTORY:?}/home" ]]

extension="$XDG_DATA_HOME/gnome-shell/extensions/super-test@local"
mkdir -p "$extension" "$HOME/.local/bin" "$ACC_TRACKER_STATE_DIR"
cp -r "$repo_root/acc-model-status@local/." "$extension/"
rm -rf "$extension/schemas"
printf '%s\n' '{"uuid":"super-test@local","name":"t","description":"t","shell-version":["46"]}' > "$extension/metadata.json"

# Stand-in history command with the latency measured on the real one.
cat > "$HOME/.local/bin/agent-command-center" <<'BASH'
#!/usr/bin/env bash
sleep .45
printf '{"prompts":["first %s",%s"%s"],"prompt_images":%s}\n' "$3" "$(cat "$TMPDIR/middle" 2>/dev/null || true)" "$(cat "$TMPDIR/latest-$3")" "$(cat "$TMPDIR/images" 2>/dev/null || echo "[]")"
BASH
chmod +x "$HOME/.local/bin/agent-command-center"
echo alpha-one > "$TMPDIR/latest-A"
echo beta-one > "$TMPDIR/latest-B"

cat > "$extension/extension.js" <<'GJS'
import GLib from 'gi://GLib';
import Gio from 'gi://Gio';
import St from 'gi://St';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import {SuperPromptPreview} from './acc_super_prompt.js';

/** Collect the text visible in a prompt card.
 * Parameters: actor - card or descendant.
 * Returns: joined label text.
 */
const cardText = actor => {
    print(`actor=${actor}`);
    const result = actor instanceof St.Label ? actor.text : actor.get_children().map(cardText).join(' ');
    print(result);
    return result;
};

export default class SuperTest {
    /** Mount the shipped preview with windows A and B registered as agents.
     * Parameters: none.
     * Returns: undefined.
     */
    enable() {
        print('parameters=none');
        Main.overview.hide();
        const button = {
            _file: Gio.File.new_for_path(`${GLib.getenv('ACC_TRACKER_STATE_DIR')}/model_status_bar.json`),
            get _panelProgressPayload() {
                // One bad poll, as after a Shell or payload hiccup, must not end the preview.
                if (!this.failedOnce) {
                    this.failedOnce = true;
                    throw new Error('expected single poll failure');
                }
                const agents = global.get_window_actors().map(actor => actor.meta_window)
                    .filter(win => ['A', 'B'].includes(win.title))
                    .map(win => ({session_id: win.title, windowSequence: win.get_stable_sequence()}));
                return {providers: [{agents}]};
            },
        };
        this._preview = new SuperPromptPreview(button);
        this._timer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 20, () => {
            const cards = Main.layoutManager.uiGroup.get_children().filter(actor =>
                actor.mapped && actor instanceof St.ScrollView && actor.has_style_class_name('ams-task-hover-prompt'));
            GLib.file_set_contents(`${GLib.getenv('TMPDIR')}/card`, cards.map(cardText).join('|'));
            const findImage = actor => actor.has_style_class_name?.('ams-prompt-image')
                ? actor : actor.get_children().map(findImage).find(Boolean);
            const image = cards.map(findImage).find(Boolean);
            const [imageX, imageY] = image?.get_transformed_position() ?? [0, 0];
            GLib.file_set_contents(`${GLib.getenv('TMPDIR')}/image`, image
                ? `${Math.round(imageX + image.width / 2)} ${Math.round(imageY + image.height / 2)} ${image.width}x${image.height}` : '');
            const primary = Main.layoutManager.primaryMonitor;
            const firstCard = cards[0] ?? null;
            GLib.file_set_contents(`${GLib.getenv('TMPDIR')}/card_geom`, firstCard && primary
                ? `${firstCard.width}x${firstCard.height} ${primary.width}x${primary.height}` : '');
            GLib.file_set_contents(`${GLib.getenv('TMPDIR')}/focus`, global.display.focus_window?.title ?? '');
            return GLib.SOURCE_CONTINUE;
        });
        print(undefined);
    }

    /** Stop the preview and probe.
     * Parameters: none.
     * Returns: undefined.
     */
    disable() {
        print('parameters=none');
        GLib.source_remove(this._timer);
        this._preview.destroy();
        print(undefined);
    }
}
GJS

gsettings set org.gnome.shell disable-user-extensions false
gsettings set org.gnome.shell enabled-extensions "['super-test@local']"
gsettings set org.gnome.mutter overlay-key ''
gnome-shell --x11 --sm-disable > "$TMPDIR/shell.log" 2>&1 &

failures=0
# Compare the visible card with an expected substring; empty means no card.
# Parameters: $1 - case label; $2 - expected text. Returns: zero; counts failures.
expect_card() {
  printf 'label=%s expected=%s\n' "$1" "$2" >&2
  local text; text="$(cat "$TMPDIR/card")"
  if [[ -n $2 && $text == *"$2"* && $text != *'|'* ]] || [[ -z $2 && -z $text ]]; then
    echo "ok: $1"
  else
    echo "FAIL: $1 (card='$text')"; failures=$((failures + 1))
  fi
  printf '0\n' >&2
}

# Poll until a window title holds focus.
# Parameters: $1 - title. Returns: zero when focused, one on timeout.
wait_focus() {
  printf 'title=%s\n' "$1" >&2
  local attempt status=1
  for ((attempt = 0; attempt < 200; attempt++)); do
    if [[ $(cat "$TMPDIR/focus" 2>/dev/null) == "$1" ]]; then status=0; break; fi
    sleep .1
  done
  printf '%s\n' "$status" >&2
  return "$status"
}

for ((attempt = 0; attempt < 200; attempt++)); do
  [[ -e $TMPDIR/card ]] && break
  sleep .1
done
for title in A B Other; do
  python3 -c "import gi,sys
gi.require_version('Gtk','3.0')
from gi.repository import Gtk
w=Gtk.Window(title=sys.argv[1]); w.show_all(); Gtk.main()" "$title" 2>/dev/null &
  for ((attempt = 0; attempt < 100; attempt++)); do
    xdotool search --name "^$title\$" >/dev/null 2>&1 && break
    sleep .1
  done
done
xdotool search --name '^A$' windowactivate; wait_focus A
sleep 1

for press in 1 2 3 4 5 6; do
  xdotool keydown Super_L; sleep .35
  expect_card "press $press shows during a short hold" alpha-one
  xdotool keyup Super_L; sleep .2
  expect_card "press $press hides on release" ''
done
xdotool keydown Super_L; sleep 2
expect_card 'long hold stays visible' alpha-one
echo alpha-two > "$TMPDIR/latest-A"
xdotool keyup Super_L; sleep .2
xdotool keydown Super_L; sleep 1
expect_card 'a hold refreshes to the newest prompt' alpha-two
xdotool search --name '^B$' windowactivate; wait_focus B; sleep 1
expect_card 'focus change while held follows the window' beta-one
xdotool search --name '^Other$' windowactivate; wait_focus Other; sleep .3
expect_card 'a non-agent window has no card' ''
xdotool keyup Super_L; sleep .2
xdotool search --name '^A$' windowactivate; wait_focus A; sleep 1
xdotool keydown Super_L; sleep .05; xdotool keyup Super_L; sleep .4
expect_card 'a quick tap shows nothing' ''
xdotool keydown Super_R; sleep .35
expect_card 'right Super works' alpha-two
xdotool keyup Super_R; sleep .2
expect_card 'right Super hides on release' ''
xdotool keydown Shift_L keydown Super_L; sleep .6
expect_card 'Shift before Super shows nothing' ''
xdotool keyup Super_L keyup Shift_L; sleep .2
xdotool keydown Super_L; sleep .5
expect_card 'Super alone still shows after Super+Shift' alpha-two
xdotool keydown Shift_R; sleep .2
expect_card 'adding right Shift hides a visible card' ''
xdotool keyup Shift_R; sleep .4
expect_card 'releasing Shift restores the card' alpha-two
xdotool keyup Super_L; sleep .2
# A prompt image is drawn in the card and a click opens it in the default viewer.
mkdir -p "$XDG_DATA_HOME/applications" "$XDG_CONFIG_HOME"
printf '#!/bin/sh\nprintf %%s "$1" > "%s/opened"\n' "$TMPDIR" > "$TMPDIR/viewer"
chmod +x "$TMPDIR/viewer"
printf '[Desktop Entry]\nType=Application\nName=Viewer\nExec=%s %%f\nMimeType=image/png;\n' "$TMPDIR/viewer" \
  > "$XDG_DATA_HOME/applications/viewer.desktop"
printf '[Default Applications]\nimage/png=viewer.desktop\n' > "$XDG_CONFIG_HOME/mimeapps.list"
python3 - "$TMPDIR/shot.png" <<'PY'
import sys
import gi
gi.require_version("GdkPixbuf", "2.0")
from gi.repository import GdkPixbuf
pixels = GdkPixbuf.Pixbuf.new(GdkPixbuf.Colorspace.RGB, False, 8, 800, 400)
pixels.fill(0xFF00FFFF)
pixels.savev(sys.argv[1], "png", [], [])
PY
printf '[["%s", "%s/gone.png"], []]' "$TMPDIR/shot.png" "$TMPDIR" > "$TMPDIR/images"
xdotool search --name '^Other$' windowactivate; wait_focus Other
xdotool search --name '^A$' windowactivate; wait_focus A; sleep 1
xdotool keydown Super_L; sleep 1
read -r image_x image_y image_size < "$TMPDIR/image" || true
if [[ ${image_size:-} =~ ^([0-9]+)x([0-9]+)$ ]] && (( BASH_REMATCH[1] - 2 * BASH_REMATCH[2] <= 2 && 2 * BASH_REMATCH[2] - BASH_REMATCH[1] <= 2 )); then
  echo "ok: the card shows the image undistorted at $image_size"
else
  echo "FAIL: the card shows no image: ${image_size:-none}"; failures=$((failures + 1))
fi
python3 - "$image_x" "$image_y" "$TMPDIR/screen.png" <<'PY' || failures=$((failures + 1))
import sys
import gi
gi.require_version("Gdk", "3.0")
from gi.repository import Gdk
root = Gdk.get_default_root_window()
shot = Gdk.pixbuf_get_from_window(root, 0, 0, root.get_width(), root.get_height())
shot.savev(sys.argv[3], "png", [], [])
x, y = int(sys.argv[1] or 0), int(sys.argv[2] or 0)
start = y * shot.get_rowstride() + x * shot.get_n_channels()
drawn = shot.get_pixels()[start:start + 3] == b"\xff\x00\xff"
print("ok: the image is drawn" if drawn else "FAIL: the image is not drawn")
sys.exit(not drawn)
PY
xdotool mousemove "${image_x:-0}" "${image_y:-0}"; sleep .2; xdotool click 1; sleep 1
xdotool keyup Super_L; sleep .3
if [[ $(cat "$TMPDIR/opened" 2>/dev/null) == "$TMPDIR/shot.png" ]]; then
  echo "ok: clicking the image opens it"
else
  echo "FAIL: clicking the image did not open it"; failures=$((failures + 1))
fi
expect_card "the image card hides on release" ''

# Holding Ctrl with Super expands the focused-window card and image to ~90% of the primary monitor.
rm -f "$TMPDIR/opened"
xdotool keydown Super_L; sleep 1
read -r _ _ normal_image_size < "$TMPDIR/image" || true
xdotool keydown Control_L; sleep .5
read -r exp_image_x exp_image_y exp_image_size < "$TMPDIR/image" || true
read -r card_dims mon_dims < "$TMPDIR/card_geom" || true
if [[ ${card_dims:-} =~ ^[0-9]+x[0-9]+$ && ${mon_dims:-} =~ ^[0-9]+x[0-9]+$ ]]; then
  card_w="${card_dims%x*}"
  mon_w="${mon_dims%x*}"
  expected_w=$(( mon_w * 9 / 10 ))
  if (( card_w >= expected_w - 4 && card_w <= expected_w + 4 )); then
    echo "ok: Ctrl+Super expands card width to 90% of primary monitor ($card_dims on $mon_dims)"
  else
    echo "FAIL: Ctrl+Super card width $card_w did not match 90% of $mon_w"; failures=$((failures + 1))
  fi
else
  echo "FAIL: Ctrl+Super card geometry missing: ${card_dims:-none} / ${mon_dims:-none}"; failures=$((failures + 1))
fi
if [[ ${exp_image_size:-} =~ ^([0-9]+)x([0-9]+)$ && ${normal_image_size:-} =~ ^([0-9]+)x([0-9]+)$ ]]; then
  exp_w="${exp_image_size%x*}"
  exp_h="${exp_image_size#*x}"
  norm_h="${normal_image_size#*x}"
  if (( exp_h > norm_h && exp_h > 200 && exp_w - 2 * exp_h <= 2 && 2 * exp_h - exp_w <= 2 )); then
    echo "ok: Ctrl+Super scales image larger than normal ($normal_image_size -> $exp_image_size)"
  else
    echo "FAIL: Ctrl+Super image did not expand cleanly ($normal_image_size -> $exp_image_size)"; failures=$((failures + 1))
  fi
else
  echo "FAIL: Ctrl+Super image size missing ($normal_image_size -> ${exp_image_size:-none})"; failures=$((failures + 1))
fi
xdotool mousemove "${exp_image_x:-0}" "${exp_image_y:-0}"; sleep .2; xdotool click 1; sleep 1
if [[ $(cat "$TMPDIR/opened" 2>/dev/null) == "$TMPDIR/shot.png" ]]; then
  echo "ok: clicking the expanded Ctrl+Super image opens it"
else
  echo "FAIL: clicking the expanded Ctrl+Super image did not open it"; failures=$((failures + 1))
fi
xdotool keyup Control_L; sleep .4
read -r _ _ restored_image_size < "$TMPDIR/image" || true
if [[ $restored_image_size == "$normal_image_size" ]]; then
  echo "ok: releasing Ctrl restores normal image size ($restored_image_size)"
else
  echo "FAIL: releasing Ctrl did not restore normal image size ($restored_image_size vs $normal_image_size)"; failures=$((failures + 1))
fi
xdotool keyup Super_L; sleep .3
expect_card "the expanded image card hides on Super release" ''

# An image on a prompt between the first and latest one is still drawn and clickable.
rm -f "$TMPDIR/opened"
printf '"middle",' > "$TMPDIR/middle"
printf '[[], ["%s"], []]' "$TMPDIR/shot.png" > "$TMPDIR/images"
xdotool search --name '^Other$' windowactivate; wait_focus Other
xdotool search --name '^A$' windowactivate; wait_focus A; sleep 1
xdotool keydown Super_L; sleep 1
expect_card "a skipped prompt is counted" '... 1 ...'
image_x='' image_y='' image_size=''
read -r image_x image_y image_size < "$TMPDIR/image" || true
xdotool mousemove "${image_x:-0}" "${image_y:-0}"; sleep .2; xdotool click 1; sleep 1
xdotool keyup Super_L; sleep .3
if [[ -n $image_size && $(cat "$TMPDIR/opened" 2>/dev/null) == "$TMPDIR/shot.png" ]]; then
  echo "ok: a skipped prompt's image is shown and opens"
else
  echo "FAIL: a skipped prompt's image is missing: ${image_size:-none}"; failures=$((failures + 1))
fi
poll_errors=$(grep 'Super prompt preview poll failed' "$TMPDIR/shell.log" || true)
if [[ $poll_errors == *'expected single poll failure' && $poll_errors != *$'\n'* ]]; then
  echo "ok: the poll failure is reported once"
else
  echo "FAIL: the poll failure was not reported once: $poll_errors"; failures=$((failures + 1))
fi
if grep -n 'JS ERROR' "$TMPDIR/shell.log"; then failures=$((failures + 1)); fi
echo "failures=$failures"
(( failures == 0 ))
