// Portable regression for Data Export's two read-only recording lists after a delayed mock reply.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {openDeletion,plain,protectedOnly} from './fixtures/saved-data-desk.mjs';
import {installLateList,target,targetName,otherName,storePath,listPath,finalPath,accessPath} from './fixtures/saved-data-late-list.mjs';

const {chromium}=await import(process.env.PLAYWRIGHT_MODULE||'playwright');
const bundle=path.resolve(process.env.GS_UI_BUNDLE);
const output=path.resolve(process.env.GS_UI_ARTIFACTS);
const browser=await chromium.launch({headless:true,executablePath:process.env.CHROME_BINARY});
const cases=[];
async function until(test,limit=5000){
    const stop=Date.now()+limit;
    do{if(await test())return true;await delay(60);}while(Date.now()<stop);
    return false;
}
async function sample(theme,width,mode){
    const result={theme,width,mode,checks:[],errors:[],observations:{}};
    cases.push(result);
    const check=(name,value)=>result.checks.push({name,pass:Boolean(value)});
    const desk=await openDeletion(browser,bundle,theme,{admin:true,grant:true});
    const {page,log}=desk;
    let fixture;
    try{
        fixture=await installLateList(desk);
        const {state}=fixture;
        const dialog=page.locator('[data-delete-review]');
        const store=page.locator('.gs26-recording-store');
        const row=name=>store.locator('.gs26-capture').filter({has:page.getByText(name,{exact:true}).first()});
        const trigger=page.locator('#recording-picker-export');
        const action=name=>dialog.locator('[data-delete-'+name+']');
        const countReads=(name,phase)=>state.answers.filter(x=>x.name===name&&x.phase===phase).length;
        const snap=async name=>{
            await page.screenshot({path:path.join(output,[theme,width,mode,name].join('-')+'.png'),animations:'disabled'});
        };
        await desk.tab('data-export');
        await page.setViewportSize({width,height:width===430?932:800});
        await desk.accessReady();
        const pick=page.locator('[data-delete-item="'+target.id+'"]');
        await pick.waitFor();
        const picked=row(targetName);
        assert.equal(await picked.count(),1);
        await picked.getByRole('button',{name:'Select for CSV / report / replay',exact:true}).click();
        assert(await until(async()=>await trigger.getAttribute('data-recording-picked')===target.id));
        assert((await trigger.innerText()).includes(targetName));
        assert.equal(await row(otherName).count(),1);
        assert(state.answers.some(x=>x.name===listPath&&x.snapshot==='before'&&x.status===200));
        assert(state.answers.some(x=>x.name===storePath&&x.snapshot==='before'&&x.status===200));
        await snap('before');
        const sockets=log.socketOpened;

        desk.preview([target],plain);
        await pick.click();
        await dialog.locator('[data-delete-plan="'+target.id+'"]').waitFor();
        await action('continue').click();
        await action('protected').waitFor();
        assert((await dialog.innerText()).includes(targetName));
        state.phase='confirm';
        desk.preview([target],protectedOnly);
        await action('protected').click();
        assert(await until(()=>state.finalCalls.length>0),'Confirmed mock never reached the interceptor');
        await fixture.held;
        assert.deepEqual(state.failures,[]);
        assert.deepEqual(desk.calls.map(({path,protected:p,accepted_fire:a})=>[path,p,a]),
            [[finalPath+'/preview',false,false],[finalPath+'/preview',true,false]]);
        await dialog.getByText('Waiting for the station to finish…',{exact:true}).waitFor();
        state.phase='held';
        await snap('held');
        if(mode!=='control'){
            state.phase='hint';
            const accessBefore=log.reads[accessPath]||0;
            desk.revoke();
            if(mode==='view-lost')state.view=false;
            desk.sessionChanged();
            assert(await until(()=>countReads('/api/auth/session','hint')>0),'Session hint did not cause a session read');
            if(mode==='field-lost')
                assert(await until(()=>(log.reads[accessPath]||0)>accessBefore),'Field grant was never reread');
            assert(await until(async()=>!await dialog.count()&&!await page.locator('[data-delete-item]').count()),
                'Retired delete grant left a review or delete controls');
            if(mode==='field-lost'){
                assert(await picked.isVisible() && await row(otherName).isVisible(),'Readable records disappeared before release');
            }
        }
        await snap('before-release');
        fixture.release();
        result.observations.delivery=await Promise.race([fixture.sent,delay(8000,'response unobserved',{ref:false})]);
        if(mode==='control')await action('close').waitFor();
        if(mode==='view-lost'){
            // Give a pending continuation the same opportunity to run as in the readable cases.
            await delay(1800);
        }else{
            await until(async()=>countReads(storePath,'released')>0&&countReads(listPath,'released')>0&&
                await picked.count()===0&&await trigger.getAttribute('data-recording-picked')!==target.id);
        }
        await delay(200);
        const counts=Object.fromEntries([storePath,listPath].map(name=>[name,countReads(name,'released')]));
        result.observations.releasedReads=counts;
        const inspected=mode!=='view-lost';
        const selected=await trigger.count()?await trigger.getAttribute('data-recording-picked'):null;
        const title=await trigger.count()?await trigger.innerText():'';
        result.observations.selectedAfter=selected;
        result.observations.targetStoreRows=await picked.count();
        result.observations.controlsAfter=await page.locator('[data-delete-item]').count();
        check('release reached fixture',result.observations.delivery==='fulfilled'||result.observations.delivery.startsWith('response discarded:'));
        result.observations.sockets={before:sockets,after:log.socketOpened,closed:log.socketClosed};
        if(mode!=='view-lost')check('socket remained the same',sockets===1&&log.socketOpened===sockets&&!log.socketClosed);
        check('one confirmed request',state.finalCalls.length===1);
        if(inspected){
            for(const [name,n] of Object.entries(counts))check('fresh GET '+name,n>=1);
            check('target left store',!await picked.count());
            check('sibling stays readable',await row(otherName).isVisible());
            check('stale selected ID cleared',selected!==target.id);
            check('stale title cleared',!title.includes(targetName));
        }else{
            check('no catalogue read after view loss',Object.values(counts).every(n=>n===0));
            check('no visible target after view loss',!await picked.isVisible()&&(!await trigger.isVisible()||!title.includes(targetName)));
            check('no catalogue data delivered while denied',!state.answers.some(x=>x.phase==='released'&&[storePath,listPath].includes(x.name)&&x.status===200));
        }
        if(mode!=='control'){
            check('review stayed closed',!await dialog.count());
            check('revoked controls stayed gone',result.observations.controlsAfter===0);
        }
        await snap('released');
        // Opening a picker fetches optional store metadata. Keep it outside the automatic refresh measurement.
        state.phase='inspect';
        if(inspected){
            if(mode==='control')await action('close').click();
            await trigger.click();
            const chooser=page.locator('dialog.gs26-recording-picker');
            const search=chooser.getByRole('searchbox');
            await search.fill(otherName);
            await chooser.locator('[data-recording-id="cap-a"]').waitFor();
            await search.fill(targetName);
            await page.evaluate(()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r))));
            check('target left flat picker',!await chooser.locator('[data-recording-id="'+target.id+'"]').count());
            await snap('picker');
        }
        const expectedResourceError=e=>/Failed to load resource/i.test(e.text)&&
            (e.path==='/api/i18n/translate'||(mode==='view-lost'&&[storePath,listPath].includes(e.path)&&e.text.includes('403')));
        result.observations.consoleErrors=state.consoleErrors;
        result.observations.unexpectedConsoleErrors=state.consoleErrors.filter(e=>!expectedResourceError(e));
        check('no unexpected console error',!result.observations.unexpectedConsoleErrors.length);
    }catch(error){result.errors.push(error.message);}
    finally{
        if(fixture){
            if(!fixture.state.released)fixture.release();
            result.observations.fixture=fixture.state;
        }
        result.observations.previewCalls=desk.calls;
        try{await desk.finish()}catch(error){result.errors.push(error.message);}
        result.observations.blocked={writes:log.writes,socketWrites:log.socketWrites,foreign:log.foreign,pageErrors:log.errors,
            uncataloguedReads:log.uncataloguedReads,blockedTranslations:log.blockedTranslations};
    }
}
try{
    await fs.mkdir(output,{recursive:true});
    for(const theme of ['light','dark'])for(const width of [430,1280])
        for(const mode of ['control','field-lost','view-lost'])await sample(theme,width,mode);
}finally{
    await browser.close();
    await fs.writeFile(path.join(output,'late-list.json'),JSON.stringify(cases,null,2)+'\n');
}
assert.equal(cases.length,12);
assert.deepEqual(cases.flatMap(c=>[...c.errors,...c.checks.filter(n=>!n.pass).map(n=>n.name)]
    .map(n=>[c.theme,c.width,c.mode,n])),[]);
