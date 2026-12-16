// The fixture validates the synthetic write and its audit before the response status is changed.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import {launch, navigate} from './fixture.mjs';
import {fileId, grainId, labels, openMotorCase} from './motor-section-fixture.mjs';
import {auditText} from '../lib/text-audit.mjs';

const args = process.argv.slice(2);
assert(args.every(a => ['--before', '--current', '--quick'].includes(a)));
assert.equal(args.filter(a => a === '--before' || a === '--current').length, 1);
const before = args.includes('--before');
const quick = args.includes('--quick');
const {GS_UI_REVISION:revision, GS_UI_BUNDLE:bundle, GS_UI_ARTIFACTS:out} = process.env;
assert(bundle && out && /^[a-f0-9]{40}$/.test(revision));
if (before) assert.equal(revision, '5c19a55c1e73fde977fa5ac8bdfbcb88588a8ee2');
for (const stamp of ['revision', 'complete']) {
    assert.equal((await fs.readFile(path.join(path.dirname(path.resolve(bundle)), stamp), 'utf8')).trim(), revision);
}
await fs.mkdir(out, {recursive:true});
assert.deepEqual(await fs.readdir(out), []);

const auditURL = 'http://127.0.0.1:43210/api/station/settings/confirmations';
const catalogueURL = 'http://127.0.0.1:43210/api/station/motor-prediction';
const noticeSelector = '[data-audit-unconfirmed]';
const noticeText = 'Setting saved. The station did not confirm the log entry.';
const diagnostic = 'Example notebook audit diagnostic';
const groupSelector = '[data-station-select-group]';
const fieldSelector = id => `[data-station-select-id="${id}"]`;
const statuses = [204, 403, 503];
const sizes = [[320,800], [375,812], [430,932], [768,1024], [1280,800]];
const reports = [];
const frames = [];

function withAuditResponse(browser, status, counts) {
    return {async newContext(options) {
        const context = await browser.newContext(options);
        return {
            close:context.close.bind(context), newPage:context.newPage.bind(context),
            addInitScript:context.addInitScript.bind(context), routeWebSocket:context.routeWebSocket.bind(context),
            route(pattern, handler) {
                if (pattern !== auditURL) return context.route(pattern, handler);
                return context.route(pattern, route => {
                    counts.attempts++;
                    // Only a request accepted by the fixture reaches fulfill. Rejected requests still abort.
                    return handler({
                        request:route.request.bind(route), abort:route.abort.bind(route),
                        fulfill(reply) {
                            if (reply.status !== 204 || route.request().method() !== 'POST')
                                return route.abort('blockedbyclient');
                            counts.accepted++;
                            return route.fulfill(status === 204 ? reply :
                                {status, json:{reason:diagnostic, message:diagnostic, error:diagnostic}});
                        }
                    });
                });
            }
        };
    }};
}

function scaleText(root, scale) {
    const nodes = [root, ...root.querySelectorAll('*')];
    for (const node of nodes) {
        if (!node.hasAttribute('data-log-old-size')) continue;
        if (node.dataset.logOldSize) node.style.setProperty('font-size', node.dataset.logOldSize, node.dataset.logOldPriority);
        else node.style.removeProperty('font-size');
        delete node.dataset.logOldSize;
        delete node.dataset.logOldPriority;
    }
    if (scale === 1) return;
    const natural = nodes.map(node => parseFloat(getComputedStyle(node).fontSize));
    nodes.forEach((node, index) => {
        node.dataset.logOldSize = node.style.getPropertyValue('font-size');
        node.dataset.logOldPriority = node.style.getPropertyPriority('font-size');
        node.style.setProperty('font-size', (natural[index] * scale) + 'px', 'important');
    });
}

function measureText(element) {
    const box = element.getBoundingClientRect();
    const walker = document.createTreeWalker(element, NodeFilter.SHOW_TEXT);
    const lines = new Set();
    let words = 0, fits = true, unbroken = true, uncovered = true;
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
        for (const word of node.textContent.matchAll(/\S+/g)) {
            const range = document.createRange();
            range.setStart(node, word.index);
            range.setEnd(node, word.index + word[0].length);
            const rects = [...range.getClientRects()].filter(r => r.width && r.height);
            const rows = rects.map(r => Math.round(r.top));
            if (new Set(rows).size !== 1) unbroken = false;
            for (const rect of rects) {
                lines.add(Math.round(rect.top));
                if (rect.left < Math.max(0,box.left)-1 || rect.right > Math.min(innerWidth,box.right)+1 ||
                    rect.top < Math.max(0,box.top)-1 || rect.bottom > Math.min(innerHeight,box.bottom)+1) fits = false;
                const top = document.elementFromPoint((rect.left + rect.right)/2, (rect.top + rect.bottom)/2);
                if (!top || !element.contains(top)) uncovered = false;
            }
            words++;
        }
    }
    return {font:parseFloat(getComputedStyle(element).fontSize), words, lines:lines.size, fits,
            unbroken, uncovered, pageFits:document.documentElement.scrollWidth <= innerWidth + 1};
}

