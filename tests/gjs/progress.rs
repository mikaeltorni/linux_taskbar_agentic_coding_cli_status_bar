//! Task progress and segment rendering in the model-status menu.
#![allow(unused_imports)]
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use serde_json::Value;
use super::*;

#[test]
pub fn model_status_task_progress_validates_payload() {
    let source =
        extension_source("acc-model-status@local");
    let js = run_gjs(
        &[extract_function(&source, "taskProgressValue")],
        r#"
const inputs = [
    {}, {workflow: null}, {workflow: {fraction: NaN}}, {workflow: {fraction: '0.5'}},
    {workflow: {fraction: -1}}, {workflow: {fraction: 2}}, {workflow: {fraction: 0}},
    {workflow: {fraction: .25}}, {workflow: {fraction: .5}, unread_completion: true},
    {workflow: {fraction: .5}, phase: 'DONE', ready_completed_at: '2026-10-07T01:00:00Z'},
    {workflow: {fraction: .5}, phase: 'DONE', ready_completed_at: ''}];
print(JSON.stringify(inputs.map(taskProgressValue)));
"#,
    );
    assert_eq!(
        js,
        serde_json::json!([null, null, null, null, 0, 1, 0, 0.25, null, null, 0.5])
    );
}

/// Extract the _agentMenuItem row-builder helpers called from the method body.
/// Parameters: source - concatenated extension sources.
/// Returns: the joined helper declarations.
pub fn agent_menu_helpers(source: &str) -> String {
    println!("parameters=none");
    let joined = ["newAgentMenuItem", "appendAgentOrigin", "appendAgentEstimate", "finishAgentMenuRow"]
        .iter()
        .map(|name| extract_function(source, name))
        .collect::<Vec<_>>()
        .join("\n");
    println!("{}", joined.len());
    joined
}

pub fn task_progress_stubs() -> String {
    r#"
class Actor {
    constructor(options = {}) {
        Object.assign(this, options); this.children = []; this.handlers = {};
        this.styles = []; this.visible = true; this.width = options.width ?? 400; this.height = 32; this.clutter_text = {};
    }
    add_child(child) { this.children.push(child); }
    connect(name, callback) { this.handlers[name] = callback; }
    get_stage = () => ({});
    get_width() { return this.width; }
    get_height() { return this.height; }
    set_size(width, height) { this.width = width; this.height = height; }
    set_position(x, y) { this.x = x; this.y = y; }
    set_style(style) { this.style = style; }
    destroy() { this.destroyed = true; }
    add_style_class_name(style) { if (!this.styles.includes(style)) this.styles.push(style); }
    remove_style_class_name(style) { this.styles = this.styles.filter(s => s !== style); }
}
const St = {Widget: Actor};
const Pango = {EllipsizeMode: {END: 3}};
const Clutter = {BinLayout: class {}, FixedLayout: class {}};
function agentPhaseBadgeText(agent) { return agent.phase || ''; }
function agentPhaseBadgeColor() { return '#fff'; }
"#.to_string()
}

