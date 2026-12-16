// Recheck keyboard focus after a grant changes on an existing recording page.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import {openDeletion, recording} from './fixtures/saved-data-desk.mjs';
import {large} from './lib/phone-width.mjs';

const {chromium} = await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const bundle = path.resolve(process.env.GS_UI_BUNDLE);
const output = path.resolve(process.env.GS_UI_ARTIFACTS);
const heights = new Map([[320,568], [375,812], [430,932], [1280,800]]);
const widths = process.env.GS_FOCUS_WIDTH ? [Number(process.env.GS_FOCUS_WIDTH)] : [...heights.keys()];
assert(widths.every(w => heights.has(w)), 'Unsupported focus matrix width');
const scenarios = ['unchecked', 'checkbox', 'bulk', 'preview', 'header-bulk', 'header-preview'];
const accessPath = '/api/station/settings/access';
const sessionPath = '/api/auth/session';
const deletePath = '/api/data/delete';
const cases = [];
const paint = page => page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));

async function checkFocus(page, node) {
    try {
        await page.waitForFunction(el => document.activeElement === el, node, {timeout:1200});
        return true;
    } catch (error) {
        if (error.name === 'TimeoutError') return false;
        throw error;
    }
}

function describeFocus(page) {
    return page.evaluate(() => {
        const el = document.activeElement;
        return {tag:el?.localName, label:el === document.body ? '' : el?.getAttribute('aria-label') || el?.textContent?.trim().slice(0,70),
            body:el === document.body, visible:!!el?.checkVisibility(), disabled:!!el?.matches(':disabled'),
            covered:!!el?.closest('[inert],[hidden],[aria-hidden="true"]')};
    });
}

async function grantHint(d, editable) {
    if (editable) d.restoreDeleteAccess();
    else d.revoke();
    const {page} = d;
    const session = page.waitForResponse(r => new URL(r.url()).pathname === sessionPath
        && r.request().method() === 'GET' && r.status() === 200);
    const access = page.waitForRequest(r => new URL(r.url()).pathname === accessPath && r.method() === 'GET');
    d.sessionChanged();
    const [reply] = await Promise.all([session, access]);
    return reply.json();
}

async function inspectAccess(responsePromise, editable) {
    const json = await (await responsePromise).json();
    assert.equal(json.settings.find(field => field.id === 'delete_saved_data')?.editable, editable,
        'Unexpected synthetic grant in response');
}

