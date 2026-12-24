#!/usr/bin/env bash
# Check the fixed panel item order in a real, isolated GNOME Shell.
set -euo pipefail
repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
if [[ ${1:-} != --nested ]]; then
    exec bash "$repo_root/scripts/run_nested_desktop_test.sh" -- \
        bash "$repo_root/tests/test_panel_order.sh" --nested
fi
[[ ${GSETTINGS_BACKEND:-} == keyfile && ${HOME-} == "${RUNTIME_DIRECTORY:?}/home" ]]

extensions="$XDG_DATA_HOME/gnome-shell/extensions"
mkdir -p "$extensions/order-test@local"
cp -r "$repo_root/agentic-cli-status@local" "$extensions/"
cp "$repo_root/acc-model-status@local/icons/mistral.svg" "$extensions/agentic-cli-status@local/"
printf '%s\n' '{"uuid":"order-test@local","name":"t","description":"t","shell-version":["46"]}' \
    > "$extensions/order-test@local/metadata.json"
cp "$repo_root/tests/panel_order.js" "$extensions/order-test@local/extension.js"

gsettings set org.gnome.shell disable-user-extensions false
gsettings set org.gnome.shell enabled-extensions "['order-test@local', 'agentic-cli-status@local']"
gnome-shell --x11 --sm-disable > "$TMPDIR/shell.log" 2>&1 &

for ((attempt = 0; attempt < 300; attempt++)); do
    [[ ! -s "$TMPDIR/order-result" ]] || break
    sleep .1
done
if [[ ! -s "$TMPDIR/order-result" ]]; then
    tail -n 40 "$TMPDIR/shell.log"
    echo 'FAIL: the panel order checks did not finish'
    exit 1
fi
cat "$TMPDIR/order-result"
if grep 'JS ERROR' "$TMPDIR/shell.log"; then exit 1; fi
! grep -q '^FAIL' "$TMPDIR/order-result"
