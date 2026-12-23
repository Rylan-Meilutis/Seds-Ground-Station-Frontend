import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import {large,measure} from './lib/phone-width.mjs';
import {auditText} from './lib/text-audit.mjs';
import {verifyLegacyFilenameFit} from './lib/legacy-recording-fit.mjs';
import {archive,both,legacy,material,openDeletion,partialReason,plain,protectedOnly,recording,rolling} from './fixtures/saved-data-desk.mjs';

const {chromium}=await import(process.env.PLAYWRIGHT_MODULE||'playwright');
const bundle=path.resolve(process.env.GS_UI_BUNDLE||'target/dx/groundstation_frontend/debug/web/public');
const output=process.env.GS_UI_ARTIFACTS;
const browser=await chromium.launch({headless:true,executablePath:process.env.CHROME_BINARY});
const widths=[[320,800],[375,812],[430,932],[768,1024],[1280,800]];
const checks=[],frames=[],errors=[],network=[],permissionLayout=[];
const modal='[data-delete-review]';
const hook=name=>'[data-delete-'+name+']';
const byId=(name,id)=>'[data-delete-'+name+'="'+id+'"]';
const control=(d,item,name='item')=>d.page.locator(byId('kind',item.kind)+' '+byId(name,item.id));
const action=(d,name)=>d.page.locator(modal).locator(hook(name));
const paint=page=>page.evaluate(async()=>{await document.fonts.ready;await new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)));});
const reader={admin:false,grant:true};
const followupOnly=process.argv.includes('--delete-follow-up-only');
const refusalOnly=process.argv.includes('--delete-refusals-only');
const outcomesOnly=process.env.GS_SAVED_DATA_REVIEW==='outcomes';
assert([outcomesOnly,refusalOnly,followupOnly].filter(Boolean).length<=1,'Select one focused mode');

// Measure the ink for each word, including punctuation attached to its last letter.
function permissionText(row){
    const findings=[];
    function lines(element){
        const box=element.getBoundingClientRect();
        const walker=document.createTreeWalker(element,NodeFilter.SHOW_TEXT);
        const byLine=new Map();
        let outside=false;
        while(walker.nextNode()){
            const node=walker.currentNode;
            for(const token of node.data.matchAll(/\S+/gu)){
                const fragments=new Map();
                const range=document.createRange();
                let offset=token.index;
                for(const char of token[0]){
                    range.setStart(node,offset);
                    offset+=char.length;
                    range.setEnd(node,offset);
                    const rect=range.getBoundingClientRect();
                    if(!rect.width||!rect.height){outside=true;continue;}
                    const top=Math.round(rect.top);
                    fragments.set(top,(fragments.get(top)??'')+char);
                    outside ||= rect.left<box.left-1||rect.right>box.right+1||rect.top<box.top-1||rect.bottom>box.bottom+1;
                }
                if(fragments.size>1)findings.push('Permission prompt word wraps: '+token[0]);
                for(const [top,fragment] of fragments){
                    const words=byLine.get(top)??[];
                    words.push(fragment);
                    byLine.set(top,words);
                }
            }
        }
        if(outside||!byLine.size)findings.push('Permission prompt text clipped: '+element.textContent.trim());
        const result=[...byLine.values()].map(words=>words.join(' '));
        for(const line of result)if(!/[\p{L}\p{N}]/u.test(line))findings.push('Permission prompt punctuation on its own line: '+line);
        return result;
    }
    const notice=row.querySelector('[data-delete-denied]'),retry=row.querySelector('[data-delete-retry]');
    const status=notice.getBoundingClientRect(),button=retry.getBoundingClientRect();
    const sideBySide=button.left>=status.right-1&&button.top<status.bottom&&button.bottom>status.top;
    if(!sideBySide&&button.top<status.bottom-1)findings.push('Permission prompt controls overlap or are out of order');
    return {noticeLines:lines(notice),retryLines:lines(retry),findings};
}

