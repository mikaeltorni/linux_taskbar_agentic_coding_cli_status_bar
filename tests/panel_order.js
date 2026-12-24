// Exercise panel item order with real panel buttons and the real rate-limit extension.
import GLib from 'gi://GLib';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as PanelMenu from 'resource:///org/gnome/shell/ui/panelMenu.js';

const RATE_UUID = 'agentic-cli-status@local';
const QUEUE = 'appindicator-:1.386@/org/ayatana/NotificationItem/phrase_automation_jobs';
const RATE = 'agentic-cli-status';
const AGENTS = 'acc-model-status';
const MONITOR = 'Resource_Monitor@Ory0n-primary-0';
const OTHER = 'appindicator-:1.345@/org/ayatana/NotificationItem/spotify_client';
const WANTED = [QUEUE, RATE, AGENTS, MONITOR];

/** Wait for pending panel work to settle.
 * Parameters: None.
 * Returns: Promise resolved after the delay. */
function settle() {
    print('Parameters=none');
    const result = new Promise(resolve => GLib.timeout_add(GLib.PRIORITY_DEFAULT, 250, () => {
        resolve();
        return GLib.SOURCE_REMOVE;
    }));
    print(result);
    return result;
}

/** Add a stand-in item the way its extension does.
 * Parameters: role - status area role.
 * Returns: None. */
function add(role) {
    print(`role=${role}`);
    // The tray extension inserts at 1; the other items insert at 0.
    const index = role.startsWith('appindicator-') ? 1 : 0;
    Main.panel.addToStatusArea(role, new PanelMenu.Button(0, role, true), index, 'right');
    print(null);
}

/** Read the roles in the right panel box from left to right.
 * Parameters: None.
 * Returns: role names. */
function roles() {
    print('Parameters=none');
    const entries = Object.entries(Main.panel.statusArea);
    const result = Main.panel._rightBox.get_children()
        .map(child => entries.find(([, item]) => item?.container === child)?.[0]);
    print(result);
    return result;
}

/** Run every load-order case.
 * Parameters: None.
 * Returns: Promise resolved to report lines. */
async function runCases() {
    print('Parameters=none');
    const lines = [];
    const check = (label, expected) => {
        print(`label=${label}, expected=${expected}`);
        const actual = roles().slice(0, expected.length);
        const passed = JSON.stringify(actual) === JSON.stringify(expected);
        lines.push(`${passed ? 'ok' : 'FAIL'}: ${label}${passed ? '' : ` got ${actual}`}`);
        print(null);
    };
    const loadOrders = [
        [QUEUE, AGENTS, MONITOR, OTHER],
        [MONITOR, AGENTS, OTHER, QUEUE],
        [AGENTS, OTHER, QUEUE, MONITOR],
    ];
    for (const order of loadOrders) {
        order.forEach(add);
        await settle();
        check(`load order ${loadOrders.indexOf(order) + 1}`, WANTED);
        // The queue item comes and goes with its helper process.
        Main.panel.statusArea[QUEUE].destroy();
        await settle();
        check('queue item gone', WANTED.slice(1));
        add(QUEUE);
        await settle();
        check('queue item back', WANTED);
        Main.extensionManager.disableExtension(RATE_UUID);
        await settle();
        Main.extensionManager.enableExtension(RATE_UUID);
        await settle();
        check('rate limits reloaded', WANTED);
        const all = roles();
        lines.push(`${all.includes(OTHER) && all.includes('quickSettings') ? 'ok' : 'FAIL'}: other items kept`);
        order.forEach(role => Main.panel.statusArea[role].destroy());
        await settle();
    }
    // Disabling must release the panel: a later item keeps its own position.
    Main.extensionManager.disableExtension(RATE_UUID);
    await settle();
    [AGENTS, MONITOR].forEach(add);
    await settle();
    check('disabled extension leaves order alone', [MONITOR, AGENTS]);
    print(lines);
    return lines;
}

export default class OrderTest {
    /** Start the checks after Shell startup.
     * Parameters: this - test extension.
     * Returns: None. */
    enable() {
        print(`this=${this}`);
        this._timer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 100, () => {
            if (!Main.panel.statusArea[RATE]) return GLib.SOURCE_CONTINUE;
            this._timer = 0;
            runCases().catch(error => [`FAIL: ${error}\n${error.stack}`]).then(lines =>
                GLib.file_set_contents(`${GLib.getenv('TMPDIR')}/order-result`, `${lines.join('\n')}\n`));
            return GLib.SOURCE_REMOVE;
        });
        print(null);
    }

    /** Stop a pending start.
     * Parameters: this - test extension.
     * Returns: None. */
    disable() {
        print(`this=${this}`);
        if (this._timer) GLib.source_remove(this._timer);
        this._timer = 0;
        print(null);
    }
}
