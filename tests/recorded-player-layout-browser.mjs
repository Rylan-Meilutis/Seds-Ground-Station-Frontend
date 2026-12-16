import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import {attach, modes} from './lib/recorded-player-layout-fixture.mjs';
import {large} from './lib/phone-width.mjs';

const {chromium} = await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const evidence = process.env.EVIDENCE_DIR;
const browser = await chromium.launch({
    executablePath: process.env.CHROME_BINARY, headless: true, args: ['--disable-webgl']
});
const rows = [];
const captions = [['short', 'Lobby B'], ['long', 'Library shelf and reading room recording']];
const viewports = [[320,800], [320,568], [375,812], [375,667], [430,932], [768,900], [900,900], [1280,800]];

function observePlayer() {
    const title = document.querySelector('.replay-title') || document.querySelector('.label');
    const source = document.querySelector('.label .source');
    const time = document.querySelector('.time');
    const buttons = [...document.querySelectorAll('.controls button')];
    const viewer = document.querySelector('gs-vehicle-viewer');
    const canvas = viewer.querySelector('canvas').getBoundingClientRect();
    const noteElement = document.querySelector('.gs-vehicle-reference-note');
    const note = noteElement.getBoundingClientRect();
    const viewerButtons = [...viewer.querySelectorAll('button')].map(b => b.getBoundingClientRect());
    const controls = document.querySelector('.controls').getBoundingClientRect();

    function glyphs(element) {
        const node = element.firstChild;
        const rects = [];
        const range = document.createRange();
        for (let i = 0; i < node.length; ++i) {
            if (/\s/.test(node.data[i])) continue;
            range.setStart(node, i);
            range.setEnd(node, i + 1);
            rects.push(range.getBoundingClientRect());
        }
        return rects;
    }
    function overlaps(a, b) {
        return Math.min(a.right, b.right) - Math.max(a.left, b.left) > 1 &&
            Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top) > 1;
    }
    const pastSides = rect => rect.left < -0.5 || rect.right > document.documentElement.clientWidth + 0.5;
    const titleGlyphs = glyphs(title), sourceGlyphs = glyphs(source), timeGlyphs = glyphs(time);
    const buttonBoxes = buttons.map(b => b.getBoundingClientRect());
    return {
        title: title.firstChild.data, caption: source.textContent, clock: time.textContent,
        fonts: [title, source, time, noteElement, ...buttons].map(e => parseFloat(getComputedStyle(e).fontSize)),
        titleOnButtons: titleGlyphs.filter(g => buttonBoxes.some(b => overlaps(g, b))).length,
        sourceOnClockText: sourceGlyphs.filter(g => timeGlyphs.some(t => overlaps(g, t))).length,
        sourceOnClockBox: sourceGlyphs.filter(g => overlaps(g, time.getBoundingClientRect())).length,
        outsideHorizontally: [...titleGlyphs, ...sourceGlyphs, ...timeGlyphs, ...glyphs(noteElement), ...buttonBoxes].filter(pastSides).length,
        singleOriginalNote: noteElement === viewer.status && document.querySelectorAll('.gs-vehicle-reference-note').length === 1,
        noteAboveCanvas: note.bottom <= canvas.top + 0.5,
        noteHeight: note.height, noteWidth: note.width,
        scrollRange: Math.max(0,document.scrollingElement.scrollHeight - innerHeight),
        canvasTop: canvas.top, canvasArea: canvas.width * canvas.height,
        viewerWidth: viewer.clientWidth, viewerHeight: viewer.clientHeight,
        horizontalOverflow: Math.max(document.body.scrollWidth, document.documentElement.scrollWidth) - innerWidth,
        cameraTargets: buttons.every((b, i) => {
            const r = buttonBoxes[i];
            return r.width >= 44 && r.height >= 44 &&
                document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2) === b;
        }),
        noteClearance: note.top - controls.bottom,
        noteOnViewerButtons: glyphs(noteElement).filter(g => viewerButtons.some(b => overlaps(g, b))).length,
        canvasWidth: canvas.width, canvasHeight: canvas.height
    };
}

