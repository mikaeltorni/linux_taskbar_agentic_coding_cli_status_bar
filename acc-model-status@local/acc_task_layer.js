/* acc_task_layer.js - Hover and menu task rows: workflow track, session context, prompt excerpt and category markup.
 *
 * Sibling module of extension.js (acc-model-status@local): GNOME Shell loads
 * extension.js as the entry, which imports this module. Public names are exported
 * at the bottom.
 */

import Clutter from 'gi://Clutter';
import GLib from 'gi://GLib';
import St from 'gi://St';
import {TASK_CATEGORIES} from './acc_constants.js';
import {agentPhaseBadgeColor, agentPhaseBadgeText} from './acc_format.js';
import {taskEstimateText, taskProgressValue} from './acc_progress.js';
import {print} from './acc_trace.js';

/**
 * Lay out measured phase and action blocks with the terminal overlay's palette.
 * Parameters: agent - published agent status; width - available progress pixels.
 * Returns: positioned and colored rectangles for the workflow track.
 */
function taskProgressRectangles(agent, width) {
    print(`agent=${agent} width=${width}`);
    const phases = ['Investigate', 'Plan', 'Establish worktree', 'Write code', 'Write documentation'];
    const palette = ['151, 196, 111', '92, 168, 255', '174, 129, 255', '55, 211, 190', '238, 171, 87'];
    const statuses = ['complete', 'in_progress', 'pending', 'skipped'];
    const segments = agent?.workflow?.segments;
    if (!Array.isArray(segments) || !segments.length || !Number.isFinite(width) || width <= 0 ||
        segments.some(s => !s || !phases.includes(s.phase) ||
            !statuses.includes(s.status))) {
        print([]);
        return [];
    }
    width = Math.floor(width);
    let gaps = segments.slice(1).map((s, i) =>
        s.phase === segments[i].phase && s.feature === segments[i].feature ? 2 : 7);
    const count = segments.length;
    if (width < count * 3 + gaps.reduce((a, b) => a + b, 0))
        gaps = gaps.map(gap => Math.min(1, gap));
    if (width < count + gaps.reduce((a, b) => a + b, 0))
        gaps = gaps.map(() => 0);
    const usable = width - gaps.reduce((a, b) => a + b, 0);
    let inset = 0;
    const rects = [];
    segments.forEach((segment, i) => {
        const x = Math.floor(usable * i / count) + inset;
        const right = Math.floor(usable * (i + 1) / count) + inset;
        // Every step keeps its phase color in every status; only the active
        // step flashes toward white, never to another hue.
        const color = palette[phases.indexOf(segment.phase)];
        const size = right - x;
        // ACC publishes a feature's steps in one block; a debug loop can pass 3.9.
        const steps = Object.keys(segment.steps || {})
            .sort((a, b) => Number(a.split('.')[1]) - Number(b.split('.')[1])).map(key => segment.steps[key]);
        const split = steps.length > 1 && size >= steps.length && steps.every(s => statuses.includes(s));
        const parts = split ? steps : [segment.status];
        const gap = split ? Math.min(2, Math.floor((size - parts.length) / (parts.length - 1))) : 0;
        const fill = size - gap * (parts.length - 1);
        parts.forEach((status, part) => {
            const start = Math.floor(fill * part / parts.length);
            const end = Math.floor(fill * (part + 1) / parts.length);
            const active = status === 'in_progress';
            const alpha = active || status === 'complete' ? 0.24 : 0.12;
            if (end > start)
                rects.push({x: x + start + gap * part, width: end - start, color, alpha, active});
        });
        inset += gaps[i] || 0;
    });
    print(JSON.stringify(rects));
    return rects;
}


/** Format the active session's goal or latest prompt for the menu or hover.
 * Parameters: agent - published session row; compact - whether this is a hover preview.
 * Returns: display text and its CSS color, or null when no active context exists.
 */
