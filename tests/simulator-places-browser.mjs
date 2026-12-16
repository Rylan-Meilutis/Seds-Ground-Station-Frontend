// Exercise the installed station dashboard with a local catalog. All HTTP and WebSocket traffic is
// intercepted. Run from the app checkout with GS_UI_BUNDLE pointing to a built dashboard. GS_UI_ARTIFACTS
// enables captures.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';

import {archive} from './fixtures/simulator-places/reader.mjs';
import {large, measure} from './lib/phone-width.mjs';
import {auditText} from './lib/text-audit.mjs';

const {chromium} = await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const bundle =
    path.resolve(process.env.GS_UI_BUNDLE || 'target/dx/groundstation_frontend/debug/web/public');
const out = process.env.GS_UI_ARTIFACTS;
const viewports = [[320, 800], [375, 812], [430, 932], [1280, 800]];

async function examine(browser, phase, provider, theme, subset) {
    let fixture;
    const cases = [];
    let failure;
    const prefix = [phase, provider, theme, subset].join('-');
    const nameFor = (state, width, scale) => [prefix, state, width, scale * 100].join('-');
    async function sampleFonts(page, selector) {
        return page.locator(selector).evaluateHandle(root => [root, ...root.querySelectorAll('*')]
            .filter(el => el.getClientRects().length && (el.matches('input,select,textarea') ||
                [...el.childNodes].some(n => n.nodeType === Node.TEXT_NODE && n.textContent.trim())))
            .map(el => ({el, initial: parseFloat(getComputedStyle(el).fontSize)}))
            .filter(item => item.initial > 0));
    }
    async function renderedScale(sample, expected) {
        const result = await sample.evaluate(items => {
            const sizes = items.filter(({el}) => el.isConnected).map(({el, initial}) => ({
                initial, current: parseFloat(getComputedStyle(el).fontSize)
            }));
            const ratios = sizes.map(({initial, current}) => current / initial);
            return {sampled: items.length, measured: sizes.length, min: Math.min(...ratios),
                    max: Math.max(...ratios), example: sizes[0]};
        });
        assert(result.measured > 0 && result.measured === result.sampled, 'The text sample changed during capture');
        assert(Math.abs(result.min - expected) < 0.005 && Math.abs(result.max - expected) < 0.005,
               `Expected ${expected}× text; measured ${JSON.stringify(result)}`);
        return result;
    }
    async function capture(selector, focus, state) {
        const page = fixture.page;
        const widths = subset === 'matrix' ? viewports : [viewports.at(-1)];
        for (const [width, height] of widths) {
            await page.setViewportSize({width, height});
            for (const scale of subset === 'matrix' ? [1, 2] : [1]) {
                const sample = await sampleFonts(page, selector);
                try {
                    if (scale !== 1) await large(page, selector, true, scale);
                    // Align the component's heading or trigger. Tall panels remain naturally scrollable.
                    await focus.evaluate(
                        el => el.scrollIntoView({block: 'start', inline: 'nearest', behavior: 'instant'}));
                    await page.evaluate(
                        () =>
                            new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done))));
                    const fontScale = await renderedScale(sample, scale);
                    const file = nameFor(state, width, scale) + '.png';
                    if (out)
                        await page.screenshot({path: path.join(out, file), animations: 'disabled'});
                    const box = await measure(page, selector),
                          text = await page.evaluate(auditText, {root: selector});
                    const image = await focus.boundingBox();
                    assert(
                        image && image.x < width && image.x + image.width > 0 && image.y < height &&
                            image.y + image.height > 0,
                        `${file}: target outside view`);
                    cases.push({file, box, text, fontScale});
                } finally {
                    await sample.dispose();
                    if (scale !== 1)
                        await large(page, selector, false);
                }
            }
        }
        await page.setViewportSize({width: 1280, height: 800});
    }
    async function stable(click) {
        const page = fixture.page, url = page.url();
        const visits = [];
        const audit = f => {
            if (f === page.mainFrame())
                visits.push(f.url());
        };
        page.on('framenavigated', audit);
        try {
            await click();
            assert.equal(page.url(), url);
            assert.deepEqual(visits, []);
        } finally {
            page.off('framenavigated', audit);
        }
    }
    async function checkWeather(page) {
        await page.getByRole('link', {name: 'Settings', exact: true}).click();
        const scopes = page.getByRole('navigation', {name: 'Settings scope'});
        await scopes.getByRole('button', {name: 'Ground Station', exact: true}).click();
        const sections = page.getByRole('navigation', {name: 'Ground Station settings sections'});
        await sections.getByRole('button', {name: 'Weather', exact: true}).click();
        const selector = provider === 'station' ? '[data-sim-weather-settings]' : 'section[aria-label="Simulator availability"]';
        const heading = page.locator(selector).getByRole('heading', {name: provider === 'station' ? 'Weather sources' : 'FlightForge', exact: true});
        await heading.waitFor();
        await capture(selector, heading, 'weather-settings');
        const extras = page.locator('[data-open-place],[data-place-picker],[data-sim-open-map]');
        assert.equal(await extras.count(), 0, 'The weather settings page must contain only settings');
    }
    try {
        fixture = await archive(browser, bundle, theme, provider);
        const page = fixture.page;
        const section = await fixture.open();
        if (subset === 'settings') {
            await checkWeather(page);
        } else if (phase === 'before') {
            assert.equal(
                await page.locator('[data-place-picker],[data-open-place],[data-sim-map-preview]').count(),
                0);
            if (provider === 'station') {
                const opener = page.locator('[data-sim-open-map]');
                await opener.waitFor();
                const mapSection = 'section:has(> [data-sim-open-map])';
                await capture(mapSection, page.locator(mapSection), 'map-closed');
                // The location picker was not present. Record the actual form when the branch includes it.
                const form = page.locator('[data-flight-sim]');
                if (await form.count())
                    await capture('[data-flight-sim]', form, 'form');
                else
                    await capture(
                        '[data-simulator-page]', page.locator('[data-simulator-page] > header').first(),
                        'form-location');
            } else {
                const selected = 'section[aria-label="Simulator availability"]';
                await capture(selected, section, 'provider-card');
                const form = page.locator('[data-flight-sim]');
                if (await form.count()) await capture('[data-flight-sim]', form, 'form');
            }
        } else {
            {
                const opener = page.locator('[data-sim-open-map]');
                const preview = page.locator('[data-sim-map-preview]');
                await stable(async () => {
                    await opener.click();
                    await preview.waitFor();
                });
                assert(await section.isVisible());
                const picture = preview.getByRole('img', {name: /^Map preview/});
                await picture.waitFor();
                await capture('[data-sim-map-preview]', preview, 'map-open');
                const layers = preview.locator('[data-preview-layers]');
                await layers.waitFor();
                const toggleSelector =
                    'input[type=checkbox],button[aria-pressed],[role=checkbox][aria-checked],[role=switch][aria-checked]';
                const control = preview.locator(toggleSelector).first();
                async function showLayers() {
                    if (!await control.isVisible())
                        await stable(async () => {
                            await layers.click();
                            await control.waitFor();
                        });
                }
                await showLayers();
                await capture('[data-sim-map-preview]', layers, 'layers');
                async function checked() {
                    return control.evaluate(
                        el => el.matches('input') ? el.checked :
                                                    (el.getAttribute('aria-pressed') ??
                                                     el.getAttribute('aria-checked')) === 'true');
                }
                async function waitChecked(expected) {
                    await page.waitForFunction(({selector, expected}) => {
                        const el =
                            document.querySelector('[data-sim-map-preview]')?.querySelector(selector);
                        if (!el)
                            return false;
                        const state = el.matches('input') ?
                            el.checked :
                            (el.getAttribute('aria-pressed') ?? el.getAttribute('aria-checked')) === 'true';
                        return state === expected;
                    }, {selector: toggleSelector, expected});
                }
                const initial = await checked();
                await stable(async () => {
                    await control.click();
                    await waitChecked(!initial);
                });
                await fixture.open();
                await opener.waitFor();
                await preview.waitFor({timeout: 4500}).catch(() => {
                    throw Error('Map preview did not remain expanded after reload');
                });
                await control.waitFor({timeout: 4500}).catch(() => {
                    throw Error('Layer choices did not remain expanded after reload');
                });
                assert(await preview.isVisible(), 'Map preview remained open after reload');
                assert(await control.isVisible(), 'Layers remained open after reload');
                assert.equal(await checked(), !initial, 'Reader layer selection persisted across reload');
                await stable(async () => {
                    await control.click();
                    await waitChecked(initial);
                    await opener.click();
                    await preview.waitFor({state: 'hidden'});
                });
                fixture.emptyArchive(true);
                await fixture.open();
                await stable(async () => {
                    await opener.click();
                    await preview.getByText('No map positions available.', {exact: true}).waitFor();
                });
                assert.equal(await picture.count(), 0, 'An empty archive must clear the previous picture');
                await capture('[data-sim-map-preview]', preview, 'empty-map');
                await stable(async () => {
                    await opener.click();
                    await preview.waitFor({state: 'hidden'});
                });
                if (provider === 'flightforge') {
                    const release = fixture.holdArchive();
                    try {
                        await stable(async () => {
                            await opener.click();
                            await preview.getByRole('status').waitFor();
                        });
                        await capture('[data-sim-map-preview]', preview, 'archive-loading');
                        fixture.archiveResponse('denied');
                    } finally {
                        release();
                    }
                    await preview.getByRole('alert').waitFor();
                    assert.match(await preview.getByRole('alert').innerText(), /archive is unavailable/i);
                    await capture('[data-sim-map-preview]', preview, 'archive-denied');
                    await stable(async () => {
                        await opener.click();
                        await preview.waitFor({state: 'hidden'});
                    });
                    fixture.archiveResponse('failed');
                    await stable(async () => {
                        await opener.click();
                        await preview.getByRole('alert').waitFor();
                    });
                    assert.match(await preview.getByRole('alert').innerText(), /503/);
                    await capture('[data-sim-map-preview]', preview, 'archive-failed');
                    await stable(async () => {
                        await opener.click();
                        await preview.waitFor({state: 'hidden'});
                    });
                    fixture.archiveResponse('ok');
                }
            }
            const open = page.locator(
                provider === 'station' ? '[data-flight-sim] [data-open-place]' : '[data-open-place]');
            await open.first().waitFor();
            assert.equal(await page.locator('[data-open-place]').count(), 1,
                         'Exactly one personal place book entry must appear on the selected provider page');
            const picker = page.locator('[data-place-picker]');
            await stable(async () => {
                await open.click();
                await picker.waitFor();
            });
            for (const name of ['Latitude', 'Longitude', 'Place name', 'Find saved place'])
                assert(await picker.getByLabel(name, {exact: true}).isVisible(), name);
            for (const name of ['Use station GPS', 'Use current pad', 'Save place'])
                assert(await picker.getByRole('button', {name, exact: true}).isVisible(), name);
            assert(await picker.locator('[data-place-grid]').isVisible());
            await capture('[data-place-picker]', picker, 'place-picker');
            await capture(
                '[data-place-picker]', picker.getByRole('button', {name: 'Save place', exact: true}),
                'place-actions');
            if (subset === 'matrix') {
                // Exercise only the browser's personal place book. Use the same fictional bookmark as the
                // archive.
                const title = 'Archive reading room A';
                await picker.getByLabel('Latitude', {exact: true}).fill('1');
                await picker.getByLabel('Longitude', {exact: true}).fill('1');
                await picker.getByLabel('Place name', {exact: true}).fill(title);
                await stable(async () => {
                    await picker.getByRole('button', {name: 'Save place', exact: true}).click();
                    await picker.getByRole('button', {name: title, exact: true}).waitFor();
                });
                async function checkAccount(id, present) {
                    await fixture.open(id);
                    if (present) {
                        await picker.waitFor();
                        assert(
                            await picker.isVisible(), 'Place book remained open for the returning reader');
                    } else if (!await picker.isVisible()) {
                        await stable(async () => {
                            await open.click();
                            await picker.waitFor();
                        });
                    }
                    const search = picker.getByLabel('Find saved place', {exact: true});
                    await search.fill('reading room');
                    if (present)
                        await picker.getByRole('button', {name: title, exact: true}).waitFor();
                    else {
                        await picker.getByText('No matching places.', {exact: true}).waitFor();
                        assert.equal(
                            await picker.getByRole('button', {name: title, exact: true}).count(), 0);
                    }
                }
                await checkAccount(0, true);
                await checkAccount(1, false);
                await checkAccount(0, true);

                await checkWeather(page);
            }
        }
        assert.deepEqual(fixture.findings.writes, []);
        assert.deepEqual(fixture.findings.foreign, []);
        assert.deepEqual(fixture.findings.socketWrites, []);
        assert.deepEqual(fixture.findings.errors, []);
        if (phase === 'after') {
            const clipped = cases.filter(
                entry => entry.box.doc > 1 || entry.box.out.length || entry.text.overlaps.length);
            assert.deepEqual(
                clipped.map(entry => ({
                                file: entry.file,
                                doc: entry.box.doc,
                                overflow: entry.box.out,
                                overlap: entry.text.overlaps
                            })),
                [], 'Horizontal overflow, clipped text or overlapping controls');
        }
        console.log(`PASS ${prefix} ${cases.length} viewport cases`);
    } catch (error) {
        failure = String(error);
        if (fixture) {
            if (out)
                await fixture.page.screenshot(
                    {path: path.join(out, prefix + '-failure.png'), animations: 'disabled'});
            console.error(JSON.stringify(fixture.findings));
        }
        throw new Error(prefix + ' failed: ' + failure, {cause: error});
    } finally {
        if (out)
            await fs.writeFile(
                path.join(out, prefix + '.json'),
                JSON.stringify(
                    {phase, provider, theme, cases, failure, network: fixture?.findings}, null, 2));
        if (fixture)
            await fixture.context.close();
    }
}

const [phase = 'after', selectedProvider, selectedTheme, subset = 'matrix'] = process.argv.slice(2);
assert(['before', 'after'].includes(phase));
assert(['matrix', 'smoke', 'settings'].includes(subset));
const providers = selectedProvider ? [selectedProvider] : ['station', 'flightforge'];
const themes = selectedTheme ? [selectedTheme] : ['light', 'dark'];
assert(providers.every(p => ['station', 'flightforge'].includes(p)));
assert(themes.every(t => ['light', 'dark'].includes(t)));
if (out)
    await fs.mkdir(out, {recursive: true});
const browser =
    await chromium.launch({headless: true, executablePath: process.env.CHROME_BINARY || undefined});
try {
    for (const provider of providers)
        for (const theme of themes) await examine(browser, phase, provider, theme, subset);
} finally {
    await browser.close();
}
