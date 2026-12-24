/* acc_layout.js - Repair a taskbar layout that GNOME Shell abandoned halfway.
 *
 * GJS skips JavaScript allocate() callbacks while it collects garbage. The actors below the
 * skipped callback then keep waiting for a layout, and Clutter drops their later requests
 * because one is already pending. The tiles stay blank until an actor above them asks again.
 */
import {print} from './acc_trace.js';

/** Restart a stalled layout from each finished actor directly above a stalled one.
 * The stage never reports an allocation, so it cannot mark where a stall begins.
 * Parameters: actor - tile strip to check, or null before it exists.
 * Returns: whether a new layout was requested.
 */
function recoverStalledLayout(actor) {
    print(`actor=${actor}`);
    let result = false;
    if (actor?.mapped) {
        let current = actor;
        for (let parent = current.get_parent(); parent; parent = current.get_parent()) {
            if (!current.has_allocation() && parent.has_allocation()) {
                parent.queue_relayout();
                result = true;
            }
            current = parent;
        }
    }
    print(result);
    return result;
}

export {recoverStalledLayout};
