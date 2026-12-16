// Use no account with action permission. All synthetic writes are handled by the exact notebook fixture.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import {launch, navigate, index, paper} from './fixture.mjs';
import {openTransactions, refusal, indexAudit, consequence} from './transaction-fixture.mjs';

const out = process.env.GS_UI_ARTIFACTS, bundle = path.resolve(process.env.GS_UI_BUNDLE);
const revision = process.env.GS_UI_REVISION;
for (const name of ['revision','complete']) assert.equal((await fs.readFile(path.join(path.dirname(bundle),name),'utf8')).trim(),revision);
assert(out && /^[a-f0-9]{40}$/.test(revision));
await fs.mkdir(out,{recursive:true});
assert.deepEqual(await fs.readdir(out), []);
const cases = [];
const browser = await launch();
const row = (page, id) => page.locator('[data-station-select-id="' + id + '"]');
const paperRow = page => row(page,paper);
const lined = page => paperRow(page).getByRole('button',{name:'Lined',exact:true});
const dotted = page => paperRow(page).getByRole('button',{name:/^Dotted(?:\s*Default)?$/});
const pick = page => row(page,index).getByRole('combobox',{name:'Index style',exact:true});

async function settings(page) {
    if (!await page.locator('.gs26-settings').isVisible()) await navigate(page,'Settings');
    await page.getByRole('navigation',{name:'Settings scope'}).getByRole('button',{name:'Ground Station',exact:true}).click();
    if (!await row(page,paper).isVisible()) await page.locator('[data-station-section="mission"]').click();
    await row(page,paper).waitFor();
}
async function bounded(promise) {
    let timer;
    try {
        return await Promise.race([promise,new Promise((_,reject) => {
            timer = setTimeout(() => reject(new Error('Expected a fixture transaction within 6 s')),6000);
        })]);
    } finally { clearTimeout(timer); }
}
async function picture(page,id) {
    await paperRow(page).scrollIntoViewIfNeeded();
    await page.screenshot({path:path.join(out,id+'.png'),animations:'disabled'});
}
async function run(id, body, access) {
    const result = {id};
    cases.push(result);
    const desk = await openTransactions(browser,access);
    try {
        await settings(desk.page);
        await body(desk,result);
        result.pass = true;
    } catch (error) {
        result.pass = false;
        result.error = error.message.split('\n').slice(0,4).join(' ');
        await picture(desk.page,id+'-failure').catch(()=>{});
    } finally {
        result.traffic = desk.stats();
        try { await desk.close(); }
        catch(error) { result.pass = false; result.isolationError = error.message.split('\n')[0]; }
    }
}

const dialogFor = (page,field) => page.locator('[data-setting-confirm="' + field + '"]');
async function reviewIndex(page, expectedEffect = consequence) {
    await pick(page).selectOption('tab_003');
    const dialog = dialogFor(page,index);
    await dialog.waitFor();
    assert.equal(await dialog.getByRole('heading').innerText(),'Change Index style?');
    assert.equal(await dialog.locator('[data-setting-from]').innerText(),indexAudit.from);
    assert.equal(await dialog.locator('[data-setting-to]').innerText(),indexAudit.to);
    assert.equal(await dialog.locator('[data-setting-affects]').innerText(),expectedEffect);
    await page.waitForFunction(() => document.activeElement?.hasAttribute('data-setting-cancel'));
    assert.equal(await pick(page).inputValue(),'tab_001');
    return dialog;
}