async function matrix(d,region,state,readPermission=false){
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
                const {headerOverlap,inset}=await region.evaluate(el=>{
                    const dialog=el.querySelector('[role="dialog"]');
                    if(!dialog)return {headerOverlap:0};
                    const bottom=Math.max(0,...[...document.querySelectorAll('.gs26-header-row')].map(n=>n.getBoundingClientRect().bottom));
                    const box=dialog.getBoundingClientRect();
                    const gutter=parseFloat(getComputedStyle(dialog).getPropertyValue('--gs-space-3'));
                    return {headerOverlap:Math.max(0,bottom-box.top),inset:{
                        left:box.left,right:innerWidth-box.right,gutter,
                    }};
                });
                if(inset&&!(inset.gutter>0&&Math.min(inset.left,inset.right)>=inset.gutter-0.5))
                    layout.out.push('Review outside its phone gutter: '+JSON.stringify(inset));
                // UI-STYLE §9: no full-width buttons on desktop. The footer's buttons keep their
                // own width and sit at the dialog's right edge.
                if(width>=768){
                    const footer=await region.evaluate(el=>{
                        const row=el.querySelector('[role="dialog"] footer');
                        if(!row)return null;
                        const box=row.getBoundingClientRect(),pad=parseFloat(getComputedStyle(row).paddingRight)||0;
                        const buttons=[...row.querySelectorAll(':scope > button')].filter(b=>b.getClientRects().length&&!b.matches('[data-delete-protected]'));
                        return {footer:box.width,right:box.right-pad,buttons:buttons.map(b=>{const r=b.getBoundingClientRect();return {text:b.innerText.trim(),width:r.width,right:r.right,top:r.top};})};
                    });
                    if(footer?.buttons.length){
                        const wide=footer.buttons.filter(b=>b.width>footer.footer/2);
                        if(wide.length)layout.out.push('Full-width dialog buttons on desktop: '+JSON.stringify(wide));
                        const last=footer.buttons.reduce((a,b)=>b.right>a.right?b:a);
                        if(Math.abs(last.right-footer.right)>1)layout.out.push('Dialog buttons not right-aligned: '+JSON.stringify(footer));
                    }
                }
                if(state==='accepted-preview'||state==='accepted-extra-confirmation'){
                    const info=await region.evaluate(el=>{
                        const box=el.querySelector('[data-delete-accepted]');
                        const label=box?.closest('label');
                        const content=el.querySelector('[data-delete-content]');
                        const rect=label?.getBoundingClientRect(), panel=content?.getBoundingClientRect();
                        return {
                            visible:!!rect && !!panel && rect.top>=panel.bottom-1 && rect.bottom<=innerHeight &&
                                rect.left>=0 && rect.right<=innerWidth && rect.height>=44 && panel.height>0,
                            inFooter:!!box?.closest('footer'),
                            checked:box?.checked,
                        };
                    });
                    assert.deepEqual(info,{visible:true,inFooter:true,checked:state==='accepted-extra-confirmation'},
                        'Keep the acknowledgement visible beside the disabled action at '+width+' × '+scale);
                }
                const view=await page.evaluate(()=>[innerWidth,innerHeight,matchMedia('(prefers-color-scheme: dark)').matches]);
                assert.deepEqual(view,[width,height,d.theme==='dark']);
                if(readPermission){
                    const reading=await region.evaluate(permissionText);
                    reading.findings.push(...layout.out,...text.overlaps,...text.walls);
                    if(layout.doc>1||text.error)reading.findings.push('Permission prompt layout audit failed');
                    permissionLayout.push({state,theme:d.theme,width,height,scale,...reading});
                    continue;
                }
                const file=[state,d.theme,width,scale*100].join('-')+'.png';
                if(output)await page.screenshot({path:path.join(output,file),animations:'disabled'});
                frames.push({state,theme:d.theme,width,height,scale,file,layout,text,headerOverlap,inset});
            }finally{if(scale===2)await large(page,root,false);}
        }
    }finally{
        await region.evaluate(el=>el.removeAttribute('data-saved-data-frame'));
        await page.setViewportSize({width:1280,height:800});
    }
}

