// The station's declared archive categories, with two invented utility logbooks.
import assert from 'node:assert/strict';
import {browser,openApp,capture,themes,until} from './fixtures/saved-report-grid/browser.mjs';
import {winter,summer,rows,pathFor,peer,gate} from './fixtures/archive-run-picker/peer.mjs';
const dialogSelector='#saved-run-picker-dialog';
const replaySelector='section[data-replay-workspace][data-recording]';
const bannerSelector=replaySelector+' [data-replay-banner]';
const overviewSelector='[data-replay-pane][aria-label="Pane 1: System overview"] [data-replay-observations="overview"]';
const valueSelector=overviewSelector+' [data-recorded-id="meter"]';

async function chooseRun(page,row){
    await page.getByRole('button',{name:'Choose run',exact:true}).click();
    const dialog=page.getByRole('dialog',{name:'Choose a saved run'});
    await dialog.getByRole('searchbox').fill(row.id);
    await dialog.locator('[data-recording-id="'+row.id+'"]').click();
}
async function replaceRecording(page,row){
    await page.locator(bannerSelector).getByRole('button',{name:'Choose recording',exact:true}).click();
    const dialog=page.getByRole('dialog',{name:'Saved recordings',exact:true});
    await dialog.getByRole('searchbox',{name:'Search recordings'}).fill(row.id);
    await dialog.locator('[data-replay-pick="'+row.id+'"]').click();
    await dialog.waitFor({state:'detached'});
}
async function selected(page,row){
    const player=page.locator(replaySelector+'[data-recording="'+row.id+'"][data-replay-source="station"]');
    await player.waitFor();
    await player.locator('[data-replay-banner]').getByText(row.label,{exact:true}).waitFor();
    await player.locator('[data-replay-banner]').getByText('Replay · Read only',{exact:true}).waitFor();
    assert.equal(await page.locator('[data-replay-banner]').count(),1);
    assert.equal(await player.getAttribute('data-playing'),'false');
    await player.getByRole('slider',{name:'Recording time'}).waitFor();
    assert.equal(await page.locator('[data-r1-scrubber]').count(),1);
    assert.equal(await page.locator('[data-flight-review]').count(),0);
    return player;
}
async function cursor(player,at){
    const time=String(at);
    await until(async()=>await player.getAttribute('data-at-ms')===time &&
        await player.locator('[data-r1-at-ms]').getAttribute('data-r1-at-ms')===time &&
        await player.getByRole('slider',{name:'Recording time'}).inputValue()===time,'one recorded cursor at '+time);
}
async function configuration(player,expected){
    const details=player.locator('details[data-section-id="replay.recorded_details"]');
    if(!await details.evaluate(el=>el.open))await details.locator('summary').click();
    const field=details.locator('[data-recorded-configuration]');
    await field.waitFor();
    assert.equal(await field.innerText(),expected);
}
async function showOverview(player){
    await player.getByRole('button',{name:'Choose view for pane 1',exact:true}).click();
    const dialog=player.getByRole('dialog',{name:'Choose view',exact:true});
    await dialog.getByLabel('View',{exact:true}).selectOption({label:'System overview'});
    await dialog.getByRole('button',{name:'Use view',exact:true}).click();
    await player.locator(overviewSelector).getByText('Layout saved with the recording',{exact:true}).waitFor();
}
async function reading(page,value){
    await page.locator(valueSelector).getByText(value+' cm',{exact:true}).waitFor();
}
async function readingGeometry(page,width,factor){
    const field=page.locator(overviewSelector+' [data-reading="meter"]');
    const label=await field.locator('.pid-reading-label').filter({hasText:'Meter'}).boundingBox();
    const value=await field.locator('.pid-reading-value').filter({hasText:'cm'}).boundingBox();
    assert.ok(label && value && label.y+label.height<=value.y+1,
        `Archived label meets its value at ${width}px and ${factor*100}%`);
    const art=await page.locator('.gs26-recorded-art svg:has([data-reading="meter"])').boundingBox();
    assert.ok(art && label.y>=art.y-1 && value.y+value.height<=art.y+art.height+1,
        `Archived reading clipped by its diagram at ${width}px and ${factor*100}%`);
    const choice=await page.getByRole('group',{name:'Recorded diagram',exact:true}).boundingBox();
    assert.ok(choice && choice.x>=-1 && choice.x+choice.width<=width+1,
        'Recorded diagram choice exceeds '+width+'px at '+factor*100+'%');
    const fits=await page.locator('[data-replay-choose]').evaluate(button=>{
        const bounds=button.getBoundingClientRect();
        const text=document.createRange();
        text.selectNodeContents(button);
        const lines=[...text.getClientRects()].filter(r=>r.width && r.height);
        return bounds.height>=44 && lines.length>0 && lines.every((line,index)=>
            line.left>=bounds.left-1 && line.right<=bounds.right+1 &&
            line.top>=bounds.top-1 && line.bottom<=bounds.bottom+1 &&
            (!index || lines[index-1].bottom<=line.top+1)
        );
    });
    assert(fits, 'Overlapping or clipped recording button at '+width+' px, '+factor*100+'%');
}
function assertArchiveReads(app,from,ids){
    const reads=app.reads.slice(from);
    assert.ok(!reads.includes('/api/flight_review/live') && !reads.includes('/api/flight_phases'),
        'The replay must not poll a live review or flight path');
    const allowed=ids.map(row=>pathFor(row,''));
    for(const path of reads.filter(p=>p.includes('/replay/'))){
        assert.ok(allowed.some(prefix=>path.startsWith(prefix)),'Unexpected recording read '+path);
    }
}
async function pickerStates(chrome,theme){
    for(const [id,options,text] of [
        ['empty',{list:[]},'No saved runs.'],
        ['denied',{listCode:403},'The station’s recording list is unavailable.'],
        ['duplicate',{list:rows.map(row=>({...row,label:'Shared register'}))},'Shared register']
    ]){
        const app=await openApp(chrome,peer(options),theme);
        try{
            await app.tab('Motor & flight');
            await app.page.getByRole('button',{name:'Choose run'}).click();
            const chooser=app.page.locator(dialogSelector);
            await chooser.getByText(text,{exact:true}).first().waitFor();
            if(id==='duplicate'){
                assert.deepEqual((await chooser.locator('[data-recording-id]').evaluateAll(nodes=>
                    nodes.map(node=>node.getAttribute('data-recording-id')))).sort(),[summer.id,winter.id].sort());
            }
            await capture(app.page,dialogSelector,'picker-'+id,theme);
            if(id==='duplicate'){
                await chooser.locator('[data-recording-id="'+summer.id+'"]').click();
                const player=await selected(app.page,{...summer,label:'Shared register'});
                await cursor(player,summer.start_ms);
                await configuration(player,'Register revision B');
            }
            app.assertReadOnly();console.log('PASS',theme,'picker',id);
        }finally{await app.close();}
    }
    const wait=gate();
    const app=await openApp(chrome,peer({listWait:wait.pending}),theme);
    try{
        await app.tab('Motor & flight');
        await app.page.getByRole('button',{name:'Choose run'}).click();
        const chooser=app.page.locator(dialogSelector);
        await chooser.getByText('Loading recordings…',{exact:true}).waitFor();
        await capture(app.page,dialogSelector,'picker-loading',theme);
        wait.release();await chooser.locator('[data-recording-id]').first().waitFor();
        app.assertReadOnly();console.log('PASS',theme,'picker loading');
    }finally{wait.release();await app.close();}
}
async function replayStates(chrome,theme){
    const loading={path:pathFor(winter,'context'),...gate()};
    for(const [id,options,pattern] of [
        ['loading',{hold:loading},/^Opening recording…$/],
        ['denied',{contextCode:403},/^Recording access denied\.$/],
        ['wrong-source',{wrongIdentity:true},/^Recording mismatch\.$/]
    ]){
        const app=await openApp(chrome,peer(options),theme);
        try{
            await app.tab('Motor & flight');await chooseRun(app.page,winter);
            const player=app.page.locator(replaySelector);
            const status=player.getByRole('status').filter({hasText:pattern});
            await status.waitFor();
            assert.equal(await player.locator('[data-replay-banner]').count(),1);
            assert.equal(await player.getByRole('slider').count(),0);
            assert.equal(await player.locator('[data-replay-pane]').count(),0);
            const banner=player.locator('[data-replay-banner]');
            if(id==='loading'){
                assert.equal(await player.getAttribute('data-recording'),winter.id);
                await banner.getByText(winter.label,{exact:true}).waitFor();
            }else{
                // Refusals and identity mismatches retire every old title and ID.
                assert.equal(await player.getAttribute('data-recording'),'');
                await banner.getByText('Saved recording',{exact:true}).waitFor();
                assert.equal(await player.getByText(winter.label,{exact:true}).count(),0);
                assert(!(await player.innerText()).includes(winter.id));
                await player.getByRole('button',{name:'Try again',exact:true}).waitFor();
            }
            await capture(app.page,replaySelector,'replay-'+id,theme);
            if(id==='loading'){
                loading.release();
                await cursor(await selected(app.page,winter),winter.start_ms);
            }
            if(id!=='loading')assert.deepEqual(app.reads.filter(p=>p.includes('/replay/')), [pathFor(winter,'context')]);
            app.assertReadOnly();console.log('PASS',theme,'replay',id);
        }finally{loading.release();await app.close();}
    }
}
// Hold a real browser request at the synthetic peer. The old request may finish
// or be canceled when its component unmounts. In either case it must not change
// the replacement recording, the selected diagram, its cursor, or its reading.
async function lateReply(chrome,theme,resource){
    const hold={path:pathFor(winter,resource),...gate()};
    const app=await openApp(chrome,peer({hold}),theme);
    const {page}=app;
    let settled=false;
    function observe(request){if(new URL(request.url()).pathname===hold.path)settled=true;}
    page.on('requestfinished',observe);
    page.on('requestfailed',observe);
    try{
        await app.tab('Motor & flight');
        await chooseRun(page,winter);
        await until(()=>app.reads.includes(hold.path),'held '+resource+' for the old recording');
        const mark=app.reads.length;
        await replaceRecording(page,summer);
        const player=await selected(page,summer);
        await showOverview(player);
        await reading(page,17);
        await player.getByRole('slider',{name:'Recording time'}).press('End');
        await player.getByRole('group',{name:'Recorded diagram',exact:true}).getByRole('button',{name:'Shelf',exact:true}).click();
        await cursor(player,summer.end_ms);
        await reading(page,28);
        hold.release();
        await until(()=>hold.released && settled,'release and settle the old '+resource+' request');
        await page.evaluate(()=>new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve))));
        await selected(page,summer);
        await cursor(player,summer.end_ms);
        await reading(page,28);
        await player.getByRole('group',{name:'Recorded diagram',exact:true}).getByRole('button',{name:'Shelf',pressed:true,exact:true}).waitFor();
        assert.equal(await page.locator(replaySelector+'[data-recording="'+winter.id+'"]').count(),0);
        assertArchiveReads(app,mark,[summer]);
        app.assertReadOnly();console.log('PASS',theme,'late '+resource+' left the selected archive and cursor intact');
    }finally{
        hold.release();await app.close();
    }
}

