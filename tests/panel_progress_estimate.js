// panel_progress_estimate.js - Running estimates below bars and trailing-estimate removal.
// Evaluated in the shared panel_progress harness scope, in file order.



const retainedEstimateCell = estimateCells[0];
const retainedEstimateBar = retainedEstimateCell._amsBar;
const retainedEstimateLabel = retainedEstimateCell._amsBar._amsEstimateLabel;
estimateAgents[0].task_time_estimate.label = '~1m left';
button._updatePanelProgress(estimatePayload, false);
check(estimateRow.children[0] === retainedEstimateCell && retainedEstimateCell._amsBar === retainedEstimateBar &&
    retainedEstimateCell._amsBar._amsEstimateLabel === retainedEstimateLabel && retainedEstimateLabel.text === '~1m',
    'estimate refresh retains cell, bar and label actors');
button._applyPanelProgressPulse(1500);
check(retainedEstimateBar.opacity === 255 && retainedEstimateBar._amsLogo.opacity === 130 && retainedEstimateLabel.opacity === 255,
    'progress bar and forecast stay steady while running background logo flashes softly');
button._updatePanelProgress(estimatePayload, true);
check(retainedEstimateLabel.opacity === 128 && retainedEstimateLabel.visible, 'stale estimate dims without removing it');
for (const state of [
    {phase: 'RUNNING', run_active: false, task_time_estimate: {status: 'estimated', label: '~9m left'}},
    {phase: 'STOPPED', run_active: true, task_time_estimate: {status: 'estimated', label: '~9m left'}},
    {phase: 'RATE', run_active: false, queued_reset_at: '2099-01-01T00:00:00Z', task_time_estimate: {status: 'estimated', label: '~9m left'}},
    {phase: 'RUNNING', run_active: true, task_time_estimate: null},
    {phase: 'RUNNING', run_active: true, task_time_estimate: {status: 'learning', label: 'learning time estimates'}},
    {phase: 'RUNNING', run_active: true, task_time_estimate: {status: 'overrun', label: 'past estimate'}},
    {phase: 'RUNNING', run_active: true, task_time_estimate: {status: 'estimated', label: ''}},
    {phase: 'RUNNING', run_active: true, task_time_estimate: {status: 'estimated', label: 3}},
    {phase: 'RUNNING', run_active: true, task_time_estimate: {status: 'estimated'}},
]) {
    Object.assign(estimateAgents[0], state);
    button._updatePanelProgress(estimatePayload, false);
    check(retainedEstimateLabel.text === '' && !retainedEstimateLabel.visible, 'no estimate for inactive or unavailable forecast state');
    check(estimateCells[1]._amsBar._amsEstimateLabel.text === '~1h1m' && estimateCells[1]._amsBar._amsEstimateLabel.visible,
        'one missing forecast never changes another running agent estimate');
}
Object.assign(estimateAgents[0], {phase: 'RUNNING', run_active: true,
    task_time_estimate: {status: 'estimated', label: '  ~4m left  '}});
button._updatePanelProgress(estimatePayload, false);
check(retainedEstimateLabel.text === '~4m' && retainedEstimateLabel.visible && retainedEstimateLabel.opacity === 255,
    'fresh estimate recovers on existing actor');
snapshot = estimatePayload;
button.menu.isOpen = true;
button._updateTaskRows = () => {};
button._refresh();
check(estimateRow.children[0] === retainedEstimateCell && retainedEstimateLabel.text === '~4m', 'open menu refresh preserves per-bar time actors');
estimateAgents[0].task_time_estimate.label = '~3m left';
button._refresh();
check(retainedEstimateLabel.text === '~3m', 'open menu refresh updates per-bar time');
button.menu.isOpen = false;
button._refresh();
check(button._panelProgress.children[0].children[1].children[0] === retainedEstimateCell,
    'closing menu does not recreate the estimate cell');
button._updatePanelProgress({providers: [{agents: [estimateAgents[1]]}]}, false);
check(visibleBars(button._panelProgress).length === 1 && button._panelProgressBars.has('estimate-b') &&
    !button._panelProgressBars.has('estimate-a'), 'closed agent removes its forecast and leaves the remaining bar');
button._updatePanelProgress(null, false);
check(button._panelProgress.children.length === 0 && button._panelProgressBars.size === 0, 'missing snapshot removes bars and forecast labels');
print('PASS: independent running estimates below bars, retained actors, state transitions and menu refreshes.');

