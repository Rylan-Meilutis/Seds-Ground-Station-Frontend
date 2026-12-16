import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import {large,measure} from './lib/phone-width.mjs';
import {auditText} from './lib/text-audit.mjs';
import {archive,both,legacy,material,openDeletion,partialReason,plain,protectedOnly,recording,rolling} from './fixtures/saved-data-desk.mjs';

const {chromium}=await import(process.env.PLAYWRIGHT_MODULE||'playwright');
const bundle=path.resolve(process.env.GS_UI_BUNDLE||'target/dx/groundstation_frontend/debug/web/public');
const output=process.env.GS_UI_ARTIFACTS;
const browser=await chromium.launch({headless:true,executablePath:process.env.CHROME_BINARY});
const widths=[[320,800],[375,812],[430,932],[768,1024],[1280,800]];
const checks=[],frames=[],errors=[],network=[];
const modal='[data-delete-review]';
const hook=name=>'[data-delete-'+name+']';
const byId=(name,id)=>'[data-delete-'+name+'="'+id+'"]';
const control=(d,item,name='item')=>d.page.locator(byId('kind',item.kind)+' '+byId(name,item.id));
const action=(d,name)=>d.page.locator(modal).locator(hook(name));
const paint=page=>page.evaluate(async()=>{await document.fonts.ready;await new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)));});
const reader={admin:false,grant:true};

async function matrix(d,region,state){
    const page=d.page,root='[data-saved-data-frame]';
    await region.evaluate(el=>el.setAttribute('data-saved-data-frame',''));
    try{
        for(const [width,height] of widths)for(const scale of [1,2]){
            await page.setViewportSize({width,height});
            const font=await region.evaluate(el=>parseFloat(getComputedStyle(el).fontSize));
            try{
                if(scale===2)await large(page,root,true,2);
                await region.evaluate(el=>el.scrollIntoView({block:'center',inline:'nearest',behavior:'instant'}));await paint(page);
                const applied=await region.evaluate(el=>parseFloat(getComputedStyle(el).fontSize));
                assert(Math.abs(applied/font-scale)<0.01,'Wrong text scale');
                const layout=await measure(page,root),text=await page.evaluate(auditText,{root,maxLines:5});
                const headerOverlap=await region.evaluate(el=>{
                    const dialog=el.querySelector('[role="dialog"]');
                    if(!dialog)return 0;
                    const bottom=Math.max(0,...[...document.querySelectorAll('.gs26-header-row')].map(n=>n.getBoundingClientRect().bottom));
                    return Math.max(0,bottom-dialog.getBoundingClientRect().top);
                });
                const view=await page.evaluate(()=>[innerWidth,innerHeight,matchMedia('(prefers-color-scheme: dark)').matches]);
                assert.deepEqual(view,[width,height,d.theme==='dark']);
                const file=[state,d.theme,width,scale*100].join('-')+'.png';
                if(output)await page.screenshot({path:path.join(output,file),animations:'disabled'});
                frames.push({state,theme:d.theme,width,height,scale,file,layout,text,headerOverlap});
            }finally{if(scale===2)await large(page,root,false);}
        }
    }finally{
        await region.evaluate(el=>el.removeAttribute('data-saved-data-frame'));
        await page.setViewportSize({width:1280,height:800});
    }
}

