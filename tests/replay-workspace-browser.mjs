// End-to-end replay against the compiled app. All readings come from the invented notebook.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import {desk} from './fixtures/replay-workspace/peer.mjs';
import {active,attachment,empty,first,localDocument,mark,rolling,saved,savedRun,second} from './fixtures/replay-workspace/archive.mjs';
import {capture,failurePage,heights,waitFor,textContrast,trackContrast} from './fixtures/replay-workspace/screens.mjs';

const ROOT='[data-replay-workspace]', PICK='[data-replay-picker]', BANNER='[data-replay-banner]';
const before='c50acfca46114bda52fa5969a42261435ab4fe80';
const pin=process.env.GS_UI_REVISION, mode=process.env.GS_REPLAY_CHECK, theme=process.env.GS_REPLAY_THEME;
const width=Number(process.env.GS_REPLAY_WIDTH),height=heights[width],out=process.env.GS_UI_ARTIFACTS;
assert.ok(/^[a-f0-9]{40}$/.test(pin)&&height&&['light','dark'].includes(theme)&&out);
assert.ok(['visual','workflow'].includes(mode));
assert.deepEqual(await fs.readdir(out),[],'Use an empty artifact directory');
const {chromium}=await import(process.env.PLAYWRIGHT_MODULE||'playwright');
const browser=await chromium.launch({headless:true,executablePath:process.env.CHROME_BINARY});
const publishedBase=pin===before, result={pin,mode,theme,width,height,frames:[],cases:[]};
const button=(region,name)=>region.getByRole('button',{name,exact:true});
const row=(page,record)=>page.locator('[data-replay-pick="'+record.id+'"]');
async function selected(page,record){
    await waitFor(async()=>await page.locator(ROOT).getAttribute('data-recording')===record.id,'Selected the expected recording');
    await page.locator('[data-r1-scrubber]').waitFor();
    assert.equal(await page.locator(BANNER).count(),1,'One replay banner');
}
async function position(page,at){
    await waitFor(async()=>Number(await page.locator(ROOT).getAttribute('data-at-ms'))===at,'Workspace cursor reached saved time');
    await waitFor(async()=>Number(await page.locator('[data-r1-at-ms]').getAttribute('data-r1-at-ms'))===at,'Timeline agrees with workspace');
}
async function picker(page){
    if(!await page.locator(PICK).isVisible())await page.locator('[data-replay-choose]').click();
    await page.locator(PICK).waitFor();
}
async function choose(page,record){
    await picker(page);await row(page,record).click();await selected(page,record);
}
async function chooseView(page,name,pane=1){
    await button(page,'Choose view for pane '+pane).click();
    const dialog=page.getByRole('dialog',{name:'Choose view'});
    await dialog.getByLabel('View',{exact:true}).selectOption({label:name});await button(dialog,'Use view').click();
}
async function preset(page,name){
    await button(page,'Choose layout').click();
    const dialog=page.getByRole('dialog',{name:'Choose layout'});
    await dialog.getByLabel('Layouts on this device',{exact:true}).selectOption({label:name});await button(dialog,'Use layout').click();
}
function shelfReading(page,quality){
    return page.locator('[data-replay-observations="sensors"] [data-replay-reading-state="'+quality+'"]')
        .filter({has:page.locator('dt').filter({hasText:/^Shelf depth$/})});
}
async function expectReading(page,value){
    const cell=shelfReading(page,'recorded').locator('dd > span');
    await cell.and(page.getByText(value+' cm',{exact:true})).waitFor();
}
async function openPage(peer){
    await peer.open(); await peer.tab(publishedBase?'3D replay':'Replay');
}
async function run(name,fn,options={}){
    const item={name,pass:false};
    result.cases.push(item);
    const peer=await desk(browser,{width,height,theme,publishedBase,...options});
    try{await fn(peer);item.pass=true;}
    catch(e){
        item.error=String(e.message).split('\n').filter(Boolean).slice(0,3).join(' ').slice(0,340);
        if(!peer.page.isClosed())item.failurePage=await failurePage(peer.page).catch(()=>({unavailable:true}));
    }
    finally{
        try{await peer.close();}catch(e){item.pass=false;item.transportError=String(e.message).split('\n')[0];}
        item.transport={reads:Object.fromEntries([...new Set(peer.state.reads)].sort().map(p=>[p,peer.state.reads.filter(r=>r===p).length])),
            violations:peer.state.violations,pageErrors:peer.state.pageErrors,connections:peer.state.connections,
            cacheMisses:peer.state.cacheMisses,embeddedShell:peer.state.embeddedShell,
            contextReads:peer.contextReads,socketEvents:peer.socketEvents};
        if(peer.windowScenario)item.transport.windowReads=peer.windowScenario.reads;
    }
    console.log(item.pass?'PASS':'FAIL',name,item.error||item.transportError||'');
}
async function unbroken(values) {
    const lines=await values.evaluateAll(nodes=>nodes.map(el=>{
        const range=document.createRange();range.selectNodeContents(el);
        return new Set([...range.getClientRects()].filter(r=>r.width>0).map(r=>Math.round(r.top))).size;
    }));
    assert.ok(lines.length&&lines.every(n=>n===1),'The date or duration stays together on its own line if needed');
}
async function visual(peer){
    const p=peer.page;await openPage(peer);
    if(publishedBase){
        await capture(p,'.gs26-replay-page','opening',result,out);
        await p.locator('#recording-picker-replay').click();
        await capture(p,'#recording-picker-replay-dialog','picker',result,out);
        assert.equal(await p.locator(ROOT).count(),1,'Published base lacks the unified saved replay workspace');
        return;
    }
    await p.locator(ROOT).waitFor();
    // openPage selected the visible accessible link. On a phone its drawer is now closed.
    const rail=p.locator('#gs26-sidebar-navigation');
    assert.equal(await rail.locator('a[aria-label="Replay"][aria-current="page"]').count(),1);
    assert.equal(await rail.locator('a[aria-label="3D replay"]').count(),0);
    const pickerText=async()=>{
        await textContrast(p.locator(PICK+' input[type="search"]'),true);
        await unbroken(p.locator(PICK+' .gs26-r1-duration'));
    };
    await picker(p);await row(p,first).waitFor();
    await capture(p,ROOT,'opening',result,out,pickerText);
    await row(p,first).click();await selected(p,first);await position(p,first.start_ms);
    // Compare the actual switch dialog with the old picker. Escape preserves the open recording.
    await picker(p);await row(p,first).waitFor();
    await capture(p,PICK,'picker',result,out,pickerText);
    await p.keyboard.press('Escape');
    await p.locator(PICK).waitFor({state:'hidden'});await selected(p,first);await position(p,first.start_ms);
    assert.equal(await p.locator(ROOT).getAttribute('data-playing'),'false');
    const equivalent=p.getByRole('region',{name:'Diagram readings',exact:true});
    await equivalent.locator('[data-recorded-id]').filter({hasText:'Shelf depth'}).getByText('17 cm',{exact:true}).waitFor();
    await capture(p,ROOT,'paused-recording',result,out,async()=>{
        await textContrast(p.locator('[data-r1-play]'));
        await trackContrast(p);
    });
    await preset(p,'Single view');await chooseView(p,'Sensors');await expectReading(p,17);
    await capture(p,ROOT,'sensors',result,out);
    await p.locator('[data-r1-events]').click();
    await capture(p,'[data-r1-event-dialog]','events',result,out,async()=>{
        await unbroken(p.locator('.gs26-r1-event-date'));
        const fits=await p.locator('[data-r1-jump]').first().evaluate(button=>{
            const box=button.getBoundingClientRect(),dlg=button.closest('dialog').getBoundingClientRect();
            return box.top>=dlg.top && box.bottom<=dlg.bottom && box.left>=dlg.left && box.right<=dlg.right;
        });
        assert.ok(fits,'The first event and the whole Jump control fit in the open list');
    });
}
async function savedPicker(peer){
    const p=peer.page;await openPage(peer);await picker(p);
    await row(p,empty).waitFor();
    const ids=await p.locator('[data-replay-pick]').evaluateAll(els=>els.map(e=>e.getAttribute('data-replay-pick')));
    assert.deepEqual(ids,saved.map(item=>item.id),'Only kept entries appear, in newest-first order');
    for(const excluded of [rolling,active,attachment])assert.equal(await row(p,excluded).count(),0);
    const filter=p.locator(PICK).getByRole('searchbox');
    await filter.fill('5 minutes');await waitFor(async()=>await p.locator('[data-replay-pick]').count()===1,'Search filters by saved recording type');
    await row(p,second).waitFor();
    await filter.fill('West');await waitFor(async()=>await p.locator('[data-replay-pick]').count()===1,'Search filters by name');
    await row(p,first).focus();await row(p,first).press('Enter');await selected(p,first);
    await p.locator('[data-r1-scrubber]').press('End');await position(p,first.end_ms);
    await picker(p);await p.keyboard.press('Escape');
    await p.locator(PICK).waitFor({state:'hidden'});await position(p,first.end_ms);
    await choose(p,second);await position(p,second.start_ms);
    assert.equal(await p.locator(ROOT).getAttribute('data-playing'),'false');
    assert.equal(await p.locator(BANNER).getByText(first.label,{exact:true}).count(),0);
    await p.locator('[data-replay-close]').click();await picker(p);
    assert.equal(await p.locator('[data-r1-scrubber]').count(),0);
}
async function playback(peer){
    const p=peer.page;await openPage(peer);await choose(p,first);await preset(p,'Single view');
    await chooseView(p,'Sensors');await expectReading(p,17);
    const scrub=p.locator('[data-r1-scrubber]');
    await scrub.focus();await scrub.press('End');await position(p,first.end_ms);await expectReading(p,27);
    await scrub.press('Home');await position(p,first.start_ms);await expectReading(p,17);
    await scrub.press('ArrowRight');await position(p,first.start_ms+1000);
    await scrub.press('ArrowRight');await position(p,first.start_ms+2000);
    await shelfReading(p,'stale').locator('dd > span').and(p.getByText('Sample expired',{exact:true})).waitFor();
    await p.locator('[data-r1-events]').click();
    const event=p.locator('[data-r1-event-id="shelf-note"]');
    await event.getByText(mark,{exact:true}).waitFor();await event.locator('[data-r1-jump]').focus();
    await event.locator('[data-r1-jump]').press('Enter');await position(p,first.start_ms+6000);await expectReading(p,22);
    const speed=p.locator('[data-r1-speed]');await speed.selectOption('2');assert.equal(await speed.inputValue(),'2');
    await position(p,first.start_ms+6000);
    await p.locator('[data-r1-play]').click();
    await waitFor(async()=>Number(await p.locator(ROOT).getAttribute('data-at-ms'))>first.start_ms+6000,'Clock advances after Play');
    await p.locator('[data-r1-play]').click();
    assert.equal(await p.locator(ROOT).getAttribute('data-playing'),'false');
    const stopped=await p.locator(ROOT).getAttribute('data-at-ms');
    await preset(p,'3D + overview');
    assert.equal(await p.locator(ROOT).getAttribute('data-at-ms'),stopped,'Changing layout preserves the paused recording time');
    assert.equal(peer.contextReads.filter(r=>r.recording===first.id).length,1,
        'Playing, seeking and changing panes on a healthy connection keep the same saved recording');
}
async function layoutAndKeyboard(peer){
    const p=peer.page;await openPage(peer);await choose(p,first);await preset(p,'Single view');
    await chooseView(p,'Sensors');await p.locator('[data-r1-scrubber]').press('End');await position(p,first.end_ms);
    await button(p,'Edit layout').click();
    const dialog=p.getByRole('dialog',{name:'Edit layout'});
    await button(dialog,'Left / right').click();
    await button(dialog,'Cancel').click();
    assert.equal(await p.locator('[data-replay-pane]').count(),1,'Cancel discards the draft split');
    await button(p,'Edit layout').click();await button(dialog,'Left / right').click();
    await dialog.getByRole('textbox',{name:'Layout name'}).fill('Reading room');
    await button(dialog,'Save layout').click();await position(p,first.end_ms);
    assert.equal(await p.locator('[data-replay-pane]').count(),2);
    if(width>=1100){
        const divider=p.locator('[data-replay-divider]').first();
        const initial=await divider.getAttribute('aria-valuenow');await divider.focus();await divider.press('ArrowRight');
        await waitFor(async()=>await divider.getAttribute('aria-valuenow')!==initial,'Keyboard resizes adjacent panes');
        await position(p,first.end_ms);
    }else{
        await button(p,'Swipe').click();
        const pager=p.locator('[data-replay-pager]');await pager.waitFor();
        if(await button(pager,'Previous').isEnabled())await button(pager,'Previous').click();
        await button(pager,'Next').press('Enter');await pager.getByText('Pane 2 of 2').waitFor();
        await position(p,first.end_ms);await button(p,'Stack').click();
        await pager.waitFor({state:'hidden'});
    }
    await p.reload();await p.locator('#gs26-sidebar-navigation').waitFor({state:'attached'});await peer.tab('Replay');
    await choose(p,second);await button(p,'Choose layout').click();
    await p.getByRole('dialog',{name:'Choose layout'}).getByRole('option',{name:'Reading room'}).waitFor({state:'attached'});
}
async function oldReplyAndAccess(peer){
    const p=peer.page;await openPage(peer);
    const routePath='/api/recordings/'+first.id+'/replay/context';
    const hold=peer.hold(routePath);
    try{
        await picker(p);await row(p,first).click();
        await waitFor(()=>peer.state.reads.includes(routePath),'The previous recording read was actually held');
        await choose(p,second);await position(p,second.start_ms);
    }finally{hold.release();}
    await waitFor(()=>peer.contextReads.some(r=>r.recording===first.id&&r.status===200),
        'The held response was released after the second recording opened');
    await chooseView(p,'Sensors');await expectReading(p,34);
    const connections=peer.state.connections,readsBeforeClose=peer.contextReads.length;
    peer.closeSockets();
    await waitFor(()=>peer.state.connections>connections,'A fresh synthetic socket replaces the retired connection',20000);
    await waitFor(()=>peer.contextReads.slice(readsBeforeClose).some(r=>r.recording===second.id&&r.status===200),
        'The selected recording was authorized again after the explicit disconnect');
    assert.equal(await p.locator(ROOT).getAttribute('data-recording'),second.id);
    await expectReading(p,34);
    peer.state.denied=first.id;
    await picker(p);await row(p,first).click();
    await p.locator(ROOT).getByText(/withdrawn|access denied|do not have permission|forbidden|unavailable|not authorized|403/i).first().waitFor();
    assert.ok(peer.contextReads.some(r=>r.recording===first.id&&r.status===403),'The fixture refused the selected recording');
    assert.equal(await p.locator('[data-replay-reading-state="recorded"]').count(),0,'Previous values are retired on refusal');
    assert.equal(await p.locator('[data-r1-scrubber]').count(),0,'Refused recordings have no active clock');
    peer.state.denied=null;await choose(p,first);await position(p,first.start_ms);
}

