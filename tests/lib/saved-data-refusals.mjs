import assert from 'node:assert/strict';
import {archive,legacy,plain,rawDenial,recording} from '../fixtures/saved-data-desk.mjs';

const access='/api/station/settings/access',commit='/api/data/delete',preview=commit+'/preview';
const choices='[data-delete-item],[data-delete-pick],[data-delete-selected],[data-sim-delete],[data-sim-delete-selected]';
const pendingActions='[data-delete-confirm],[data-delete-continue],[data-delete-protected]';
const review='[data-delete-review]';
const granted=body=>body.settings.some(s=>s.id==='delete_saved_data'&&s.editable===true&&s.section==='flight');
const unknownText=/did not confirm which items|unknown outcome|before trying again/i;
const item=recording(legacy),other=archive('fire-a');
const pathFor=(d,path)=>new URL(path,d.page.url()).href;
const replyFor=(d,path,method,status)=>d.page.waitForResponse(r=>
    r.url()===pathFor(d,path)&&r.request().method()===method&&r.status()===status);

export function refusalCases({action,control,legacyRows,paint,quiet,start}){
    async function httpDenied(d,stage){
        await legacyRows(d);
        const oldPick=control(d,item,'pick'),otherPick=control(d,other,'pick');
        await oldPick.check();await otherPick.check();
        assert(await oldPick.isChecked()&&await otherPick.isChecked());
        const items=[item],opener=control(d,item);
        if(stage!=='first')await start(d,items);
        d.preview(items,plain,{forbidden:stage!=='final'});
        if(stage==='final')d.execute(items,plain,{forbidden:true});
        const chronology=[];
        const observeResponse=r=>{
            if(r.url()===pathFor(d,access)&&r.request().method()==='GET'&&r.status()===200)
                chronology.push('grant');
            if(r.url()===pathFor(d,stage==='final'?commit:preview)&&r.status()===403)
                chronology.push('refusal');
        };
        const observeRequest=r=>{
            if(chronology.includes('refusal')&&r.url()===pathFor(d,access)&&r.method()==='GET')
                chronology.push('automatic recheck');
        };
        d.page.on('response',observeResponse);d.page.on('request',observeRequest);
        const [permission,denial]=await Promise.all([
            replyFor(d,access,'GET',200),replyFor(d,stage==='final'?commit:preview,'POST',403),
            (stage==='first'?opener:action(d,'confirm')).click()
        ]);
        assert(granted(await permission.json()),'The positive permission read must precede the refused action');
        assert.equal((await denial.json()).error,rawDenial);
        // Wait for either a current denial notice or the older completed message.
        await d.page.waitForFunction(()=>document.querySelector('[data-delete-denied],[data-delete-close]'));
        await paint(d.page);
        const text=await d.page.locator('body').innerText();
        const notices=await d.page.locator('.gs26-recording-store [data-delete-denied]').allInnerTexts();
        assert.deepEqual(notices,['No permission to delete.'],'A refused request needs a generic permission notice');
        assert(!text.includes(rawDenial)&&!unknownText.test(text),'The UI disclosed the HTTP diagnostic or claimed an unknown outcome');
        assert.equal(await d.page.locator(choices).count(),0,'A collection kept its delete controls after HTTP 403');
        assert.equal(await d.page.locator(pendingActions).count(),0,'A refused action remained confirmable');
        const paths=stage==='first'?[preview]:stage==='second'?[preview,preview]:[preview,preview,commit];
        assert.deepEqual(d.calls.map(c=>c.path),paths);
        await quiet(d);
        d.page.off('response',observeResponse);d.page.off('request',observeRequest);
        assert(chronology.indexOf('grant')>=0&&chronology.indexOf('grant')<chronology.indexOf('refusal'));
        assert(!chronology.includes('automatic recheck'),'HTTP 403 scheduled an unrequested permission retry');
        const retry=d.page.locator('.gs26-recording-store [data-delete-retry]');
        await retry.waitFor();
        const [fresh]=await Promise.all([replyFor(d,access,'GET',200),retry.click()]);
        assert(granted(await fresh.json()));
        await oldPick.waitFor();await otherPick.waitFor();await paint(d.page);
        assert(!await oldPick.isChecked()&&!await otherPick.isChecked(),'A new grant restored an old selection');
        for(const kind of ['recording','fire_archive'])
            assert(await d.page.locator('[data-delete-kind="'+kind+'"] [data-delete-selected]').isDisabled());
        assert.equal(await d.page.locator(review).count(),0,'A grant recheck reopened a prior review');
        assert.deepEqual(d.calls.map(c=>c.path),paths,'An explicit permission read repeated a deletion request');
        for(const call of d.calls)assert.deepEqual(call.items,items);
        await quiet(d);
    }

    async function rowRefused(d){
        const reason='This example file is in use.';
        await legacyRows(d);
        await start(d,[item]);
        d.preview([item],plain,{rowRefusal:reason});
        const [response]=await Promise.all([replyFor(d,preview,'POST',200),action(d,'confirm').click()]);
        const body=await response.json();
        assert.equal(body.items.length,1);assert.equal(body.items[0].status,'refused');
        assert.equal(body.items[0].refusal,reason);assert.equal(body.would_delete,0);assert.equal(body.total_bytes,0);
        const dialog=d.page.locator(review);
        await dialog.getByText(reason,{exact:false}).first().waitFor({timeout:3500}).catch(()=>{
            assert.fail('The second preview did not display the reason for the refused row');
        });
        assert.equal(await dialog.locator(pendingActions).count(),0,'A refused row can still be confirmed');
        assert.deepEqual(d.calls.map(c=>c.path),[preview,preview]);
        await quiet(d);
    }

    async function mountDenial(d,late){
        const {page}=d;
        const tools=page.locator('details.gs26-utility-menu');
        await tools.locator(':scope > summary').click();
        await tools.getByRole('button',{name:'Split view',exact:true}).click();
        const primary=page.getByLabel('First workspace pane',{exact:true});
        const secondary=page.getByLabel('Second workspace pane',{exact:true});
        await primary.selectOption('state');
        await secondary.selectOption('data-export');
        await control(d,recording('cap-a')).waitFor();await control(d,other).waitFor();
        // The collapsed ordinary row is mounted too. Its old controls must be removed.
        await legacyRows(d);
        await control(d,item).waitFor();
        await page.locator('.gs26-recording-store summary').filter({hasText:/Other saved recordings/i}).click();
        assert.equal(await control(d,item).count(),1);assert(!await control(d,item).isVisible());

        let batch;
        try{
            if(late){
                await secondary.selectOption('flight-review');
                await control(d,other).waitFor({state:'detached'});
                batch=await holdEarlierGrants(d);
                await secondary.selectOption('data-export');
                await page.locator('.gs26-recording-store .gs26-capture').first().waitFor();
                await page.locator('article[data-fire="fire-a"]').waitFor();
                await batch.twoPending;
                assert.equal(await page.locator(choices).count(),0,'Both collections must still be awaiting their grant');
                batch.forwardNew();
            }
            d.revoke();
            const [observed]=await Promise.all([replyFor(d,access,'GET',200),primary.selectOption('simulator')]);
            assert(!granted(await observed.json()),'Newly mounted panel must receive a negative grant for the same account');
            await page.locator('[data-workspace-tab="simulator"] [data-sim-runs]').waitFor();
            d.log.newPanelDenied=true;
            if(batch)await batch.release();
            await paint(page);
            assert.equal(await page.locator(choices).count(),0,late?
                'Late allowed responses restored previously invalidated controls':
                'A negative mount grant left eligible controls in the other pane');
            assert.deepEqual(d.calls,[],'Opening these panels must remain read-only');
            await quiet(d);
        }finally{if(batch)await batch.close();}
    }

    return [
        ['first-preview-403',{},d=>httpDenied(d,'first')],
        ['second-preview-403',{},d=>httpDenied(d,'second')],
        ['final-delete-403',{},d=>httpDenied(d,'final')],
        ['second-preview-row-refused',{},rowRefused],
        ['mount-denial-revokes-other-pane',{admin:false,grant:true,splitSetup:true},d=>mountDenial(d,false)],
        ['mount-denial-ignores-late-grants',{admin:false,grant:true,splitSetup:true},d=>mountDenial(d,true)],
    ];
}

