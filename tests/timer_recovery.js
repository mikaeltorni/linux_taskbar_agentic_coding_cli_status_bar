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

// Replace ACC's document atomically, as the tracker does. Each new question
// state must be readable on the next dispatch, even during a window debounce.
const watchFile = Gio.File.new_for_uri(import.meta.url).get_parent().get_parent()
    .resolve_relative_path('acc-model-status@local/acc_button_watch.js');
const watchSource = new TextDecoder().decode(watchFile.load_contents(null)[1]);
const watchBody = watchSource.match(/_startWatching = function \(\) \{\n([\s\S]*?)\n\};/)[1];
const startWatching = new Function('GLib', 'Gio', 'liveTimer', 'POLL_SECONDS',
    `return function () {${watchBody}};`)(GLib, Gio, liveTimer, 15);
const context = GLib.MainContext.default();
const dir = Gio.File.new_for_path(GLib.dir_make_tmp('acc-question-XXXXXX'));
const file = dir.get_child('model_status_bar.json');
const seen = [];
const watcher = {_file: file, _refreshId: 0, _pollId: 0, _timerKeepers: [], _queueRefresh: queueRefresh,
    _refresh: () => seen.push(JSON.parse(new TextDecoder().decode(file.load_contents(null)[1])).phase)};
try {
    GLib.file_set_contents(file.get_path(), '{}');
    startWatching.call(watcher);
    let notified = false;
    watcher._monitor.connect('changed', () => { notified = true; });
    const requested = GLib.get_monotonic_time();
    watcher._queueRefresh();
    check(context.find_source_by_id(watcher._refreshId).get_ready_time() > requested,
        'window activity alone stays throttled');
    for (const phase of ['ATTN', 'RUNNING', 'ATTN', 'RUNNING']) {
        notified = false;
        const before = seen.length;
        const staged = dir.get_child('new.json');
        GLib.file_set_contents(staged.get_path(), JSON.stringify({
            phase, phase_reason: phase === 'ATTN' ? 'awaiting-user-answer' : 'in-flight-footer',
        }));
        staged.move(file, Gio.FileCopyFlags.OVERWRITE, null, null);
        const guard = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 2000, () => GLib.SOURCE_REMOVE);
        while (!notified && liveTimer(guard))
            context.iteration(true);
        if (liveTimer(guard))
            GLib.source_remove(guard);
        check(notified, `file monitor receives ${phase}`);
        while (context.pending())
            context.iteration(false);
        check(seen.length === before + 1 && seen.at(-1) === phase,
            `redraw ${phase} once without waiting for the window debounce`);
    }
} finally {
    watcher._monitor?.cancel();
    for (const id of [watcher._refreshId, watcher._pollId]) {
        if (liveTimer(id))
            GLib.source_remove(id);
    }
    file.delete(null);
    dir.delete(null);
}