async function seek(page,time){
    await page.locator('[data-r1-scrubber]').evaluate((input,time)=>{
        input.value=String(time);
        input.dispatchEvent(new Event('input',{bubbles:true}));
    },time);
    await position(page,time);
}

async function notebookPanes(peer){
    const p=peer.page;
    await openPage(peer);await choose(p,first);
    await preset(p,'Single view');await chooseView(p,'System overview');
    await seek(p,first.start_ms);
    await p.locator('[data-recorded-id="depth"]').getByText('17 cm',{exact:true}).waitFor();
    await button(p,'Edit layout').click();
    const editor=p.getByRole('dialog',{name:'Edit layout'});
    await button(editor,'Left / right').click();
    await editor.getByRole('textbox',{name:'Layout name'}).fill('Notebook review');
    await button(editor,'Save layout').click();
    await chooseView(p,'Report graphs',2);
    await p.locator('[data-replay-chart="Shelf depth"]').getByText('17 cm',{exact:true}).waitFor();
}

async function windowAccess(peer){
    const p=peer.page, scenario=peer.windowScenario, status=scenario.status;
    const {cameraReads,mediaPath}=await import('./fixtures/saved-video/peer.mjs');
    const media=await cameraReads(p);
    const segment=mediaPath+'Mix/4.mp4';
    // One real decoder and one delayed valid segment span the failing page.
    const releaseMedia=media.hold(segment);
    let segmentSettled=false;
    const onSettled=req=>{if(new URL(req.url()).pathname===segment)segmentSettled=true;};
    p.on('requestfinished',onSettled);
    p.on('requestfailed',onSettled);
    let held,decoder;
    try{
        await notebookPanes(peer);
        await button(p,'Cameras (2)').click();
        const menu=p.getByRole('dialog',{name:'Cameras',exact:true});
        await button(menu,'Show Desk').click();
        await button(menu,'Show Main stream · Mix').click();
        await button(menu,'Close').click();
        const camera='[data-replay-camera="camera:Desk"] video';
        await p.waitForFunction(selector=>document.querySelector(selector)?.readyState>=2,camera);
        decoder=await p.locator(camera).elementHandle();
        const connection=peer.state.connections;
        assert.ok(connection>0&&scenario.reads.some(r=>r.status===200),'The first saved window was authorized');
        await p.locator(BANNER).getByText(first.label,{exact:true}).waitFor();
        await p.locator('[data-replay-chart="Shelf depth"]').waitFor();
        await p.locator('[data-replay-observations="overview"] .gs26-recorded-art').waitFor();
        await p.locator('[data-r1-speed]').selectOption('0.25');
        const windowPath='/api/recordings/'+first.id+'/replay/window';
        held=peer.hold(windowPath);
        await seek(p,first.start_ms+2100);
        await waitFor(()=>media.assets.includes('Mix/4.mp4'),'A second saved source has a pending read');
        await p.locator('[data-replay-camera="program:Mix"]').getByText('Loading segment…',{exact:true}).waitFor();
        assert.equal(segmentSettled,false,'The late segment is still outstanding when access changes');
        await p.locator('[data-r1-play]').click();
        await waitFor(async()=>await p.locator(ROOT).getAttribute('data-playing')==='true'&&
            Number(await p.locator(ROOT).getAttribute('data-at-ms'))>first.start_ms+2100,
            'The selected recording was playing when its next window was refused');
        held.release();
        await waitFor(()=>scenario.reads.some(r=>r.from===first.start_ms+2000&&r.status===status&&r.connection===connection),
            'The same connection received the expected saved-window response');
        await p.locator(ROOT).getByRole('status').filter({hasText:/sign in|access denied|withdrawn|permission|not authorized/i}).first().waitFor();
        const root=p.locator(ROOT);
        assert.equal(await root.getAttribute('data-playing'),'false');
        assert.ok(!(await root.getAttribute('data-recording')),'The retired recording ID is cleared');
        assert.ok(!(await root.innerText()).includes(first.label),'The former title is cleared');
        const privateContent='[data-r1-scrubber],[data-r1-at-ms],[data-r1-events],[data-replay-pane],'+
            '[data-replay-chart],.gs26-recorded-art,[data-recorded-id],[data-replay-camera],video';
        assert.equal(await root.locator(privateContent).count(),0,'Transport, graph, drawing and saved cameras retire together');
        await p.waitForFunction(el=>!el.isConnected&&el.paused&&!el.hasAttribute('src'),decoder);
        assert.equal(peer.state.connections,connection,'Revocation took effect without a reconnect');

        // Release the old response only after another recording has loaded.
        await choose(p,second);await preset(p,'Single view');await chooseView(p,'Sensors');await expectReading(p,34);
        releaseMedia();
        await waitFor(()=>segmentSettled,'The retired media request finished or was cancelled');
        await p.evaluate(()=>new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(done))));
        await position(p,second.start_ms);await expectReading(p,34);
        assert.equal(await root.getAttribute('data-recording'),second.id);
        assert.equal(await root.locator('[data-replay-camera],video').count(),0,'A retired media response cannot remount a camera');
        assert.equal(media.indices,1,'The old saved index was not reopened');
    }finally{
        held?.release();releaseMedia();await decoder?.dispose();
        p.off('requestfinished',onSettled);p.off('requestfailed',onSettled);
    }
}

