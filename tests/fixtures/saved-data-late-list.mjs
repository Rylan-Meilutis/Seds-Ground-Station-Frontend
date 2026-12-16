// Two fixed read catalogues and a single synthetic reply. Nothing removes a file or edits a store.
import assert from 'node:assert/strict';
import {material,protectedOnly,recording} from './saved-data-desk.mjs';
import {responses} from './report-layout/desk.mjs';

export const target=recording('cap-b');
export const targetName='Archive sample';
export const otherName='Retained sample';
export const storePath='/api/recordings/store',listPath='/api/recordings';
export const finalPath='/api/data/delete',accessPath='/api/station/settings/access';
const sessionPath='/api/auth/session';

function catalogue(after){
    const store=structuredClone(responses[storePath].body);
    const list=structuredClone(responses[listPath].body);
    for(const row of list)if(row.id==='cap-a')row.label=otherName;
    for(const group of store.groups){
        for(const row of group.captures)if(row.id==='cap-a')row.label=row.manifest.label=otherName;
        if(after)group.captures=group.captures.filter(row=>row.id!==target.id);
    }
    return {[storePath]:store,[listPath]:after?list.filter(row=>row.id!==target.id):list};
}

export async function installLateList(desk){
    const {page}=desk,origin=new URL(page.url()).origin;
    const before=catalogue(false),after=catalogue(true);
    const session=structuredClone(responses[sessionPath].body);
    session.roles=['admin'];
    const state={phase:'setup',released:false,view:true,answers:[],finalCalls:[],failures:[],
        requests:[],consoleErrors:[]};
    let release,arrived,delivered;
    const gate=new Promise(resolve=>{release=resolve});
    const held=new Promise(resolve=>{arrived=resolve});
    const sent=new Promise(resolve=>{delivered=resolve});
    page.on('request',req=>{
        const url=new URL(req.url());
        if(url.pathname.startsWith('/api/'))state.requests.push({phase:state.phase,method:req.method(),path:url.pathname});
    });
    page.on('console',msg=>{
        if(msg.type()!=='error')return;
        const url=msg.location().url;
        let pathname='';
        try{pathname=new URL(url).pathname}catch{}
        state.consoleErrors.push({phase:state.phase,path:pathname,text:msg.text().replaceAll(origin,'[fixture]')});
    });
    for(const name of [storePath,listPath,sessionPath]){
        await page.route(origin+name,async route=>{
            if(route.request().method()!=='GET'){
                state.failures.push('Unexpected method on synthetic read '+name);
                return route.fulfill({status:405,json:{}});
            }
            const status=state.view||name===sessionPath?200:403;
            const snapshot=state.released?'after':'before';
            state.answers.push({phase:state.phase,name,status,snapshot});
            if(name===sessionPath){
                const body=structuredClone(session);
                if(!state.view){body.roles=[];body.permissions.view_data=false;}
                return route.fulfill({status,json:body});
            }
            return route.fulfill({status,json:status===200?(state.released?after:before)[name]:{reason:'Viewing is unavailable.'}});
        });
    }
    // Installed after openDeletion, so even the original fixture's in-memory execute handler cannot run.
    await page.route(origin+finalPath,async route=>{
        try{
            const req=route.request();
            assert.equal(req.method(),'POST');
            const body=req.postDataJSON();
            state.finalCalls.push({phase:state.phase,items:body.items,protected:body.protected,accepted_fire:body.accepted_fire});
            assert.equal(state.finalCalls.length,1,'An extra mock final request was observed');
            assert.equal(state.phase,'confirm');
            assert.deepEqual(body,{items:[target],...protectedOnly});
            arrived();
            await gate;
            const row={...material(target,protectedOnly),status:'deleted'};
            try{
                await route.fulfill({json:{deleted:1,not_deleted:0,bytes_freed:row.bytes,results:[row]}});
                delivered('fulfilled');
            }catch(error){
                // A disposed request is an observation. A closed page or an absent handshake still fails the case.
                delivered('response discarded: '+error.message.split('\n')[0]);
            }
        }catch(error){
            state.failures.push(error.message);
            arrived();
            delivered('invalid synthetic request');
            await route.fulfill({status:409,json:{reason:'Unexpected synthetic request.'}});
        }
    });
    return {state,held,sent,release(){
        state.released=true;
        state.phase='released';
        release();
    }};
}
