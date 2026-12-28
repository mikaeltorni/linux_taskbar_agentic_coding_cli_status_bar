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

import {taskProgressRectangles} from './acc_workflow.js';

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
        const owned = rects.some(rect => rect.owner);
        if (this.owned !== owned && (owned || this.owned))
            row.set_style(owned ? 'padding-bottom: 15px;' : '');
        this.owned = owned;
        fill.visible = track.visible && this.fraction > 0 && !rects.length;
        fill.set_position(0, 0);
        fill.set_size(Math.floor(width * this.fraction), height);
        while (this.blocks.length > rects.length)
            this.blocks.pop().destroy();
        rects.forEach((rect, i) => {
            if (!this.blocks[i]) {
                const block = new St.Widget({style_class: 'ams-task-progress-block', reactive: false,
                    layout_manager: new Clutter.FixedLayout()});
                track.add_child(block);
                this.blocks.push(block);
            }
            const block = this.blocks[i];
            block.set_position(rect.x, 0);
            block.set_size(rect.width, height);
            if (rect.owner) {
                if (!block._amsOwner) {
                    block._amsOwner = new St.Label({reactive: false,
                        style: 'font-size: 10px; font-family: monospace; font-weight: bold; color: white; background-color: #19212c;'});
                    block.add_child(block._amsOwner);
                }
                const label = block._amsOwner;
                label.text = rect.owner;
                const span = Math.min(rect.width, rect.owner.length * 7 + 2);
                label.set_size(span, 14);
                label.set_position(Math.floor((rect.width - span) / 2), Math.max(0, height - 14));
            } else if (block._amsOwner) {
                block._amsOwner.destroy();
                block._amsOwner = null;
            }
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