#[test]
pub fn model_status_task_progress_layer_updates_in_place() {
    let source =
        extension_source("acc-model-status@local");
    let snippets = vec![
        task_progress_stubs(),
        extract_function(&source, "taskProgressValue"),
        extract_function(&source, "taskProgressRectangles"),
        extract_function(&source, "taskEstimateText"),
        extract_function(&source, "updateTaskProgress"),
        extract_function(&source, "buildTaskProgressLayer"),
    ];
    let js = run_gjs(
        &snippets,
        r#"
const item = new Actor(); item.actor = item;
const text = new Actor(), badge = new Actor();
const agent = {phase: 'RUNNING', title: 'First task', workflow: {fraction: .25, label: 'Write code 1 out of 4'}};
const widgets = buildTaskProgressLayer(item, text, badge, agent);
const otherItem = new Actor(); otherItem.actor = otherItem;
const other = buildTaskProgressLayer(otherItem, new Actor(), new Actor(),
    {phase: 'RUNNING', workflow: {fraction: .75}});
const before = {behind: item.children[0].children[0] === widgets.track &&
    item.children[0].children[1] === text,
    firstWidth: widgets.fill.width, otherWidth: other.fill.width,
    caption: item.accessible_name};
widgets.track.width = 200;
widgets.track.handlers['notify::allocation']();
const resized = widgets.fill.width;
updateTaskProgress(widgets, {phase: 'DONE', unread_completion: true, ready_completed_at: 'finish', workflow: {fraction: 1}});
const done = {hidden: !widgets.track.visible, glow: item.styles.includes('ams-agent-unread')};
updateTaskProgress(widgets, {phase: 'DONE', unread_completion: false, ready_completed_at: 'finish', workflow: {fraction: 1}});
const read = {hidden: !widgets.track.visible, glow: item.styles.includes('ams-agent-unread')};
updateTaskProgress(widgets, {phase: 'RUNNING', workflow: {fraction: .5}});
const resumed = {shown: widgets.track.visible, width: widgets.fill.width, glow: item.styles.includes('ams-agent-unread')};
updateTaskProgress(widgets, {phase: 'RUNNING'});
print(JSON.stringify({before, resized, done, read, resumed, missingHidden: !widgets.track.visible}));
"#,
    );
    assert_eq!(
        js,
        serde_json::json!({
            "before": {"behind": true, "firstWidth": 100, "otherWidth": 300, "caption": "First task · Write code 1 out of 4"},
            "resized": 50,
            "done": {"hidden": true, "glow": true}, "read": {"hidden": true, "glow": false},
            "resumed": {"shown": true, "width": 100, "glow": false}, "missingHidden": true
        })
    );
}

#[test]
/// Split each Write code block into its published steps, from 3.0 and past 3.9.
/// Parameters: none.
/// Returns: unit after asserting step geometry, status and fallbacks.
pub fn model_status_code_steps_split_task_background() {
    println!("parameters=none");
    let source = extension_source("acc-model-status@local");
    let js = run_gjs(
        &[extract_function(&source, "taskProgressRectangles")],
        r#"
const code = (feature, a, b, c, status) => ({phase: 'Write code', status, feature,
    steps: {'3.1': a, '3.2': b, '3.3': c}});
const draw = (segments, width) => taskProgressRectangles({workflow: {segments}}, width);
const rects = draw([{phase: 'Plan', status: 'complete'},
    code('one', 'complete', 'complete', 'complete', 'complete'),
    code('two', 'complete', 'in_progress', 'pending', 'in_progress')], 314);
const bad = draw([{phase: 'Write code', status: 'complete', steps: {'3.1': 'bad', '3.2': 'complete'}}], 100);
const loop = {'3.1': 'complete', '3.2': 'complete', '3.3': 'complete', '3.4': 'complete', '3.5': 'complete',
    '3.6': 'complete', '3.7': 'complete', '3.8': 'complete', '3.9': 'in_progress', '3.10': 'pending'};
const looped = draw([{phase: 'Write code', status: 'in_progress', steps: loop}], 118).map(r => r.active);
const worktree = draw([{phase: 'Investigate', status: 'complete'}, {phase: 'Plan', status: 'complete'},
    {phase: 'Write code', status: 'in_progress', feature: 'app/export',
        steps: {'3.1': 'pending', '3.0': 'in_progress', '3.2': 'pending', '3.3': 'pending', '3.4': 'pending'}},
    {phase: 'Write documentation', status: 'pending'}], 400);
const bounded = [1, 2, 3, 5, 9, 20, 81].every(width => {
    const rs = draw([code('one', 'complete', 'pending', 'pending', 'in_progress'),
        code('two', 'pending', 'pending', 'pending', 'pending')], width);
    return rs.length && rs.every((r, i) => r.width > 0 && r.x >= 0 && r.x + r.width <= width &&
        (!i || rs[i - 1].x + rs[i - 1].width <= r.x));
});
print(JSON.stringify({x: rects.map(r => r.x), width: rects.map(r => r.width),
    teal: rects.slice(1).every(r => r.color === '55, 211, 190'),
    alpha: rects.map(r => r.alpha), active: rects.map(r => r.active), bad: bad.length, bounded, looped,
    worktree: worktree.map(r => [r.color, r.active])}));
"#,
    );
    assert_eq!(
        js,
        serde_json::json!({
            "x": [0, 107, 141, 175, 214, 248, 282],
            "width": [100, 32, 32, 32, 32, 32, 32],
            "teal": true,
            "alpha": [0.24, 0.24, 0.24, 0.24, 0.24, 0.24, 0.12],
            "active": [false, false, false, false, false, true, false],
            "bad": 1, "bounded": true,
            "looped": [false, false, false, false, false, false, false, false, true, false],
            "worktree": [["151, 196, 111", false], ["92, 168, 255", false], ["55, 211, 190", true],
                ["55, 211, 190", false], ["55, 211, 190", false], ["55, 211, 190", false],
                ["55, 211, 190", false], ["238, 171, 87", false]]
        })
    );
    println!("()");
}

