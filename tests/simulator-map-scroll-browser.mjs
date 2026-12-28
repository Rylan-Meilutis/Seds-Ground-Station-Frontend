// The Simulator's map preview must move as one rigid block when the page scrolls it partly
// off the top: the picture keeps its size and framing, and the drawn prediction and the map
// controls stay where they are on the picture. Synthetic, read-only fixture; nothing is sent.
// Run from the app checkout with GS_UI_BUNDLE pointing to a built dashboard. GS_UI_ARTIFACTS
// enables captures.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';

import {archive} from './fixtures/simulator-places/reader.mjs';

const {chromium} = await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const bundle =
    path.resolve(process.env.GS_UI_BUNDLE || 'target/dx/groundstation_frontend/debug/web/public');
const out = process.env.GS_UI_ARTIFACTS;
const viewports = [[430, 640], [1280, 560]];
const frame = () => new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done)));

// Every box relative to the picture, in CSS pixels, plus the picture's own size.
async function layout(preview) {
    return preview.evaluate(root => {
        const surface = root.querySelector('.gs26-place-surface');
        const s = surface.getBoundingClientRect();
        const rel = el => {
            const r = el.getBoundingClientRect();
            return {x: r.left - s.left, y: r.top - s.top, w: r.width, h: r.height};
        };
        const parts = {svg: surface.querySelector('svg')};
        for (const part of ['path', 'area', 'spot'])
            parts[part] = surface.querySelector('[data-preview-' + part + ']');
        parts.controls = root.querySelector('[role=group][aria-label="Map controls"]');
        parts.distances = root.querySelector('[data-preview-distances]');
        return {
            top: s.top,
            width: s.width,
            height: s.height,
            parts: Object.fromEntries(Object.entries(parts).map(([k, el]) => [k, el && rel(el)]))
        };
    });
}

function same(a, b, label) {
    const near = (x, y) => Math.abs(x - y) <= 1;
    assert(near(a.width, b.width) && near(a.height, b.height),
           `${label}: the picture changed size from ${a.width}x${a.height} to ${b.width}x${b.height}`);
    for (const [part, box] of Object.entries(a.parts)) {
        const now = b.parts[part];
        assert(box && now, `${label}: ${part} is missing`);
        assert(near(box.x, now.x) && near(box.y, now.y) && near(box.w, now.w) && near(box.h, now.h),
               `${label}: ${part} moved on the picture from ${JSON.stringify(box)} to ${JSON.stringify(now)}`);
    }
}

async function examine(browser, provider, theme) {
    const fixture = await archive(browser, bundle, theme, provider);
    const page = fixture.page;
    try {
        await fixture.open();
        const preview = page.locator('[data-sim-map-preview]');
        await page.locator('[data-sim-open-map]').click();
        await preview.getByRole('img', {name: /^Map preview/}).waitFor();
        await preview.locator('[data-preview-path]').waitFor();
        // The page's own scroller (the dashboard keeps its header outside it), and its top edge:
        // what "off the top" means. Room is added under the page so the picture can scroll that
        // far at any window height; it is test scaffolding, not part of the page.
        const surface = preview.locator('.gs26-place-surface');
        await surface.evaluate(el => {
            let node = el.parentElement;
            while (node && !/(auto|scroll)/.test(getComputedStyle(node).overflowY)) node = node.parentElement;
            node = node || document.scrollingElement;
            node.dataset.testScroller = '';
            const room = document.createElement('div');
            room.dataset.testRoom = '';
            room.style.height = '200vh';
            node.append(room);
        });
        const scroller = page.locator('[data-test-scroller]');
        for (const [width, height] of viewports) {
            await page.setViewportSize({width, height});
            const name = state => `${provider}-${theme}-${width}-${state}.png`;
            // Put the picture fully in view, well below the scroller's top, and measure it at rest.
            const settle = async below => {
                await scroller.evaluate((node, below) => {
                    const top = node.getBoundingClientRect().top;
                    const pic = node.querySelector('.gs26-place-surface').getBoundingClientRect();
                    node.scrollTop += pic.top - top - below;
                }, below);
                await page.evaluate(frame);
            };
            await settle(24);
            const edge = await scroller.evaluate(node => node.getBoundingClientRect().top);
            const rest = await layout(preview);
            assert(rest.top > edge && rest.height > 40, `${width}: the picture must start fully in view`);
            if (out) await page.screenshot({path: path.join(out, name('rest')), animations: 'disabled'});
            for (const share of [0.25, 0.5, 0.75]) {
                await settle(-rest.height * share);
                const now = await layout(preview);
                assert(Math.abs(now.top - (edge - rest.height * share)) <= 1,
                       `${width} ${share}: the picture must be ${share * 100}% above the top`);
                if (out) await page.screenshot({path: path.join(out, name('off-top-' + share * 100)),
                                                animations: 'disabled'});
                same(rest, now, `${provider} ${theme} ${width} px with ${share * 100}% scrolled off the top`);
            }
            await settle(24);
            same(rest, await layout(preview), `${provider} ${theme} ${width} px scrolled back`);
        }
        assert.deepEqual(fixture.findings.writes, []);
        assert.deepEqual(fixture.findings.socketWrites, []);
        assert.deepEqual(fixture.findings.foreign, []);
        assert.deepEqual(fixture.findings.errors, []);
        console.log(`PASS ${provider} ${theme}`);
    } catch (error) {
        if (out) await page.screenshot({path: path.join(out, `${provider}-${theme}-failure.png`), animations: 'disabled'});
        throw error;
    } finally {
        await fixture.context.close();
    }
}

if (out) await fs.mkdir(out, {recursive: true});
const browser =
    await chromium.launch({headless: true, executablePath: process.env.CHROME_BINARY || undefined});
try {
    for (const provider of ['station', 'flightforge'])
        for (const theme of ['light', 'dark']) await examine(browser, provider, theme);
} finally {
    await browser.close();
}