async function quiet(d){
    await paint(d.page);
    d.verify();
}
async function expectFocus(d,locator){
    const handle=await locator.elementHandle();
    try{await d.page.waitForFunction(el=>el===document.activeElement,handle,{timeout:3000});}
    finally{await handle.dispose();}
}
async function keyboardInert(d,button){
    await button.focus();
    assert(await button.evaluate(el=>el===document.activeElement),'Danger control must receive keyboard focus');
    for(const key of ['Enter','Space']){
        const sent=d.calls.length;
        await button.press(key);
        await quiet(d);
        assert(await button.isVisible(),'Keyboard advanced confirmation');
        assert.equal(d.calls.length,sent,'Keyboard sent a new request');
    }
}
async function start(d,items,opener=control(d,items[0])){
    d.preview(items);
    await opener.click();
    await action(d,'cancel').waitFor();
    const dialog=d.page.locator(modal);
    await dialog.locator(byId('plan',items[0].id)).waitFor();
    await expectFocus(d,action(d,'cancel'));
    await quiet(d);
    return dialog;
}
async function scope(dialog,items){
    assert.equal(await dialog.locator('[data-delete-plan]').count(),items.length);
    // Expand native, presentational disclosures so reviewers can inspect every file and link.
    for(const item of items){
        const expected=material(item,plain);
        const row=dialog.locator(byId('plan',item.id));
        for(const summary of await row.locator('details:not([open]) > summary').all())await summary.click();
        const text=(await row.innerText()).replaceAll('\u200b','');
        assert(text.includes(expected.label),'Wrong selected name '+item.id);
        assert(text.includes(item.id),'Missing selected ID '+item.id);
        const hasBytes=(t,n)=>new RegExp('(?:^|\\D)'+n+'\\s+bytes\\b','i').test(t);
        assert(hasBytes(text,expected.bytes),'Wrong item size '+item.id);
        assert.equal(await row.locator('[data-delete-file]').count(),expected.files.length);
        for(const file of expected.files){
            const entry=row.locator(byId('file',file.path));
            await entry.waitFor();
            const line=(await entry.innerText()).replaceAll('\u200b','');
            assert(line.includes(file.path)&&hasBytes(line,file.bytes),'Wrong file path or size '+file.path);
        }
        assert.equal(await row.locator('[data-delete-link-action]').count(),expected.linked.length);
        for(const linked of expected.linked){
            const entry=row.locator(byId('link-action',linked.action)).filter({hasText:linked.label});
            assert.equal(await entry.count(),1,'Link disposition for '+linked.label);
            assert((await entry.innerText()).includes(linked.id)&&(await entry.innerText()).includes(linked.note),'Missing link ID or note');
        }
        for(const warning of [expected.protected_reason,expected.consequence].filter(Boolean))
            assert((await dialog.innerText()).includes(warning),'Missing station warning '+warning);
    }
}
async function closeAndReturn(d,opener,method){
    if(method==='Escape')await d.page.keyboard.press('Escape');
    else await action(d,method).click();
    await d.page.locator(modal).waitFor({state:'hidden'});
    if(opener)await expectFocus(d,opener);
    await quiet(d);
}
async function legacyRows(d){
    const summary=d.page.locator('.gs26-recording-store summary').filter({hasText:/Other saved recordings/i});
    await summary.waitFor();
    if(!await summary.evaluate(el=>el.parentElement.open))await summary.click();
}
async function waitForResult(d){
    await action(d,'close').waitFor();
    await quiet(d);
}
async function permissions(d,{grant}){
    await legacyRows(d);
    const doc=d.page;
    await doc.locator('article[data-fire="fire-a"]').waitFor();
    assert.equal(await doc.locator(byId('item',rolling)+','+byId('pick',rolling)).count(),0,'Rolling item offered for removal');
    for(const item of [recording(legacy),recording('cap-a'),archive('fire-a')]){
        for(const hook of ['item','pick']){
            const target=control(d,item,hook);
            if(grant){await target.waitFor();assert(await target.isEnabled());}
            else assert.equal(await target.isVisible()?await target.isEnabled():false,false,'Missing grant enables '+item.kind);
        }
    }
    if(!grant){
        const store=d.page.locator('.gs26-recording-store');
        assert.equal(await store.getByRole('button',{name:/delete/i}).evaluateAll(els=>els.filter(el=>!el.disabled).length),0,'Legacy admin shortcut remained');
    }
    assert.equal(d.calls.length,0);
}
async function ordinary(d){
    await legacyRows(d);
    const items=[recording(legacy)],opener=control(d,items[0]);
    let review=await start(d,items);await scope(review,items);await matrix(d,review,'ordinary-preview');
    await closeAndReturn(d,opener,'Escape');
    await start(d,items);await closeAndReturn(d,opener,'cancel');
    review=await start(d,items);
    for(const key of ['Enter','Space']){
        const body=review.locator('[data-delete-content]');
        await body.focus();await body.press(key);
        await quiet(d);
        assert(await action(d,'confirm').isVisible());
    }
    await keyboardInert(d,action(d,'confirm'));
    d.preview(items);d.execute(items);
    await action(d,'confirm').click();await waitForResult(d);
    assert(!await action(d,'confirm').isVisible());
    assert(/deleted|removed/i.test(await review.innerText()),'Ordinary outcome missing');
    await closeAndReturn(d,null,'close');
    await opener.waitFor({state:'detached'});
}
async function enterProtected(d,accepted){
    const next=action(d,'continue');
    const ack=action(d,'accepted');
    await next.waitFor();
    if(accepted){
        assert(await next.isDisabled()&&await ack.isVisible()&&!await ack.isChecked(),'Missing accepted-fire acknowledgement gate');
        await ack.check();
        assert(await next.isEnabled());
    }else assert.equal(await ack.count(),0);
    await next.click();
    const final=action(d,'protected');
    await final.waitFor();
    await expectFocus(d,action(d,'cancel'));
    if(accepted){
        assert(await ack.isChecked());
        await ack.uncheck();assert(await final.isDisabled());await ack.check();
    }
    assert(await final.isEnabled(),'Missing protected confirmation');
    await keyboardInert(d,final);
    await quiet(d);
    return final;
}
async function protectedArchive(d,changed=false){
    const items=[archive('fire-a')],opener=control(d,items[0]),review=await start(d,items);
    await scope(review,items);
    if(!changed)await matrix(d,review,'accepted-preview');
    const final=await enterProtected(d,true);
    if(!changed)await matrix(d,review,'accepted-extra-confirmation');
    d.preview(items,both,{changed});
    if(!changed)d.execute(items,both);
    await final.click();await waitForResult(d);
    if(changed){
        assert.equal(d.calls.filter(r=>r.path.endsWith('/delete')).length,0);
        assert.match(await review.getByRole('alert').innerText(),/changed.*nothing was deleted/i);
        await matrix(d,review,'changed-preview');
        await closeAndReturn(d,opener,'close');
        await start(d,items);
        const ack=action(d,'accepted');
        if(await ack.isVisible())assert(!await ack.isChecked(),'Old acknowledgement reused');
        await closeAndReturn(d,opener,'cancel');
    }else{
        await closeAndReturn(d,null,'close');await opener.waitFor({state:'detached'});
    }
}
async function multiple(d,kind){
    const items=kind==='recording'?['cap-a','cap-b'].map(recording):['fire-a','fire-b'].map(archive);
    const picker=d.page.locator('#recording-picker-export');
    const picked=await picker.getAttribute('data-recording-picked');
    for(const item of items)await control(d,item,'pick').check();
    assert.equal(await picker.getAttribute('data-recording-picked'),picked,'Multi-select changed export choice');
    const opener=d.page.locator(byId('kind',kind)+' '+hook('selected'));
    const review=await start(d,items,opener);await scope(review,items);
    if(kind==='recording')await matrix(d,review,'multiple-preview');
    const flags=kind==='recording'?protectedOnly:both;
    const final=await enterProtected(d,flags.accepted_fire);
    d.preview(items,flags);d.execute(items,flags,{failed:items[1].id});
    await final.click();await waitForResult(d);
    const removed=review.locator(byId('plan',items[0].id)),failed=review.locator(byId('plan',items[1].id));
    assert(await removed.getByText('Deleted',{exact:true}).isVisible());
    assert(await failed.getByText('Deletion failed',{exact:true}).isVisible());
    assert.match(await review.getByRole('status').innerText(),/Deleted 1\. Not deleted 1\. Freed \d+ bytes/i);
    assert((await failed.innerText()).includes(partialReason),'Missing per-item failure');
    if(kind==='recording')await matrix(d,review,'partial-outcome');
    await closeAndReturn(d,null,'close');
    await control(d,items[0]).waitFor({state:'detached'});
    assert(await control(d,items[1],'pick').isChecked(),'Failed item lost its selection');
}
async function doubleClickProtected(d){
    await start(d,[recording('cap-a')]);
    const proceed=action(d,'continue');
    assert(await proceed.isEnabled());
    await proceed.dblclick();
    await action(d,'protected').waitFor({timeout:4000});
    await expectFocus(d,action(d,'cancel'));
    await quiet(d);
    assert.equal(d.calls.length,1,'Double-click must not confirm a protected item');
    await closeAndReturn(d,null,'cancel');
}

