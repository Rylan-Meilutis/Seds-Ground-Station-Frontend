// Run from the scratch fixture directory against a sealed public/ directory. See PLAN.md.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import fs from 'node:fs/promises';
import path from 'node:path';
import {capture, hash, index, launch, navigate, openDesk, paper} from './fixture.mjs';

const {GS_UI_ARTIFACTS:out, GS_UI_BUNDLE:bundle, GS_UI_REVISION:revision} = process.env;
assert(out && bundle && /^[a-f0-9]{40}$/.test(revision), 'Supply a fresh output directory, public bundle and pinned revision');
const seal = path.dirname(path.resolve(bundle));
for (const name of ['revision','complete']) assert.equal((await fs.readFile(path.join(seal,name),'utf8')).trim(),revision);
await fs.mkdir(out,{recursive:true});
assert.deepEqual(await fs.readdir(out), [], 'Use an empty destination for each run');
const checks = [], frames = [], traffic = [];
const group = '[data-station-select-group]';
const checklist = 'main[aria-label="Shared checklists"]';
const panel = '.gs26-settings [aria-label="File details"]';
const row = (page, id) => page.locator('[data-station-select-id="' + id + '"]');
async function check(name, task) {
    try { await task(); checks.push({name,pass:true}); }
    catch (error) { checks.push({name,pass:false,error:error.message.split('\n').slice(0,3).join(' ')}); }
}
// Include the shared hover brightness in the sRGB values actually painted.
function selectedContrast(button) {
    const style = getComputedStyle(button);
    const brightness = style.filter === 'none' ? 1 : Number(/^brightness\(([\d.]+)\)$/.exec(style.filter)?.[1]);
    function luminance(color) {
        const rgb = /^rgb\((\d+), (\d+), (\d+)\)$/.exec(color);
        if (!rgb) return NaN;
        const [r,g,b] = rgb.slice(1).map(channel => {
            const s = Math.min(255, Number(channel) * brightness) / 255;
            return s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
        });
        return 0.2126*r + 0.7152*g + 0.0722*b;
    }
    const bg = luminance(style.backgroundColor);
    return [button, ...button.querySelectorAll('span, small')].map(part => {
        const fg = luminance(getComputedStyle(part).color);
        return (Math.max(bg,fg)+0.05) / (Math.min(bg,fg)+0.05);
    });
}
function checklistCaptions(buttons) {
    return buttons.map(button => {
        const bounds = button.getBoundingClientRect();
        const walker = document.createTreeWalker(button, NodeFilter.SHOW_TEXT);
        const words = [];
        while (walker.nextNode()) {
            const node = walker.currentNode;
            for (const match of node.textContent.matchAll(/\S+/g)) {
                const range = document.createRange();
                range.setStart(node,match.index);
                range.setEnd(node,match.index + match[0].length);
                const rects = [...range.getClientRects()].filter(r => r.width > 0 && r.height > 0);
                const lines = new Set(rects.map(r => Math.round(r.top))).size;
                const inside = rects.every(r => r.left >= bounds.left - 1 && r.right <= bounds.right + 1 &&
                    r.top >= bounds.top - 1 && r.bottom <= bounds.bottom + 1);
                words.push({word:match[0],lines,inside});
            }
        }
        return words;
    });
}
async function shot(page, selector, name, theme) {
    const region = page.locator(selector).first();
    const font = () => region.evaluate(e => parseFloat(getComputedStyle(e).fontSize));
    const normalAtWidth = new Map();
    await capture(page, selector, name, theme, undefined, undefined, async frame => {
        const actual = await font();
        if (frame.scale === 1) normalAtWidth.set(frame.width,actual);
        const normal = normalAtWidth.get(frame.width);
        const observation = {...frame, measuredPx:actual, normalPx:normal};
        frames.push(observation);
        const id = [name,theme,frame.width,frame.scale].join('/');
        await check(id+'/text-scale',
            () => assert(Math.abs(actual - normal * frame.scale) < .2, 'Measured text size differs from the requested size'));
        if (selector === checklist) {
            await check(id+'/whole-choice-words',async () => {
                const group = region.getByRole('group',{name:'Checklist',exact:true});
                const captions = await group.getByRole('button').evaluateAll(checklistCaptions);
                observation.checklistCaptions = captions;
                assert.deepEqual(captions.map(words => words.map(w => w.word).join(' ')),['Library inventory','Desk inventory']);
                for (const {word,lines,inside} of captions.flat()) {
                    assert.equal(lines,1,'Visible lines occupied by “'+word+'”');
                    assert(inside,'“'+word+'” extends outside its button');
                }
            });
            await check(id+'/read-only-contrast',async () => {
                const mode = region.getByRole('group',{name:'Checklist view',exact:true})
                    .getByRole('button',{name:'Read only',exact:true,pressed:true});
                assert(await mode.isEnabled(), 'Read only must be an enabled choice');
                const [ratio] = await mode.evaluate(selectedContrast);
                observation.readOnlyContrast = ratio;
                assert(ratio >= 4.5,'Read only contrast is '+ratio.toFixed(2)+':1');
            });
        }
    });
}
async function settings(page, openMotor = true) {
    await navigate(page,'Settings');
    await page.getByRole('navigation',{name:'Settings scope'}).getByRole('button',{name:'Ground Station',exact:true}).click();
    if (openMotor) await page.locator('[data-station-section="motor"]').click();
}
async function session(theme, kind, run) {
    const desk = await openDesk(browser, theme, kind);
    try { await check(theme+'/'+kind+'/body', () => run(desk)); }
    finally { traffic.push({theme,kind,...desk.traffic()}); await check(theme+'/'+kind+'/isolation',() => desk.close()); }
}

