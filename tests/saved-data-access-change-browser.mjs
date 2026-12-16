// A station permission hint may arrive without a change of login, role or socket.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import {openDeletion,recording} from './fixtures/saved-data-desk.mjs';

const {chromium}=await import(process.env.PLAYWRIGHT_MODULE||'playwright');
const bundle=path.resolve(process.env.GS_UI_BUNDLE);
const output=path.resolve(process.env.GS_UI_ARTIFACTS);
const browser=await chromium.launch({headless:true,executablePath:process.env.CHROME_BINARY});
const settings='/api/station/settings/access';
const cases=[];
const paint=page=>page.evaluate(()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r))));

async function sample(theme,width,review){
    const name=[theme,width,review?'review':'selection'].join('-');
    const state={name,checks:[],failures:[]};
    const check=(key,value)=>{
        state.checks.push({key,passed:Boolean(value)});
        if(!value)state.failures.push(key);
    };
    cases.push(state);
    const d=await openDeletion(browser,bundle,theme,{admin:false,grant:true});
    const {page,log}=d;
    const item=recording('cap-b');
    const pick=page.locator('[data-delete-kind="recording"] [data-delete-pick="cap-b"]');
    const del=page.locator('[data-delete-kind="recording"] [data-delete-item="cap-b"]');
    const dialog=page.locator('[data-delete-review]');
    const shot=async stage=>{
        await paint(page);
        await page.screenshot({path:path.join(output,name+'-'+stage+'.png'),animations:'disabled'});
    };
    const hint=async editable=>{
        if(editable)d.restoreDeleteAccess();
        else d.revoke();
        const before=log.reads[settings]||0;
        const session=page.waitForResponse(r=>new URL(r.url()).pathname==='/api/auth/session' && r.status()===200);
        d.sessionChanged();
        await (await session).finished();
        const deadline=Date.now()+3000;
        while(Date.now()<deadline && (log.reads[settings]||0)===before)await paint(page);
        const requested=log.reads[settings]>before;
        check(editable?'grant rechecked':'revocation rechecked',requested);
        return requested;
    };
    try{
        await d.tab('data-export');
        await d.accessReady();
        await pick.waitFor();
        await page.setViewportSize({width,height:width===430?932:800});
        const store=page.locator('.gs26-recording-store');
        await store.evaluate(el=>{el.dataset.accessProbe='same-page';});
        await pick.check();
        check('initial selection',await pick.isChecked());
        if(review){
            d.preview([item]);
            await del.click();
            await dialog.locator('[data-delete-plan="cap-b"]').waitFor();
        }
        await shot('granted');
        const sockets=log.socketOpened;
        const release=d.hold(settings);
        let denial;
        try{
            if(await hint(false))denial=d.accessResponse(200);
            await paint(page);
            check('review closed before grant response',!await dialog.count());
            check('controls gone while checking',!await page.locator('[data-delete-item]').count());
            await shot('checking');
        }finally{release();}
        if(denial)await (await denial).finished();
        await paint(page);
        check('controls stay gone',!await page.locator('[data-delete-item]').count());
        check('review remains closed',!await dialog.count());
        await shot('revoked');
        await hint(true);
        await del.waitFor();
        await pick.waitFor();
        await paint(page);
        check('no restored selection',!await pick.isChecked());
        check('no restored review',!await dialog.count() && await del.isEnabled());
        check('station socket preserved',log.socketOpened===sockets && !log.socketClosed);
        check('page preserved',await store.getAttribute('data-access-probe')==='same-page');
        check('preview only',d.calls.length===(review?1:0) && d.calls.every(c=>c.path==='/api/data/delete/preview'));
        await shot('restored');
    }finally{
        state.sockets=log.socketOpened;
        state.accessReads=log.reads[settings];
        state.requests=d.calls.map(c=>c.path);
        await d.finish();
    }
}
try{
    await fs.mkdir(output,{recursive:true});
    for(const theme of ['light','dark'])for(const width of [430,1280])
        for(const review of [false,true])await sample(theme,width,review);
}finally{
    await browser.close();
    await fs.writeFile(path.join(output,'access-changes.json'),JSON.stringify(cases,null,2)+'\n');
}
assert.equal(cases.length,8);
assert.deepEqual(cases.flatMap(c=>c.failures.map(f=>c.name+' '+f)),[]);
console.log(cases.reduce((sum,c)=>sum+c.checks.length,0)+' saved-data permission checks passed');