try {
    if (evidence) await fs.mkdir(evidence, {recursive: true});
    for (const scheme of ['light', 'dark']) {
        for (const [label, caption] of captions) {
            const page = await browser.newPage({colorScheme: scheme, serviceWorkers: 'block', viewport: {width: 320, height: 800}});
            const fixture = await attach(page, {...modes.monitor, caption});
            await fixture.visit();
            const nested = page.frameLocator('#recorded-scene');
            await nested.locator('.time').filter({hasText: /Paused/}).waitFor();
            await nested.locator('gs-vehicle-viewer[data-loaded=true] canvas').waitFor();
            const frame = page.frames().find(f => new URL(f.url()).pathname === '/api/media-assets/recorded-vehicle');
            for (const [width,height] of viewports) {
                // The proposed change addresses the narrow player; the short public caption also checks desktop.
                if (label === 'long' && width > 900) continue;
                await page.setViewportSize({width, height});
                let normalFonts;
                for (const scale of [1, 2]) {
                    if (scale === 2) {
                        await large(page, 'body', true, 2);
                        await large(frame, 'body', true, 2);
                    }
                    await frame.evaluate(() => new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r))));
                    await frame.evaluate(() => window.scrollTo(0,0));
                    const data = await frame.evaluate(observePlayer);
                    assert.equal(await nested.getByRole('note').filter({hasText:'Compatibility preview'}).count(),1);
                    assert(data.singleOriginalNote, 'the live renderer note remains the only accessible copy');
                    assert.equal(data.caption, caption);
                    assert.equal(data.title, 'RECORDED FLIGHT · REPLAY');
                    assert.match(data.clock, /Paused/);
                    if (scale === 1) normalFonts = data.fonts;
                    if (scale === 2) data.fonts.forEach((size, i) => assert(Math.abs(size / normalFonts[i] - 2) < .005));
                    const failures = [];
                    for (const name of ['titleOnButtons', 'sourceOnClockText', 'sourceOnClockBox', 'outsideHorizontally'])
                        if (data[name]) failures.push(name);
                    if (data.horizontalOverflow > 1) failures.push('horizontalOverflow');
                    if ((scale === 1 || (width >= 430 && height >= 900)) && data.scrollRange > 1) failures.push('unnecessaryScroll');
                    if (!data.cameraTargets) failures.push('cameraTargets');
                    if (width <= 900 && data.noteClearance < 6) failures.push('referenceNoteOnControls');
                    if (data.canvasWidth < width-20 || data.canvasHeight < 240 || data.canvasHeight > height+1) failures.push('canvasArea');
                    if (Math.abs(data.canvasWidth - data.viewerWidth) > 1 || Math.abs(data.canvasHeight - data.viewerHeight) > 1) failures.push('canvasMapping');
                    if (width <= 900 && !data.noteAboveCanvas) failures.push('noteOnCanvas');
                    if (data.noteOnViewerButtons) failures.push('noteOnViewerButtons');
                    const focusOrder = [];
                    await nested.locator('[data-camera=follow]').focus();
                    for (const key of [null, 'Tab', 'Tab', 'Shift+Tab']) {
                        if (key) await page.keyboard.press(key);
                        focusOrder.push(await frame.evaluate(() => document.activeElement?.dataset.camera));
                    }
                    assert.deepEqual(focusOrder, ['follow', 'overview', 'reset', 'overview']);
                    await frame.evaluate(() => document.activeElement?.blur());
                    const reach = await frame.evaluate(() => {
                        const names = ['.label .source', '.time', '.gs-vehicle-reference-note', '.replay-title, .label'];
                        const reachable = names.map(selector => {
                            const e = selector === '.replay-title, .label' ? document.querySelector('.replay-title') || document.querySelector('.label') : document.querySelector(selector);
                            e.scrollIntoView({block:'center'});
                            const b = e.getBoundingClientRect();
                            return b.top >= -.5 && b.bottom <= innerHeight+.5;
                        });
                        const targets = [...document.querySelectorAll('button')].map(b => {
                            b.scrollIntoView({block:'center'});
                            const r = b.getBoundingClientRect();
                            const hit = document.elementFromPoint(r.left+r.width/2,r.top+r.height/2);
                            return {width:r.width,height:r.height,onTop:b.contains(hit)};
                        });
                        window.scrollTo(0,0);
                        return {reachable,targets};
                    });
                    if (reach.reachable.some(v => !v)) failures.push('unreachableText');
                    if (reach.targets.length !== 7 || reach.targets.some(t => t.width < 44 || t.height < 44 || !t.onTop)) failures.push('unreachableTarget');

                    // Scroll with a real wheel over the page heading, away from the viewer's camera gestures.
                    let wheelOffset = 0;
                    if (data.scrollRange > 1) {
                        const bounds = await page.locator('#recorded-scene').boundingBox();
                        await page.mouse.move(bounds.x+12,bounds.y+12);
                        await page.mouse.wheel(0,data.scrollRange+height);
                        try {await frame.waitForFunction(() => window.scrollY >= document.scrollingElement.scrollHeight-innerHeight-1, null, {timeout:1000});}
                        catch {failures.push('wheelReach');}
                        wheelOffset = await frame.evaluate(() => window.scrollY);
                        await frame.evaluate(() => window.scrollTo(0,0));
                    }
                    await frame.evaluate(() => {
                        const e = document.querySelector('gs-vehicle-viewer canvas');
                        e.scrollIntoView({block:'center'});
                    });
                    // The renderer redraws asynchronously after a resize. Wait for actual
                    // wire pixels of the only mesh in this fixture before taking evidence.
                    await frame.waitForFunction(() => {
                        const canvas = document.querySelector('gs-vehicle-viewer canvas');
                        const pixels = canvas.getContext('2d').getImageData(0, 0, canvas.width, canvas.height).data;
                        let wirePixels = 0;
                        for (let i = 0; i < pixels.length; i += 4) {
                            if (pixels[i] > 55 && pixels[i + 2] > pixels[i] + 35 && pixels[i + 3] > 80 && ++wirePixels >= 20) return true;
                        }
                        return false;
                    }, null, {timeout: 6000});
                    const wire = await frame.evaluate(() => {
                        const viewer = document.querySelector('gs-vehicle-viewer');
                        const canvas = viewer.querySelector('canvas');
                        const bounds = canvas.getBoundingClientRect();
                        const overlays = [...document.querySelectorAll('button, [role=note], .time, .label .source, .replay-title')].map(e => e.getBoundingClientRect());
                        const pixels = canvas.getContext('2d').getImageData(0, 0, canvas.width, canvas.height).data;
                        let total = 0, visible = 0;
                        for (let i = 0; i < pixels.length; i += 4) {
                            if (pixels[i] <= 55 || pixels[i + 2] <= pixels[i] + 35 || pixels[i + 3] <= 80) continue;
                            const x = bounds.left + (i / 4 % canvas.width + .5) * bounds.width / canvas.width;
                            const y = bounds.top + (Math.floor(i / 4 / canvas.width) + .5) * bounds.height / canvas.height;
                            total++;
                            if (!overlays.some(r => x >= r.left && x < r.right && y >= r.top && y < r.bottom)) visible++;
                        }
                        return {total, visible};
                    });
                    if (wire.visible !== wire.total) failures.push('triangleCovered');
                    rows.push({label, scheme, width, height, scale, ...data, reach, wheelOffset, focusOrder, wire, failures});
                    if (evidence && scheme === 'light' && (
                        (label === 'long' && scale === 2 && [[320,568],[320,800],[375,667],[430,932]].some(([w,h]) => width===w && height===h)) ||
                        (label === 'short' && (width === 430 || width === 1280) && scale === 1))) {
                        const name=label+'-'+width+'x'+height+'-'+scale+'x';
                        await frame.evaluate(() => window.scrollTo(0,0));
                        await page.screenshot({path:path.join(evidence,name+'-top.png'),animations:'disabled'});
                        if (data.scrollRange > 1) {
                            await frame.evaluate(() => window.scrollTo(0,document.scrollingElement.scrollHeight));
                            await page.screenshot({path:path.join(evidence,name+'-bottom.png'),animations:'disabled'});
                        }
                    }
                    await frame.evaluate(() => window.scrollTo(0,0));
                    if (scale === 2) {
                        await large(page, 'body', false);
                        await large(frame, 'body', false);
                    }
                }
            }
            fixture.isolated();
            await page.close();
        }
    }
} finally {
    await browser.close();
    if (evidence) await fs.writeFile(path.join(evidence, 'layout.json'), JSON.stringify(rows, null, 2) + '\n');
}
assert.equal(rows.length, 60);
const failures = rows.filter(r => r.failures.length);
for (const row of failures)
    console.error(row.label, row.scheme, row.width, row.height, row.scale, row.failures.join(', '));
assert.equal(failures.length, 0, 'populated player layout');
console.log(rows.length + ' populated player layouts passed');
