// panel_progress_harbor.js - Independent Harbor entries sharing workspace headings.
// Evaluated in the shared panel_progress harness scope, in file order.


// Ctrl+left-click hides one exact instance while retaining its workspace label.
const hideButton = Object.assign({_iconsDir: iconsDir, _box: new Actor(), _syncTaskHover: () => {}}, owners.updater);
const hideTasks = [
    {session_id: 'hide-a', note_id: 'hide-note', workspace: 2, phase: 'DONE'},
    {session_id: 'hide-b', workspace: 4, phase: 'DONE'},
];
const hidePayload = {providers: [{kind: 'codex', agents: hideTasks}]};
hideButton._focusAgent = () => { throw Error('hide must not focus a terminal'); };
hideButton._updatePanelProgress(hidePayload, false);
const ctrlClick = {get_button: () => 1, get_state: () => Clutter.ModifierType.CONTROL_MASK};
const hiddenCell = hideButton._panelProgressBars.get('hide-a').get_parent();
const panelLogoSize = hiddenCell._amsBar._amsLogo.icon_size;
check(hiddenCell['button-press-event'](hiddenCell, ctrlClick) === Clutter.EVENT_STOP, 'Ctrl+click consumes the task event');
check(visibleBars(hideButton._panelProgress).map(bar => bar._amsAgent.session_id).join() === 'hide-b',
    'Ctrl+click removes just the selected instance from the bar');
check(hideButton._panelProgress.children[0].children[0].children[1].text === 'W2', 'workspace label remains when its last task is hidden');
hideButton._updatePanelProgress(hidePayload, true);
check(visibleBars(hideButton._panelProgress).length === 1, 'regular refresh keeps the selected instance hidden');
const unlinkedCell = hideButton._panelProgressBars.get('hide-b').get_parent();
check(unlinkedCell.reactive, 'unlinked instance accepts Ctrl+click');
unlinkedCell['button-press-event'](unlinkedCell, ctrlClick);
check(visibleBars(hideButton._panelProgress).length === 0 && hideButton._panelProgress.visible,
    'all-hidden panel still shows workspace labels');
print('PASS: hide one instance by Ctrl+click, preserve sibling tasks and workspace labels, and retain state through refresh.');
