// Exercise the sidebar through the keyboard and wheel against a read-only station.
// GS_UI_BUNDLE=<public> GS_UI_ARTIFACTS=<directory> node tests/sidebar-viewport-focus-browser.mjs
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import {openFixture} from './permission-station.mjs';

const {chromium} = await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const bundle = path.resolve(process.env.GS_UI_BUNDLE);
const out = process.env.GS_UI_ARTIFACTS;
if (out) await fs.mkdir(out, {recursive: true});
const cases = [];
const browser = await chromium.launch({headless: true, executablePath: process.env.CHROME_BINARY || undefined});

async function tabTo(page, label, key = 'Tab') {
    for (let i = 0; i < 60; i++) {
        await page.keyboard.press(key);
        if (await page.evaluate(() => document.activeElement?.getAttribute('aria-label')) === label) return;
    }
    throw new Error(key + ' did not reach ' + label);
}

function measure() {
    const rail = document.getElementById('gs26-sidebar-navigation');
    const nav = rail.querySelector('nav'), warning = nav.querySelector('a[aria-label="Warnings"]');
    const settings = rail.querySelector('footer a'), w = warning.getBoundingClientRect(), n = nav.getBoundingClientRect();
    const bounds = [n.top, Math.min(n.bottom, settings.closest('footer').getBoundingClientRect().top, innerHeight)];
    const hit = el => {
        const r = el.getBoundingClientRect();
        return [[3, 3], [r.width - 3, 3], [3, r.height - 3], [r.width - 3, r.height - 3], [r.width / 2, r.height / 2]]
            .every(([x, y]) => el.contains(document.elementFromPoint(r.left + x, r.top + y)));
    };
    const style = getComputedStyle(warning);
    const ring = Math.max(0, parseFloat(style.outlineOffset) + parseFloat(style.outlineWidth));
    return {
        height: innerHeight, dpr: devicePixelRatio, navTop: bounds[0], navBottom: bounds[1], navLeft: n.left,
        top: w.top, rowHeight: w.height, visible: Math.max(0, Math.min(w.bottom, bounds[1]) - Math.max(w.top, bounds[0])),
        scroll: nav.scrollTop, warningHit: hit(warning), settingsHit: hit(settings),
        warningFocused: warning.matches(':focus-visible'), focus: document.activeElement?.getAttribute('aria-label'),
        outlineVisible: style.outlineStyle !== 'none' && w.top - ring >= bounds[0] - .5 && w.bottom + ring <= bounds[1] + .5,
        page: nav.querySelector('[aria-current=page]')?.getAttribute('aria-label')
    };
}

async function scenario(id, viewport, tab, scale, run) {
    const context = {newContext: options => browser.newContext({...options, deviceScaleFactor: scale})};
    const fixture = await openFixture(context, bundle, {role: 'viewer', theme: 'dark', viewport, tab});
    const entry = {id, steps: []};
    cases.push(entry);
    const {page, state} = fixture;
    async function record(name) {
        await page.evaluate(() => new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r))));
        const row = await page.evaluate(measure);
        entry.steps.push({name, ...row});
        if (out) await page.screenshot({path: path.join(out, id + '-' + name + '.png'), animations: 'disabled'});
        return row;
    }
    try {
        await run(page, record);
    } catch (e) {
        entry.failure = e.message;
    } finally {
        await fixture.close();
        entry.traffic = [state.writes, state.socketWrites, state.external, state.errors];
        assert.deepEqual(entry.traffic, [[], [], [], []]);
    }
}

function checkFocus(row) {
    assert.equal(row.warningFocused, true, 'Warnings retained keyboard focus');
    assert.equal(row.visible, row.rowHeight, 'visible height of focused Warnings');
    assert.equal(row.warningHit && row.outlineVisible, true, 'whole link and keyboard outline above Settings');
    assert.equal(row.settingsHit, true, 'Settings retains its own hit area');
}

try {
    for (const scale of [1, 1.7]) {
        const width = 1515;
        await scenario('desktop-' + scale, {width, height: 813}, 'checklists', scale, async (page, record) => {
            const resize = height => page.setViewportSize({width, height: Math.round(height)});
            const a = await record('initial');
            // Adjust the viewport, never the scroll position, to reproduce the initial half-row.
            const foldHeight = Math.round(a.height + a.top + a.rowHeight / 2 - a.navBottom);
            await resize(foldHeight);
            const fold = await record('fold');
            assert(fold.visible > 0 && fold.visible < fold.rowHeight && fold.settingsHit && fold.scroll === 0);
            await page.mouse.move(fold.navLeft + 30, fold.navBottom - 5);
            await page.mouse.wheel(0, 100);
            await page.waitForFunction(() => document.querySelector('#gs26-sidebar-navigation nav').scrollTop > 0);
            const revealed = await record('wheel');
            assert(revealed.warningHit && revealed.settingsHit && revealed.visible === revealed.rowHeight);
            await page.mouse.wheel(0, -1500);
            await page.waitForFunction(() => document.querySelector('#gs26-sidebar-navigation nav').scrollTop === 0);
            await tabTo(page, 'Warnings');
            checkFocus(await record('tab'));
            await tabTo(page, 'Settings');
            await tabTo(page, 'Warnings', 'Shift+Tab');
            const before = await record('reverse-tab');
            checkFocus(before);
            const short = Math.round(foldHeight + before.top + before.rowHeight / 2 - before.navBottom);
            await resize(short);
            const partial = await record('resize');
            await resize(short - 65);
            const hidden = await record('resize-shorter');
            await tabTo(page, 'Settings');
            const settings = await record('settings');
            assert.equal(settings.focus, 'Settings');
            assert.equal(settings.settingsHit, true);
            assert.equal(settings.page, before.page);
            await tabTo(page, 'Warnings', 'Shift+Tab');
            checkFocus(await record('return'));
            checkFocus(partial);
            checkFocus(hidden);
        });
    }
    await scenario('phone', {width: 430, height: 600}, 'warnings', 1, async (page, record) => {
        await tabTo(page, 'Show navigation sidebar');
        await page.keyboard.press('Enter');
        await page.waitForFunction(() => document.activeElement?.getAttribute('aria-label') === 'Warnings');
        const opened = await record('open-current');
        await page.keyboard.press('Escape');
        await page.waitForFunction(() => document.activeElement?.matches('.gs26-mobile-sidebar-toggle'));
        checkFocus(opened);
    });
} finally {
    await browser.close();
    if (out) await fs.writeFile(path.join(out, 'sidebar-focus.json'), JSON.stringify(cases, null, 2) + '\n');
}
const failures = cases.filter(c => c.failure).map(c => c.id + ' ' + c.failure);
assert.deepEqual(failures, []);
console.log(cases.length + ' sidebar keyboard and viewport scenarios passed');