#[test]
/// Render measured investigation and the remaining taskbar workflow phases.
/// Parameters: none.
/// Returns: unit after asserting segment colors, gaps and bounds.
pub fn model_status_segmented_task_background() {
    println!("parameters=none");
    let source =
        extension_source("acc-model-status@local");
    let js = run_gjs(
        &[extract_function(&source, "taskProgressRectangles")],
        r#"
const agent = {workflow: {segments: [
    {phase: 'Investigate', status: 'complete'},
    {phase: 'Plan', status: 'complete'}, {phase: 'Establish worktree', status: 'complete'},
    {phase: 'Write code', status: 'complete'}, {phase: 'Write code', status: 'complete'},
    {phase: 'Write code', status: 'in_progress'}, {phase: 'Write code', status: 'pending'},
    {phase: 'Write documentation', status: 'pending'}]}};
const rects = taskProgressRectangles(agent, 280);
const gaps = rects.slice(1).map((r, i) => r.x - rects[i].x - rects[i].width);
const bounded = [0, 1, 20, 120, 280].every(width => {
    const rs = taskProgressRectangles(agent, width);
    return rs.every((r, i) => r.x >= 0 && r.width > 0 && r.x + r.width <= width &&
        (!i || rs[i - 1].x + rs[i - 1].width <= r.x));
});
const skipped = taskProgressRectangles({workflow: {segments: [{phase: 'Plan', status: 'skipped'}]}}, 1)[0].color;
const many = taskProgressRectangles({workflow: {segments: Array.from({length: 100}, () => ({phase: 'Write code', status: 'pending'}))}}, 20);
const invalid = [{}, {workflow: {segments: 'bad'}},
    {workflow: {segments: [null]}}, {workflow: {segments: [{phase: 'unknown', status: 'complete'}]}},
    {workflow: {segments: [{phase: 'Plan', status: 'bad'}]}}];
print(JSON.stringify({colors: rects.map(r => r.color), alphas: rects.map(r => r.alpha),
    active: rects.map(r => r.active), gaps, bounded,
    edge: rects.at(-1)?.x + rects.at(-1)?.width, skipped, many: many.length, invalid: invalid.map(a => taskProgressRectangles(a, 280))}));
"#,
    );
    assert_eq!(
        js,
        serde_json::json!({"colors": ["151, 196, 111", "92, 168, 255", "174, 129, 255", "55, 211, 190", "55, 211, 190", "55, 211, 190", "55, 211, 190", "238, 171, 87"],
        "alphas": [0.24, 0.24, 0.24, 0.24, 0.24, 0.24, 0.12, 0.12],
        "active": [false, false, false, false, false, true, false, false],
        "gaps": [7,7,7,2,2,2,7], "bounded": true, "edge": 280, "skipped": "92, 168, 255", "many": 20, "invalid": [[],[],[],[],[]]})
    );
    println!("{:?}", ());
}