async function sample(browser, theme, width, scale, scenario) {
    const id = [theme, width, scale+'x', scenario].join('-');
    const state = {id, theme, width, height:heights.get(width), scale, scenario, checks:[], focus:{}, frames:[]};
    cases.push(state);
    const check = (name, passed) => state.checks.push({name, passed:Boolean(passed)});
    let desk, release;
    let rejectedDeletes = 0, downloads = 0, popups = 0;
    let stage = 'fixture setup';
    try {
        desk = await openDeletion(browser, bundle, theme, {admin:false, grant:true});
        const {page, log} = desk;
        await page.route('**/api/data/delete', route => {
            rejectedDeletes++;
            return route.fulfill({status:405});
        });
        page.on('download', download => { downloads++; void download.cancel().catch(() => {}); });
        page.on('popup', popup => { popups++; void popup.close().catch(() => {}); });
        const paneSelector = await desk.tab('data-export');
        await desk.accessReady();
        await page.setViewportSize({width, height:heights.get(width)});
        const store = page.locator(paneSelector).locator('.gs26-recording-store');
        const pick = id => store.locator('[data-delete-kind="recording"] [data-delete-pick="'+id+'"]');
        const bulk = store.locator('[data-delete-kind="recording"] [data-delete-selected]');
        const dialog = page.locator('[data-delete-review]');
        await pick('cap-a').waitFor();
        const storeNode = await store.elementHandle();
        const heading = await store.getByRole('heading', {name:'Recordings', exact:true}).elementHandle();
        const about = await store.getByRole('button', {name:'About Recordings', exact:true}).elementHandle();
        const tools = page.locator('.gs26-header-row .gs26-header-menu-toggle:visible, .gs26-header-row .gs26-utility-menu > summary:visible');
        assert.equal(await tools.count(), 1, 'Expected exactly one visible Tools control');
        assert.equal((await tools.textContent()).trim(), 'Tools');
        const toolsNode = await tools.elementHandle();
        const menuClosed = () => toolsNode.evaluate(el => el.tagName === 'SUMMARY'
            ? !el.parentElement.open : el.getAttribute('aria-expanded') === 'false');
        const headingSize = () => heading.evaluate(el => parseFloat(getComputedStyle(el).fontSize));
        const initialFont = await headingSize();
        const url = page.url();
        const mainFrame = page.mainFrame();
        const navigations = [];
        page.on('framenavigated', frame => { if (frame === mainFrame) navigations.push(true); });
        const header = scenario.startsWith('header-');
        const preview = scenario.endsWith('preview');
        const ids = scenario === 'unchecked' ? [] : scenario === 'checkbox' ? ['cap-a'] : ['cap-a','cap-b'];
        const control = ids.length < 2 ? pick('cap-a') : bulk;
        stage = 'select recordings';
        for (const item of ids) await pick(item).check();
        assert.equal((await bulk.textContent()).trim(), ids.length ? 'Delete selected ('+ids.length+')' : 'Delete selected');
        assert.equal(await pick('cap-a').isChecked(),ids.length > 0);
        assert.equal(await pick('cap-b').isChecked(), ids.length === 2);
        if (preview) {
            desk.preview(ids.map(recording));
            await bulk.click();
            for (const item of ids) await dialog.locator('[data-delete-plan="'+item+'"]').waitFor();
            assert.equal(await dialog.locator('[data-delete-plan]').count(), 2);
        }
        if (scale === 2) await large(page, 'body', true, 2);
        check('measured text scale', Math.abs(await headingSize() / initialFont - scale) < 0.01);
        const start = preview ? dialog.locator('[data-delete-cancel]') : control;
        if (!preview) await start.focus();
        assert(await checkFocus(page, await start.elementHandle()), 'The initial delete control never had focus');
        if (header) await tools.focus();
        const initial = header ? toolsNode : await start.elementHandle();
        assert(await checkFocus(page, initial), 'Initial keyboard focus was unavailable');
        assert(await menuClosed(), 'Tools menu opened during setup');
        const target = header ? toolsNode : heading;
        const trace = await page.evaluateHandle(el => {
            const state = {lostHeader:0, enteredOther:0, keys:[]};
            window.addEventListener('focusout', e => { if (e.target === el) state.lostHeader++; }, true);
            window.addEventListener('focusin', e => { if (e.target !== el) state.enteredOther++; }, true);
            window.addEventListener('keydown', e => { if (e.key === 'Tab') state.keys.push(e); }, true);
            return state;
        }, toolsNode);
        const shot = async name => {
            const filename = id+'-'+name+'.png';
            state.focus[name] = await describeFocus(page);
            await page.screenshot({path:path.join(output,filename), animations:'disabled'});
            state.frames.push(filename);
        };
        await shot('granted');
        const sockets = log.socketOpened;
        assert.equal(sockets, 1);
        const grantedAccess = desk.accessSnapshot();
        assert.equal(grantedAccess.body.settings.find(s=>s.id==='delete_saved_data')?.editable,true);
        const controls = store.locator('[data-delete-item],[data-delete-pick],[data-delete-selected]');
        async function removed(phase) {
            await paint(page);
            check(phase+' reached intended focus', await checkFocus(page,target));
            check(phase+' focus target is on screen', await target.evaluate(el => {
                const box = el.getBoundingClientRect();
                return el.isConnected && el.checkVisibility() && box.width > 0 && box.height > 0
                    && box.bottom > 0 && box.top < innerHeight && box.right > 0 && box.left < innerWidth;
            }));
            check(phase+' removed all recording delete controls', await controls.count() === 0);
            check(phase+' closed review', await dialog.count() === 0);
            check(phase+' preserved collection accessibility', await heading.evaluate(el =>
                el.isConnected && el.checkVisibility() && !el.closest('[inert],[hidden],[aria-hidden="true"]')));
            if (header) {
                check(phase+' preserved uninterrupted header focus', await trace.evaluate(t =>
                    !t.lostHeader && !t.enteredOther));
                check(phase+' kept Tools collapsed', await menuClosed());
            }
            await shot(phase);
        }

        stage = 'pending access recheck';
        release = desk.hold(accessPath);
        const deniedSession = await grantHint(desk,false);
        assert.deepEqual(deniedSession.roles,[]);
        assert.deepEqual(deniedSession.permissions,{view_data:true,send_commands:false});
        await removed('checking');
        stage = 'confirmed revocation';
        const denial = desk.accessResponse(200);
        release();
        release = undefined;
        await inspectAccess(denial,false);
        await removed('revoked');

        stage = 'free keyboard traversal';
        for (const key of ['Tab','Shift+Tab']) {
            const previous = await page.evaluateHandle(() => document.activeElement);
            const before = await trace.evaluate(t => t.keys.length);
            await page.keyboard.press(key);
            await paint(page);
            check(key+' reached another available tab stop', await previous.evaluate(el => {
                const next = document.activeElement;
                return next !== el && next !== document.body && next?.isConnected && next.tabIndex >= 0
                    && next.checkVisibility() && !next.matches(':disabled')
                    && !next.closest('[inert],[hidden],[aria-hidden="true"]');
            }));
            check(key+' was delivered once and untrapped', await trace.evaluate((t,count) =>
                t.keys.length === count+1 && !t.keys[count].defaultPrevented,before));
            if (key === 'Tab' && !header) check('Tab resumed at About Recordings', await checkFocus(page,about));
            if (header && key === 'Shift+Tab') check('reverse Tab returned to Tools', await checkFocus(page,toolsNode));
            state.focus[key] = await describeFocus(page);
            await previous.dispose();
        }

        stage = 'restoration';
        const prior = await page.evaluateHandle(() => document.activeElement);
        const restoreTrace = await prior.evaluateHandle(el => {
            const log = {focusOut:0, focusInOther:0};
            window.addEventListener('focusout', e => { if (e.target === el) log.focusOut++; }, true);
            window.addEventListener('focusin', e => { if (e.target !== el) log.focusInOther++; }, true);
            return log;
        });
        const restored = desk.accessResponse(200);
        const [,restoredSession] = await Promise.all([inspectAccess(restored,true),grantHint(desk,true)]);
        assert.deepEqual(restoredSession,deniedSession,'Role or session changed during grant refresh');
        assert.deepEqual(desk.accessSnapshot(),grantedAccess,'Restored fixture differs from original');
        await pick('cap-a').waitFor();
        check('selection stayed clear', !await pick('cap-a').isChecked() && !await pick('cap-b').isChecked()
            && await bulk.isDisabled());
        check('review stayed closed', await dialog.count() === 0);
        check('restoring permission preserved keyboard focus', await checkFocus(page,prior)
            && await restoreTrace.evaluate(t => !t.focusOut && !t.focusInOther));
        check('same mounted collection and route',
            await store.evaluate((el,initial) => el === initial, storeNode) && page.url() === url && !navigations.length);
        check('same open station socket', log.socketOpened === sockets && log.socketClosed === 0);
        check('preview request count and records', desk.calls.length === (preview?1:0)
            && desk.calls.every(call => call.path === deletePath+'/preview' && !call.protected && !call.accepted_fire
                && call.items.length === 2 && call.items.every(item => item.kind === 'recording')
                && call.items.map(item => item.id).sort().join(',') === 'cap-a,cap-b'));
        await shot('restored');
    } catch (error) {
        state.error = {stage, kind:error.name, message:String(error.message).split('\n')[0].slice(0,180)};
    } finally {
        release?.();
        if (desk) {
            const {log} = desk;
            state.transport = {rejectedDeletes, downloads, popups, previewRequests:desk.calls.length,
                foreign:log.foreign.length, writes:log.writes.length, socketWrites:log.socketWrites.length,
                errors:log.errors.length, blockedTranslations:log.blockedTranslations, accessReads:log.reads[accessPath]||0};
            check('zero deletes, writes, foreign traffic, downloads or popups', !rejectedDeletes && !downloads && !popups
                && !log.foreign.length && !log.writes.length && !log.socketWrites.length && !log.errors.length);
            try { await desk.finish(); }
            catch { check('closed fixture with all expected requests accounted for', false); }
        }
    }
}

await fs.mkdir(output,{recursive:true});
let browser;
try {
    browser = await chromium.launch({headless:true, executablePath:process.env.CHROME_BINARY});
    for (const width of widths) for (const theme of ['light','dark']) for (const scale of [1,2])
        for (const scenario of scenarios) await sample(browser,theme,width,scale,scenario);
} finally {
    await browser?.close();
    const failures = cases.flatMap(c => [
        ...(c.error?[c.id+' '+c.error.stage]:[]),
        ...c.checks.filter(k=>!k.passed).map(k=>c.id+' '+k.name),
    ]);
    const summary = {revision:process.env.REVISION||null, widths, expectedCases:widths.length*4*scenarios.length,
        caseCount:cases.length, checks:cases.reduce((total,c)=>total+c.checks.length,0),
        frames:cases.reduce((total,c)=>total+c.frames.length,0), failures, cases};
    await fs.writeFile(path.join(output,'focus.json'),JSON.stringify(summary,null,2)+'\n');
    console.log(cases.length+' cases, '+summary.checks+' assertions, '+summary.frames+' frames, '+failures.length+' failures');
    if (failures.length || cases.length !== summary.expectedCases || summary.frames !== cases.length*4) process.exitCode=1;
}
