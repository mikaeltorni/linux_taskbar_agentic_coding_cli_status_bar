/* acc_separators.js - Cairo-drawn workspace and monitor separator actors for the panel strip.
 *
 * Sibling module of extension.js (acc-model-status@local): GNOME Shell loads
 * extension.js as the entry, which imports this module. Declarations keep
 * their original form; public names are re-exported at the bottom.
 */

import {attachHarborStatus, harborCountText, formatHarborEstimate} from './harbor.js';
import Cairo from 'cairo';
import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import GObject from 'gi://GObject';
import Meta from 'gi://Meta';
import Pango from 'gi://Pango';
import Shell from 'gi://Shell';
import St from 'gi://St';

import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as BoxPointer from 'resource:///org/gnome/shell/ui/boxpointer.js';
import * as PanelMenu from 'resource:///org/gnome/shell/ui/panelMenu.js';
import * as PopupMenu from 'resource:///org/gnome/shell/ui/popupMenu.js';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';

/**
 * Paint a dashed grey line across the separator's allocated content width.
 * Parameters: area - DrawingArea being repainted at the current menu width.
 * Returns: undefined after releasing its Cairo context.
 */
function paintMonitorSeparator(area) {
    const [width] = area.get_surface_size();
    const context = area.get_context();
    context.setSourceRGBA(0.63, 0.63, 0.63, 0.55);
    context.setLineWidth(1);
    context.setDash([6, 4], 0);
    context.moveTo(0, 0.5);
    context.lineTo(width, 0.5);
    context.stroke();
    context.$dispose();
}


/**
 * Build a compact dashed separator with the standard line's side margins.
 * Parameters: none.
 * Returns: a noninteractive native separator with a full-width dashed drawing.
 */
function buildMonitorSeparator() {
    const separator = new PopupMenu.PopupSeparatorMenuItem();
    separator.actor.add_style_class_name('ams-monitor-separator');
    for (const child of separator.get_children()) {
        if (child.has_style_class_name('popup-separator-menu-item-separator'))
            child.destroy();
    }
    const area = new St.DrawingArea({
        style_class: 'popup-separator-menu-item-separator ams-monitor-dashes',
        x_expand: true,
        y_align: Clutter.ActorAlign.CENTER,
    });
    area.connect('repaint', paintMonitorSeparator);
    separator.add_child(area);
    return separator;
}


/**
 * Draw larger round grey workspace dots through the full allocated panel height.
 * Parameters: area - divider DrawingArea with its current allocated size.
 * Returns: undefined after releasing the Cairo drawing context.
 */
function paintPanelWorkspaceSeparator(area) {
    const [width, height] = area.get_surface_size();
    const context = area.get_context();
    context.setSourceRGBA(0.63, 0.63, 0.63, 0.55);
    context.setLineWidth(2);
    context.setLineCap(Cairo.LineCap.ROUND);
    // GJS requires positive dash lengths; round caps turn this tiny dash into a dot.
    context.setDash([0.01, 5.99], 0);
    context.moveTo(width / 2, 0);
    context.lineTo(width / 2, height);
    context.stroke();
    context.$dispose();
}


/**
 * Build an inert full-height dotted separator between workspace progress groups.
 * Parameters: none.
 * Returns: a full-height DrawingArea with no label or added interaction.
 */
function buildPanelWorkspaceSeparator() {
    const area = new St.DrawingArea({
        style_class: 'ams-panel-workspace-divider',
        width: 6,
        reactive: false,
        y_expand: true,
        y_align: Clutter.ActorAlign.FILL,
    });
    area.connect('repaint', paintPanelWorkspaceSeparator);
    return area;
}


/**
 * Paint a solid one-pixel teal line through the centered half of the monitor boundary.
 * Parameters: area - monitor divider with its current allocated panel size.
 * Returns: undefined after releasing the Cairo context.
 */
function paintPanelMonitorSeparator(area) {
    const [width, height] = area.get_surface_size();
    const context = area.get_context();
    context.setSourceRGBA(0, 1, 230 / 255, 0.8);
    context.setLineWidth(1);
    context.moveTo(width / 2, height / 4);
    context.lineTo(width / 2, height * 3 / 4);
    context.stroke();
    context.$dispose();
}


/**
 * Build a centered half-height teal monitor boundary with twice the normal bar gap.
 * Parameters: none.
 * Returns: an inert DrawingArea stretching through the allocated panel height.
 */
function buildPanelMonitorSeparator() {
    const area = new St.DrawingArea({
        style_class: 'ams-panel-monitor-divider',
        // The two adjacent six-pixel gaps double the spacing around this line.
        width: 1,
        reactive: false,
        y_expand: true,
        y_align: Clutter.ActorAlign.FILL,
    });
    area.connect('repaint', paintPanelMonitorSeparator);
    return area;
}



export {paintMonitorSeparator, buildMonitorSeparator, paintPanelWorkspaceSeparator, buildPanelWorkspaceSeparator, paintPanelMonitorSeparator, buildPanelMonitorSeparator};
