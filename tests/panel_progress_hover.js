// panel_progress_hover.js - Hover, confirmation arming and stage attachment during refresh.
// Evaluated in the shared panel_progress harness scope, in file order.

// GNOME clears hover if an attached instance subtree is removed, even when reused.
button._renderPanelHarnessRates = payload => {
    if (payload?.providers?.length)
        button._box.add_child(new Actor({style_class: 'ams-rate', text: '64/s', reactive: false}));
};
button._renderTotalCount = payload => {
    if (!payload?.providers?.length)
        return;
    const total = payload.providers.reduce((sum, provider) => sum + (provider.running || 0), 0);
    button._box.add_child(new Actor({style_class: 'ams-count', text: String(total), reactive: false}));
};
button._renderMenu = payload => { button.lastMenuPayload = payload; };
snapshot = selectionPayload;
button.menu.isOpen = false;
button._refresh();
const steadyStrip = button._panelProgress;
const steadyCell = selectionCell('select-a');
const initialDetachments = steadyCell.stageDetachments || 0;
const initialRestackings = steadyStrip.restackings || 0;
const steadySummaries = button._box.get_children().filter(child => child !== steadyStrip);
for (let motion = 0; motion < 20; motion++) {
    steadyCell.hover = true;
    snapshot = {...selectionPayload, providers: [{kind: 'codex', running: motion % 3,
        agents: selectionAgents.map(agent => ({...agent, workflow: {fraction: motion / 20}}))}]};
    button._refresh();
    check(steadyCell.hover === true, 'public status refresh must not interrupt pointer hover');
    check(steadySummaries.every(child => !child.destroyed && child.get_parent() === button._box),
        'hover refresh must preserve surrounding summary actors and their allocations');
    check(!button.lastMenuPayload, 'closed details must not build hidden task rows on each publication');
    check((steadyStrip.restackings || 0) === initialRestackings,
        'hovered instance strip must not be restacked during summary refresh');
    check((steadyCell.stageDetachments || 0) === initialDetachments && steadyStrip.get_parent() === button._box,
        'hovered instance strip stays continuously attached through refresh');
    check(selectionCell('select-a') === steadyCell && steadyCell.width === 52 && steadyCell.y_expand,
        'preserve the exact existing full-height highlight area and actor');
    check(button._box.children.at(-1) === steadyStrip && button._box.children.length === 3,
        'fresh rate/total chips precede the retained strip without accumulating old chips');
    check(button._panelProgressBars.get('select-a')._amsAgent.workflow.fraction === motion / 20,
        'retained hover never freezes live task updates');
    check(!selectionCell('select-b').hover, 'neighbor remains unhighlighted during pointer movement');
}
button._prepareMenu();
check(button.lastMenuPayload === snapshot, 'opening details after hover uses the latest published tasks');
steadyCell.hover = false;
button._refresh();
check(steadySummaries.every(child => child.destroyed) && button._box.children[1].text === '1',
    'leaving the instance applies the latest deferred merged total');
steadyCell.hover = true;
const steadySelections = selectedWindows.length;
steadyCell['button-press-event'](steadyCell, {get_button: () => 1});
check(selectedWindows.length === steadySelections + 1 && selectedWindows.at(-1) === 21,
    'steady hover preserves exact instance click action');
for (const open of [true, false, true, false]) {
    button.menu.isOpen = open;
    button._refresh();
    check(steadyCell.hover && (steadyCell.stageDetachments || 0) === initialDetachments,
        'opening or dismissing details never detaches the hovered instance');
}
// A background launch can change the panel layout while the pointer is over the confirmation.
Object.assign(button, owners.confirmation);
const completedFromPanel = [];
button._completeAgent = agent => completedFromPanel.push(agent.session_id);
const altClick = {
    get_button: () => 1,
    get_state: () => Clutter.ModifierType.MOD1_MASK,
};
const launchedAgent = {...selectionAgents[0], session_id: 'new-session', windowSequence: 24, workspace: 1};
const afterLaunch = {providers: [{kind: 'codex', running: 2, agents: [...selectionAgents, launchedAgent]}]};
const confirmationCell = selectionCell('select-a');
check(confirmationCell['button-press-event'](confirmationCell, altClick) === Clutter.EVENT_STOP,
    'Alt-click opens the task completion confirmation');
const launchConfirmation = button._taskConfirmation?.popup;
check(launchConfirmation?.group === confirmationCell, 'confirmation is anchored to the original session tile');
confirmationCell.hover = false;
confirmationCell['notify::hover']();
launchConfirmation.hover = true;
snapshot = afterLaunch;
button._refresh();
check(button._taskConfirmation?.popup === launchConfirmation && !launchConfirmation.destroyed &&
    selectionCell('select-a') === confirmationCell,
    'spawning a session while the pointer is on the confirmation preserves the popup and its anchor');
check(steadyStrip.visible && !button._panelProgressBars.has('new-session'),
    'the panel defers the tile insertion while the user is confirming');
const doneButton = launchConfirmation.children[0].children.at(-1).children.find(child => child.label === 'Close and mark Done');
doneButton.clicked();
check(launchConfirmation.destroyed && completedFromPanel.join() === 'select-a',
    'clicking Done still completes the original selected session exactly once');
const deferredRefresh = timers.get(button._refreshId);
check(deferredRefresh?.delay === 120, 'dismissing the confirmation schedules the deferred layout refresh');
timers.delete(button._refreshId);
deferredRefresh();
check(button._panelProgressBars.has('new-session') && button._box.children[1].text === '2',
    'the deferred refresh shows the new session and running count after dismissal');
const removalCell = selectionCell('select-a');
removalCell['button-press-event'](removalCell, altClick);
const removedConfirmation = button._taskConfirmation?.popup;
check(removedConfirmation?.group === removalCell, 'a second confirmation opens on the rebuilt tile');
snapshot = {providers: [{kind: 'codex', agents: [launchedAgent]}]};
button._refresh();
check(removedConfirmation.destroyed && !button._taskConfirmation && completedFromPanel.length === 1,
    'removing the selected session closes its confirmation without completing another task');
const removalRefresh = timers.get(button._refreshId);
timers.delete(button._refreshId);
removalRefresh();
print('PASS: new sessions preserve the armed confirmation and appear after dismissal.');

snapshot = {providers: []};
button.menu.isOpen = false;
button._refresh();
check(steadyCell.destroyed && button._panelProgressBars.size === 0 && !button._panelProgress.visible,
    'closing all terminals still destroys their click targets and hides the strip');
snapshot = selectionPayload;
button._refresh();
check(selectionCell('select-a') !== steadyCell && selectionCell('select-a').reactive,
    'freshly reopened terminals recover their selection and hover targets');
snapshot = null;
button._refresh();
check(button._panelProgressBars.size === 0 && !button._panelProgress.visible,
    'missing publication still clears obsolete instances');
print('PASS: continuous stage attachment during pointer/closed-menu refresh, unchanged highlight area, current updates, clicks and recovery.');
