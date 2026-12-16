// Exercise the empty recording filter and one synthetic library chart in the sealed app.
import assert from 'node:assert/strict';
import {openDesk} from './fixtures/time-axis/station.mjs';
import {capture, launch, navigate, openStation, readJson} from './lib/generic-settings-station.mjs';

const failures = [];

function record(frame, measurements, passed) {
    console.log(JSON.stringify({...frame, ...measurements, passed}));
    if (!passed) failures.push({...frame, ...measurements});
}

function searchWidth(input) {
    // Intrinsic sizing uses Chromium's actual search field decoration, padding and placeholder font.
    if (!CSS.supports('field-sizing', 'content')) throw new Error('Cannot measure the native search field');
    const probe = input.cloneNode(false);
    probe.removeAttribute('id');
    probe.setAttribute('aria-hidden', 'true');
    probe.tabIndex = -1;
    for (const [name, value] of Object.entries({
        position: 'absolute', visibility: 'hidden', 'field-sizing': 'content',
        width: 'auto', 'min-width': '0', 'max-width': 'none'
    })) probe.style.setProperty(name, value, 'important');
    input.after(probe);
    try {
        return {prompt: input.placeholder, available: input.getBoundingClientRect().width,
            required: probe.getBoundingClientRect().width};
    } finally { probe.remove(); }
}

function legendContrast(row) {
    // Composite translucent legend surfaces over their painted ancestors before comparing text.
    const canvas = document.createElement('canvas');
    canvas.width = canvas.height = 1;
    const ctx = canvas.getContext('2d', {willReadFrequently: true});
    const fill = color => { ctx.fillStyle = color; ctx.fillRect(0, 0, 1, 1); };
    const rgb = () => [...ctx.getImageData(0, 0, 1, 1).data].slice(0, 3);
    const surfaces = [];
    for (let el = row; el; el = el.parentElement) surfaces.push(getComputedStyle(el).backgroundColor);
    fill('white');
    for (const surface of surfaces.reverse()) fill(surface);
    const background = rgb();
    fill(getComputedStyle(row).color);
    const foreground = rgb();
    function luminance(channels) {
        const [r, g, b] = channels.map(value => {
            const s = value / 255;
            return s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
        });
        return 0.2126 * r + 0.7152 * g + 0.0722 * b;
    }
    const a = luminance(foreground), b = luminance(background);
    return {foreground, background, ratio: (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05)};
}

async function checkSearch(browser, theme) {
    const desk = await openStation(browser, {theme, reply: async (_, route) => {
        if (route === '/api/recordings') return {json: []};
        if (route === '/api/recordings/store') return {json: {groups: []}};
        if (route === '/api/recordings/flights') return {json: {flights: []}};
        return null;
    }});
    try {
        const {page} = desk;
        const hasRecordings = await page.getByRole('link', {name: 'Recordings', exact: true}).count();
        await navigate(page, hasRecordings ? 'Recordings' : 'Data Export');
        await page.getByRole('button', {name: 'Recording to download', exact: true}).click();
        const dialog = page.getByRole('dialog', {name: 'Choose a recording'});
        const input = dialog.getByRole('searchbox', {name: 'Search recordings', exact: true});
        await input.waitFor();
        await dialog.getByText('No saved recordings.', {exact: true}).waitFor();
        assert.equal(await input.inputValue(), '');
        await capture(page, 'dialog.gs26-recording-picker', 'empty-search', theme, input, undefined, async frame => {
            const measured = await input.evaluate(searchWidth);
            record(frame, measured, measured.prompt.trim().length > 0 && measured.required <= measured.available + 1);
        }, [1, 2]);
        desk.assertIsolated();
        assert.deepEqual(desk.puts, []);
    } finally { await desk.close(); }
}

async function checkLegend(browser, theme) {
    const desk = await openDesk(browser, process.env.GS_UI_BUNDLE, theme);
    try {
        const {page} = desk;
        await desk.tab('Data');
        await page.getByRole('button', {name: 'Library copies', exact: true}).click();
        desk.samples();
        const plot = page.locator('[data-time-plot]').filter({has: page.locator('canvas')}).first();
        const legend = plot.getByText('Copies on shelf', {exact: true}).filter({has: page.locator('svg > line')});
        await legend.waitFor();
        await plot.evaluate(el => el.setAttribute('data-library-legend-test', ''));
        await capture(page, '[data-library-legend-test]', 'series-legend', theme, legend, undefined, async frame => {
            const measured = await legend.evaluate(legendContrast);
            record(frame, measured, measured.ratio >= 4.5);
        }, [1, 2]);
        await desk.tab('Connection Status');
        await page.getByRole('button', {name: 'More network diagnostics'}).click();
        const entry = page.getByRole('button', {name: 'Full screen', exact: true})
            .and(page.locator('button:not([data-time-fullscreen])')).first();
        await checkEntry(page, entry, 'connection-entry', theme);
        assert.deepEqual(desk.writes, []);
        assert.deepEqual(desk.errors, []);
    } finally { await desk.close(); }
}

// Inspect the focused button itself. A descendant-only text audit skips its direct label.
function buttonTextBounds(button) {
    const box = button.getBoundingClientRect();
    const style = getComputedStyle(button);
    const inside = {
        left: box.left + parseFloat(style.borderLeftWidth) + parseFloat(style.paddingLeft),
        right: box.right - parseFloat(style.borderRightWidth) - parseFloat(style.paddingRight),
        top: box.top + parseFloat(style.borderTopWidth) + parseFloat(style.paddingTop),
        bottom: box.bottom - parseFloat(style.borderBottomWidth) - parseFloat(style.paddingBottom),
    };
    const range = document.createRange();
    range.selectNodeContents(button);
    const lines = [...range.getClientRects()].filter(r => r.width && r.height);
    const overlapping = lines.some((line, i) => i > 0 && lines[i - 1].bottom > line.top + 1);
    const fits = lines.length > 0 && lines.every(r => r.left >= inside.left - 1 && r.right <= inside.right + 1
        && r.top >= inside.top - 1 && r.bottom <= inside.bottom + 1);
    return {fits, overlapping, height: box.height, lines: lines.map(r => [r.top - box.top, r.bottom - box.top])};
}

async function checkEntry(page, button, state, theme) {
    await button.waitFor();
    await button.evaluate(el => el.setAttribute('data-entry-readability-test', ''));
    await button.focus();
    await capture(page, '[data-entry-readability-test]', state, theme, button, undefined, async frame => {
        const measured = await button.evaluate(buttonTextBounds);
        record(frame, measured, measured.fits && !measured.overlapping && measured.height >= 44);
    }, [1, 2]);
}

async function checkNetwork(browser, theme) {
    const layout = await readJson('docs/api-examples/layout.full.json');
    const desk = await openStation(browser, {theme, reply: async (_, route) =>
        route === '/api/layout' ? {json: layout} : null});
    try {
        const {page} = desk;
        await navigate(page, layout.branding.tab_labels['network-topology'] || 'Network Topology');
        const entry = page.getByRole('button', {name: 'Full screen', exact: true}).first();
        await checkEntry(page, entry, 'network-entry', theme);
        desk.assertIsolated();
        assert.deepEqual(desk.puts, []);
    } finally { await desk.close(); }
}

const browser = await launch();
try {
    for (const theme of ['light', 'dark']) {
        await checkSearch(browser, theme);
        await checkLegend(browser, theme);
        await checkNetwork(browser, theme);
    }
} finally { await browser.close(); }
assert.deepEqual(failures, [], 'Recording search, chart legend and fullscreen controls must be readable in every captured frame');