const settled = page => page.evaluate(() => new Promise(resolve =>
    requestAnimationFrame(() => requestAnimationFrame(resolve))));

async function viewports(page, group, focus, report) {
    const views = quick ? (report.theme === 'light' ? [[430,932,1]] : [[320,800,2]]) :
        sizes.flatMap(([w,h]) => [[w,h,1], [w,h,2]]);
    for (const [width,height,scale] of views) {
        await page.setViewportSize({width,height});
        await group.evaluate(scaleText, 1);
        const natural = await focus.evaluate(el => parseFloat(getComputedStyle(el).fontSize));
        await group.evaluate(scaleText, scale);
        await focus.evaluate(el => el.scrollIntoView({block:'center', inline:'nearest'}));
        await settled(page);
        const visual = await focus.evaluate(measureText);
        const audit = await page.evaluate(auditText, {root:report.noticePresent ? noticeSelector : fieldSelector(grainId)});
        const unexpectedWalls = (audit.walls ?? []).filter(w => !w.endsWith('"'+noticeText+'"'));
        const fit = visual.pageFits && visual.fits && visual.unbroken && visual.uncovered && visual.words > 0 &&
            Math.abs(visual.font - natural*scale) < 0.2 && !audit.error && !(audit.overlaps ?? []).length && !unexpectedWalls.length;
        const file = `audit-${report.status}-${report.theme}-${width}-${scale}x.png`;
        assert(!(await page.locator('body').innerText()).includes(diagnostic), 'The app exposed the synthetic response detail');
        await page.screenshot({path:path.join(out,file),animations:'disabled'});
        frames.push({file,theme:report.theme,status:report.status,width,height,scale,natural,...visual,fit});
    }
    await group.evaluate(scaleText, 1);
}

