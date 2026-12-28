import {print} from './acc_trace.js';

/**
 * Lay out measured phase and action blocks with the terminal overlay's palette.
 * Parameters: agent - published agent status; width - available progress pixels.
 * Returns: positioned and colored rectangles for the workflow track.
 */
function taskProgressRectangles(agent, width) {
    print(`agent=<session> width=${width}`);
    const phases = ['Investigate', 'Plan', 'Establish worktree', 'Write code', 'Write documentation'];
    const palette = ['151, 196, 111', '92, 168, 255', '174, 129, 255', '55, 211, 190', '238, 171, 87'];
    const statuses = ['complete', 'in_progress', 'pending', 'skipped'];
    const segments = agent?.workflow?.segments;
    if (!Array.isArray(segments) || !segments.length || !Number.isFinite(width) || width < 1 ||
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
    let reserve = 0;
    segments.forEach((segment, i) => {
        const x = Math.floor(usable * i / count) + inset;
        const right = Math.floor(usable * (i + 1) / count) + inset;
        // Every step keeps its phase color in every status; only the active
        // step flashes toward white, never to another hue.
        const color = palette[phases.indexOf(segment.phase)];
        const owner = segment.status === 'in_progress' && typeof segment.owner === 'string' &&
            /^(A1|S[1-9]\d*)$/.test(segment.owner) ? segment.owner : '';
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
            const label = active ? owner : '';
            if (end > start || label) {
                const rect = {x: x + start + gap * part, width: end - start, color, alpha, active};
                if (label) {
                    rect.owner = label;
                    reserve += label.length * 7 + 4;
                }
                rects.push(rect);
            }
        });
        inset += gaps[i] || 0;
    });
    // Keep the relative step positions while reserving space for each active ID.
    if (reserve) {
        const scale = Math.max(0, 1 - reserve / width);
        let offset = 0;
        for (const rect of rects) {
            const start = Math.round(rect.x * scale + offset);
            if (rect.owner)
                offset += (rect.owner.length * 7 + 4) * Math.min(1, width / reserve);
            rect.width = Math.round((rect.x + rect.width) * scale + offset) - start;
            rect.x = start;
        }
    }
    print(JSON.stringify(rects));
    return rects;
}


export {taskProgressRectangles};
