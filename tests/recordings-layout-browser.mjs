// Real Data Export page and the station responses invented for saved-report review.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import {cases, openReports, responses} from './fixtures/report-layout/desk.mjs';
import {large} from './lib/phone-width.mjs';
import {auditText} from './lib/text-audit.mjs';

import {checklistExportGeometry} from './lib/recordings-control-fit.mjs';

const {chromium} = await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const bundle = path.resolve(process.env.GS_UI_BUNDLE || 'target/dx/groundstation_frontend/debug/web/public');
const output = process.env.GS_UI_ARTIFACTS;
const evidence = [];
const baseline = process.argv.includes('--capture-before');
if (baseline) assert(output, '--capture-before needs GS_UI_ARTIFACTS');
const browser = await chromium.launch({headless: true, executablePath: process.env.CHROME_BINARY});

async function before(first, second) {
    const next = await second.elementHandle();
    assert(next);
    try {
        assert(await first.evaluate((element, following) =>
            Boolean(element.compareDocumentPosition(following) & Node.DOCUMENT_POSITION_FOLLOWING), next));
    } finally {
        await next.dispose();
    }
}

async function measure(page, selector, name, theme) {
    const region = page.locator(selector);
    const widths = name === 'checklist-exports' ? [320, 375, 430, 768, 1280] : [320, 430, 1280];
    for (const width of widths) {
        await page.setViewportSize({width, height: ({375: 812, 430: 932, 768: 1024})[width] ?? 800});
        for (const scale of [1, 2]) {
            if (scale === 2) await large(page, selector, true, scale);
            try {
                await region.evaluate(element => element.scrollIntoView({block: 'start', behavior: 'instant'}));
                await page.evaluate(async () => {
                    await document.fonts.ready;
                    await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
                });
                const geometry = await region.evaluate(element => {
                    const box = element.getBoundingClientRect();
                    const buttons = element.matches('button') ? [element] : [...element.querySelectorAll('button')];
                    const clipped = buttons.filter(button => {
                        if (!button.getClientRects().length) return false;
                        const range = document.createRange();
                        range.selectNodeContents(button);
                        const bounds = button.getBoundingClientRect();
                        return [...range.getClientRects()].some(rect => rect.width > 0 && (
                            rect.left < bounds.left - 1 || rect.right > bounds.right + 1 ||
                            rect.top < bounds.top - 1 || rect.bottom > bounds.bottom + 1
                        ));
                    });
                    return {left: box.left, right: box.right, clipped: clipped.map(b => b.innerText)};
                });
                const frame = [name, theme, width, scale * 100].join('-');
                const text = await page.evaluate(auditText, {root: selector});
                const checklist = name === 'checklist-exports' ? await checklistExportGeometry(region) : [];
                evidence.push({frame, width, ...geometry, ...text, checklist});
                if (!baseline) {
                    assert(geometry.left >= -1 && geometry.right <= width + 1, frame);
                    assert.deepEqual(checklist.filter(item => !item.fits), [], frame);
                    assert.deepEqual(geometry.clipped, [], frame);
                    assert.deepEqual(text, {walls: [], overlaps: []}, frame);
                }
                if (output) await page.screenshot({path: path.join(output, frame + '.png'), animations: 'disabled'});
            } finally {
                if (scale === 2) await large(page, selector, false);
            }
        }
    }
}