async function run(browser, theme, status) {
    const report = {theme,status};
    reports.push(report);
    const counts = {attempts:0, accepted:0};
    let desk;
    let step = 'open synthetic viewer';
    try {
        desk = await openMotorCase(withAuditResponse(browser, status, counts), theme, 'admin');
        const {page} = desk;
        let putAttempts = 0;
        page.on('request', req => {
            if (req.url() === catalogueURL && req.method() === 'PUT') putAttempts++;
        });
        await navigate(page, 'Settings');
        await page.getByRole('navigation',{name:'Settings scope'}).getByRole('button',{name:'Ground Station',exact:true}).click();
        await page.locator('[data-station-section="motor"]').click();
        const group = page.locator(groupSelector).filter({has:page.locator(fieldSelector(grainId))});
        const chips = group.locator(fieldSelector(grainId));
        const selected = chips.getByRole('button',{name:labels[grainId][1],exact:true});
        const choice = group.locator(fieldSelector(fileId)).getByRole('combobox');
        const notice = group.locator(noticeSelector);
        await selected.waitFor();
        assert.equal(await group.count(), 1);
        assert.equal(await page.locator(noticeSelector).count(), 0);
        assert.equal(await selected.getAttribute('aria-pressed'), 'false');
        assert.equal(putAttempts + counts.attempts, 0);
        assert(desk.reads.actionsInhibited > 0);

        step = 'confirm a synthetic change';
        await selected.click();
        const dialog = page.locator(`[data-setting-confirm="${grainId}"]`);
        await dialog.waitFor();
        const from = await dialog.locator('[data-setting-from]').innerText();
        const to = await dialog.locator('[data-setting-to]').innerText();
        desk.arm(grainId, from, to);
        const [auditReply] = await Promise.all([
            page.waitForResponse(r => r.url() === auditURL && r.request().method() === 'POST'),
            dialog.getByTestId('setting-confirm-button').click()
        ]);
        assert.equal(auditReply.status(), status);
        await auditReply.finished();
        await page.waitForFunction(({id,label}) => {
            const field = document.querySelector('[data-station-select-id="'+id+'"]');
            return field?.querySelector('button[aria-pressed=true]:enabled')?.innerText.trim() === label;
        }, {id:grainId,label:labels[grainId][1]});

        step = 'inspect the recorded outcome';
        if (!before && status !== 204) {
            try { await notice.waitFor({state:'visible',timeout:3500}); }
            catch (error) { if (error.name !== 'TimeoutError') throw error; }
        }
        await settled(page);
        report.noticePresent = await notice.count() === 1;
        assert.equal(await page.locator(noticeSelector).count(), report.noticePresent ? 1 : 0);
        const warning = report.noticePresent ? (await notice.innerText()).trim() : null;
        if (report.noticePresent) {
            assert(await notice.isVisible());
            assert.equal(warning, noticeText);
            assert.equal(await notice.locator('br').count(), 0);
            assert.equal(await page.getByText(noticeText,{exact:true}).count(), 1);
        }
        if (status === 204) {
            assert.equal(await group.locator('[role="alert"]:visible').count(), 0);
            assert.equal(await page.getByText(noticeText,{exact:true}).count(), 0);
        }
        report.expectedNotice = status !== 204;
        const noticeMatches = report.noticePresent === report.expectedNotice;
        report.missingWarning = !report.noticePresent && status !== 204;
        const allChips = chips.locator('button[aria-pressed]');
        assert.equal(await allChips.count(), 2);
        assert(await choice.isEnabled() && await selected.isEnabled());
        assert.equal(await chips.locator('button[aria-pressed]:disabled').count(), 0);
        assert.equal(await selected.getAttribute('aria-pressed'), 'true');

        step = 'capture the setting group';
        await viewports(page, group, report.noticePresent ? notice : selected, report);
        step = 'reselect the current value';
        await selected.click();
        await settled(page);
        // Observe a real quiet interval as well as the requests made throughout geometry capture.
        await page.waitForTimeout(1250);
        assert.equal(await dialog.count(), 0);
        assert.equal(await selected.getAttribute('aria-pressed'), 'true');
        assert(await choice.isEnabled() && await selected.isEnabled());
        assert.equal(await chips.locator('button[aria-pressed]:disabled').count(), 0);
        assert.equal(await page.locator(noticeSelector).count(), report.noticePresent ? 1 : 0);
        assert(!(await page.locator('body').innerText()).includes(diagnostic));
        assert.deepEqual(desk.history.map(entry => [entry.method,entry.setting]), [['PUT',grainId],['POST',grainId]]);
        assert.equal(putAttempts, 1);
        assert.equal(counts.attempts, 1);
        assert.equal(counts.accepted, 1);
        const traffic = desk.stats();
        assert.equal(traffic.otherWrites + traffic.unexpectedRequests + traffic.notebookUpdates, 0);
        assert.deepEqual(traffic.blockedReasons, []);
        assert.deepEqual(traffic.blocked, []);
        assert(desk.reads.catalogue > 0 && desk.reads.catalogue === desk.reads.authenticatedCatalogue);
        Object.assign(report, {putAttempts, auditAttempts:counts.attempts, authenticatedAudits:counts.accepted,
            saved:true, choicesEnabled:true, repeatedCurrent:false, diagnosticsVisible:false, noticeMatches});
    } catch {
        report.failedStep = step;
    } finally {
        if (desk) {
            try { await desk.close(); }
            catch { report.isolationFailed = true; }
        }
    }
}

const browser = await launch();
try {
    for (const theme of ['light','dark']) for (const status of statuses) await run(browser, theme, status);
} finally {
    await browser.close();
    const expectedFrames = quick ? 6 : 60;
    const missing = reports.filter(r => r.missingWarning).length;
    const matched = reports.every(r => r.noticeMatches || (before && r.missingWarning));
    const pass = reports.length === 6 && reports.every(r => r.saved && !r.failedStep && !r.isolationFailed) &&
        frames.length === expectedFrames && frames.every(f => f.fit) && matched && missing === (before ? 4 : 0);
    const result = {revision,mode:before?'before':'current',quick,expectedFrames,reports,frames,missing,pass};
    await fs.writeFile(path.join(out,'motor-log.json'), JSON.stringify(result,null,2)+'\n', {flag:'wx'});
    console.log(JSON.stringify({pass, frames:frames.length, missing,
        failed:reports.filter(r => r.failedStep || r.isolationFailed).map(r => [r.theme,r.status,r.failedStep ?? 'fixture isolation']),
        layoutFindings:frames.filter(f => !f.fit).map(f => f.file)}));
    if (!pass) process.exitCode = 1;
}