#[test]
pub fn model_status_segmented_actors_resize_and_retain_click_target() {
    let source =
        extension_source("acc-model-status@local");
    let snippets = vec![
        task_progress_stubs(),
        extract_function(&source, "taskProgressValue"),
        extract_function(&source, "taskProgressRectangles"),
        extract_function(&source, "taskEstimateText"),
        extract_function(&source, "updateTaskProgress"),
        extract_function(&source, "buildTaskProgressLayer"),
    ];
    let js = run_gjs(
        &snippets,
        r#"
const item = new Actor(); item.actor = item;
const row = new Actor(), badge = new Actor();
const agent = {phase: 'RUNNING', workflow: {fraction: .5, segments: [
    {phase: 'Plan', status: 'complete'}, {phase: 'Write code', status: 'in_progress'}]}};
const widgets = buildTaskProgressLayer(item, row, badge, agent);
const first = widgets.blocks[0];
const initial = {count: widgets.blocks.length, fillHidden: !widgets.fill.visible,
    firstColor: first.style, activeColor: widgets.blocks[1].style, activeFlag: widgets.blocks[1]._amsActive,
    behind: item.children[0].children[0] === widgets.track && item.children[0].children[1] === row,
    inert: widgets.blocks.every(b => b.reactive === false)};
widgets.track.width = 100; widgets.track.height = 24;
widgets.track.handlers['notify::allocation']();
const resize = {edge: widgets.blocks[1].x + widgets.blocks[1].width, height: first.height,
    sameBlock: first === widgets.blocks[0]};
agent.workflow.segments[1].status = 'complete'; updateTaskProgress(widgets, agent);
const changed = {style: widgets.blocks[1].style, activeFlag: widgets.blocks[1]._amsActive};
agent.workflow.segments.pop(); updateTaskProgress(widgets, agent);
const shrunk = widgets.blocks.length;
updateTaskProgress(widgets, {phase: 'DONE', ready_completed_at: 'finish', unread_completion: true});
print(JSON.stringify({initial, resize, changed, shrunk,
    done: {hidden: !widgets.track.visible, glow: item.styles.includes('ams-agent-unread')},
    sameItem: widgets.item === item}));
"#,
    );
    assert_eq!(
        js,
        serde_json::json!({"initial": {"count": 2, "fillHidden": true,
        "firstColor": "background-color: rgba(92, 168, 255, 0.24);", "activeColor": "background-color: rgba(55, 211, 190, 0.24);", "activeFlag": true, "behind": true, "inert": true},
        "resize": {"edge": 100, "height": 24, "sameBlock": true},
        "changed": {"style": "background-color: rgba(55, 211, 190, 0.24);", "activeFlag": false}, "shrunk": 1,
        "done": {"hidden": true, "glow": true}, "sameItem": true})
    );
}