async function choices(theme, kind) {
    await session(theme,kind,async ({page, puts, allowLined}) => {
        const id = theme + '/' + kind;
        await settings(page);
        const small = row(page,paper), many = row(page,index);
        await small.waitFor();
        await shot(page,group,kind,theme);
        if (kind === 'editor') {
            await check(id+'/selected-choice-contrast',async () => {
                const selected = small.getByRole('button',{pressed:true});
                assert(await selected.isEnabled());
                try {
                    for (const hover of [false,true]) {
                        if (hover) await selected.hover();
                        else await page.mouse.move(0,0);
                        const ratios = await selected.evaluate(selectedContrast);
                        assert(ratios.every(ratio=>ratio>=4.5), 'Selected preference caption contrast: '+ratios.join(', '));
                    }
                } finally { await page.mouse.move(0,0); }
            });
        }
        await check(id+'/no-noise',async () => assert.doesNotMatch(await page.locator(group).innerText(), /\bNot set\b|\b\d+ options?\b|View only\./i));
        await check(id+'/no-internal-identifiers',async () => assert.doesNotMatch(await small.innerText(), /stock_011|stock_022|example-notebook\.txt/));
        await check(id+'/current-default',async () => {
            const visible = await small.innerText();
            assert.match(visible, /\bDotted\b/); assert.match(visible, /\bDefault\b/);
        });
        const help = small.getByRole('button',{name:'About Paper style',exact:true});
        await check(id+'/info-alignment',async () => {
            const aligned = await help.evaluate(b => {
                const caption = b.closest('[data-station-select-id]').querySelector('.gs-form-label');
                const label = document.createRange(); label.selectNodeContents(caption);
                const r = label.getBoundingClientRect();
                const glyph = document.createRange(); glyph.selectNodeContents(b);
                const style = getComputedStyle(b);
                const hasPaint = style.backgroundColor !== 'rgba(0, 0, 0, 0)' ||
                    (parseFloat(style.borderTopWidth) > 0 && style.borderTopStyle !== 'none' && style.borderTopColor !== 'rgba(0, 0, 0, 0)');
                const g = hasPaint ? b.getBoundingClientRect() : glyph.getBoundingClientRect();
                return g.height > 0 && g.height <= r.height * 1.6 && Math.abs((g.top + g.bottom) - (r.top + r.bottom)) <= r.height * .85;
            });
            assert(aligned, 'The painted info mark fits and aligns with the field label');
        });
        await help.click();
        const info = page.getByRole('dialog',{name:'Paper style',exact:true});
        await info.waitFor();
        await shot(page,'[role="dialog"][aria-label="Paper style"]',kind+'-info',theme);
        await check(id+'/info-identifiers',async () => {
            assert.match(await info.innerText(), /stock_011/);
            assert.equal(await info.locator('input,select,a[href]').count(),0);
            assert.equal(await info.getByRole('button').count(),1);
        });
        const reasonVisible = (await info.innerText()).includes('This desk has no stamp.');
        await info.getByRole('button',{name:'Close',exact:true}).click();
        assert.deepEqual(puts, []);
        if (kind === 'viewer') {
            await check(id+'/read-only-text',async () => {
                assert.equal(await small.locator('button[aria-pressed],select').count(),0);
                assert.equal(await many.locator('button[aria-pressed],select').count(),0);
                assert.match(await many.innerText(), /\bWeekly\b/);
            });
            return;
        }
        await check(id+'/disabled-choice',async () => {
            assert(await small.getByRole('button',{name:/^Stamped/}).isDisabled());
            assert(reasonVisible || (await small.innerText()).includes('This desk has no stamp.'));
        });
        await check(id+'/ordered-long-list',async () => {
            const select = many.getByRole('combobox',{name:'Index style',exact:true});
            assert(await select.isEnabled());
            assert.equal(await select.inputValue(),'tab_002');
            assert.deepEqual(await select.locator('option').evaluateAll(opts => opts.map(o=>o.value)),
                ['tab_000','tab_001','tab_002','tab_003']);
            assert.equal(await select.getByRole('option',{name:'Daily',exact:true}).count(),2);
        });
        await check(id+'/one-permitted-update',async () => {
            const different = small.getByRole('button',{name:'Lined',exact:true});
            assert(await different.isEnabled());
            const acknowledged = page.waitForResponse(response =>
                response.request().method() === 'PUT' && response.status() === 200).catch(() => null);
            allowLined();
            await different.click();
            // An implementation with an explicit Save can use its existing row/group control.
            if (!puts.length) {
                const save = page.locator(group).getByRole('button',{name:/^Save( settings)?$/});
                if (await save.count() === 1 && await save.isEnabled()) await save.click();
            }
            assert(await acknowledged, 'The fake settings transport acknowledged exactly one requested choice');
            await page.waitForFunction(() => document.querySelector('[data-station-select-id="notebook_paper"] button[aria-pressed="true"]')?.textContent.trim() === 'Lined');
            assert.equal(puts.length,1);
            await shot(page,group,'saved',theme);
            await page.reload();
            await settings(page);
            await row(page,paper).waitFor();
            assert.equal(await row(page,paper).getByRole('button',{name:'Lined',exact:true}).getAttribute('aria-pressed'),'true');
            assert.equal(puts.length,1);
        });
    });
}
async function locations(theme) {
    await session(theme,'viewer',async ({page,puts}) => {
        const id = theme + '/location';
        await navigate(page,'Checklists');
        const main = page.getByRole('main',{name:'Shared checklists'});
        await main.getByRole('button',{name:'Read only',exact:true}).click();
        const choose = name => main.getByRole('button',{name,exact:true}).click();
        await choose('Library inventory');
        await main.getByRole('heading',{name:'Library inventory'}).waitFor();
        await shot(page,checklist,'ordinary-checklist',theme);
        await check(id+'/unrelated',async () => {
            assert.equal(await main.getByRole('region',{name:'File details'}).count(),0);
            assert.equal(await main.getByRole('link',{name:'View file details'}).count(),0);
        });
        await choose('Desk inventory');
        await main.getByRole('heading',{name:'Desk inventory'}).waitFor();
        await shot(page,checklist,'related-checklist',theme);
        const link = main.getByRole('link',{name:'View file details',exact:true});
        await check(id+'/one-summary',async () => {
            assert.equal(await main.getByRole('region',{name:'File details'}).count(),0);
            assert.equal(await link.count(),1);
            const visible = await main.innerText();
            assert.match(visible,/Dotted/); assert.doesNotMatch(visible,/stock_011|example-notebook\.txt|[a-f0-9]{64}/);
        });
        if (await link.count() === 1) await link.click();
        else await settings(page);
        const details = page.locator(panel);
        await check(id+'/settings-details',async () => {
            await details.waitFor({timeout:2000});
            assert(await page.getByRole('heading',{name:'Motor',level:2,exact:true}).isVisible());
            const visible = await details.innerText();
            assert(visible.includes(hash.slice(0,12)) && !visible.includes(hash));
            assert.match(visible,/Dotted/);
            await shot(page,panel,'metadata-summary',theme);
            await details.getByRole('button',{name:'Copy full hash',exact:true}).click();
            assert.equal(await page.evaluate(()=>window.__notebookClipboard),hash);
            const disclosure = details.locator('summary').filter({hasText:/^Details$/});
            if (await disclosure.count()) await disclosure.click();
            else await details.getByRole('button',{name:'Details',exact:true}).click();
            assert((await details.innerText()).includes(hash));
            await shot(page,panel,'metadata-expanded',theme);
        });
        assert.deepEqual(puts,[]);
    });
}
async function state(theme, kind) {
    await session(theme,kind,async ({page, puts, release}) => {
        const id = theme + '/' + kind;
        await settings(page,false);
        if (kind === 'legacy' || kind === 'stale') {
            const section = page.locator('[data-station-section="motor"]');
            await page.waitForFunction(() => document.querySelector('[data-station-section="motor"], [data-station-select-status="unavailable"]'));
            if (await section.isVisible()) await section.click();
            else await shot(page,'[data-station-select-status]',kind+'-unavailable',theme);
            await check(id+'/fallback',async () => {
                const first = row(page,paper);
                await first.waitFor({timeout:2000});
                const visible = await first.innerText();
                if (kind === 'legacy') assert.match(visible,/stock_011/);
                else { assert.match(visible,/unavailable/i); assert.doesNotMatch(visible,/retired_stock/); }
                await shot(page,group,kind,theme);
            });
        } else {
            const selector = kind === 'empty' ? '[data-settings-access="none"]' : '[data-station-select-status]';
            await shot(page,selector,kind,theme);
            const visible = await page.locator(selector).innerText();
            if (kind === 'denied') assert(visible.includes('This desk catalogue is private.'));
            if (kind === 'offline') assert(visible.includes('The desk catalogue is unavailable.'));
            assert.equal(await row(page,paper).count(),0);
            if (kind === 'loading') release();
        }
        assert.deepEqual(puts,[]);
    });
}