const chrome=await browser();
try{
    for(const theme of themes){
        const app=await openApp(chrome,peer(),theme);
        try{
            await app.tab('Motor & flight');
            const trigger=app.page.getByRole('button',{name:'Choose run',exact:true});
            if(process.env.GS_RUN_PICKER_BEFORE==='1'){
                await app.page.locator('[data-flight-review]').waitFor();
                assert.equal(await trigger.count(),0);
                await capture(app.page,'[data-flight-review]','before-no-picker',theme);
                console.log('EXPECTED BEFORE',theme,'Motor & flight has no run picker');
                continue;
            }
            await trigger.waitFor();assert.equal(await trigger.innerText(),'Choose run');
            await capture(app.page,'#saved-run-picker','choose-run',theme,'[data-saved-run-view]');
            await trigger.click();
            const dialog=app.page.getByRole('dialog',{name:'Choose a saved run'});
            await dialog.locator('[data-recording-id="'+winter.id+'"]').waitFor();
            assert.equal(await dialog.locator('[data-recording-id="sidecar"]').count(),0);
            await dialog.getByRole('searchbox').fill('register');
            await dialog.locator('[data-recording-id="ledger-winter"]').waitFor();
            assert.equal(await dialog.locator('[data-recording-id]').count(),2);
            assert.equal(await dialog.getByText('Paper sidecar').count(),0);
            await capture(app.page,dialogSelector,'runs',theme);
            await dialog.locator('[data-recording-id="ledger-winter"]').click();
            // The unified banner shows the saved title. The workspace carries the
            // selected ID, and Recorded details retains the recorded configuration.
            const winterPlayer=await selected(app.page,winter);
            const mark=app.reads.length;
            await cursor(winterPlayer,winter.start_ms);
            await configuration(winterPlayer,'Not recorded');
            await showOverview(winterPlayer);
            await reading(app.page,7);
            await capture(app.page,bannerSelector,'selected-run',theme,replaySelector);

            const switchMark=app.reads.length;
            assertArchiveReads(app,mark,[winter]);
            await replaceRecording(app.page,summer);
            const player=await selected(app.page,summer);
            await cursor(player,summer.start_ms);
            await configuration(player,'Register revision B');
            assert.equal(await player.getByText(/Layout unavailable/).count(),0);
            assert.equal(await player.getByText(winter.label,{exact:true}).count(),0);
            assert.equal(await player.getByText(winter.id,{exact:false}).count(),0);
            await showOverview(player);
            await reading(app.page,17);
            const slider=player.getByRole('slider',{name:'Recording time'});
            assert.equal(await slider.getAttribute('min'),String(summer.start_ms));
            assert.equal(await slider.getAttribute('max'),String(summer.end_ms));
            await slider.press('End');
            await cursor(player,summer.end_ms);
            await reading(app.page,28);
            const view=player.getByRole('group',{name:'Recorded diagram',exact:true});
            assert.deepEqual(await view.getByRole('button').allTextContents(),['Journal','Shelf']);
            await view.getByRole('button',{name:'Journal',exact:true,pressed:true}).waitFor();
            const diagrams=player.locator(overviewSelector).getByRole('group',{name:'Diagram',exact:true});
            await diagrams.getByRole('button',{name:'Journal sheet',exact:true,pressed:true}).waitFor();
            await view.getByRole('button',{name:'Shelf',exact:true}).click();
            await diagrams.getByRole('button',{name:'Shelf sheet',exact:true,pressed:true}).waitFor();
            await view.getByRole('button',{name:'Shelf',exact:true,pressed:true}).waitFor();
            // Drawing changes affect the sheet only. Details keep their recorded profile.
            await player.locator('[data-replay-details][data-replay-stage="hitl"][data-recorded-mode="hitl"]').waitFor();
            assert.equal(await player.locator('[data-replay-context="view"]').count(),0);
            await cursor(player,summer.end_ms);
            await reading(app.page,28);
            const beforeCancel=app.reads.length;
            await player.getByRole('button',{name:'Choose recording',exact:true}).click();
            const replacement=app.page.getByRole('dialog',{name:'Saved recordings',exact:true});
            await replacement.locator('[data-replay-pick="'+winter.id+'"]').waitFor();
            await replacement.getByRole('button',{name:'Close',exact:true}).click();
            await replacement.waitFor({state:'detached'});
            await selected(app.page,summer);
            await cursor(player,summer.end_ms);
            await view.getByRole('button',{name:'Shelf',exact:true,pressed:true}).waitFor();
            await reading(app.page,28);
            assert.ok(!app.reads.slice(beforeCancel).some(path=>path.endsWith('/replay/context')),
                'Cancel leaves the current recording open without a context reload');
            await capture(app.page,valueSelector,'later-reading',theme,replaySelector,readingGeometry);
            await capture(app.page,'.gs26-recorded-art','later-reading-diagram',theme,replaySelector,readingGeometry);
            await slider.press('Home');
            await cursor(player,summer.start_ms);
            await reading(app.page,17);
            assertArchiveReads(app,switchMark,[summer]);
            assert.ok(app.reads.includes(pathFor(winter,'window')) && app.reads.includes(pathFor(summer,'window')),
                'Both meter readings came from their own saved window');
            // Close now returns to the original Motor & flight page.
            await player.getByRole('button',{name:'Close replay',exact:true}).click();
            await trigger.waitFor();
            await app.page.locator('[data-flight-review]').waitFor();
            assert.equal(await app.page.locator('[data-replay-banner]').count(),0);
            app.assertReadOnly();
            console.log('PASS',theme,'two distinct run IDs, one recorded cursor, live view unmounted');
        }finally{await app.close();}
        if(process.env.GS_RUN_PICKER_BEFORE!=='1'){
            await pickerStates(chrome,theme);
            await replayStates(chrome,theme);
            for(const resource of ['context','window'])await lateReply(chrome,theme,resource);
        }
    }
    if(process.env.GS_RUN_PICKER_BEFORE==='1')process.exitCode=20;
}finally{await chrome.close();}