function sessionContextPresentation(agent, compact) {
    print(`agent=${agent} compact=${compact}`);
    const context = agent?.session_context;
    let result = null;
    if (String(agent?.phase || '').trim().toUpperCase() === 'RUNNING' &&
        typeof context?.text === 'string') {
        let text = context.text.replace(/\s+/g, ' ').trim();
        const limit = compact ? Infinity : 110;
        if (text.length > limit) {
            const prefix = text.slice(0, limit - 1);
            const boundary = prefix.lastIndexOf(' ');
            text = (boundary > limit / 2 ? prefix.slice(0, boundary) : prefix).trimEnd() + '…';
        }
        if (text)
            result = {text, color: context.kind === 'goal' ? '#c59af4' : '#a9bac8'};
    }
    print(JSON.stringify(result));
    return result;
}


/** Select the two ends of the console's user prompt history.
 * Parameters: prompts - oldest-first user prompts from ACC console history; images - image paths per prompt,
 *     absent from older ACC versions.
 * Returns: first prompt, optional latest prompt, skipped count and the images of all three parts, or null without history.
 */
function taskPromptExcerpt(prompts, images = []) {
    print(`promptCount=${Array.isArray(prompts) ? prompts.length : 0} imageRows=${images?.length}`);
    let result = null;
    if (Array.isArray(prompts) && prompts.length && prompts.every(prompt => typeof prompt === 'string')) {
        const first = prompts[0];
        const latest = prompts.length > 1 ? prompts.at(-1) : null;
        if (first.trim() || latest?.trim())
            result = {
                first, latest, skipped: Math.max(0, prompts.length - 2),
                firstImages: images?.[0] ?? [],
                skippedImages: (images ?? []).slice(1, Math.max(1, prompts.length - 1)).flatMap(paths => paths ?? []),
                latestImages: latest === null ? [] : images?.[prompts.length - 1] ?? [],
            };
    }
    print(`skipped=${result?.skipped}`);
    return result;
}


/** Resolve the CSS color of a task category from the published payload.
 * Parameters: agent - published session row.
 * Returns: #rrggbb from category_color when valid, else the shared palette color, else neutral silver.
 */
function taskCategoryColor(agent) {
    print(`agent=${agent}`);
    const published = String(agent?.category_color || '');
    const palette = TASK_CATEGORIES.find(item => item.name === String(agent?.category || '').toLowerCase())?.color;
    const result = /^[0-9a-f]{6}$/i.test(published) ? `#${published}` : palette || '#cbd5e1';
    print(result);
    return result;
}


/** Build the hover model line with the category word wrapped in its task color.
 * Parameters: model - model name text; effort - reasoning effort text; category - display category text; color - CSS color for the category word.
 * Returns: Pango markup for the model label.
 */
function taskCategoryModelMarkup(model, effort, category, color) {
    print(`model=${model} effort=${effort} category=${category} color=${color}`);
    const parts = [model, effort].filter(Boolean).map(part => GLib.markup_escape_text(part, -1));
    parts.push(`<span foreground="${color}">${GLib.markup_escape_text(category, -1)}</span>`);
    const result = parts.join(' · ');
    print(result);
    return result;
}


/** Update task progress, completion glow and session details in place.
 * Parameters: widgets - retained row actors; agent - current session snapshot.
 * Returns: undefined.
 */
