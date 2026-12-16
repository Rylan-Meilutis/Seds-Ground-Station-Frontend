// The station's declared archive categories, with two invented utility logbooks.
import assert from 'node:assert/strict';
import {browser,openApp,capture,themes} from './fixtures/saved-report-grid/browser.mjs';
const ids=['ledger-winter','ledger-summer'];
const labels=['Winter register','Summer register'];
const rows=ids.map((id,index)=>({id,bytes:230,active:false,kind:'capture',event_type:'hitl',label:labels[index],start_ms:300000+index*900000,end_ms:310000+index*900000}));
const attachment={...rows[0],id:'sidecar',kind:'attachment',label:'Paper sidecar'};
const dialogSelector='#saved-run-picker-dialog';
const replaySelector='[data-replay="true"]';
function peer({list=rows, listCode=200, listWait, contextCode=200, contextWait, wrongIdentity=false}={}){
    const diagram={origin:'capture',diagrams:[{schema:1,id:'utility',title:'Water register',view_box:[0,0,400,180],
        readings:[{id:'meter',label:'Meter',x:80,y:70,value:{telemetry:'LEVEL',sender:'West'},unit:'cm',precision:0}]}]};
    return {async read(path){
        if(path==='/api/recordings'){
            if(listWait)await listWait;
            return listCode===200?{json:[...list,attachment]}:{status:listCode,json:{reason:'Archive unavailable.'}};
        }
        if(path==='/api/recordings/store')return {json:{groups:[{captures:list.map(row=>({...row,manifest:{station_mode:'hitl',result:'Register complete',event_start_ms:row.start_ms},attachments:[]}))}]}};
        if(path==='/api/flight_review/live')return {json:{}};
        if(path==='/api/burn_reports')return {json:{reports:[]}};
        for(const row of rows){
            const prefix='/api/recordings/'+row.id+'/replay/';
            if(path===prefix+'context'){
                if(contextWait)await contextWait;
                if(contextCode!==200)return {status:contextCode,json:{reason:'Archive unavailable.'}};
                return {json:{recording:wrongIdentity?'other-ledger':row.id,replay:true,read_only:true,recorded_mode:'hitl',configuration_id:row.id===ids[1]?'Register revision B':null,hitl:true,mode_source:'manifest',default_view:'normal',view_options:['normal','test_fire'],
                    view_profiles:[{id:'normal',label:'Journal',tabs:['overview']},{id:'test_fire',label:'Shelf',tabs:['overview']}],start_ms:row.start_ms,end_ms:row.end_ms,upper_id:2,diagram_catalog:diagram,
                    series:[{data_type:'LEVEL',sender_id:'West',rows:2}]}};
            }
            if(path===prefix+'layout')return {json:{version:1,main_tabs:['state','data'],connection_tab:{sections:[]},actions_tab:{actions:[]},state_tab:{states:[]},data_tab:{tabs:[]}}};
            if(path===prefix+'overlays')return {json:{}};
            if(path===prefix+'alerts')return {json:[]};
            if(path===prefix+'window')return {json:{rows:[1,2].map((id,i)=>({
                id,timestamp_ms:row.start_ms+i*5000, sender_id:'West', data_type:'LEVEL', values:[17+i*11]
            })),seeds:[],has_more:false,next_id:0}};
        }
    }};
}
async function choose(page,id){
    await page.getByRole('button',{name:'Choose run',exact:true}).click();
    const dialog=page.getByRole('dialog',{name:'Choose a saved run'});
    await dialog.getByRole('searchbox').fill(id);
    await dialog.locator('[data-recording-id="'+id+'"]').click();
}
async function readingGeometry(page,width,factor){
    const field=page.locator('[data-reading="meter"]');
    const label=await field.locator('.pid-reading-label').filter({hasText:'Meter'}).boundingBox();
    const value=await field.locator('.pid-reading-value').filter({hasText:'cm'}).boundingBox();
    assert.ok(label && value && label.y+label.height<=value.y+1,
        `Archived label meets its value at ${width}px and ${factor*100}%`);
    const art=await page.locator('.gs26-recorded-art svg:has([data-reading="meter"])').boundingBox();
    assert.ok(art && label.y>=art.y-1 && value.y+value.height<=art.y+art.height+1,
        `Archived reading clipped by its diagram at ${width}px and ${factor*100}%`);
    const choice=await page.getByRole('combobox',{name:/Replay view/}).boundingBox();
    assert.ok(choice && choice.x>=-1 && choice.x+choice.width<=width+1,
        `Recorded view choice exceeds ${width}px at ${factor*100}%`);
    const fits=await page.locator('[data-replay-review]').evaluate(button=>{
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
    assert(fits, 'Overlapping or clipped report button at '+width+' px, '+factor*100+'%');
}
function gate(){
    let release;
    const pending=new Promise(resolve=>{release=resolve;});
    return {pending,release};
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
            if(id==='duplicate')assert.equal(await chooser.locator('[data-recording-id]').count(),2);
            await capture(app.page,dialogSelector,'picker-'+id,theme);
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
    const loading=gate();
    for(const [id,options,pattern] of [
        ['loading',{contextWait:loading.pending},/Loading the recorded context/],
        ['denied',{contextCode:403},/^Archive unavailable\.$/],
        ['wrong-source',{wrongIdentity:true},/^Wrong recording or playback status\.$/]
    ]){
        const app=await openApp(chrome,peer(options),theme);
        try{
            await app.tab('Motor & flight');await choose(app.page,ids[0]);
            const player=app.page.locator(replaySelector);
            const status=player.getByRole('status').filter({hasText:pattern});
            await status.waitFor();
            assert.equal(await player.locator('[data-replay-banner]').count(),1);
            assert.equal(await player.getByRole('slider').count(),0);
            await capture(app.page,replaySelector,'replay-'+id,theme);
            if(id==='loading'){
                loading.release();
                await player.getByRole('slider').waitFor();
            }
            app.assertReadOnly();console.log('PASS',theme,'replay',id);
        }finally{loading.release();await app.close();}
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
            await dialog.getByRole('searchbox').fill('register');
            await dialog.locator('[data-recording-id="ledger-winter"]').waitFor();
            assert.equal(await dialog.locator('[data-recording-id]').count(),2);
            assert.equal(await dialog.getByText('Paper sidecar').count(),0);
            await capture(app.page,dialogSelector,'runs',theme);
            await dialog.locator('[data-recording-id="ledger-winter"]').click();
            const header=app.page.locator('[data-replay-banner="replay"]');
            await header.getByText('ledger-winter',{exact:true}).waitFor();
            assert.equal(await header.count(),1);
            await app.page.locator('[data-recorded-configuration]').filter({hasText:/^Not recorded$/}).waitFor();
            assert.equal(await app.page.locator('[data-flight-review]').count(),0);
            await capture(app.page,'[data-replay-header]','selected-run',theme,replaySelector);
            const previous=app.reads.filter(path=>path==='/api/flight_review/live').length;
            await choose(app.page,'ledger-summer');
            await header.getByText('ledger-summer',{exact:true}).waitFor();
            const slider=app.page.getByRole('slider',{name:'Replay position'});
            await slider.waitFor();
            await app.page.locator('[data-recorded-configuration]').filter({hasText:/^Register revision B$/}).waitFor();
            assert.equal(await app.page.getByText(/Layout unavailable/).count(),0);
            assert.equal(await app.page.getByText('ledger-winter',{exact:true}).count(),0);
            assert.equal(app.reads.filter(path=>path==='/api/flight_review/live').length,previous);
            assert.equal(await app.page.locator('[data-replay-banner]').count(),1);
            await app.page.getByRole('button',{name:'System overview',exact:true}).click();
            const meter=app.page.locator('[data-recorded-id="meter"] dd');
            await meter.filter({hasText:'17 cm'}).waitFor();
            await slider.focus();await slider.press('End');
            await meter.filter({hasText:'28 cm'}).waitFor();
            const view=app.page.getByRole('combobox',{name:/Replay view/});
            await view.selectOption('test_fire');assert.equal(await slider.inputValue(),'10000');
            await app.page.getByRole('button',{name:'System overview',exact:true}).click();
            await meter.filter({hasText:'28 cm'}).waitFor();
            await capture(app.page,'[data-recorded-id="meter"]','later-reading',theme,replaySelector,readingGeometry);
            await capture(app.page,'.gs26-recorded-art','later-reading-diagram',theme,replaySelector,readingGeometry);
            await slider.press('Home');await meter.filter({hasText:'17 cm'}).waitFor();
            await header.getByRole('button',{name:'Close replay'}).click();
            await trigger.waitFor();
            await app.page.locator('[data-flight-review]').waitFor();
            assert.equal(await header.count(),0);
            app.assertReadOnly();
            console.log('PASS',theme,'two distinct run IDs, one recorded cursor, live view unmounted');
        }finally{await app.close();}
        if(process.env.GS_RUN_PICKER_BEFORE!=='1'){
            await pickerStates(chrome,theme);
            await replayStates(chrome,theme);
        }
    }
    if(process.env.GS_RUN_PICKER_BEFORE==='1')process.exitCode=20;
}finally{await chrome.close();}