async function losesAccess(d){
    await legacyRows(d);
    const item=recording(legacy);
    await start(d,[item]);
    d.revoke();
    await action(d,'confirm').click();
    await d.page.locator('.gs26-recording-store [data-delete-denied]').waitFor();
    await d.page.locator(modal).waitFor({state:'detached'});
    assert.equal(await control(d,item).count(),0,'Do not keep a revoked delete button');
    assert.equal(d.calls.length,1,'No preview or execution after losing permission');
    await quiet(d);
}

async function run(theme,name,options,test){
    const d=await openDeletion(browser,bundle,theme,options);
    d.theme=theme;
    try{
        await d.tab('data-export');
        await d.page.locator('.gs26-recording-store .gs26-capture').first().waitFor();
        await d.accessReady();
        await test(d);checks.push({theme,name});
    }finally{
        try{await d.finish();}finally{network.push({theme,name,calls:d.calls,...d.log});}
    }
}
try{
    if(output)await fs.mkdir(output,{recursive:true});
    for(const theme of ['light','dark']){
        const scenarios=[
            ['admin-granted',{admin:true,grant:true},d=>permissions(d,{grant:true})],
            ['admin-missing-grant',{admin:true,grant:false},d=>permissions(d,{grant:false})],
            ['reader-missing-grant',{admin:false,grant:false},d=>permissions(d,{grant:false})],
            ['viewer-explicit-grant',reader,async d=>{
                await permissions(d,{grant:true});const items=[recording('cap-b')],opener=control(d,items[0]);
                await start(d,items);await closeAndReturn(d,opener,'cancel');
            }],
            ['double-click-protected',{},doubleClickProtected],
            ['grant-revoked',{},losesAccess],
            ['ordinary-recording',{},ordinary],['protected-accepted-archive',{},d=>protectedArchive(d)],
            ['changed-protected-preview',{},d=>protectedArchive(d,true)],
            ['multiple-recordings-partial',{},d=>multiple(d,'recording')],
            ['multiple-archive-partial',{},d=>multiple(d,'fire_archive')],
        ];
        for(const [name,options,test] of scenarios){
            try{await run(theme,name,options,test);}
            catch(e){errors.push({theme,name,error:e.stack??String(e)});console.error(theme,name,String(e));}
        }
    }
}finally{
    await browser.close();
    if(output)await fs.writeFile(path.join(output,'saved-data-deletion.json'),JSON.stringify({checks,frames,errors,network},null,2)+'\n');
}
const bad=frames.filter(f=>f.headerOverlap>1||f.layout.doc>1||f.layout.out.length||f.text.error||f.text.overlaps.length||f.text.walls.length);
assert.deepEqual(errors,[],'Synthetic deletion scenarios');
assert.equal(checks.length,22);
assert.equal(frames.length,120);
assert.deepEqual(bad.map(f=>({state:f.state,theme:f.theme,width:f.width,scale:f.scale,layout:f.layout.out,text:f.text})),[],'Deletion review layout');
console.log(checks.length+' scenarios, '+frames.length+' frames, no layout findings.');
