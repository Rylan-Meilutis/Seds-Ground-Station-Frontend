// Read-only replay at large text, using the archived notebook and the real shell.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import {first} from './fixtures/replay-workspace/archive.mjs';
import {desk} from './fixtures/replay-workspace/peer.mjs';
import {heights, waitFor} from './fixtures/replay-workspace/screens.mjs';
import {large} from './lib/phone-width.mjs';

const out = process.env.GS_UI_ARTIFACTS;
const pin = process.env.GS_UI_REVISION;
assert.match(pin, /^[a-f0-9]{40}$/);
assert.deepEqual(await fs.readdir(out), [], 'Use a new proof directory');
const {chromium} = await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const browser = await chromium.launch({headless: true, executablePath: process.env.CHROME_BINARY});
const button = (scope, name) => scope.getByRole('button', {name, exact: true});
const badgeText = /^replay\s*·\s*read only$/i;
const shell = '.gs26-dashboard-shell';
const cases = [];

async function settle(page) {
    await page.evaluate(async () => {
        await document.fonts.ready;
        await new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done)));
    });
}

// Never changes scroll or focus. A DOM match can be outside a scrollport, or
// behind the fixed shell, even when getBoundingClientRect() has positive area.
function paint(nodes, box) {
    return nodes.map(node => {
        const bounds = {left: 0, top: 0, right: innerWidth, bottom: innerHeight};
        for (let parent = node.parentElement; parent; parent = parent.parentElement) {
            const style = getComputedStyle(parent);
            const r = parent.getBoundingClientRect();
            if (style.overflowX !== 'visible') {
                bounds.left = Math.max(bounds.left, r.left + parent.clientLeft);
                bounds.right = Math.min(bounds.right, r.left + parent.clientLeft + parent.clientWidth);
            }
            if (style.overflowY !== 'visible') {
                bounds.top = Math.max(bounds.top, r.top + parent.clientTop);
                bounds.bottom = Math.min(bounds.bottom, r.top + parent.clientTop + parent.clientHeight);
            }
        }
        const range = document.createRange();
        range.selectNodeContents(node);
        const rects = box ? [node.getBoundingClientRect()] : [...range.getClientRects()];
        const lines = rects.filter(r => r.width > 0 && r.height > 0).map(r => {
            const fits = r.left >= bounds.left - 1 && r.right <= bounds.right + 1 &&
                r.top >= bounds.top - 1 && r.bottom <= bounds.bottom + 1;
            const unobscured = [.04, .5, .96].every(fraction => {
                const hit = document.elementFromPoint(r.left + r.width * fraction, r.top + r.height / 2);
                return hit !== null && (node.contains(hit) ||
                    (getComputedStyle(node).pointerEvents === 'none' && hit === node.parentElement));
            });
            return {left: r.left, top: r.top, right: r.right, bottom: r.bottom, fits, unobscured};
        });
        return {bounds, lines, painted: node.checkVisibility({opacityProperty: true, visibilityProperty: true})
            && lines.length > 0 && lines.every(line => line.fits && line.unobscured)};
    });
}

async function reveal(page, locator) {
    await locator.evaluate(node => node.scrollIntoView({block: 'center', inline: 'nearest', behavior: 'instant'}));
    await settle(page);
}

async function selectOption(page, opener, dialogName, field, choice, apply) {
    await button(page, opener).click();
    const dialog = page.getByRole('dialog', {name: dialogName, exact: true});
    await dialog.getByLabel(field, {exact: true}).selectOption({label: choice});
    await button(dialog, apply).click();
    await dialog.waitFor({state: 'detached'});
}

