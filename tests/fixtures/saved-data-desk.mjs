// All POST replies are generated in memory. The existing desk intercepts every other request.
import assert from 'node:assert/strict';
import {openReports,responses} from './report-layout/desk.mjs';

export const legacy='groundstation_recording_1600000000000.db';
export const rolling='rolling.segment_2020-09-13_12-26-40_000.db';
export const recording=id=>({kind:'recording',id});
export const archive=id=>({kind:'fire_archive',id});
export const plain={protected:false,accepted_fire:false};
export const protectedOnly={protected:true,accepted_fire:false};
export const both={protected:true,accepted_fire:true};
export const changedFile='example/late-supplement.csv';
export const partialReason='This sample is still being saved.';
export const rawDenial='Synthetic diagnostic 403. Internal record detail.';
const refused='Example protected capture.';
const origin='http://127.0.0.1:43718';
const api='/api/data/delete';
const file=(path,bytes,what)=>({path,bytes,what});
const link=(kind,id,label,action,note)=>({kind,id,label,action,note});
const catalogue={
    [legacy]:{label:'Older example recording',files:[file(legacy,41,'recording'),file('example/older.csv',7,'csv')],
        linked:[link('csv','csv-old','Older CSV export','deleted','The exported table goes with the recording.')]},
    'cap-a':{label:'Archive sample',protected_reason:refused,
        files:[file('example/first/recording.db',43,'recording'),file('example/first/report.json',11,'burn_report'),file('example/first/board.csv',5,'board_sd')],
        linked:[link('burn_report','rep-a','First report','deleted','This report goes with the capture.'),
            link('fire_archive','fire-a','Retained archive entry','kept','The archive entry stays available.')]},
    'cap-b':{label:'Archive sample',protected_reason:refused,
        files:[file('example/second/recording.db',53,'recording'),file('example/second/extra.csv',7,'csv')],linked:[]},
    'fire-a':{label:'Archive sample',protected_reason:'This is a saved archive entry.',
        consequence:'Removing the accepted entry changes which saved sample the planner uses.',
        files:[file('example/first/archive.json',47,'fire_record'),file('example/first/trace.csv',13,'trace')],
        linked:[link('capture','cap-a','Original capture','kept','The original recording stays available.')]},
    'fire-b':{label:'Archive sample',protected_reason:'This is a saved archive entry.',
        files:[file('example/second/archive.json',39,'fire_record')],linked:[]},
};
export function material(item,flags,changed=false) {
    const spec=catalogue[item.id];
    assert(spec,'Unknown synthetic ID: '+item.id);
    assert.equal(item.kind,item.id.startsWith('fire-')?'fire_archive':'recording');
    const files=structuredClone(spec.files);
    if(changed)files.push(file(changedFile,17,'csv'));
    const needs=[];
    if(spec.protected_reason&&!flags.protected)needs.push('protected');
    if(spec.consequence&&!flags.accepted_fire)needs.push('accepted_fire');
    return {...item,label:spec.label,found:true,status:needs.length?'needs_confirmation':'would_delete',
        protected:!!spec.protected_reason,protected_reason:spec.protected_reason??null,
        accepted_fire:!!spec.consequence,consequence:spec.consequence??null,needs,refusal:null,
        bytes:files.reduce((n,f)=>n+f.bytes,0),files,linked:spec.linked};
}
const order=items=>items.map(i=>[i.kind,i.id]).sort((a,b)=>JSON.stringify(a).localeCompare(JSON.stringify(b)));
export async function openDeletion(browser,bundle,theme,{admin=true,grant=true,splitSetup=false}={}) {
    const overrides=structuredClone(Object.fromEntries(['/api/auth/session','/api/recordings','/api/recordings/store','/api/fire_archive','/api/station/settings/access'].map(k=>[k,responses[k]])));
    const viewer=overrides['/api/auth/session'].body;
    viewer.roles=admin?['admin']:[];
    assert.deepEqual(viewer.permissions,{view_data:true,send_commands:false});
    const store=overrides['/api/recordings/store'].body;
    store.is_admin=admin;
    store.legacy.push({id:legacy,bytes:48},{id:rolling,bytes:9});
    overrides['/api/recordings'].body.push({id:legacy,kind:'legacy',active:false,bytes:48},{id:rolling,kind:'rolling',active:false,bytes:9});
    if(grant)overrides['/api/station/settings/access'].body.settings.push({id:'delete_saved_data',section:'flight',editable:true,requires:[['admin']]});
    const accessPath='/api/station/settings/access';
    const accessReply=overrides[accessPath];
    const advertisedAccess=accessReply.body;
    if(splitSetup)for(const path of ['/api/sim/catalog','/api/sim/runs','/api/live_prediction'])
        overrides[path]={status:503,body:{reason:'Synthetic saved-list access test.'}};
    const desk=await openReports(browser,bundle,theme,{responses:overrides});
    const page=desk.page;
    // Watch the original desk's response so an absent-grant assertion cannot pass during loading.
    let observedAccess;
    page.on('response',reply=>{
        if(reply.url()===origin+'/api/station/settings/access')observedAccess=reply;
    });
    const expected=[],calls=[],errors=[];
    // Register only the fixture's two exact absolute URLs. All other origins and methods remain blocked by the shared desk.
    async function handle(route) {
        try{
            const req=route.request();
            assert.equal(req.method(),'POST');
            const path=new URL(req.url()).pathname;
            assert(grant,'Action attempted without advertised permission');
            const step=expected.shift();
            assert(step,'Unexpected request '+path);
            assert.equal(path,step.path);
            const body=req.postDataJSON();
            assert.deepEqual(Object.keys(body).filter(k=>k!=='device').sort(),['accepted_fire','items','protected']);
            if(body.device!==undefined)assert.equal(typeof body.device,'string');
            for(const item of body.items)assert.deepEqual(Object.keys(item).sort(),['id','kind']);
            assert.deepEqual(order(body.items),order(step.items));
            assert.equal(body.protected,step.flags.protected);
            assert.equal(body.accepted_fire,step.flags.accepted_fire);
            const plans=body.items.map(item=>material(item,step.flags,step.changed));
            const total=rows=>rows.reduce((n,p)=>n+p.bytes,0);
            calls.push({path,items:body.items,protected:body.protected,accepted_fire:body.accepted_fire});
            if(step.forbidden){
                (desk.log.refusedPosts??=[]).push({path,status:403});
                return await route.fulfill({status:403,json:{error:rawDenial}});
            }
            if(path===api+'/preview'){
                if(step.sharedFile){
                    assert.equal(plans.length,2);
                    plans[1].files[0].path=plans[0].files[0].path;
                }
                if(step.rowRefusal){
                    assert.equal(plans.length,1);
                    Object.assign(plans[0],{status:'refused',refusal:step.rowRefusal});
                    (desk.log.refusedPosts??=[]).push({path,status:200,rowStatus:'refused'});
                }
                const ready=plans.filter(r=>r.status==='would_delete');
                if(step.wait)await step.wait;
                return await route.fulfill({json:{items:plans,would_delete:ready.length,total_bytes:total(ready),needs:[...new Set(plans.flatMap(r=>r.needs))]}});
            }
            assert(plans.every(p=>p.status==='would_delete'),'Unconfirmed plans cannot produce a mock result');
            const results=plans.map(p=>p.id===step.failed?{...p,status:'failed',refusal:partialReason}:{...p,status:'deleted'});
            if(step.newProtection){
                assert.equal(results.length,1);
                assert(!step.flags.protected);
                Object.assign(results[0],{status:'needs_confirmation',protected:true,
                    protected_reason:'This recording is now protected.',needs:['protected']});
            }
            const removed=results.filter(r=>r.status==='deleted');
            const ids=new Set(removed.filter(r=>r.kind==='recording').map(r=>r.id));
            const fireIds=new Set(removed.filter(r=>r.kind==='fire_archive').map(r=>r.id));
            store.groups.forEach(g=>{g.captures=g.captures.filter(r=>!ids.has(r.id));});
            store.legacy=store.legacy.filter(r=>!ids.has(r.id));
            overrides['/api/recordings'].body=overrides['/api/recordings'].body.filter(r=>!ids.has(r.id));
            const fires=overrides['/api/fire_archive'].body;
            fires.fires=fires.fires.filter(r=>!fireIds.has(r.id));
            return await route.fulfill({json:{results,deleted:removed.length,not_deleted:results.length-removed.length,bytes_freed:total(removed)}});
        }catch(error){
            errors.push(error.message);
            await route.fulfill({status:409,json:{error:'Unexpected synthetic fixture request.'}});
        }
    }
    await page.route(origin+api+'/preview',handle);
    await page.route(origin+api,handle);
    return {...desk,calls,
        accessSnapshot(){return structuredClone(accessReply);},
        accessAvailable(available){
            accessReply.status=available?200:503;
            accessReply.body=available?advertisedAccess:{reason:'Temporary fixture read failure.'};
        },
        accessResponse(status){
            return page.waitForResponse(reply=>reply.url()===origin+accessPath &&
                reply.request().method()==='GET' && reply.status()===status);
        },
        nextPreviewRequest(){
            return page.waitForRequest(req=>req.url()===origin+api+'/preview' && req.method()==='POST');
        },
        revoke(){
            advertisedAccess.settings.find(s=>s.id==='delete_saved_data').editable=false;
        },
        restoreDeleteAccess(){
            advertisedAccess.settings.find(s=>s.id==='delete_saved_data').editable=true;
        },
        async accessReady(){
            const access=observedAccess??await page.waitForResponse(r=>r.url()===origin+'/api/station/settings/access');
            assert.equal(access.status(),200);
            await access.finished();
            await page.evaluate(()=>new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve))));
        },
        preview(items,flags=plain,options={}){expected.push({path:api+'/preview',items,flags,...options});},
        execute(items,flags=plain,options={}){expected.push({path:api,items,flags,...options});},
        verify(){assert.deepEqual(errors,[]);assert.deepEqual(expected,[]);},
        async finish(){
            await desk.close();
            assert.deepEqual(errors,[]);assert.deepEqual(expected,[]);
            for(const key of ['foreign','writes','socketWrites','errors'])assert.deepEqual(desk.log[key],[],key);
        },
    };
}