#[test]
pub fn model_status_active_segment_flashes_white_and_keeps_phase_hue() {
    let source =
        extension_source("acc-model-status@local");
    let snippets = vec![
        task_progress_stubs(),
        extract_function(&source, "panelProgressWave"),
        extract_function(&source, "taskSegmentFlashStyle"),
        extract_function(&source, "taskProgressValue"),
        extract_function(&source, "taskProgressRectangles"),
        extract_function(&source, "taskEstimateText"),
        extract_function(&source, "updateTaskProgress"),
        extract_function(&source, "buildTaskProgressLayer"),
        format!("const updater = {{ {}, {} }};",
            extract_method(&source, "_liveTaskProgressLayers"),
            extract_method(&source, "_applyPanelProgressPulse")),
    ];
    let js = run_gjs(
        &snippets,
        r#"
const item = new Actor(); item.actor = item;
const row = new Actor(), badge = new Actor();
const agent = {phase: 'RUNNING', workflow: {fraction: .5, segments: [
    {phase: 'Plan', status: 'complete'}, {phase: 'Write code', status: 'in_progress'}]}};
const widgets = buildTaskProgressLayer(item, row, badge, agent);
widgets.track.width = 200; widgets.track.height = 20;
widgets.track.handlers['notify::allocation']();
const active = widgets.blocks[1];
const base = active.style;
const button = Object.assign({_taskRows: new Map([['s', widgets]]), _panelProgressBars: new Map()}, updater);
button._applyPanelProgressPulse(1500);
const flash = active.style;
button._applyPanelProgressPulse(0);
const rest = active.style;
agent.workflow.segments[1].status = 'complete'; updateTaskProgress(widgets, agent);
const cleared = {style: active.style, flashing: active._amsFlashing};
print(JSON.stringify({base, flash, rest, cleared,
    direct: taskSegmentFlashStyle('55, 211, 190', 0.24, 1500)}));
"#,
    );
    assert_eq!(
        js,
        serde_json::json!({
            "base": "background-color: rgba(55, 211, 190, 0.24);",
            "flash": "background-color: rgba(225, 248, 245, 0.66);",
            "rest": "background-color: rgba(55, 211, 190, 0.24);",
            "cleared": {"style": "background-color: rgba(55, 211, 190, 0.24);", "flashing": false},
            "direct": "background-color: rgba(225, 248, 245, 0.66);"
        })
    );
}

#[test]
pub fn model_status_compact_workflow_count_precedes_timer() {
    let source =
        extension_source("acc-model-status@local");
    let snippets = [
        extract_function(&source, "formatRunTimer"),
        extract_function(&source, "modelCapacityElapsed"),
        extract_function(&source, "taskMarkedDone"),
        extract_function(&source, "displayedPhase"),
        extract_function(&source, "agentPhaseBadgeText"),
    ];
    let js = run_gjs(
        &snippets,
        r#"
const now = Date.parse('2026-10-07T12:02:05Z');
const agent = {phase: 'RUNNING', run_active: true, run_started_at: '2026-10-07T12:00:00Z',
    workflow: {phase_completed: 1, phase_total: 4, label: 'Establish worktree'}};
const text = agentPhaseBadgeText(agent, now);
const tick = agentPhaseBadgeText(agent, now + 1000);
const invalid = [{}, {phase_completed: -1, phase_total: 4}, {phase_completed: 1.5, phase_total: 4},
    {phase_completed: 1, phase_total: 0}, {phase_completed: 5, phase_total: 4},
    {phase_completed: '1', phase_total: 4}, {phase_completed: 1, phase_total: NaN}];
const bad = invalid.map(workflow => agentPhaseBadgeText({...agent, workflow}, now));
const zero = agentPhaseBadgeText({...agent, workflow: {phase_completed: 0, phase_total: 4}}, now);
const full = agentPhaseBadgeText({...agent, workflow: {phase_completed: 4, phase_total: 4}}, now);
const queued = agentPhaseBadgeText({...agent, phase: 'WAITING', queued_reset_at: '2026-10-07T12:03:05Z'}, now);
const waiting = agentPhaseBadgeText({...agent, phase: 'WAITING', run_active: false}, now);
const done = agentPhaseBadgeText({...agent, phase: 'DONE', ready_completed_at: 'finished'}, now);
const unread = agentPhaseBadgeText({...agent, phase: 'DONE', unread_completion: true}, now);
const finishedRate = agentPhaseBadgeText({phase: 'RATE', workflow: {phase_completed: 6, phase_total: 6},
    queued_reset_at: '2026-10-07T18:00:00Z'}, now);
const waitingRate = agentPhaseBadgeText({phase: 'RATE', workflow: {phase_completed: 1, phase_total: 6}}, now);
print(JSON.stringify({text, tick, bad, zero, full, queued, waiting, done, unread, finishedRate, waitingRate}));
"#,
    );
    assert_eq!(
        js,
        serde_json::json!({"text": "[1/4] 2:05", "tick": "[1/4] 2:06",
        "bad": ["2:05", "2:05", "2:05", "2:05", "2:05", "2:05", "2:05"],
        "zero": "[0/4] 2:05", "full": "[4/4] 2:05", "queued": "[1/4] -1:00",
        "waiting": "[1/4] WAITING", "done": "DONE", "unread": "DONE",
        "finishedRate": "DONE", "waitingRate": "[1/6] RATE"})
    );
}

