/* acs_trace.js - Routine function traces, printed only in debug mode.
 *
 * Sibling module of extension.js (agentic-cli-status@local). GNOME Shell sends print() to the
 * system journal, where rsyslog writes every line to disk a second time. Each
 * refresh traces thousands of lines, so they stay off unless ACS_DEBUG=1.
 * Startup and failure messages use log() or logError() and always appear.
 */
import GLib from 'gi://GLib';

let acsTraceEnabled = null;

/** Print one routine trace when ACS_DEBUG=1 is set.
 * This function is the trace sink, so it does not trace itself.
 * Parameters: values - values joined by spaces, like print().
 * Returns: undefined.
 */
function acsTrace(...values) {
    acsTraceEnabled ??= GLib.getenv('ACS_DEBUG') === '1';
    if (acsTraceEnabled)
        print(...values);
}

export {acsTrace as print};