function updateTaskProgress(widgets, agent) {
    print(`widgets=${widgets} agent=${agent}`);
    widgets.agent = agent;
    const fraction = taskProgressValue(agent);
    widgets.fraction = fraction ?? 0;
    widgets.track.visible = fraction !== null;
    widgets.resize();
    if (agent.unread_completion)
        widgets.item.actor.add_style_class_name('ams-agent-unread');
    else
        widgets.item.actor.remove_style_class_name('ams-agent-unread');
    const model = typeof agent.model === 'string' ? agent.model.trim() : '';
    const effort = typeof agent.reasoning_effort === 'string' ? agent.reasoning_effort.trim() : '';
    const category = widgets.compactContext && ({
        __proto__: null,
        feature: 'Feature', bugfix: 'Bugfix', docs: 'Docs', config: 'Config',
        query: 'Question', refactor: 'Refactor', test: 'Testing', other: 'Other',
        performance: 'Performance',
    })[agent.category];
    const modelDetails = [model, effort, category].filter(Boolean).join(' · ');
    if (widgets.modelLabel) {
        if (category) {
            widgets.modelLabel.clutter_text.set_markup(
                taskCategoryModelMarkup(model, effort, String(category).toUpperCase(), taskCategoryColor(agent))
            );
        } else {
            widgets.modelLabel.clutter_text.use_markup = false;
            widgets.modelLabel.text = modelDetails;
        }
        widgets.modelLabel.visible = Boolean(modelDetails);
    }
    widgets.item.accessible_name = [agent.title, modelDetails, agent.workflow?.label]
        .filter(Boolean).join(' · ');
    widgets.badge.text = agentPhaseBadgeText(agent);
    widgets.badge.set_style(`color: ${agentPhaseBadgeColor(agent)};`);
    widgets.badge._amsAgent = agent;
    if (widgets.estimateLabel) {
        widgets.estimateLabel.text = taskEstimateText(agent);
        widgets.estimateLabel.visible = Boolean(widgets.estimateLabel.text);
    }
    if (widgets.contextLabel) {
        const context = sessionContextPresentation(agent, widgets.compactContext);
        widgets.contextLabel.text = context?.text || '';
        widgets.contextLabel.visible = Boolean(context);
        if (context)
            widgets.contextLabel.set_style(`color: ${context.color};`);
    }
    print(undefined);
}


/** Layer a measured fill behind task text without changing its click target.
 * Parameters: item - menu row; row - text container; badge - status label; agent - task snapshot.
 * Returns: retained progress widgets whose geometry updates only while attached to the stage.
 */
function buildTaskProgressLayer(item, row, badge, agent) {
    print(`item=${item} row=${row} badge=${badge} agent=<session>`);
    const stack = new St.Widget({layout_manager: new Clutter.BinLayout(), x_expand: true});
    const track = new St.Widget({style_class: 'ams-task-progress',
        layout_manager: new Clutter.FixedLayout(), x_expand: true, y_expand: true,
        reactive: false});
    const fill = new St.Widget({style_class: 'ams-task-progress-fill', reactive: false});
    track.add_child(fill);
    stack.add_child(track);
    row.x_expand = true;
    stack.add_child(row);
    item.add_child(stack);
    const widgets = {item, track, fill, badge, blocks: [], fraction: 0,
    /** Size attached progress actors without requesting themes during construction or teardown.
     * Parameters: this - retained progress widget group.
     * Returns: undefined.
     */
    resize() {
        print(`this=${this}`);

        if (!track.get_stage()) {
            print(undefined);
            return;
        }
        const width = track.get_width(), height = track.get_height();
        const rects = taskProgressRectangles(this.agent, width);
        fill.visible = track.visible && this.fraction > 0 && !rects.length;
        fill.set_position(0, 0);
        fill.set_size(Math.floor(width * this.fraction), height);
        while (this.blocks.length > rects.length)
            this.blocks.pop().destroy();
        rects.forEach((rect, i) => {
            if (!this.blocks[i]) {
                const block = new St.Widget({style_class: 'ams-task-progress-block', reactive: false});
                track.add_child(block);
                this.blocks.push(block);
            }
            const block = this.blocks[i];
            block.set_position(rect.x, 0);
            block.set_size(rect.width, height);
            block._amsColor = rect.color;
            block._amsAlpha = rect.alpha;
            block._amsActive = rect.active === true;
            block._amsFlashing = false;
            block.set_style(`background-color: rgba(${rect.color}, ${rect.alpha});`);
        });
        print(undefined);
    }};
    track.connect('notify::allocation', () => widgets.resize());
    updateTaskProgress(widgets, agent);
    print(widgets);
    return widgets;
}

export {taskProgressRectangles, sessionContextPresentation, taskPromptExcerpt, taskCategoryColor, taskCategoryModelMarkup, updateTaskProgress, buildTaskProgressLayer};
