// Synthetic status observations. All visible rows retain their original occurrence and time.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import {browser, openArchive, textSize, waitFor} from './lib/outage-station.mjs';
const before=process.env.GS_CAUSE_BEFORE==='1', output=process.env.GS_UI_ARTIFACTS;
const engine=await browser();
const now=1730000000000;
function item(number,source,severity,cause){
    return {authority:'office',occurrence_id:'office:'+number,key:'archive-status:'+number,source,
        severity,state:'active',cause_id:cause,message:'Archive observation '+number,
        raised_at_ms:now,updated_at_ms:now,resolved_at_ms:null};
}
function fake(){
    const peer={revision:1,rows:[],membership:true,clock:{timestamp_ms:now,utc_synced:true}};
    peer.conditions=()=>({version:1,authority:'office',revision:peer.revision,complete:true,
        evaluated:peer.rows.map(({source,key})=>({source,key})),awaiting_evidence:[],persistence_error:null,records:peer.rows});
    const original=peer.conditions;
    peer.conditions=()=>{
        const snapshot=original();
        // Membership comes from the snapshot; the client must never infer it from matching wording.
        if(peer.membership) snapshot.active_display_occurrence_ids=peer.rows
            .filter(r=>r.state==='active' && (r.occurrence_id!=='office:1' || !peer.rows.some(other=>other.severity==='error'&&other.state==='active')))
            .map(r=>r.occurrence_id);
        return snapshot;
    };
    return peer;
}
async function frames(ui,theme,state){
    if(!output)return;
    const panel=ui.page.locator('.gs26-message-history').last();await panel.waitFor();
    for(const [width,height] of [[1280,800],[430,932],[375,812],[320,800]]){
        await ui.page.setViewportSize({width,height});
        for(const scale of [1,2]){
            await textSize(panel,scale);
            await panel.scrollIntoViewIfNeeded();
            assert(await ui.page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth+1));
            await ui.page.screenshot({path:path.join(output,[state,theme,width,scale+'x'].join('-')+'.png'),animations:'disabled'});
        }
        await textSize(panel,1);
    }
    await ui.page.setViewportSize({width:1280,height:800});
}
try{
    if(output)await fs.mkdir(output,{recursive:true});
    for(const theme of ['light','dark']){
        const peer=fake();
        function observe(source,cause,other) {
            peer.rows=[item(1,source,'warning',cause),item(2,source,'error',cause),
                item(3,source+' B','warning',other),item(4,source,'error',cause)];
        }
        observe('Reader','board:reader','board:archive-B');
        const ui=await openArchive(engine,peer,theme);
        const record=n=>ui.page.locator('[data-occurrence-id="office:'+n+'"]');
        const tick=()=>{peer.revision++;ui.broadcast('AlertConditions',peer.conditions());};
        try{
            await ui.tab('Errors');await record(2).waitFor();await record(4).waitFor();
            await frames(ui,theme,'two-error-occurrences');
            await ui.tab('Warnings');await record(3).waitFor();
            if(before){
                peer.membership=false;tick();
                await waitFor(async()=>await record(1).count()===0,'previous inferred grouping without membership');
                await frames(ui,theme,'matching-warning');
                console.log('BEFORE',theme,'warning hidden in the absence of station display membership');continue;
            }
            await waitFor(async()=>await record(1).count()===0,'higher active notice');
            await frames(ui,theme,'matching-warning');
            for(const [source,cause,other] of [
                ['Reader','board:reader','board:archive-B'],['Pressure desk','PT:desk-A:1','PT:desk-A:2'],
                ['Weighing desk','load-cell:A','load-cell:B'],['Desk clock','clock:desk','clock:office'],
            ]){
                observe(source,cause,other);tick();await record(3).getByText('Active · '+source+' B',{exact:true}).waitFor();
                assert.equal(await record(1).count(),0);
                for(const error of [peer.rows[1],peer.rows[3]]){error.state='resolved';error.resolved_at_ms=now+50;}
                tick();await record(1).waitFor();
                assert.equal(await record(1).getAttribute('data-condition-state'),'Active');
                if(source==='Reader')await frames(ui,theme,'returned-warning');
                peer.rows[0].state='resolved';peer.rows[0].resolved_at_ms=now+70;tick();
                await waitFor(async()=>await record(1).getAttribute('data-condition-state')==='Resolved','resolved warning stays in history');
                console.log('PASS',theme,source,'only linked active lower severity omitted, independent source retained, clearance and history verified');
            }
            peer.membership=false;
            observe('Scanner','shared','different');tick();
            await record(1).waitFor();
            for(const index of [1,3]){
                peer.rows[index].authority='other-issuer';peer.rows[index].occurrence_id='other-issuer:'+index;
            }
            tick();await record(1).getByText('Active · Scanner',{exact:true}).waitFor();
            observe('Scanner','shared','different');peer.rows[0].cause_id=3;tick();
            await record(1).waitFor();
            delete peer.rows[0].cause_id;tick();await record(1).waitFor();
            assert.deepEqual(ui.writes,[]);assert.deepEqual(ui.errors,[]);
            console.log('PASS',theme,'unscoped, malformed and foreign authority notices remain visible; zero writes');
        }finally{await ui.close();}
    }
}finally{await engine.close();}
