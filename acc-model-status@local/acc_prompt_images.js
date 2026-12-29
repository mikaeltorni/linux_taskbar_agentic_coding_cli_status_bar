/* acc_prompt_images.js - Prompt text and clickable images shared by the Super overlay and the tile preview.
 *
 * Sibling module of extension.js (acc-model-status@local).
 */

import Cogl from 'gi://Cogl';
import GdkPixbuf from 'gi://GdkPixbuf';
import Gio from 'gi://Gio';
import Pango from 'gi://Pango';
import St from 'gi://St';
import {print} from './acc_trace.js';

const PROMPT_IMAGE_MAX_HEIGHT = 200;
const PROMPT_IMAGES_PER_ROW = 3;
const PROMPT_IMAGE_GAP = 8;
// Card padding, border and scrollbar room.
const PROMPT_CARD_INSET = 50;


/** Open one prompt image in the desktop's default viewer.
 * Parameters: file - image Gio.File.
 * Returns: undefined.
 */
function openPromptImage(file) {
    print('file=[redacted]');
    Gio.AppInfo.launch_default_for_uri_async(file.get_uri(), global.create_app_launch_context(0, -1), null,
        (_source, result) => {
            try {
                Gio.AppInfo.launch_default_for_uri_finish(result);
            } catch (error) {
                logError(error, 'ACC could not open a prompt image');
            }
        });
    print(undefined);
}


/** Decode a scaled picture without blocking the Shell and paint it on its button.
 * Parameters: button - thumbnail; file - image file; width, height - physical pixel size.
 * Returns: undefined.
 */
function paintPromptImage(button, file, width, height) {
    print(`button=${button} file=[redacted] width=${width} height=${height}`);
    let alive = true;
    button.connect('destroy', () => {
        alive = false;
    });
    file.read_async(0, null, (_file, opened) => {
        try {
            const stream = file.read_finish(opened);
            GdkPixbuf.Pixbuf.new_from_stream_at_scale_async(stream, width, height, false, null, (_source, decoded) => {
                try {
                    const pixels = GdkPixbuf.Pixbuf.new_from_stream_finish(decoded);
                    if (!alive)
                        return;
                    const content = St.ImageContent.new_with_preferred_size(width, height);
                    content.set_bytes(pixels.read_pixel_bytes(),
                        pixels.get_has_alpha() ? Cogl.PixelFormat.RGBA_8888 : Cogl.PixelFormat.RGB_888,
                        width, height, pixels.get_rowstride());
                    button.set_content(content);
                } catch (error) {
                    logError(error, 'ACC could not decode a prompt image');
                }
            });
        } catch (error) {
            logError(error, 'ACC could not read a prompt image');
        }
    });
    print(undefined);
}


/** Build one clickable thumbnail or expanded preview image.
 * Parameters: path - image file; maxWidth - pixel width limit; options - optional {maxHeight, expanded}.
 * Returns: St.Button, or null when the file is missing or not an image.
 */
function buildPromptImage(path, maxWidth, options = {}) {
    print(`path=[redacted] maxWidth=${maxWidth} expanded=${Boolean(options?.expanded)} maxHeight=${options?.maxHeight ?? PROMPT_IMAGE_MAX_HEIGHT}`);
    let button = null;
    const [format, width, height] = GdkPixbuf.Pixbuf.get_file_info(path);
    if (format && width > 0 && height > 0) {
        const expanded = Boolean(options?.expanded);
        const maxHeight = options?.maxHeight ?? PROMPT_IMAGE_MAX_HEIGHT;
        const factor = St.ThemeContext.get_for_stage(global.stage).scale_factor;
        const scale = expanded
            ? Math.min(maxWidth / width, maxHeight / height)
            : Math.min(1, maxWidth / width, maxHeight / height) * factor;
        const shownWidth = Math.max(1, Math.round(width * scale));
        const shownHeight = Math.max(1, Math.round(height * scale));
        const file = Gio.File.new_for_path(path);
        button = new St.Button({
            style_class: 'ams-prompt-image', width: shownWidth, height: shownHeight,
            reactive: true, can_focus: false, accessible_name: 'Open prompt image',
        });
        button.connect('clicked', () => openPromptImage(file));
        paintPromptImage(button, file, shownWidth, shownHeight);
    }
    print(`button=${button}`);
    return button;
}


/** Lay out one prompt's thumbnails in rows.
 * Parameters: body - prompt container; paths - image files; width - card width; options - optional {maxHeight, expanded}.
 * Returns: undefined.
 */
function addPromptImages(body, paths, width, options = {}) {
    print(`body=${body} paths=${paths.length} width=${width} expanded=${Boolean(options?.expanded)}`);
    const expanded = Boolean(options?.expanded);
    const perRow = expanded ? 1 : Math.min(paths.length, PROMPT_IMAGES_PER_ROW);
    const maxWidth = Math.max(1, Math.floor((width - PROMPT_CARD_INSET - PROMPT_IMAGE_GAP * (perRow - 1)) / perRow));
    const images = paths.map(path => buildPromptImage(path, maxWidth, options)).filter(Boolean);
    for (let start = 0; start < images.length; start += perRow) {
        const row = new St.BoxLayout({style_class: 'ams-prompt-image-row'});
        for (const image of images.slice(start, start + perRow))
            row.add_child(image);
        body.add_child(row);
    }
    print(undefined);
}


/** Build the first and latest prompts with their images, and skipped prompts' images between them.
 * Parameters: excerpt - prompts, images and skipped count; width - card width; options - optional {maxHeight, expanded}.
 * Returns: St.BoxLayout content.
 */
function buildPromptBody(excerpt, width, options = {}) {
    print(`excerpt=[redacted] width=${width} expanded=${Boolean(options?.expanded)}`);
    const body = new St.BoxLayout({vertical: true});
    const addPrompt = (text, images) => {
        print(`text=[redacted] images=${images.length}`);
        const label = new St.Label({text});
        label.clutter_text.line_wrap = true;
        label.clutter_text.line_wrap_mode = Pango.WrapMode.WORD_CHAR;
        label.clutter_text.ellipsize = Pango.EllipsizeMode.NONE;
        body.add_child(label);
        if (images.length)
            addPromptImages(body, images, width, options);
        print(undefined);
    };
    addPrompt(excerpt.first, excerpt.firstImages);
    if (excerpt.latest !== null) {
        body.add_child(new St.Label({
            text: excerpt.skipped ? `... ${excerpt.skipped} ...` : '...',
            style_class: 'ams-task-hover-prompt-separator',
        }));
        if (excerpt.skippedImages.length)
            addPromptImages(body, excerpt.skippedImages, width, options);
        addPrompt(excerpt.latest, excerpt.latestImages);
    }
    print(`body=${body}`);
    return body;
}

export {buildPromptBody};
