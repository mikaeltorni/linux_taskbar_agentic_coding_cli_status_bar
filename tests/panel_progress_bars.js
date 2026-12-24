// panel_progress_bars.js - Taskbar progress bars: real per-agent fills, colors, pulse lifecycle.
// Evaluated in the shared panel_progress harness scope, in file order.

button._updatePanelProgress(payload, false);
let bars = visibleBars(button._panelProgress);
check(bars.length === 2, 'one bar for every open agent');
check(bars.every(bar => bar.width === 52 && bar.height === 11), '52x11 drawing room preserves the 50x8 fill and outside outline');
check(bars[0].draws.at(-1).rect[2] === 12.5, 'actual 25% fill');
check(bars[1].draws.at(-1).rect[2] === 30, 'actual 60% fill');
check(bars[1].draws.at(-1).color[3] === .72, 'partial fill must show the mark underneath');
const brandAgent = {session_id: 'branding', kind: 'codex', workflow: {fraction: 0}};
const brandProvider = {kind: 'codex', agents: [brandAgent]};
button._updatePanelProgress({providers: [brandProvider]}, false);
const brandBar = button._panelProgressBars.get('branding');
const brandCell = brandBar.get_parent();
const brandLogo = brandBar._amsLogo;
check(brandCell.children[0] === brandLogo &&
    brandCell.children[1] === brandBar &&
    brandCell.children[2] === brandBar._amsEstimateLabel.get_parent() &&
    brandCell.children[3] === brandBar._amsRuntimeLabel &&
    brandLogo.gicon.get_file().get_basename() === 'acc-provider-codex-symbolic.svg',
    'Codex artwork is behind the progress fill, footer and runtime');
check(brandCell.clip_to_allocation && brandLogo.icon_size === brandCell.width &&
    brandLogo.x_align === Clutter.ActorAlign.CENTER && brandLogo.y_align === Clutter.ActorAlign.CENTER &&
    !brandLogo.reactive && brandLogo.opacity > 0 && brandLogo.opacity < 128,
    'full-cell artwork spans the time labels while staying within the cell and subdued');
check(brandLogo.visible && brandBar.draws.at(-1).color[3] === .22, 'empty bar reveals the mark through the track');
brandAgent.category_color = '4ade80';
button._updatePanelProgress({providers: [brandProvider]}, false);
check(brandLogo.style === 'color: #4ade80;' && brandLogo.opacity > 62 && brandLogo.opacity < 128,
    'late feature classification colors the existing logo');
const categoryOpacity = brandLogo.opacity;
brandAgent.category_color = 'f87171';
button._updatePanelProgress({providers: [brandProvider]}, true);
check(brandLogo.style === 'color: #f87171;' && brandLogo.opacity < categoryOpacity,
    'stale bugfix logo retains its tint while dimmed');
for (const value of ['ffffff; background: red', undefined]) {
    brandAgent.category_color = value;
    button._updatePanelProgress({providers: [brandProvider]}, false);
    check(!brandLogo.style && brandLogo.opacity === 62, 'unclassified logos restore neutral styling');
}
brandAgent.kind = brandProvider.kind = 'vibe';
brandProvider.icon = 'acc-provider-generic-symbolic';
brandAgent.workflow = {available: false};
button._updatePanelProgress({providers: [brandProvider]}, false);
check(brandBar === button._panelProgressBars.get('branding') && brandCell.children[0] === brandLogo && brandLogo === brandBar._amsLogo,
    'harness change retains the cell, bar and logo actors');
check(brandLogo.gicon.get_file().get_basename() === 'acc-provider-vibe-symbolic.svg' &&
    brandLogo.visible && brandBar.draws.at(-1).color[3] < 1, 'Vibe resolves even with a legacy generic icon and unknown progress');
brandAgent.kind = brandProvider.kind = 'antigravity';
brandProvider.icon = 'applications-development-symbolic';
button._updatePanelProgress({providers: [brandProvider]}, false);
check(brandLogo.gicon.get_file().get_basename() === 'acc-provider-antigravity-symbolic.svg' &&
    brandLogo.visible, 'Antigravity resolves to its symbolic logo even with a legacy icon name');
brandAgent.kind = brandProvider.kind = 'claude';
brandAgent.workflow = {fraction: 1};
button._updatePanelProgress({providers: [brandProvider]}, false);
check(brandLogo.gicon.get_file().get_basename() === 'acc-provider-claude-symbolic.svg' &&
    brandLogo.visible && brandBar.draws.at(-1).color[3] === 1, 'completion covers the middle of the logo with opaque fill while leaving the full-cell background');
brandAgent.kind = brandProvider.kind = 'future';
brandAgent.workflow = {fraction: .5};
button._updatePanelProgress({providers: [brandProvider]}, false);
check(brandLogo.visible && brandLogo.gicon.get_file().get_basename() === 'acc-provider-generic-symbolic.svg',
    'an unknown harness still has a fallback mark');
const freshLogoOpacity = brandLogo.opacity;
button._updatePanelProgress({providers: [brandProvider]}, true);
check(brandLogo.visible && brandLogo.opacity > 0 && brandLogo.opacity < freshLogoOpacity,
    'stale data dims the background without removing the artwork');