// Draft tracks and measured fills use the same lime as the visible DRAFT badge.
for (const phase of ['DRAFT', ' draft ']) {
    for (const fraction of [0, 0.25, 0.5, 1]) {
        const draft = {session_id: 'draft-color', phase, run_active: false,
            workflow: {available: true, fraction}};
        check(owners.agentPhaseBadgeColor(draft, 0) === '#84c32f', 'draft menu badge retains lime');
        for (let refresh = 0; refresh < 2; refresh++) {
            button._updatePanelProgress({providers: [{agents: [draft]}]}, false);
            button._applyPanelProgressPulse(1500);
            const bar = button._panelProgressBars.get('draft-color');
            const track = bar.draws.at(fraction > 0 ? -2 : -1);
            const fill = bar.draws.at(-1);
            for (const paint of [track, fill]) {
                const rgb = paint.color.slice(0, 3).map(channel => Math.round(channel * 255));
                check(JSON.stringify(rgb) === '[132,195,47]',
                    `DRAFT bar matches lime menu color at fraction ${fraction}, got ${rgb}`);
            }
            check(track.color[3] === .22 && track.rect[2] === 50, 'draft retains faint full-width track');
            check(fill.rect[2] === (fraction > 0 ? 50 * fraction : 50), 'draft preserves measured fill width');
            check(fill.color[3] === (fraction === 1 ? 1 : fraction > 0 ? .72 : .22), 'zero-progress draft invents no opaque fill');
            check(bar.opacity === 255 && timers.size === 0, 'draft stays steady without running or ready pulses');
        }
        button._updatePanelProgress({providers: [{agents: [draft]}]}, true);
        const staleDraft = button._panelProgressBars.get('draft-color');
        check(staleDraft.opacity === 128 && timers.size === 0, 'stale draft keeps normal dimming');
        check(JSON.stringify(staleDraft.draws.at(-1).color.slice(0, 3).map(channel => Math.round(channel * 255))) === '[132,195,47]',
            'staleness retains the draft hue');
        button._updatePanelProgress(null, false);
        check(button._panelProgressBars.size === 0, 'draft case cleanup removes the bar');
    }
}
const draftTransition = {session_id: 'draft-transition', phase: 'DRAFT', workflow: {available: true, fraction: .5}};
button._updatePanelProgress({providers: [{agents: [draftTransition]}]}, false);
const draftTransitionBar = button._panelProgressBars.get('draft-transition');
for (const [phase, run_active, expected] of [
    ['RUNNING', true, [137,133,81]], ['DRAFT', false, [132,195,47]],
    ['DONE', false, [137,133,81]], ['DRAFT', false, [132,195,47]],
]) {
    Object.assign(draftTransition, {phase, run_active});
    button._updatePanelProgress({providers: [{agents: [draftTransition]}]}, false);
    check(button._panelProgressBars.get('draft-transition') === draftTransitionBar, 'phase changes reuse draft actor');
    check(JSON.stringify(draftTransitionBar.draws.at(-1).color.slice(0, 3).map(channel => Math.round(channel * 255))) === JSON.stringify(expected),
        'leaving draft restores the ordinary progress gradient');
}
draftTransition.workflow.available = false;
button._updatePanelProgress({providers: [{agents: [draftTransition]}]}, false);
check(JSON.stringify(draftTransitionBar.draws.at(-1).color.slice(0, 3).map(channel => Math.round(channel * 255))) === '[48,52,64]',
    'unavailable draft progress retains neutral track');
button._updatePanelProgress(null, false);
check(timers.size === 0, 'draft transitions clean up animation');
print('PASS: DRAFT bars match lime menu badges, retaining measured widths, alpha, stale dimming and phase transitions.');
// No aggregate estimate actor remains at the right, including hidden or empty states.
snapshot = estimatePayload;
button.menu.isOpen = false;
button._refresh();
check(button._box.children.every(child => child.style_class !== 'ams-panel-estimate'), 'far-right aggregate estimate actor is completely removed');
const localEstimateCell = button._panelProgress.children[0].children[1].children[0];
check(localEstimateCell._amsBar._amsEstimateLabel.text === '~3m', 'removing aggregate keeps the running agent estimate');
for (const isOpen of [true, false]) {
    button.menu.isOpen = isOpen;
    for (const value of [estimatePayload, null, {providers: []}, estimatePayload]) {
        snapshot = value;
        button._refresh();
        check(button._box.children.every(child => child.style_class !== 'ams-panel-estimate'),
            'open/closed menu and missing/empty/recovered payload never recreate trailing estimate');
    }
}
check(visibleBars(button._panelProgress).some(bar => bar._amsEstimateLabel.text === '~3m'), 'own-agent forecasts survive refresh and recovery');
print('PASS: trailing estimate removed in every refresh state; per-bar forecast remains.');
