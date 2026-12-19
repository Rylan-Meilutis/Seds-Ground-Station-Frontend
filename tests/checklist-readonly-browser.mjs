// Build the real app with dx build --platform web. All page traffic stays in Playwright's fixture.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import {auditText} from './lib/text-audit.mjs';
import {checklistEditControls} from './lib/checklist-read-state.mjs';
import {large} from './lib/phone-width.mjs';

const {chromium} = await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const root = path.resolve(process.env.GS_UI_BUNDLE || 'target/dx/groundstation_frontend/debug/web/public');
const shots = process.env.GS_UI_ARTIFACTS;
const origin = 'http://127.0.0.1:43210';
const example = async name => JSON.parse(await fs.readFile(`docs/api-examples/${name}.json`, 'utf8'));
const layout = await example('layout.full');
const session = {
    ...await example('auth-session.anonymous'), authenticated: true, anonymous: false,
    username: 'reviewer', roles: ['admin'], permissions: {view_data: true, send_commands: false},
};
const contentTypes = {
    '.html': 'text/html', '.js': 'text/javascript', '.mjs': 'text/javascript',
    '.css': 'text/css', '.wasm': 'application/wasm', '.svg': 'image/svg+xml', '.png': 'image/png',
};
const item = (id, text, checked = false) => ({id, text, checked});
const list = (id, title, items = []) => ({id, title, required_before_launch: false, items});
const first = list('19ef01a254c965dfe4b93c82176368ab', 'Sample list', [item('first', 'Sample entry', true), item('second', 'Sample entry')]);
const second = list('right', 'Sample list', [item('other', 'Verify the label')]);
const blank = list('blank', 'Empty list');
const additional = list('fourth', 'Additional list');
const documentOf = (revision, checklists) => ({revision, checklists, enforce_before_launch: false, signoffs: []});
const sync = {
    enabled: true, ready: true, durability_pending: false, definition_pending: false, conflict_count: 1,
    qualification_binding_valid: true, conflicts: {
        'checklists/progress/conflict': {heads: [
            {clock: {left: 1}, value: {list_id: first.id, item_id: 'second', checked: true}},
            {clock: {right: 1}, value: {list_id: first.id, item_id: 'second', checked: false}},
        ]},
    },
};

async function enlargedCaptions(page, main) {
    const scope='main[aria-label="Shared checklists"]';
    const original=await main.evaluate(el=>parseFloat(getComputedStyle(el).fontSize));
    await large(page,scope,true,2);
    try {
        await page.evaluate(()=>document.fonts.ready);
        return await main.evaluate((el,expected)=>{
            const issues=[];
            if (parseFloat(getComputedStyle(el).fontSize)!==expected) issues.push('Text did not double');
            const section=el.querySelector('[aria-label="Checklist items"]');
            const page=el.getBoundingClientRect(), card=section.getBoundingClientRect();
            const controls=section.querySelectorAll('[aria-label="Checklist"] button, li > .gs-badge, .gs26-checklist-caption');
            for (const control of controls) {
                const box=control.getBoundingClientRect(), lines=[];
                const walker=document.createTreeWalker(control,NodeFilter.SHOW_TEXT);
                for (let node=walker.nextNode();node;node=walker.nextNode()) {
                    if (!node.textContent.trim()) continue;
                    const range=document.createRange();range.selectNodeContents(node);
                    lines.push(...[...range.getClientRects()].filter(r=>r.width>0&&r.height>0));
                }
                if (!lines.length || lines.some(r=>r.left<Math.max(box.left,card.left,page.left)-1 ||
                    r.right>Math.min(box.right,card.right,page.right)+1 ||
                    r.top<box.top-1 || r.bottom>box.bottom+1))
                    issues.push('Clipped: '+control.innerText);
                if (lines.some((r,i)=>lines.slice(i+1).some(other=>
                    Math.min(r.right,other.right)-Math.max(r.left,other.left)>1 &&
                    Math.min(r.bottom,other.bottom)-Math.max(r.top,other.top)>1)))
                    issues.push('Overlapping lines: '+control.innerText);
            }
            const select=section.querySelector('select');
            if(select){
                const value=select.selectedOptions[0].textContent;
                const caption=section.querySelector('.gs26-checklist-caption');
                if(caption){
                    const box=caption.getBoundingClientRect(),target=select.getBoundingClientRect();
                    if(caption.innerText!==value || !caption.checkVisibility() ||
                        caption.getAttribute('aria-hidden')!=='true' || getComputedStyle(caption).pointerEvents!=='none' ||
                        box.left<target.left-1 || box.right>target.right+1 || box.top<target.top-1 || box.bottom>target.bottom+1)
                        issues.push('The native selection and its visible caption disagree: '+value);
                }else{
                    const style=getComputedStyle(select),ctx=document.createElement('canvas').getContext('2d');
                    ctx.font=[style.fontWeight,style.fontSize,style.fontFamily].join(' ');
                    const space=select.clientWidth-parseFloat(style.paddingLeft)-parseFloat(style.paddingRight)-
                        (style.appearance==='none'?0:16);
                    if(ctx.measureText(value).width>space+1)issues.push('Clipped native selection: '+value);
                }
            }
            return issues;
        },2*original);
    }finally{await large(page,scope,false);}
}