async function windowTemporary(peer){
    const p=peer.page, scenario=peer.windowScenario;
    await notebookPanes(peer);await seek(p,first.start_ms+6000);
    await waitFor(()=>scenario.reads.some(r=>r.status===503),'The next saved window temporarily failed');
    await p.locator(ROOT).getByRole('status').filter({hasText:/unavailable|temporar|could not load|try again/i}).first().waitFor();
    assert.equal(await p.locator(ROOT).getAttribute('data-recording'),first.id);
    await p.locator(BANNER).getByText(first.label,{exact:true}).waitFor();
    await p.locator('[data-replay-chart="Shelf depth"]').getByText('22 cm',{exact:true}).waitFor();
    await p.locator('[data-replay-observations="overview"] .gs26-recorded-art').waitFor();
    scenario.status=200;
    await seek(p,first.start_ms);await seek(p,first.start_ms+6000);
    await p.locator('[data-recorded-id="depth"]').getByText('22 cm',{exact:true}).waitFor();
    assert.ok(scenario.reads.some(r=>r.from===first.start_ms+2000&&r.status===200),'The same recording recovered its saved readings');
}
async function missingAndDirect(peer){
    const p=peer.page;await peer.open(empty.id);
    await selected(p,empty);await position(p,empty.start_ms);
    assert.equal(await p.locator('[data-replay-reading-state="recorded"]').count(),0);
    await p.locator('[data-r1-events]').click();
    const dialog=p.locator('[data-r1-event-dialog]');await dialog.waitFor();assert.equal(await dialog.locator('[data-r1-event-id]').count(),0);
    await dialog.getByText(/no recorded events|no events/i).first().waitFor();
    await p.keyboard.press('Escape');await p.locator('[data-replay-close]').click();
    await picker(p);
}
async function launchFromArchivePages(peer){
    const p=peer.page;await peer.open();peer.state.allowArchiveEntry=true;
    await peer.tab('Motor & flight');await button(p,'Choose run').click();
    const dialog=p.getByRole('dialog',{name:'Choose a saved run'});
    await dialog.locator('[data-recording-id="'+savedRun.id+'"]').click();
    await selected(p,savedRun);await position(p,savedRun.start_ms);
    await p.locator('[data-replay-close]').click();await peer.tab('Data Export');
    const capture=p.locator('.gs26-recording-store .gs26-capture').filter({has:p.getByText(first.label,{exact:true})});
    await capture.locator('[data-replay-open="'+first.id+'"]').click();
    await selected(p,first);await position(p,first.start_ms);
}
async function localFile(peer){
    const p=peer.page;await openPage(peer);
    const start=peer.state.reads.length;
    if(!await p.locator('[data-replay-file]').count())await picker(p);
    const file=p.locator('[data-replay-file]');
    if(await file.evaluate(el=>el.matches('input[type=file]')))await file.setInputFiles(localDocument());
    else{
        const select=p.waitForEvent('filechooser');await file.click();
        await (await select).setFiles(localDocument());
    }
    await p.locator('[data-r1-scrubber]').waitFor();await position(p,first.start_ms);
    assert.equal(await p.locator(BANNER).count(),1);
    await p.locator('[data-r1-scrubber]').press('End');await position(p,first.end_ms);
    assert.ok(!peer.state.reads.slice(start).some(name=>/\/api\/recordings\/[^/]+\/replay(?:\/|$)/.test(name)),
        'A local file never borrows recording samples or media from the station');
}
try{
    if(mode==='visual')await run('responsive-archive-screens',visual);
    else{
        assert.ok(!publishedBase,'The published comparison uses its original archive screens');
        await run('saved-only-picker-switch-close',savedPicker);
        await run('one-archive-clock-and-reading',playback);
        await run('layout-keyboard-and-persistence',layoutAndKeyboard);
        await run('retired-read-socket-and-refusal',oldReplyAndAccess);
        for(const status of [401,403])await run('window-access-'+status,windowAccess,{savedCameraAccess:true,windowStatus:status});
        await run('window-temporary-503',windowTemporary,{windowStatus:503});
        await run('missing-data-deep-link',missingAndDirect);
        await run('archive-run-and-recording-entry',launchFromArchivePages);
        await run('offline-file-clock',localFile);
    }
}finally{
    await browser.close();
    await fs.writeFile(path.join(out,'receipt.json'),JSON.stringify(result,null,2)+'\n',{flag:'wx'});
}
if(result.cases.some(r=>!r.pass)||result.frames.some(r=>!r.ok))process.exitCode=1;
