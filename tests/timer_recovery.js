// Run with: gjs -m tests/timer_recovery.js
// GLib drops a timer whose callback GNOME Shell blocked; the panel must start it again.
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import {liveTimer} from '../acc-model-status@local/acc_timers.js';

/** Stop the test on a broken expectation.
 * Parameters: condition - expected truth; message - failure text. Returns: undefined.
 */
function check(condition, message) {
    print(`condition=${condition} message=${message}`);
    if (!condition)
        throw new Error(message);
    print(undefined);
}

/** Extract the shipped _queueRefresh body and bind it to a plain object.
 * Parameters: none. Returns: function taking no arguments, called with a panel as this.
 */
function shippedQueueRefresh() {
    print('parameters=none');
    const file = Gio.File.new_for_uri(import.meta.url).get_parent().get_parent()
        .resolve_relative_path('acc-model-status@local/acc_button.js');
    const source = new TextDecoder().decode(file.load_contents(null)[1]);
    const body = source.match(/\n    _queueRefresh\(\) \{\n([\s\S]*?)\n    \}\n/)[1];
    const result = new Function('GLib', 'liveTimer', `return function () {${body}};`)(GLib, liveTimer);
    print('result=function');
    return result;
}

const FOREVER = 60000;
const running = GLib.timeout_add(GLib.PRIORITY_DEFAULT, FOREVER, () => GLib.SOURCE_CONTINUE);
check(liveTimer(running) === running, 'a running timer keeps its ID');
GLib.source_remove(running);
check(liveTimer(running) === 0, 'a dropped timer reports no ID');
check(liveTimer(0) === 0, 'no timer reports no ID');

const queueRefresh = shippedQueueRefresh();
let kept = 0;
const panel = {_refreshId: 0, _timerKeepers: [() => { kept++; }], _refresh() {}};
queueRefresh.call(panel);
const first = panel._refreshId;
queueRefresh.call(panel);
check(panel._refreshId === first, 'a pending redraw is not queued twice');
GLib.source_remove(first);
queueRefresh.call(panel);
check(panel._refreshId !== first && liveTimer(panel._refreshId) !== 0,
    'a dropped redraw is queued again');
check(kept === 3, 'every refresh request checks the repeating timers');
GLib.source_remove(panel._refreshId);
print('Timer recovery checks passed');