async function measurePermission(d,state,message){
    const notice=d.page.locator('.gs26-recording-store [data-delete-denied]');
    assert.equal(await notice.innerText(),message);
    const prompt=notice.locator('..');
    assert(await prompt.getByRole('status').isVisible());
    const retry=prompt.getByRole('button',{name:'Check permission again',exact:true});
    assert(await retry.isVisible()&&await retry.isEnabled());
    await matrix(d,prompt,state,true);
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
async function reviewTabOrder(d){
    const menu=d.page.locator('.gs26-header-row .gs26-utility-menu:visible').first();
    assert(await menu.locator(':scope > summary').isVisible());
    assert(!await menu.evaluate(node=>node.open));
    const controls=await d.page.locator('.gs26-header-row *,[data-delete-review] *').evaluateAll(
        els=>els.filter(el=>el.tabIndex>=0).length);
    const requests=d.calls.length;
    for(const key of ['Tab','Shift+Tab']){
        await expectFocus(d,action(d,'cancel'));
        let tools=false,returned=false;
        for(let step=0;step<=controls;step++){
            await d.page.keyboard.press(key);
            const focus=await d.page.evaluate(()=>{
                const el=document.activeElement;
                return {
                    allowed:!!el.closest('.gs26-header-row,[data-delete-review]') && el.checkVisibility(),
                    tools:el.matches('.gs26-utility-menu > summary'),
                    cancel:el.matches('[data-delete-cancel]'),
                };
            });
            assert(focus.allowed,key+' reached an unavailable control');
            tools||=focus.tools;
            if(focus.cancel){returned=true;break;}
        }
        assert(tools&&returned,key+' must visit Tools and return to Cancel');
    }
    assert(!await menu.evaluate(node=>node.open));
    assert.equal(d.calls.length,requests);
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
        // The station's label names the item; its id would only stand in for a missing label.
        // (A legacy recording's id is also its file name, which the file list shows.)
        const idLines=text.split('\n').filter(line=>line.trim()===item.id).length;
        assert.equal(idLines,expected.files.filter(f=>f.path===item.id).length,'Raw ID shown beside its label '+item.id);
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
            const linkText=await entry.innerText();
            assert(linkText.includes(linked.note),'Missing link note');
            assert(!linkText.split('\n').some(line=>line.trim()===linked.id),'Raw link ID shown beside its label '+linked.id);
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
    await expectFocus(d,d.page.locator('.gs26-recording-store').getByRole('heading').first());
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
    const collection=kind==='recording'?'.gs26-recording-store':'[data-fire-archive]';
    await expectFocus(d,d.page.locator(collection).getByRole('heading').first());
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

async function losesAccess(d,state='permission-denied'){
    await legacyRows(d);
    const item=recording(legacy);
    await start(d,[item]);
    d.revoke();
    await action(d,'confirm').click();
    await d.page.locator('.gs26-recording-store [data-delete-denied]').waitFor();
    await d.page.locator(modal).waitFor({state:'detached'});
    assert.equal(await control(d,item).count(),0,'Do not keep a revoked delete button');
    assert.equal(d.calls.length,1,'No preview or execution after losing permission');
    await measurePermission(d,state,'No permission to delete.');
    await quiet(d);
}

async function escapeDuringPreview(d){
    await legacyRows(d);
    const items=[recording(legacy)],review=await start(d,items);
    let release;
    const wait=new Promise(resolve=>{release=resolve;});
    d.preview(items,plain,{wait});
    let request,cancelled=false;
    try{
        [request]=await Promise.all([d.nextPreviewRequest(),action(d,'confirm').click()]);
        await action(d,'confirm').waitFor({state:'detached'});
        await paint(d.page);
        const reachedCancel=await action(d,'cancel').evaluate(button=>button===document.activeElement);
        for(const key of ['Tab','Tab','Shift+Tab','Shift+Tab']){
            await d.page.keyboard.press(key);
            assert(await d.page.evaluate(()=>!!document.activeElement.closest('[data-delete-review],.gs26-header-row')),
                'Tab reached the covered workspace');
        }
        // A pending re-render can temporarily return focus to the document.
        await d.page.evaluate(()=>document.activeElement.blur());
        await d.page.keyboard.press('Escape');
        await paint(d.page);
        cancelled=await review.count()===0;
        // Let an older UI leave the pending review before the mock answers.
        if(!cancelled)await action(d,'cancel').click();
        assert(reachedCancel,'Checking did not restore focus to Cancel');
    }finally{release();}
    const response=await request.response();
    if(response)await response.finished();
    await quiet(d);
    assert(cancelled,'Escape missed the pending second preview after the focused confirmation disappeared');
    assert.equal(await review.count(),0,'The late preview restored a cancelled review');
    assert.deepEqual(d.calls.map(call=>call.path),['/api/data/delete/preview','/api/data/delete/preview']);
}

async function crossCollectionAccess(d){
    const other=archive('fire-a');
    for(const name of ['item','pick']){
        await control(d,other,name).waitFor();
        assert(await control(d,other,name).isEnabled());
    }
    await losesAccess(d,'cross-collection-denied');
    for(const name of ['item','pick'])
        assert.equal(await control(d,other,name).count(),0,'Archive retained '+name+' after the recording panel observed a denial');
    const otherBulk=d.page.locator(byId('kind','fire_archive')+' '+hook('selected'));
    assert.equal(await otherBulk.count(),0,'Archive retained bulk deletion after a denial');
}

async function retryTransientAccess(d){
    await legacyRows(d);
    const item=recording(legacy),opener=control(d,item),review=await start(d,[item]);
    d.accessAvailable(false);
    const [failure]=await Promise.all([d.accessResponse(503),action(d,'confirm').click()]);
    await failure.finished();
    await review.waitFor({state:'detached'});
    await quiet(d);
    assert.equal(await opener.count(),0,'An unavailable grant left Delete available');
    await measurePermission(d,'permission-unavailable',"Couldn't check permission.");
    const retry=d.page.locator('.gs26-recording-store '+hook('retry'));
    assert(await retry.isVisible(),'A temporary grant read failure offered no retry');
    d.accessAvailable(true);
    const [recovery]=await Promise.all([d.accessResponse(200),retry.click()]);
    await recovery.finished();
    await opener.waitFor();
    assert(await opener.isEnabled(),'Fresh read did not restore the eligible action');
    await quiet(d);
    assert.equal(await review.count(),0,'Permission recovery reopened the previous confirmation');
    assert.equal(d.calls.length,1,'A grant retry must only read access');
    await start(d,[item]);
    await closeAndReturn(d,opener,'cancel');
    assert(d.calls.every(call=>call.path==='/api/data/delete/preview' && !call.protected && !call.accepted_fire));
}

async function failedLinkEffects(d){
    const items=['cap-b','cap-a'].map(recording);
    for(const item of items)await control(d,item,'pick').check();
    const bulk=d.page.locator(byId('kind','recording')+' '+hook('selected'));
    const review=await start(d,items,bulk);
    const final=await enterProtected(d,false);
    d.preview(items,protectedOnly);
    d.execute(items,protectedOnly,{failed:'cap-a'});
    await final.click();
    await waitForResult(d);
    const successful=review.locator(byId('plan','cap-b')),failed=review.locator(byId('plan','cap-a'));
    assert(await successful.getByText('Deleted',{exact:true}).isVisible());
    assert(await failed.getByText('Deletion failed',{exact:true}).isVisible());
    assert((await failed.innerText()).includes(partialReason));
    for(const [action,label,heading] of [['deleted','First report','Planned for deletion'],['kept','Retained archive entry','Planned to keep']]){
        assert(await failed.locator(byId('link-action',action)).filter({hasText:label}).isVisible());
        assert(await failed.getByRole('heading',{name:heading,exact:true}).isVisible(),'Failed row lacks the heading '+heading);
    }
    assert.equal(await failed.getByRole('heading',{name:/^(Included in deletion|Kept)$/}).count(),0);
    await closeAndReturn(d,null,'close');
}

async function protectedAfterPreview(d){
    await legacyRows(d);
    const items=[recording(legacy)],opener=control(d,items[0]);
    const review=await start(d,items);
    d.preview(items);d.execute(items,plain,{newProtection:true});
    await action(d,'confirm').click();
    await waitForResult(d);
    const row=review.locator(byId('plan',legacy));
    assert.match(await review.innerText(),/Deleted 0\. Not deleted 1\. Freed 0 bytes\./);
    assert((await row.innerText()).includes('This recording is now protected.'));
    assert.equal(await action(d,'confirm').count(),0);
    assert.equal(d.calls.length,3);
    await matrix(d,review,'protection-changed');
    assert(await row.getByRole('heading',{name:'Planned for deletion',exact:true}).isVisible(),
        'Newly protected result must mark links as planned');
    assert.equal(await row.getByRole('heading',{name:/^(Included in deletion|Kept)$/}).count(),0);
    assert(await row.getByText('Not deleted. Confirmation required.',{exact:true}).isVisible());
    await closeAndReturn(d,null,'close');
    await legacyRows(d);
    assert(await opener.isVisible());
    assert.equal(d.calls.length,3);
}

async function sharedFile(d){
    const items=['cap-b','cap-a'].map(recording);
    for(const item of items)await control(d,item,'pick').check();
    d.preview(items,plain,{sharedFile:true});
    const bulk=d.page.locator(byId('kind','recording')+' '+hook('selected'));
    await bulk.click();
    const review=d.page.locator(modal);
    await review.locator(byId('plan','cap-a')).waitFor();
    await quiet(d);
    assert.equal(await review.locator('[data-delete-plan]').count(),2);
    assert.equal(await review.locator('[data-delete-confirm],[data-delete-continue],[data-delete-protected]').count(),0);
    assert.equal(d.calls.length,1);
    await matrix(d,review,'shared-file');
    assert((await review.innerText()).includes('Cancel and choose only one of the records that share a file.'),
        'Shared file must explain how to narrow the selection');
    await closeAndReturn(d,bulk,'cancel');
    assert.equal(d.calls.length,1);
}

async function run(theme,name,options,test){
    const d=await openDeletion(browser,bundle,theme,options);
    d.theme=theme;
    try{
        if(!options.splitSetup){
            await d.tab('data-export');
            await d.page.locator('.gs26-recording-store .gs26-capture').first().waitFor();
            await d.accessReady();
        }
        await test(d);checks.push({theme,name});
    }finally{
        try{await d.finish();}finally{network.push({theme,name,calls:d.calls,...d.log});}
    }
}
try{
    if(output)await fs.mkdir(output,{recursive:true});
    for(const theme of ['light','dark']){
        const scenarios=[
            ['admin-granted',{admin:true,grant:true},async d=>{
                await permissions(d,{grant:true});
                await verifyLegacyFilenameFit(d.page,[legacy,rolling]);
            }],
            ['admin-missing-grant',{admin:true,grant:false},d=>permissions(d,{grant:false})],
            ['reader-missing-grant',{admin:false,grant:false},d=>permissions(d,{grant:false})],
            ['viewer-explicit-grant',reader,async d=>{
                await permissions(d,{grant:true});const items=[recording('cap-b')],opener=control(d,items[0]);
                const name=await opener.getAttribute('aria-label');
                assert(name);
                const sameName=d.page.getByRole('button',{name,exact:true});
                const initial=await sameName.count();
                assert(initial>0);
                const store=d.page.locator('.gs26-recording-store');
                await store.evaluate(el=>el.setAttribute('aria-hidden','false'));
                const dialog=await start(d,items);
                await reviewTabOrder(d);
                const covered=await d.page.evaluate(()=>{
                    const nodes=[...document.querySelectorAll('[data-delete-kind]')];
                    return {
                        count:nodes.length,
                        behind:nodes.every(node=>!!node.closest('[inert]') && !!node.closest('[aria-hidden="true"]')),
                        uncovered:![...document.querySelectorAll('.gs26-header-row,[data-delete-review]')]
                            .some(node=>node.closest('[inert],[aria-hidden="true"]')),
                    };
                });
                assert(covered.count>0 && covered.behind,'Covered saved-data controls remain available');
                assert(covered.uncovered,'Review or station header is inaccessible');
                assert.equal(await sameName.count(),0,'A covered deletion control is still discoverable by role');
                assert(await dialog.getByRole('button',{name:'Cancel',exact:true}).isVisible());
                await closeAndReturn(d,opener,'cancel');
                assert(await opener.evaluate(node=>!node.closest('[inert]')),'Collection was not restored');
                assert.equal(await store.getAttribute('aria-hidden'),'false','Collection state was lost');
                assert.equal(await sameName.count(),initial,'Controls stayed hidden after Cancel');
                assert.equal(await d.page.locator('[data-fire-archive][aria-hidden="true"]').count(),0);
            }],
            ['double-click-protected',{},doubleClickProtected],
            ['grant-revoked',{},losesAccess],
            ['ordinary-recording',{},ordinary],['protected-accepted-archive',{},d=>protectedArchive(d)],
            ['changed-protected-preview',{},d=>protectedArchive(d,true)],
            ['multiple-recordings-partial',{},d=>multiple(d,'recording')],
            ['multiple-archive-partial',{},d=>multiple(d,'fire_archive')],
        ];
        const followup=[
            ['escape-during-second-preview',{},escapeDuringPreview],
            ['cross-collection-revocation',{},crossCollectionAccess],
            ['retry-transient-access',{},retryTransientAccess],
            ['failed-row-planned-links',{},failedLinkEffects],
        ];
        const outcomes=[
            ['protected-after-preview',{},protectedAfterPreview],
            ['shared-file',{},sharedFile],
        ];
        const selected=outcomesOnly?outcomes:refusalOnly?(await import('./lib/saved-data-refusals.mjs')).refusalCases(
            {action,control,legacyRows,paint,quiet,start}):followupOnly?followup:[...scenarios,...followup,...outcomes];
        for(const [name,options,test] of selected){
            try{await run(theme,name,options,test);}
            catch(e){errors.push({theme,name,error:e.stack??String(e)});console.error(theme,name,String(e));}
        }
    }
}finally{
    await browser.close();
    if(output)await fs.writeFile(path.join(output,'saved-data-deletion.json'),JSON.stringify({checks,frames,errors,network,permissionLayout},null,2)+'\n');
}
const bad=frames.filter(f=>f.headerOverlap>1||f.layout.doc>1||f.layout.out.length||f.text.error||f.text.overlaps.length||f.text.walls.length);
assert.deepEqual(errors,[],'Synthetic deletion scenarios');
assert.equal(checks.length,outcomesOnly?4:refusalOnly?12:followupOnly?8:34);
assert.equal(frames.length,outcomesOnly?40:refusalOnly||followupOnly?0:160);
assert.deepEqual(bad.map(f=>({state:f.state,theme:f.theme,width:f.width,scale:f.scale,layout:f.layout.out,text:f.text})),[],'Deletion review layout');
// The cross-collection case repeats the same notice while the other archive is open.
const followupNotices=['cross-collection-denied','permission-unavailable'];
const states=outcomesOnly||refusalOnly?[]:followupOnly?followupNotices:['permission-denied',...followupNotices];
const cells=permissionLayout.map(({state,theme,width,scale})=>[state,theme,width,scale].join('/'));
const expected=states.flatMap(state=>['light','dark'].flatMap(theme=>widths.flatMap(([width])=>[1,2].map(scale=>[state,theme,width,scale].join('/')))));
assert.deepEqual(cells.sort(),expected.sort(),'Permission prompt observations');
assert.deepEqual(permissionLayout.filter(row=>row.findings.length).map(({state,theme,width,scale,findings})=>({state,theme,width,scale,findings})),
    [],'Permission prompt readability');
console.log(checks.length+' scenarios, '+frames.length+' frames, no layout findings.');
