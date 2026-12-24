/* acs_panel_order.js - Keep the related panel items in one fixed order.
 *
 * Every panel extension inserts its item at a fixed index when it loads, so the
 * last one to load lands furthest left. This module re-sorts the right panel box
 * whenever an item is added.
 */

import Meta from 'gi://Meta';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import {print} from './acs_trace.js';

/* Left to right: review queue, rate limits, agents, system usage monitor. */
const PANEL_ITEM_ORDER = [
    /^appindicator-.*\/phrase_automation_jobs$/,
    /^agentic-cli-status$/,
    /^acc-model-status$/,
    /^Resource_Monitor@Ory0n-/,
];

/** Move the known items to the left end of a panel box in their fixed order.
 * Parameters: panel - Shell panel; box - panel box to sort.
 * Returns: None. */
function sortPanelItems(panel, box) {
    print(`panel=${panel}, box=${box}`);
    const items = Object.entries(panel.statusArea);
    const containers = PANEL_ITEM_ORDER.flatMap(pattern => items
        .filter(([role, item]) => pattern.test(role) && item?.container?.get_parent() === box)
        .map(([, item]) => item.container));
    containers.forEach((container, index) => {
        if (box.get_child_at_index(index) !== container)
            box.set_child_at_index(container, index);
    });
    print(null);
}

/** Sort the right panel box now and after every added item.
 * Parameters: None.
 * Returns: function that stops the sorting. */
function keepPanelOrder() {
    print('Parameters=none');
    const panel = Main.panel;
    const box = panel._rightBox;
    const laters = global.compositor.get_laters();
    let laterId = 0;
    /* Sort before the next frame: the item is still being inserted here. */
    const queueSort = () => {
        print(`laterId=${laterId}`);
        if (!laterId) {
            laterId = laters.add(Meta.LaterType.BEFORE_REDRAW, () => {
                laterId = 0;
                sortPanelItems(panel, box);
                return false;
            });
        }
        print(null);
    };
    const signalId = box.connect('child-added', queueSort);
    queueSort();
    const stop = () => {
        print(`signalId=${signalId}, laterId=${laterId}`);
        box.disconnect(signalId);
        if (laterId) laters.remove(laterId);
        laterId = 0;
        print(null);
    };
    print(stop);
    return stop;
}

export {keepPanelOrder};