const browser = await launch();
try {
    if (process.argv.includes('--guard-probe')) {
        await session('light','empty', async ({page}) => {
            await settings(page,false);
            await page.waitForFunction(()=>!!document.querySelector('[data-settings-access="none"], [data-settings-access="failed"]'), undefined, {timeout:9000}).catch(()=>{});
            const seen = await page.locator('[data-settings-access],[data-station-section],[data-station-select-status]').evaluateAll(nodes=>nodes.map(e=>Object.values(e.dataset).join(',')));
            console.log('Empty fixture status and sections',JSON.stringify(seen));
        });
    } else for (const theme of ['light','dark']) {
        for (const kind of ['viewer','editor']) await check(theme+'/'+kind,() => choices(theme,kind));
        await check(theme+'/checklist-navigation',() => locations(theme));
        for (const kind of ['loading','empty','denied','offline','legacy','stale']) await check(theme+'/'+kind,() => state(theme,kind));
    }
} finally {
    const version = browser.version();
    await browser.close();
    const hashes = {};
    for (const name of (await fs.readdir(out)).filter(n=>n.endsWith('.png')).sort()) {
        hashes[name] = createHash('sha256').update(await fs.readFile(path.join(out,name))).digest('hex');
    }
    const observed = (await fs.readFile(path.join(seal,'wasm.sha256'),'utf8')).split(/\s+/)[0];
    const receipt = {revision, wasmSha256:observed, browser:version, checks, frames, traffic, screenshots:hashes, sharedLayoutAuditExit:process.exitCode || 0};
    await fs.writeFile(path.join(out,'receipt.json'),JSON.stringify(receipt,null,2)+'\n',{flag:'wx'});
    const failed = checks.filter(c=>!c.pass);
    console.log(checks.length + ' checks, ' + failed.length + ' failures, ' + Object.keys(hashes).length + ' screenshots.');
    for (const finding of failed) console.log(finding.name + ' — ' + finding.error);
    if (failed.length) process.exitCode = 1;
}