// Snapshot the response at request arrival. Later reads use the fixture's current grant.
async function holdEarlierGrants(d){
    const url=pathFor(d,access),held=[];
    let holding=true,release,ready;
    const gate=new Promise(resolve=>{release=resolve;});
    const twoPending=new Promise(resolve=>{ready=resolve;});
    const handler=async route=>{
        if(!holding||route.request().method()!=='GET')return route.fallback();
        const snapshot=d.accessSnapshot();
        assert.equal(snapshot.status,200);assert(granted(snapshot.body));
        held.push(route.request());
        d.log.reads[access]=(d.log.reads[access]||0)+1;
        if(held.length===2)ready();
        await gate;
        return route.fulfill({status:200,json:snapshot.body});
    };
    await d.page.route(url,handler);
    return {
        get twoPending(){return Promise.race([twoPending,new Promise((_,reject)=>{
            const timer=setTimeout(()=>reject(Error('Two prior grant reads were not captured')),4000);timer.unref();
        })]);},
        forwardNew(){holding=false;},
        async release(){
            assert(held.length>=2);
            release();
            for(const req of held){
                const response=await req.response();
                assert(response&&granted(await response.json()),'Older allowed read must actually complete');
                assert.equal(await response.finished(),null);
            }
            d.log.latePositiveReads=held.length;
        },
        async close(){holding=false;release();await d.page.unroute(url,handler);}
    };
}