async function exercise(peer, record) {
    const page = peer.page;
    await peer.open();
    await peer.tab('Replay');
    await page.locator('[data-replay-pick="' + first.id + '"]').click();
    const workspace = page.locator('[data-replay-workspace][data-at-ms]');
    await workspace.waitFor();
    await selectOption(page, 'Choose layout', 'Choose layout', 'Layouts on this device', 'Single view', 'Use layout');
    await selectOption(page, 'Choose view for pane 1', 'Choose view', 'View', 'Sensors', 'Use view');
    const reading = workspace.locator('[data-replay-observations="sensors"] [data-replay-reading-state="recorded"]')
        .filter({has: page.getByText('Shelf depth', {exact: true})}).locator('dd > span');
    const name = workspace.getByText(first.label, {exact: true});
    const close = button(workspace, 'Close replay');
    const scrub = workspace.getByRole('slider', {name: 'Recording time', exact: true});
    const play = button(workspace, 'Play');
    const badge = page.getByText(badgeText);
    await reading.and(page.getByText('17 cm', {exact: true})).waitFor();
    assert.equal(await page.locator('[data-replay-banner]').count(), 1, 'One read-only banner');
    const font = node => node.evaluate(el => parseFloat(getComputedStyle(el).fontSize));
    const normal = [await font(reading), await font(page.locator(shell))];
    await large(page, shell, true, 2);
    await settle(page);
    record.scales = [await font(reading) / normal[0], await font(page.locator(shell)) / normal[1]];
    assert.ok(record.scales.every(scale => Math.abs(scale - 2) <= .015), 'Shell and reading are at 200%');

    async function observe(stage, target, box, takePicture = false) {
        // Sample the badge in the position established by the target. A
        // badge locator focus/click/scroll here would erase the regression.
        const markers = await badge.evaluateAll(paint, false);
        const targetPaint = await target.evaluateAll(paint, box);
        const at = await workspace.getAttribute('data-at-ms');
        const timelineAt = await workspace.locator('[data-r1-at-ms]').getAttribute('data-r1-at-ms');
        const expectedAt = stage === 'reading-start' ? first.start_ms : first.end_ms;
        const ok = markers.filter(m => m.painted).length === 1;
        const reachable = targetPaint.length === 1 && targetPaint[0].painted;
        const paused = await workspace.getAttribute('data-playing') === 'false';
        record.positions.push({stage, markers, target: targetPaint, at, timelineAt, paused});
        if (!ok) record.failures.push(stage + ': expected one completely painted read-only badge');
        if (!reachable) record.failures.push(stage + ': requested target is clipped or covered');
        if (!paused || at !== String(expectedAt) || timelineAt !== at) record.failures.push(stage + ': paused recording time changed');
        if (takePicture) {
            const file = record.theme + '-' + record.width + '-2x-' + stage + '.png';
            await page.screenshot({path: path.join(out, file), animations: 'disabled'});
            record.frames.push(file);
        }
    }

    await reveal(page, reading);
    await observe('reading-start', reading, false, true);
    await reveal(page, scrub);
    await scrub.focus();
    await page.keyboard.press('End');
    await waitFor(async () => await workspace.getAttribute('data-at-ms') === String(first.end_ms), 'End seeks to the saved end');
    await reading.and(page.getByText('27 cm', {exact: true})).waitFor();
    assert.ok(await scrub.evaluate(el => el === document.activeElement), 'The timeline retains keyboard focus');
    await settle(page);
    await observe('seek-end', scrub, true, true);
    await reveal(page, play);
    await observe('transport', play, true, true);
    await reveal(page, reading);
    await observe('reading-end', reading, false, true);
    await reveal(page, name);
    await observe('recording-name', name, false);
    await reveal(page, close);
    await observe('close-control', close, true);
    await close.click();
    await workspace.waitFor({state: 'detached'});
    assert.equal(await page.locator('[data-r1-scrubber]').count(), 0, 'Close retires the saved timeline');
    const remaining = await badge.evaluateAll(paint, false);
    assert.ok(!remaining.some(m => m.painted), 'Closing playback retires its painted read-only marker');
    record.closed = true;
}

try {
    for (const width of [430, 1280, 320]) {
        for (const theme of ['light', 'dark']) {
            const record = {width, height: heights[width], theme, positions: [], frames: [], failures: [], errors: [], closed: false};
            cases.push(record);
            let peer;
            try {
                peer = await desk(browser, {width, height: record.height, theme});
                await exercise(peer, record);
            } catch (error) {
                record.errors.push(String(error.message).slice(0, 650));
            } finally {
                if (peer) {
                    try { await peer.close(); } catch (error) { record.errors.push(String(error.message).slice(0, 650)); }
                    record.transport = {violations: [...peer.state.violations], pageErrors: peer.state.pageErrors};
                }
            }
            record.pass = !record.errors.length && !record.failures.length && record.closed;
            console.log(record.pass ? 'PASS' : 'FAIL', width, theme, [...record.failures, ...record.errors].join(' | '));
        }
    }
} finally {
    await browser.close();
    await fs.writeFile(path.join(out, 'banner.json'), JSON.stringify({pin, cases}, null, 2) + '\n', {flag: 'wx'});
}
if (cases.length !== 6 || cases.some(c => !c.pass)) process.exitCode = 1;
