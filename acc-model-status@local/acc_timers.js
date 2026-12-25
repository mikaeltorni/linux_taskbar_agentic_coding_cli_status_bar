/* acc_timers.js - Notice main-loop timers that GNOME Shell dropped.
 *
 * GJS blocks JavaScript callbacks while it collects garbage. A blocked timer callback counts
 * as "stop repeating", so GLib removes the timer while its owner still holds the old ID.
 */
import GLib from 'gi://GLib';
import {print} from './acc_trace.js';

/** Return a timer ID only while GLib still runs that timer.
 * Parameters: id - main-loop source ID, or 0 when no timer was started.
 * Returns: the same ID, or 0 when the timer is gone and must be started again.
 */
function liveTimer(id) {
    print(`id=${id}`);
    const result = id && GLib.MainContext.default().find_source_by_id(id) ? id : 0;
    print(result);
    return result;
}

export {liveTimer};