/// Keep the estimate aligned and refreshable in the session row.
/// Parameters: none.
/// Returns: None.
#[test]
pub fn model_status_estimate_is_right_of_summary_and_refreshes_in_place() {
    println!("parameters=none");
    let source =
        extension_source("acc-model-status@local");
    let menu = format!(
        "const builder = {{ {} }};",
        extract_method(&source, "_agentMenuItem")
    );
    let stubs = r#"
const PopupMenu = {PopupBaseMenuItem: class extends Actor {
    constructor(options) { super(options); this.actor = this; }
}};
St.BoxLayout = Actor; St.Icon = Actor; St.Label = Actor;
Clutter.ActorAlign = {CENTER: 0, END: 1};
function codexInstanceLabel() { return null; }
"#
    .to_string();
    let snippets = vec![
        task_progress_stubs(),
        stubs,
        extract_function(&source, "taskEstimateText"),
        extract_function(&source, "taskProgressValue"),
        extract_function(&source, "taskProgressRectangles"),
        extract_function(&source, "sessionContextPresentation"),
        extract_function(&source, "updateTaskProgress"),
        extract_function(&source, "buildTaskProgressLayer"),
        agent_menu_helpers(&source),
        menu,
    ];
    let js = run_gjs(
        &snippets,
        r#"
const extension = Object.assign({_runClockActors: [], _taskRows: new Map(), _icon() { return {}; }, _providerIcon() { return {}; }}, builder);
const agent = {session_id: 'task', note_id: 'note', project_tag: 'ACC', project: 'agent_command_center',
    title: 'AI summary', branch: 'feat/example', phase: 'RUNNING', run_active: true,
    task_time_estimate: {status: 'estimated', label: '~9m left'}};
const item = extension._agentMenuItem(agent, {}, 0);
const widgets = extension._taskRows.get('task');
const row = item.children[0].children[1].children[0];
const initial = {last: row.children.at(-1).text, title: row.children.find(c => c.style_class === 'ams-agent-title').text,
    origin: row.children.find(c => c.style_class === 'ams-agent-origin').text,
    tag: row.children[0].text, aligned: row.children.at(-1).x_align === 1, expands: row.children.at(-1).x_expand};
const actor = widgets.estimateLabel;
updateTaskProgress(widgets, {...agent, task_time_estimate: {status: 'estimated', label: '~4m left'}});
const refreshed = actor.text;
updateTaskProgress(widgets, {...agent, phase: 'DONE', run_active: false});
const idle = actor.text;
const states = [null, [], {label: 123}, {status: 'complete', label: '~9m left'},
    {status: 'learning', label: 'learning time estimates'}, {status: 'overrun', label: 'past estimate'}]
    .map(task_time_estimate => taskEstimateText({...agent, task_time_estimate}));
const waiting = taskEstimateText({...agent, phase: 'STOPPED', run_active: false,
    queued_reset_at: '2099-01-01T00:00:00Z'});
print(JSON.stringify({initial, refreshed, idle, states, waiting, same: actor === widgets.estimateLabel && item === widgets.item}));
"#,
    );
    assert_eq!(
        js,
        serde_json::json!({"initial": {"last": "~9m left", "title": "AI summary", "tag": "ACC", "origin": "(feat/example)", "aligned": true, "expands": true},
        "refreshed": "~4m left", "idle": "", "states": ["", "", "", "", "learning time estimates", "past estimate"],
        "waiting": "~9m left", "same": true})
    );
    println!("None");
}

