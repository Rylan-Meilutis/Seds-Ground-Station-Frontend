import assert from 'node:assert/strict';
import {large} from './phone-width.mjs';

const listSelector = '.gs26-recording-store [data-section-id="recording.store.legacy"][open] > ul';

function measureNames(list, names) {
    const pane = list.closest('.gs26-export-scroll');
    const left = pane.getBoundingClientRect().left + pane.clientLeft;
    const right = left + pane.clientWidth;
    const filenames = names.map(name => {
        const walker = document.createTreeWalker(list, NodeFilter.SHOW_TEXT);
        while (walker.nextNode()) {
            const node = walker.currentNode;
            const start = node.data.indexOf(name);
            if (start === -1) continue;
            const row = node.parentElement.closest('li').getBoundingClientRect();
            const range = document.createRange();
            range.setStart(node, start);
            range.setEnd(node, start + name.length);
            const lines = [...range.getClientRects()].filter(rect => rect.width && rect.height);
            const overflow = Math.max(0, ...lines.flatMap(rect => [
                Math.max(left, row.left) - rect.left,
                rect.right - Math.min(right, row.right),
            ]));
            return {name, lines: lines.length, overflow};
        }
        return {name, lines: 0};
    });
    return {filenames, paneOverflow: pane.scrollWidth - pane.clientWidth};
}

export async function verifyLegacyFilenameFit(page, names, capture) {
    const list = page.locator(listSelector);
    await list.waitFor({state: 'visible'});
    const viewport = page.viewportSize();
    const measurements = [];
    try {
        for (const [width, height] of [[320, 800], [375, 812]]) {
            await page.setViewportSize({width, height});
            const normal = await list.evaluate(el => parseFloat(getComputedStyle(el).fontSize));
            for (const scale of [1, 2]) {
                try {
                    if (scale === 2) await large(page, listSelector, true, 2);
                    await list.evaluate(async el => {
                        await document.fonts.ready;
                        el.scrollIntoView({block: 'center', inline: 'nearest', behavior: 'instant'});
                        el.closest('.gs26-export-scroll').scrollLeft = 0;
                    });
                    const font = await list.evaluate(el => parseFloat(getComputedStyle(el).fontSize));
                    assert(Math.abs(font / normal - scale) < 0.01, 'Legacy list text scale');
                    const frame = {width, scale, ...await list.evaluate(measureNames, names)};
                    measurements.push(frame);
                    if (capture) await capture(frame);
                } finally {
                    if (scale === 2) await large(page, listSelector, false);
                }
            }
        }
    } finally {
        await page.setViewportSize(viewport);
    }
    const failures = measurements.filter(frame => frame.paneOverflow > 1 ||
        frame.filenames.some(file => !file.lines || file.overflow > 1));
    assert.deepEqual(failures, [], 'Keep each complete legacy filename within its row and the Data Export pane');
}