async function run(browser, width, height, findings) {
    const context = await browser.newContext({viewport: {width, height}, serviceWorkers: 'block'});
    const writes = [], external = [], errors = [], socketWrites = [], states = [];
    let release, reply = documentOf(1, [first, second, blank]);
    let failure = null, translations = 0;
    const loading = new Promise(resolve => { release = resolve; });
    const sockets = new Set();
    const heartbeat = setInterval(() => {
        for (const socket of sockets) socket.send(JSON.stringify({ty: 'NetworkTime', data: {timestamp_ms: Date.now()}}));
    }, 200);
    try {
        await context.addInitScript(({session, origin}) => {
            // The browser reaches this synthetic station inside an isolated network namespace.
            Object.defineProperty(navigator, 'onLine', {get: () => true});
            if (!URL.parse) URL.parse = (url, base) => {try { return new URL(url, base); } catch { return null; }};
            localStorage.setItem('navigation-style', 'tabs');
            localStorage.setItem('auth_session_v1', JSON.stringify({entries: [{host_scope: origin, updated_at_ms: Date.now(),
                session: {token: 'fixture', session, remember_me: true}}]}));
        }, {session, origin});
        await context.routeWebSocket('**/*', socket => {
            if (new URL(socket.url()).pathname === '/ws') {
                sockets.add(socket);
                socket.onClose(() => sockets.delete(socket));
            }
            socket.onMessage(message => {
                if (new URL(socket.url()).pathname === '/ws') socketWrites.push(String(message));
            });
        });
        await context.route('**/*', async route => {
            const request = route.request(), url = new URL(request.url());
            if (url.origin !== origin) { external.push(url.origin); return route.abort(); }
            // The dashboard's shared translation lookup batches display strings in a POST.
            if (request.method() === 'POST' && url.pathname === '/api/i18n/translate') {
                const body = request.postDataJSON();
                assert.deepEqual(Object.keys(body).sort(), ['target_lang', 'texts']);
                assert(Array.isArray(body.texts) && body.texts.every(text => typeof text === 'string'));
                translations++;
                return route.fulfill({json: {lang: body.target_lang, translations: Object.fromEntries(body.texts.map(text => [text, text]))}});
            }
            if (!['GET', 'HEAD'].includes(request.method())) {
                writes.push(`${request.method()} ${url.pathname}`);
                return route.fulfill({status: 405, body: 'Read only'});
            }
            if (url.pathname === '/api/checklists') {
                await loading;
                if (failure) {
                    const payload = typeof failure.reason === 'string' ? {body: failure.reason} : {json: failure.reason};
                    return route.fulfill({status: failure.status, ...payload});
                }
                return route.fulfill({json: reply});
            }
            if (url.pathname.startsWith('/api/')) {
                const body = {'/api/auth/session': session, '/api/layout': layout, '/api/checklists/sync': sync};
                return route.fulfill({json: body[url.pathname] ?? []});
            }
            const relative = ['/', '/dashboard'].includes(url.pathname) ? 'index.html' : url.pathname.slice(1);
            const file = path.resolve(root, relative);
            assert(file.startsWith(root + path.sep));
            try {
                return await route.fulfill({body: await fs.readFile(file), contentType: contentTypes[path.extname(file)] || 'application/octet-stream'});
            } catch (error) {
                if (error.code !== 'ENOENT') throw error;
                return route.fulfill({status: 404, body: 'Missing asset'});
            }
        });
        const page = await context.newPage();
        page.setDefaultTimeout(7500);
        page.on('pageerror', error => errors.push(error.message));
        await page.goto(origin + '/dashboard');
        await page.getByRole('button', {name: /Choose tab/}).click();
        await page.getByRole('button', {name: 'Checklists', exact: true}).click();
        const main = page.getByRole('main', {name: 'Shared checklists'});
        await main.waitFor();
        const readOnly = main.getByRole('button', {name: 'Read only', exact: true});
        const progress = main.getByRole('button', {name: 'Update progress', exact: true});
        const items = main.getByRole('region', {name: 'Checklist items'});

        async function savePicture(state) {
            if (shots) {
                await fs.mkdir(shots, {recursive: true});
                await page.screenshot({path: path.join(shots, `checklists-${state}-${width}x${height}.png`)});
            }
            states.push(state);
        }

        async function expectReason(reason) {
            const message = main.getByText(reason).last();
            await message.waitFor();
            assert.equal((await message.innerText()).trim(), reason, 'The checklist must show the station reason without an export prefix.');
            assert.equal(await main.getByText(/Export request failed/i).count(), 0);
        }

        async function expectPassive(state) {
            const controls = await checklistEditControls(main);
            if (controls.length) findings.push({width, height, state, controls});
        }

        async function capture(state, current = true) {
            if (current) assert.equal(await readOnly.getAttribute('aria-pressed'), 'true', state);
            else await expectPassive(state);
            assert.equal(await main.getByRole('checkbox').count(), 0, state);
            for (const button of await main.getByRole('button').all()) {
                assert((await button.boundingBox()).height >= 44, state + ' button height');
            }
            assert.equal(await main.getByRole('button', {name: /sign off|manage|use version|save template/i}).count(), 0, state);
            assert.equal(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1), true, state);
            assert.equal(await items.evaluate(panel => panel.scrollWidth <= panel.clientWidth + 1), true, state + ' card width');
            assert.deepEqual(await page.evaluate(auditText, {root: 'main[aria-label="Shared checklists"]'}), {walls: [], overlaps: []}, state);
            if(['duplicate-items-conflict','second-list','reordered-lists','stale'].includes(state)){
                for(const issue of await enlargedCaptions(page,main))findings.push({width,height,state,issue});
            }
            await savePicture(state);
        }

        const loadingNotice = main.getByText('Loading checklists…', {exact: true});
        if (!await loadingNotice.isVisible() && await readOnly.isVisible()) {
            await expectPassive('initial loading');
            findings.push({width, height, state: 'missing loading notice'});
            await readOnly.click();
        }
        await loadingNotice.waitFor();
        await capture('loading', false);
        release();
        await readOnly.click();
        await items.getByText('Conflicting updates', {exact: true}).waitFor();
        const rows = items.getByRole('listitem');
        assert.equal(await rows.count(), 2);
        assert.equal(await rows.getByText('Sample entry', {exact: true}).count(), 2);
        assert.equal(await rows.nth(0).getByText('Complete', {exact: true}).count(), 1);
        assert.equal(await rows.nth(1).getByText('Conflicting updates', {exact: true}).count(), 1);
        await capture('duplicate-items-conflict');
        const choices = main.getByRole('group', {name: 'Checklist', exact: true});
        const duplicates = choices.getByRole('button', {name: /Sample list/});
        assert.equal(await duplicates.count(), 2);
        // Lists sharing a title are numbered in the station's order, never shown by id.
        assert.equal((await duplicates.nth(0).innerText()).trim(), 'Sample list');
        assert.equal((await duplicates.nth(1).innerText()).trim(), 'Sample list (2)');
        await duplicates.nth(1).click();
        await rows.getByText('Verify the label').waitFor();
        assert.equal(await duplicates.nth(1).getAttribute('aria-pressed'), 'true');
        await rows.getByText('Incomplete', {exact: true}).waitFor();
        await capture('second-list');
        reply = documentOf(2, [blank, second, additional, first]);
        const selector = main.getByRole('combobox', {name: 'Checklist', exact: true});
        await selector.waitFor();
        assert.equal(await selector.inputValue(), second.id);
        await rows.getByText('Verify the label').waitFor();
        await capture('reordered-lists');
        await selector.selectOption(first.id);
        await rows.getByText('Conflicting updates', {exact: true}).waitFor();
        assert.equal(await selector.inputValue(),first.id);
        for(const issue of await enlargedCaptions(page,main))findings.push({width,height,state:'longest-selected-caption',issue});
        await selector.selectOption(blank.id);
        await items.getByText('No items in this checklist.').waitFor();
        await capture('empty-list');
        await selector.selectOption(second.id);
        await rows.getByText('Verify the label').waitFor();
        failure = {status: 503, reason: 'Sample archive unavailable'};
        await main.getByText('Showing the last received checklist.', {exact: true}).waitFor();
        await expectReason(failure.reason);
        assert.equal(await rows.getByText('Verify the label').count(), 1);
        await capture('stale', false);
        for (const mode of ['read-only', 'progress']) {
            if (mode === 'progress') {
                failure = null;
                // A refusal clears the selection. The first list in the recovered document is empty.
                await selector.selectOption(second.id);
                await items.getByRole('listitem').first().waitFor();
                await progress.click();
                await main.getByRole('checkbox').first().waitFor();
            }
            // Each mode sees a 403 before the final 503, so that last read has no cached data.
            for (const [state, refusal, reason] of [
                ['refused', {status: 403, reason: 'Sample access refused'}, 'Sample access refused'],
                ['structured-refusal', {status: 403, reason: {error: 'Sample review is private'}}, 'Sample review is private'],
                ['quoted-refusal', {status: 403, reason: JSON.stringify('Entry is private')}, 'Entry is private'],
                ['empty-refusal-reason', {status: 503, reason: ''}, 'Could not load checklists (HTTP 503).'],
            ]) {
                failure = refusal;
                await expectReason(reason);
                assert.equal(await main.getByText('Verify the label').count(), 0, state);
                if (mode === 'read-only') await capture(state, false);
                else {
                    await expectPassive(state + ' from progress');
                    if (state === 'refused') await savePicture('refused-progress-view');
                }
            }
        }
        failure = null;
        reply = documentOf(3, []);
        await main.getByText('No checklists available.', {exact: true}).waitFor();
        await readOnly.click();
        await capture('empty-document');
        await progress.click();
        assert.equal(await progress.getAttribute('aria-pressed'), 'true');
        assert(await main.getByRole('button', {name: 'Manage checklists', exact: true}).isEnabled(),
            'An administrator can manage a current empty document');
        reply = documentOf(4, [second]);
        await main.getByRole('checkbox').waitFor();
        await readOnly.click();
        await items.getByText('Verify the label', {exact: true}).waitFor();
        assert.equal(await readOnly.getAttribute('aria-pressed'), 'true');
        await progress.click();
        await main.getByRole('checkbox').waitFor();
        assert.deepEqual(writes, [], 'written API calls');
        assert.deepEqual(socketWrites, [], 'station WebSocket writes');
        assert.deepEqual(external, [], 'external requests');
        assert.deepEqual(errors, [], 'browser errors');
        console.log(`PASS ${width}x${height} · ${states.length} states · zero writes · ${translations} translation lookups`);
        return states.length;
    } finally {
        clearInterval(heartbeat);
        release();
        await context.close();
    }
}

const browser = await chromium.launch({headless: true, executablePath: process.env.CHROME_BINARY || undefined});
try {
    let total = 0;
    const findings = [];
    for (const [width, height] of [[430, 932], [1280, 800], [320, 800]]) total += await run(browser, width, height, findings);
    for (const finding of findings) console.error('FAIL checklist availability', JSON.stringify(finding));
    assert.deepEqual(findings, [], 'Checklist availability and enlarged captions');
    console.log(`${total} read-only checklist state checks passed.`);
} finally {
    await browser.close();
}
