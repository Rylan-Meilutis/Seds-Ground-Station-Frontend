// A successful recording selection, one refused or interrupted refresh, then recovery.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import {capture} from './lib/generic-settings-station.mjs';
import {openReports,responses} from './fixtures/report-layout/desk.mjs';

const {chromium}=await import(process.env.PLAYWRIGHT_MODULE||'playwright');
const bundle=path.resolve(process.env.GS_UI_BUNDLE||'target/dx/groundstation_frontend/debug/web/public');
const output=process.env.GS_UI_ARTIFACTS;
const browser=await chromium.launch({headless:true,executablePath:process.env.CHROME_BINARY});
const observations=[];
const failures=[];
const region='section[aria-label="Recording selection"]';
const picker='dialog.gs26-recording-picker';
async function photo(page,selector,state,theme){
    if(output)await capture(page,selector,state,theme);
}
const turn=page=>page.evaluate(()=>new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve))));

async function scenario(theme,code,linked){
    const source=structuredClone(responses['/api/recordings']);
    const store=structuredClone(responses['/api/recordings/store']);
    const first=store.body.groups.flatMap(g=>g.captures).find(c=>c.id==='cap-a');
    const id=linked?'desk-attachment':'cap-a';
    const title=linked?'Index attachment':'Index book';
    first.label=first.manifest.label='Index book';
    source.body.find(r=>r.id==='cap-a').label='Index book';
    first.attachments=[{id:'desk-attachment',bytes:128}];
    source.body.push({id:'desk-attachment',kind:'attachment',event_type:'manual',label:'Index attachment',active:false,bytes:128});
    const original=structuredClone(source.body);
    const desk=await openReports(browser,bundle,theme,{responses:{'/api/recordings':source,'/api/recordings/store':store}});
    const {page}=desk;
    const checks={};
    const seen=[];
    try{
        const [initial]=await Promise.all([
            page.waitForResponse(r=>new URL(r.url()).pathname==='/api/recordings'&&r.status()===200),
            desk.tab('data-export'),
        ]);
        await initial.finished();
        const trigger=page.locator('#recording-picker-export');
        const dialog=page.locator('dialog.gs26-recording-picker');
        const choose=dialog.locator('[data-recording-id="'+id+'"]');
        const selected=()=>trigger.getAttribute('data-recording-picked');
        const opener=page.getByRole('button',{name:'Refresh recordings',exact:true});
        async function changeList(status,gesture){
            source.status=status;
            source.body=status===200?structuredClone(original):{reason:'Example recording catalogue is unavailable.'};
            const [response]=await Promise.all([
                page.waitForResponse(r=>new URL(r.url()).pathname==='/api/recordings' && r.request().method()==='GET' && r.status()===status),
                gesture(),
            ]);
            await response.finished();
            await opener.waitFor({state:'visible'});
            await turn(page);
            seen.push(status);
        }
        if(linked){
            const attachmentSelect=page.locator('.gs26-recording-store .gs26-capture')
                .getByRole('button',{name:'Select',exact:true});
            await attachmentSelect.first().waitFor();
            assert.equal(await attachmentSelect.count(),1,'One synthetic linked item in this store');
            await changeList(200,()=>attachmentSelect.click());
        }else{
            await trigger.click();
            const search=dialog.getByRole('searchbox');
            await search.fill(title);
            await choose.click();
        }
        assert.equal(await selected(),id,'The warm scenario must start with the selected station ID');
        const originalTitle=await trigger.innerText();
        await photo(page,region,'selected-before-'+code,theme);
        assert(originalTitle.includes(title),'The warm scenario must start with the saved title');
        await changeList(code,()=>opener.click());
        const afterId=await selected();
        const afterTitle=await trigger.innerText();
        const rejected=code===401||code===403;
        const replay=page.getByRole('button',{name:'Replay selected recording',exact:true});
        if(rejected){
            checks['cleared refused selection']=afterId==='';
            checks['cleared refused title']=!afterTitle.includes(title);
            checks['linked tools withdrawn']=await replay.isDisabled() && !await page.getByRole('region',{name:'SD files and diagnostics',exact:true}).count();
        }else{
            checks['preserved selection during transient failure']=afterId===id;
            checks['preserved title during transient failure']=afterTitle===originalTitle;
        }
        let matchesAfterFailure=null;
        if(await trigger.isEnabled()){
            await trigger.click();
            const search=dialog.getByRole('searchbox');
            await search.fill(title);
            matchesAfterFailure=await dialog.locator('[data-recording-id]:enabled').count();
            if(rejected)checks['filtered picker cannot select refused rows']=matchesAfterFailure===0;
            await photo(page,picker,'filtered-after-'+code,theme);
            await search.press('Escape');
            await dialog.waitFor({state:'hidden'});
        }else{
            if(rejected)checks['filtered picker cannot select refused rows']=true;
            await photo(page,region,'filtered-after-'+code,theme);
        }
        const restoredTitle=rejected?(linked?'Returned attachment':'Returned notebook'):title;
        original.find(row=>row.id===id).label=restoredTitle;
        if(!linked)first.label=first.manifest.label=restoredTitle;
        await changeList(200,()=>opener.click());
        const recoveredId=await selected(),recoveredTitle=await trigger.innerText();
        checks['fresh list did not invent a choice']=recoveredId===(rejected?'':id);
        checks['fresh trigger title']=rejected?!recoveredTitle.includes(title):recoveredTitle===originalTitle;
        await trigger.click();
        const search=dialog.getByRole('searchbox');
        if(rejected){
            await search.fill(title);
            checks['previous title removed from search']=await choose.count()===0;
        }
        await search.fill(restoredTitle);
        await choose.waitFor({state:'visible'});
        checks['fresh row title']=(await choose.locator('strong').innerText())===restoredTitle;
        checks['restored row reflects only current choice']=(await choose.getAttribute('aria-pressed'))===(rejected?'false':'true');
        await photo(page,picker,'restored-'+code,theme);
        await dialog.getByRole('searchbox').press('Escape');
        await dialog.waitFor({state:'hidden'});
        observations.push({theme,code,linked,id,originalTitle,seen,afterId,afterTitle,matchesAfterFailure,recoveredId,recoveredTitle,checks});
        for(const [key,passed] of Object.entries(checks))if(!passed)failures.push(theme+' '+code+' '+key);
    }finally{
        await desk.close();
        for(const k of ['writes','socketWrites','foreign','errors'])assert.deepEqual(desk.log[k],[],k);
    }
}
async function cold(theme,state){
    const catalogue=state==='empty'?{status:200,body:[]}:
        state==='loading'?structuredClone(responses['/api/recordings']):{status:Number(state),body:{reason:'Catalogue unavailable.'}};
    const desk=await openReports(browser,bundle,theme,{responses:{'/api/recordings':catalogue}});
    const release=state==='loading'?desk.hold('/api/recordings'):()=>{};
    try{
        const page=desk.page;
        const ready=state==='loading'?page.waitForRequest(r=>new URL(r.url()).pathname==='/api/recordings'):
            page.waitForResponse(r=>new URL(r.url()).pathname==='/api/recordings'&&r.status()===catalogue.status);
        const [read]=await Promise.all([ready,desk.tab('data-export')]);
        if(state!=='loading')await read.finished();
        const trigger=page.locator('#recording-picker-export');
        await trigger.waitFor();
        if(state!=='loading')await page.getByRole('button',{name:'Refresh recordings',exact:true}).waitFor();
        await turn(page);
        const disabled=await trigger.isDisabled();
        let selector=region;
        if(!disabled){
            await trigger.click();
            const dialog=page.locator(picker);
            const msg=state==='empty'?'No saved recordings.':state==='loading'?'Loading recordings…':'The station’s recording list is unavailable.';
            await dialog.getByText(msg,{exact:true}).waitFor();
            assert.equal(await dialog.locator('[data-recording-id]:enabled').count(),0);
            selector=picker;
        }
        assert.equal(await trigger.getAttribute('data-recording-picked'),'');
        await photo(page,selector,'cold-'+state,theme);
        observations.push({theme,state:'cold-'+state,disabled,status:catalogue.status});
    }finally{
        release();
        await desk.close();
        for(const k of ['writes','socketWrites','foreign','errors'])assert.deepEqual(desk.log[k],[],k);
    }
}
try{
    for(const theme of ['light','dark'])for(const state of ['empty','loading','401','403','503']){
        try{await cold(theme,state);}catch(error){failures.push(theme+' cold '+state+' fixture: '+error.message);}
    }
    for(const theme of ['light','dark'])for(const [code,linked] of [[401,false],[403,true],[503,false]]){
        try{await scenario(theme,code,linked);}
        catch(error){failures.push(theme+' '+code+' fixture: '+error.message);}
    }
}finally{
    await browser.close();
    if(output){await fs.mkdir(output,{recursive:true});await fs.writeFile(path.join(output,'warm-access.json'),JSON.stringify({observations,failures},null,2)+'\n');}
}
assert.deepEqual(failures,[],'Warm read access and recovery');
console.log('Ten cold and six warm recording picker access scenarios passed');
