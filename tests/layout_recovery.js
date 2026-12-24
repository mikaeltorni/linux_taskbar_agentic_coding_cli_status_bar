// Run with: gjs -m tests/layout_recovery.js
// Exercise the shipped stalled-layout repair with actors that follow Clutter's relayout rules.
import {recoverStalledLayout} from '../acc-model-status@local/acc_layout.js';

/** Actor stand-in whose relayout request stops at the first ancestor already waiting for one. */
class LayoutActor {
    /** Create an actor. Parameters: name - label; parent - containing actor or null. Returns: the actor. */
    constructor(name, parent = null) {
        print(`name=${name} parent=${parent?.name}`);
        Object.assign(this, {name, parent, mapped: true, dirty: false, requests: 0});
    }

    /** Report a finished layout. Parameters: none. Returns: whether this actor is allocated. */
    has_allocation() {
        print('parameters=none');
        // GNOME Shell's stage reports no allocation even when its layout is finished.
        const result = this.parent !== null && !this.dirty;
        print(result);
        return result;
    }

    /** Read the containing actor. Parameters: none. Returns: the parent or null. */
    get_parent() {
        print('parameters=none');
        print(this.parent?.name);
        return this.parent;
    }

    /** Request a layout as Clutter does. Parameters: none. Returns: undefined. */
    queue_relayout() {
        print('parameters=none');
        this.requests++;
        for (let actor = this; actor && !actor.dirty; actor = actor.parent)
            actor.dirty = true;
        print(undefined);
    }
}

/** Build a stage-to-tiles chain. Parameters: none. Returns: actors ordered from stage to tiles. */
function buildChain() {
    print('parameters=none');
    const chain = [];
    for (const name of ['stage', 'panelBox', 'panel', 'button', 'tiles'])
        chain.push(new LayoutActor(name, chain.at(-1) ?? null));
    print(chain.length);
    return chain;
}

/** Fail on a false condition. Parameters: condition - expected truth; message - failure text. Returns: undefined. */
function check(condition, message) {
    print(`condition=${condition} message=${message}`);
    if (!condition)
        throw new Error(message);
    print(undefined);
}

{
    const chain = buildChain();
    const [stage, panelBox, panel, button, tiles] = chain;
    for (const actor of [panel, button, tiles])
        actor.dirty = true;
    tiles.queue_relayout();
    check(!stage.dirty, 'an ordinary tile refresh cannot reach the stage past a stalled panel');
    check(recoverStalledLayout(tiles) === true, 'a stalled layout is reported as repaired');
    check(panelBox.requests === 1 && stage.dirty, 'repair starts above the stalled panel and reaches the stage');
}
{
    const [stage, panelBox, panel, button, tiles] = buildChain();
    panel.dirty = tiles.dirty = true;
    check(recoverStalledLayout(tiles) === true && stage.dirty, 'separate stalls reach the stage');
    check(button.requests === 1 && panelBox.requests === 1, 'repair starts above every stalled section');
}
{
    const chain = buildChain();
    check(recoverStalledLayout(chain.at(-1)) === false, 'a finished layout needs no repair');
    check(chain.every(actor => actor.requests === 0), 'a finished layout is left alone');
}
{
    const chain = buildChain();
    chain.at(-1).dirty = true;
    chain.at(-1).mapped = false;
    check(recoverStalledLayout(chain.at(-1)) === false && chain.every(actor => actor.requests === 0),
        'hidden tiles have no layout to repair');
    check(recoverStalledLayout(null) === false, 'a missing actor is ignored');
}
print('PASS: stalled tile layouts restart above the blocked ancestor.');