try {
    await run('long-list-same-label', async ({page,arm,attempts,audits}) => {
        const select = pick(page);
        assert(await select.isEnabled(), 'The four-choice notebook selector is editable');
        assert.equal(await select.inputValue(),'tab_001');
        assert.equal(await select.getByRole('option',{name:'Daily',exact:true}).count(),2);
        const dialog = await reviewIndex(page);
        assert.deepEqual(attempts,[]);
        assert.deepEqual(audits,[]);
        await page.screenshot({path:path.join(out,'long-list-confirmation.png'),animations:'disabled'});
        const request = arm(index,'tab_003','accept',indexAudit);
        await dialog.getByTestId('setting-confirm-button').click();
        await bounded(request.started);
        assert.deepEqual(audits,[], 'Audit must wait for the authoritative receipt');
        request.release();
        assert.equal(await bounded(request.complete),'delivered');
        await bounded(request.audited);
        assert.deepEqual(audits,[indexAudit]);
        await page.waitForFunction(() => {
            const s = document.querySelector('[data-station-select-id="notebook_index"] select');
            return s && !s.disabled && s.value === 'tab_003' && s.selectedOptions[0].textContent.trim() === 'Daily';
        });
        await page.reload(); await settings(page);
        assert.equal(await pick(page).inputValue(),'tab_003');
        assert.deepEqual(attempts,[{expected_revision:8,values:{[index]:'tab_003'}}]);
        await picture(page,'long-list-saved');
    });
    for (const [name,level] of [['missing',null],['unknown','future']]) {
        await run('cancel-'+name+'-confirmation-level',async ({page,attempts,audits}) => {
            for (const gesture of ['Cancel','Space','Escape','Tab+Enter']) {
                const effect = level === null ? 'Every user and device connected to this station sees the change.' : consequence;
                const dialog = await reviewIndex(page,effect);
                if (gesture === 'Cancel') await dialog.getByRole('button',{name:'Cancel'}).click();
                else if (gesture === 'Tab+Enter') {
                    await page.keyboard.press('Tab');
                    assert(await dialog.locator('[data-setting-cancel]').evaluate(el => el === document.activeElement));
                    await page.keyboard.press('Enter');
                } else await page.keyboard.press(gesture);
                await dialog.waitFor({state:'detached'});
                await page.waitForFunction(() => {
                    const select = document.querySelector('[data-station-select-id="notebook_index"] select');
                    return select && !select.disabled && select.value === 'tab_001';
                });
            }
            assert.deepEqual(attempts,[]);
            assert.deepEqual(audits,[]);
        },{indexLevel:level});
    }
    await run('consent-without-canonical-receipt',async ({page,arm,audits}) => {
        const dialog = await reviewIndex(page);
        const request = arm(index,'tab_003','unacknowledged');
        await dialog.getByTestId('setting-confirm-button').click();
        await bounded(request.started);
        request.release(); await bounded(request.complete);
        const alert = row(page,index).getByRole('alert');
        await alert.waitFor();
        assert.match(await alert.innerText(),/did not confirm/);
        assert.equal(await pick(page).inputValue(),'tab_001');
        assert.deepEqual(audits,[]);
    });
    await run('retired-view-cannot-consent',async desk => {
        const {page,attempts,audits} = desk;
        const dialog = await reviewIndex(page);
        const before = desk.stats();
        desk.replaceWithViewer();
        // A background account/view replacement can unmount Settings while the dialog
        // owns focus. Retire that view without sending a pointer through the backdrop.
        const overlay = page.locator('.gs26-settings-dialog');
        await overlay.getByRole('button',{name:'Close',exact:true}).evaluate(button => button.click());
        await overlay.waitFor({state:'detached'});
        if (await dialog.isVisible()) await dialog.getByTestId('setting-confirm-button').click();
        await settings(page);
        await row(page,index).getByText('Daily',{exact:true}).waitFor();
        assert(desk.stats().accessReads > before.accessReads && desk.stats().catalogueReads > before.catalogueReads,
            'The reopened viewer read its own grants and catalogue');
        assert.equal(await pick(page).count(),0);
        assert.deepEqual(attempts,[]);
        assert.deepEqual(audits,[]);
    });
    await run('refused-save-reload', async desk => {
        const {page,arm,attempts} = desk;
        assert(await lined(page).isEnabled(), 'The offered notebook preference can be selected');
        const request = arm(paper,'stock_022','refuse');
        await lined(page).click();
        const dialog = dialogFor(page,paper);
        await dialog.waitFor();
        assert.deepEqual(attempts,[]);
        assert.equal(await dialog.locator('[data-setting-from]').innerText(),'Dotted');
        assert.equal(await dialog.locator('[data-setting-to]').innerText(),'Lined');
        await dialog.getByTestId('setting-confirm-button').click();
        await bounded(request.started);
        request.release();
        assert.equal(await bounded(request.complete),'delivered');
        const alert = paperRow(page).getByRole('alert');
        await alert.waitFor();
        assert((await alert.innerText()).includes(refusal), 'Station refusal is visible on the row');
        assert.equal(await dotted(page).getAttribute('aria-pressed'),'true');
        assert.equal(await lined(page).getAttribute('aria-pressed'),'false');
        await picture(page,'save-refused');
        const before = desk.stats().catalogueReads;
        await paperRow(page).getByRole('button',{name:'Reload',exact:true}).click();
        await alert.waitFor({state:'detached'});
        await dotted(page).waitFor();
        assert.equal(await dotted(page).getAttribute('aria-pressed'),'true');
        assert(desk.stats().catalogueReads > before, 'Reload read the authoritative catalogue');
        assert.equal(attempts.length,1, 'Reload did not submit again');
        assert.deepEqual(desk.audits,[]);
    },{paperLevel:'required'});
    await run('pending-repeat', async ({page,arm,attempts}) => {
        const other = lined(page);
        assert(await other.isEnabled(),'The offered notebook preference can be selected');
        await other.scrollIntoViewIfNeeded();
        const box = await other.boundingBox(), point = [box.x+box.width/2,box.y+box.height/2];
        const request = arm(paper,'stock_022','accept');
        await page.mouse.dblclick(...point);
        await bounded(request.started);
        await paperRow(page).getByText('Saving…',{exact:true}).waitFor();
        assert(await other.isDisabled());
        assert.equal(await dotted(page).getAttribute('aria-pressed'),'true', 'Only the last confirmed value is shown while waiting');
        await page.mouse.click(...point);
        assert.equal(attempts.length,1);
        await picture(page,'save-pending');
        request.release();
        assert.equal(await bounded(request.complete),'delivered');
        await page.waitForFunction(() => document.querySelector('[data-station-select-id="notebook_paper"] button[aria-pressed=true]')?.textContent.trim() === 'Lined');
        assert.equal(attempts.length,1);
    });
    await run('late-reply-after-permission-change', async (desk,result) => {
        const {page,arm,attempts} = desk;
        assert(await lined(page).isEnabled(),'The original catalogue grants editing');
        const request = arm(paper,'stock_022','accept');
        await lined(page).click();
        await dialogFor(page,paper).getByTestId('setting-confirm-button').click();
        await bounded(request.started);
        await paperRow(page).getByText('Saving…',{exact:true}).waitFor();
        const overlay = page.locator('.gs26-settings-dialog');
        await overlay.getByRole('button',{name:'Close',exact:true}).click();
        await overlay.waitFor({state:'detached'});
        const before = desk.stats();
        desk.replaceWithViewer();
        await settings(page);
        await page.waitForFunction(() => {
            const r = document.querySelector('[data-station-select-id="notebook_paper"]');
            return r && /Dotted/.test(r.innerText) && !r.querySelector('button[aria-pressed],select');
        });
        assert(desk.stats().accessReads > before.accessReads && desk.stats().catalogueReads > before.catalogueReads);
        request.release();
        result.oldReply = await bounded(request.complete);
        assert(['delivered','cancelled'].includes(result.oldReply));
        await page.evaluate(()=>new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(done))));
        assert.match(await paperRow(page).innerText(),/Dotted/);
        assert.doesNotMatch(await paperRow(page).innerText(),/Lined|Saving/);
        assert.equal(await paperRow(page).locator('button[aria-pressed],select').count(),0);
        assert.equal(attempts.length,1);
        await picture(page,'reopened-viewer');
        assert.deepEqual(desk.audits,[]);
    },{paperLevel:'required'});
} finally {
    const version = browser.version();
    await browser.close();
    await fs.writeFile(path.join(out,'transactions.json'),JSON.stringify({revision,browser:version,cases},null,2)+'\n',{flag:'wx'});
}
for (const c of cases) console.log((c.pass?'PASS ':'FAIL ')+c.id+(c.error?' — '+c.error:''));
if (cases.some(c=>!c.pass)) process.exitCode = 1;