try {
    if (output) await fs.mkdir(output, {recursive: true});
    for (const theme of ['light', 'dark']) {
        const previewReply = structuredClone(responses['/api/recordings/report']);
        const desk = await openReports(browser, bundle, theme, {responses: {'/api/recordings/report': previewReply}});
        try {
            const {page} = desk;
            const pane = await desk.tab('data-export');
            const selection = pane + (baseline ? ' .gs26-recording-export-buttons' : ' section[aria-label="Recording selection"]');
            const studio = page.locator(pane + ' .gs26-recording-preview');
            const picker = page.getByRole('button', {name: 'Recording to download', exact: true});
            const full = page.getByRole('button', {name: 'Download full recording CSV', exact: true});
            await page.locator(selection).waitFor();
            await page.locator(pane + ' .gs26-capture').first().waitFor();
            assert.equal(await picker.getAttribute('data-recording-picked'), '');
            assert(await full.isDisabled());
            assert(await page.getByRole('button', {name: 'Replay selected recording', exact: true}).isDisabled());
            assert.equal(await studio.count(), 0);
            assert.equal(await full.locator('xpath=..').locator('#recording-picker-export').count(), 1);
            const reports = baseline ? '[data-burn-reports]' : '[data-saved-reports-link]';
            for (const section of [reports, '[data-fire-archive]', '.gs26-recording-store']) {
                const list = page.locator(pane + ' ' + section);
                assert.equal(await list.count(), 1);
                if (!baseline) await before(picker, list);
            }
            if (!baseline) {
                assert.equal(await page.locator(pane + ' [data-burn-reports]').count(), 0);
                assert.equal(await page.getByRole('region', {name:'Burn reports'}).getByRole('button', {name:'Open reports'}).count(), 1);
                assert.equal(desk.log.reads['/api/burn_reports'] || 0, 0);
            }
            const other = baseline ? page.locator(pane) : page.getByRole('region', {name: 'Other exports', exact: true});
            for (const label of ['Recovery history', 'Checklists']) {
                assert.equal(await other.getByRole('heading', {name: label, exact: true}).count(), 1);
            }
            const checklist = other.getByRole('heading', {name: 'Checklists', exact: true}).locator('xpath=..');
            await checklist.evaluate(el => el.setAttribute('data-measure-checklist-exports', ''));
            await measure(page, pane + ' [data-measure-checklist-exports]', 'checklist-exports', theme);
            if (output) {
                const title = page.locator(pane).getByRole('heading', {name: 'Data Export', exact: true});
                for (const width of [320, 430, 1280]) {
                    await page.setViewportSize({width, height: width === 430 ? 932 : 800});
                    await title.evaluate(element => element.scrollIntoView({block: 'start', behavior: 'instant'}));
                    await page.screenshot({path: path.join(output, 'recordings-page-' + theme + '-' + width + '.png'), animations: 'disabled'});
                }
            }
            await measure(page, selection, 'recording-choice-empty', theme);

            const record = cases.records.find(row => row.case === 'accepted');
            await picker.click();
            const dialog = page.getByRole('dialog', {name: 'Choose a recording'});
            await dialog.getByRole('searchbox').fill(record.label);
            await dialog.locator('[data-recording-id="' + record.captureId + '"]').click();
            await dialog.waitFor({state: 'hidden'});
            await studio.waitFor();
            assert.equal(await picker.getAttribute('data-recording-picked'), record.captureId);
            assert(await full.isEnabled());
            const format = studio.getByRole('combobox', {name: 'File format', exact: true});
            const submit = studio.getByRole('button', {name: 'Export selected data', exact: true});
            const load = studio.getByRole('button', {name: 'Load / refresh graphs', exact: true});
            assert(await submit.isDisabled());
            await before(picker, load);
            await before(load, format);
            if (!baseline) {
                await before(format, studio.getByRole('heading', {name: '3. Download', exact: true}));
                await before(submit, studio.getByRole('region', {name: 'Portable replay'}));
                await before(studio, page.getByRole('region', {name: 'SD files and diagnostics'}));
            }
            await measure(page, selection, 'recording-choice-selected', theme);

            const read = page.waitForRequest(req => new URL(req.url()).pathname === '/api/recordings/report');
            await load.click();
            const request = JSON.parse(new URL((await read).url()).searchParams.get('request'));
            assert.equal(request.recording, record.captureId);
            assert.equal(request.format, 'preview');
            await page.getByText(/Archive catalogue count/).first().waitFor();
            if (!baseline) {
                assert(await studio.getByText('Recording: ' + record.label, {exact:true}).isVisible());
                assert.equal(await studio.getByText('Recording: ' + record.captureId, {exact:true}).count(), 0);
                assert(await studio.getByText('No numeric samples to plot.', {exact:true}).isVisible());
                assert.equal(await studio.getByRole('img', {name:'Recorded channel example-count'}).count(), 0);
            }
            await format.selectOption('xlsx');
            assert.equal(await format.inputValue(), 'xlsx');
            assert(await submit.isEnabled());
            await submit.evaluate(button => button.setAttribute('data-recording-export-probe', ''));
            const download = baseline ? '[data-recording-export-probe]' : '[role="group"][aria-label="Download selected data"]';
            await measure(page, pane + ' ' + download, 'recording-download', theme);
            if (!baseline) {
                // Refresh the same synthetic recording after the ordinary screenshot sequence.
                const channel = previewReply.body.channels[0];
                const time = previewReply.body.start_ms;
                previewReply.body.recorded_rows = 2;
                previewReply.body.channels = [
                    {...channel, count: 1, points: [[time, null]]},
                    {...channel, key: 'shelf-count', label: 'Shelf count', count: 1, finite_count: 1, points: [[time + 500, 0]]},
                ];
                await load.click();
                await studio.getByText('Shelf count', {exact: true}).waitFor();
                assert.equal(await studio.getByText('No numeric samples to plot.', {exact: true}).count(), 1);
                assert.equal(await studio.getByRole('img', {name: 'Recorded channel example-count'}).count(), 0);
                const zeroPlot = studio.getByRole('img', {name: 'Recorded channel shelf-count', exact: true});
                assert(await zeroPlot.isVisible());
                const dot = zeroPlot.locator('path[stroke-linecap="round"]');
                assert.match(await dot.getAttribute('d'), /M [\d.]+ [\d.]+ h0/);
            }
            assert.deepEqual(desk.log.writes, []);
            assert.deepEqual(desk.log.socketWrites, []);
            assert.deepEqual(desk.log.foreign, []);
            assert.deepEqual(desk.log.errors, []);
        } finally {
            await desk.close();
        }
    }
} finally {
    await browser.close();
    if (output) await fs.writeFile(path.join(output, 'measurements.json'), JSON.stringify(evidence, null, 2) + '\n');
}
console.log(baseline ? 'Captured baseline recording layout' : 'PASS recording selection, export format and download layout');