button._updatePanelProgress(payload, false);
bars = visibleBars(button._panelProgress);

const retained = bars[0];
a.workflow.fraction = 0.8;
button._updatePanelProgress(payload, false);
bars = visibleBars(button._panelProgress);
check(bars[0] === retained, 'reuse actor during progress updates');
check(bars[0].draws.at(-1).rect[2] === 40, 'progress refresh to 80%');
const cases = [
    [{phase: 'DONE', ready_completed_at: '2026-10-10T10:00:00Z'}, 1],
    [{phase: 'DONE', unread_completion: true}, 1],
    [{workflow: {available: true, fraction: 0}}, 0],
    [{workflow: {available: true, fraction: 1}}, 1],
    [{workflow: {available: false, fraction: 0}}, null],
    [{workflow: {fraction: NaN}}, null],
    [{workflow: {fraction: Infinity}}, null],
    [{workflow: {fraction: '0.5'}}, null],
    [{workflow: {fraction: -0.2}}, 0],
    [{workflow: {fraction: 1.2}}, 1],
    [{}, null],
];
for (const [agent, expected] of cases)
    check(owners.panelTaskProgressValue(agent) === expected, 'progress endpoints and unavailable data');
button._updatePanelProgress({providers: [{agents: [b]}]}, true);
check(button._panelProgress.children.length === 1, 'remove closed agents');
button._updatePanelProgress(null, false);
check(button._panelProgress.children.length === 0, 'clear unavailable snapshot');
print('PASS: per-agent taskbar bars use real progress and update without replacing actors.');

for (const [fraction, expected] of [
    [0, [239, 68, 68]], [0.25, [188, 100, 75]], [0.5, [137, 133, 81]],
    [0.75, [85, 165, 88]], [1, [34, 197, 94]],
]) {
    const bar = owners.buildPanelTaskProgress({workflow: {fraction}});
    bar.queue_repaint();
    const rgb = bar.draws.at(-1).color.slice(0, 3).map(channel => Math.round(channel * 255));
    check(JSON.stringify(rgb) === JSON.stringify(expected), 'red-to-green gradient at actual progress');
    if (fraction > 0)
        check(bar.draws.at(-1).rect[2] === fraction * 50, 'color never changes measured fill width');
    else
        check(bar.draws.length === 1 && bar.draws[0].color[3] < 1, '0% shows a faint red track with no invented fill');
}
print('PASS: progress color moves continuously from red at 0% to green at 100%.');

for (const now of [0, 750, 1500, 2250, 3000, 4500])
    check(owners.panelProgressOpacity(true, now, false) === 255, 'running progress bar stays steady at full opacity');
for (const phase of ['DONE', 'STOPPED', 'ATTN', 'INTERRUPTED', 'TRANSFERRED', 'DRAFT'])
    check(owners.panelProgressUnderway({...a, phase}) === false, 'only underway agents pulse');
check(owners.panelProgressUnderway(a) === true, 'active running turn is underway');
check(owners.panelProgressUnderway({...a, run_active: false}) === false, 'inactive turn stays steady');
check(owners.panelProgressOpacity(false, 1500, false) === 255, 'idle snapshot stays steady');
check(owners.panelProgressOpacity(true, 1500, true) === 128, 'stale snapshot stays steadily dim');
button._updatePanelProgress(payload, false);
check(timers.size === 1, 'one pulse timer for all underway tiles');
button._updatePanelProgress(payload, false);
check(timers.size === 1, 'updates retain the existing animation source');
const runningBar = button._panelProgressBars.get('a');
const stoppedBar = button._panelProgressBars.get('b');
const paints = runningBar.repaints;
button._applyPanelProgressPulse(1500);
check(runningBar.opacity === 255 && stoppedBar.opacity === 255, 'live tick keeps progress bars steady');
check(runningBar._amsLogo.opacity === 130 && stoppedBar._amsLogo.opacity === 62, 'live tick gently brightens only the underway background logo without flashing white');
check(runningBar.repaints === paints, 'pulse updates logo compositor opacity without repainting progress pixels');
button._updatePanelProgress(payload, true);
check(timers.size === 0, 'stale data stops animation');
button._updatePanelProgress({providers: [{agents: [b]}]}, false);
check(timers.size === 0, 'idle agents have no animation source');
button._updatePanelProgress(payload, false);
check(timers.size === 1, 'new active work starts animation again');
button._updatePanelProgress(null, false);
check(timers.size === 0, 'closing all agents removes animation source');
button._updatePanelProgress(payload, false);
const destroyer = new owners.Destroyer();
Object.assign(destroyer, {_panelPulseId: button._panelPulseId, _taskRows: new Map(),
    _shellSignals: [], _windowSignals: new Map()});
destroyer.destroy();
check(timers.size === 0 && destroyer.destroyed === true, 'disable releases timer and destroys the actor');
print('PASS: underway bars pulse smoothly and animation sources stop on idle, stale data and disable.');