/// Exercise session context in the real menu and hover row builder.
/// Parameters: none.
/// Returns: None.
#[test]
pub fn model_status_active_context_appears_below_menu_row_and_fills_hover() {
    println!("parameters=none");
    let source =
        extension_source("acc-model-status@local");
    let menu = format!(
        "const builder = {{ {}, {} }};",
        extract_method(&source, "_agentMenuItem"),
        extract_method(&source, "_updateTaskRows")
    );
    let stubs = r#"
const PopupMenu = {PopupBaseMenuItem: class extends Actor { constructor(options) { super(options); this.actor = this; } }};
St.BoxLayout = Actor; St.Icon = Actor; St.Label = Actor;
Clutter.ActorAlign = {CENTER: 0, END: 1};
function codexInstanceLabel() { return null; }
"#.to_string();
    let snippets = vec![
        task_progress_stubs(),
        stubs,
        extract_function(&source, "taskEstimateText"),
        extract_function(&source, "taskProgressValue"),
        extract_function(&source, "taskProgressRectangles"),
        extract_function(&source, "sessionContextPresentation"),
        extract_function(&source, "updateTaskProgress"),
        extract_function(&source, "buildTaskProgressLayer"),
        agent_menu_helpers(&source),
        menu,
    ];
    let result = run_gjs(
        &snippets,
        r#"
const extension = Object.assign({_runClockActors: [], _taskRows: new Map(), _icon() { return {}; }, _providerIcon() { return {}; }}, builder);
const goal = {session_id: 'x', phase: 'RUNNING', session_context: {kind: 'goal', text: 'Create a useful feature for this session and then verify it carefully'}};
const item = extension._agentMenuItem(goal, {}, 0);
const container = item.children[0].children[1];
const label = container.children[1];
const initial = {below: container.children[0].style_class === 'ams-agent-row', text: label.text, style: label.style, visible: label.visible};
const widgets = extension._taskRows.get('x');
updateTaskProgress(widgets, {...goal, session_context: {kind:'prompt', text:'Latest human request'}});
const prompt = {text:label.text, style:label.style, visible:label.visible};
updateTaskProgress(widgets, {...goal, phase:'DONE'});
const inactive = label.visible;
updateTaskProgress(widgets, goal);
extension._updateTaskRows({providers: []});
const missing = label.visible;
const hoverLabel = extension._agentMenuItem(goal, {}, 0, false).children[0].children[1].children[1];
const hover = {text: hoverLabel.text, width: hoverLabel.width, ellipsize: hoverLabel.clutter_text?.ellipsize};
print(JSON.stringify({initial, prompt, inactive, missing, hover}));
"#,
    );
    assert_eq!(result["initial"]["below"], true);
    assert_eq!(result["initial"]["visible"], true);
    assert!(result["initial"]["text"]
        .as_str()
        .unwrap()
        .contains("Create a useful feature"));
    assert!(result["initial"]["style"]
        .as_str()
        .unwrap()
        .contains("#c59af4"));
    assert_eq!(result["prompt"]["text"], "Latest human request");
    assert!(result["prompt"]["style"]
        .as_str()
        .unwrap()
        .contains("#a9bac8"));
    assert_eq!(result["inactive"], false);
    assert_eq!(result["missing"], false);
    assert_eq!(
        result["hover"]["text"],
        "Create a useful feature for this session and then verify it carefully"
    );
    assert_eq!(result["hover"]["width"], 0);
    assert_eq!(result["hover"]["ellipsize"], 3);
    println!("None");
}
