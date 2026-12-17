// Ordinary presence notices from a fictional archive. The only permitted mutation is its review receipt.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import {browser, openArchive, textSize, themes, waitFor} from './lib/outage-station.mjs';
import {auditText} from './lib/text-audit.mjs';

import {actor, reader, officeSnapshot, reviewFixture} from './lib/outage-review-fixture.mjs';

const baseline=process.env.GS_NOTICE_BEFORE==='1';
const output=process.env.GS_UI_ARTIFACTS;
const visualFindings=[];
const reasonMeasurements=[];
const sizes=[[1280,800],[430,932],[375,812],[320,800]];
const quoted='Current condition status is not confirmed yet. Acknowledging events does not confirm recovery.';

async function frames(page,selector,name,theme,reason){
    const region=page.locator(selector).first();
    await region.waitFor();
    for(const [width,height] of (output?sizes:[[320,800]])){
        await page.setViewportSize({width,height});
        for(const scale of [1,2]){
            await textSize(region,scale);
            await region.scrollIntoViewIfNeeded();
            if(reason){
                const m=await region.evaluate((row,requested)=>{
                    const walker=document.createTreeWalker(row,NodeFilter.SHOW_TEXT);
                    let node;
                    while((node=walker.nextNode())&&node.data!==requested){}
                    if(!node)throw new Error('Original reason text not present');
                    const parent=node.parentElement;
                    const cardBounds=[row.getBoundingClientRect(),parent.getBoundingClientRect()];
                    const scrollable=[];
                    const clippedAncestors=[];
                    for(let el=parent.parentElement;el;el=el.parentElement){
                        const style=getComputedStyle(el);
                        if(['hidden','clip','auto','scroll'].includes(style.overflowY))clippedAncestors.push(el);
                        if((['auto','scroll'].includes(style.overflowY)||el===document.scrollingElement)&&
                            el.scrollHeight>el.clientHeight+1)scrollable.push([el,el.scrollTop]);
                    }
                    const bounds=[...cardBounds,...clippedAncestors.map(el=>el.getBoundingClientRect()),
                        {top:0,left:0,bottom:innerHeight,right:innerWidth}];
                    const beyond=(b,a)=>b.left<a.left-1||b.top<a.top-1||b.right>a.right+1||b.bottom>a.bottom+1;
                    function readable(range) {
                        try{
                            for(const [el] of scrollable){
                                const b=range.getBoundingClientRect(),a=el.getBoundingClientRect();
                                const visibleTop=Math.max(0,a.top), visibleBottom=Math.min(innerHeight,a.bottom);
                                if(b.top<visibleTop||b.bottom>visibleBottom)
                                    el.scrollTo({top:el.scrollTop+(b.top+b.bottom-visibleTop-visibleBottom)/2,behavior:'instant'});
                            }
                            const rect=range.getBoundingClientRect();
                            const x=(rect.left+rect.right)/2,y=(rect.top+rect.bottom)/2;
                            return !beyond(rect,{top:0,left:0,bottom:innerHeight,right:innerWidth})&&
                                !clippedAncestors.some(el=>beyond(rect,el.getBoundingClientRect()))&&
                                parent.contains(document.elementFromPoint(x,y));
                        }finally{for(const [el,start] of scrollable)el.scrollTo({top:start,behavior:'instant'});}
                    }
                    const neighbours=[...parent.parentElement.children].filter(el=>el!==parent)
                        .map(el=>el.getBoundingClientRect()).filter(b=>b.width&&b.height);
                    const lines=new Set();let words=0,splits=0,outsideCard=0,initiallyOutside=0,unreachable=0,overlaps=0;
                    for(const match of node.data.matchAll(/\S+/gu)){
                        const r=document.createRange();r.setStart(node,match.index);r.setEnd(node,match.index+match[0].length);
                        const rects=[...r.getClientRects()].filter(b=>b.width&&b.height);
                        const wordLines=new Set(rects.map(b=>Math.round(b.top)));
                        words++;
                        if(wordLines.size>1)splits++;
                        for(const top of wordLines)lines.add(top);
                        if(!rects.length||rects.some(b=>cardBounds.some(a=>beyond(b,a))))outsideCard++;
                        if(!rects.length||rects.some(b=>bounds.some(a=>beyond(b,a))))initiallyOutside++;
                        if(!readable(r))unreachable++;
                        if(rects.some(b=>neighbours.some(a=>Math.min(b.right,a.right)-Math.max(b.left,a.left)>1&&
                            Math.min(b.bottom,a.bottom)-Math.max(b.top,a.top)>1)))overlaps++;
                    }
                    return {words,lines:lines.size,splits,outsideCard,initiallyOutside,unreachable,overlaps};
                },reason);
                const record={name,theme,width,scale,...m};
                reasonMeasurements.push(record);
                if(m.splits||m.outsideCard||m.unreachable||m.overlaps)visualFindings.push({...record,reasonGeometry:true});
            }
            const audit=await page.evaluate(auditText,{root:selector});
            if(audit.walls.length||audit.overlaps.length)
                visualFindings.push({name,theme,width,scale,walls:audit.walls,overlaps:audit.overlaps});
            const problems=await region.locator('button').evaluateAll(buttons=>{
                const problems=[];
                for(const button of buttons){
                    const bounds=button.getBoundingClientRect();
                    const lines=new Map();
                    const nodes=document.createTreeWalker(button,NodeFilter.SHOW_TEXT);
                    for(let node=nodes.nextNode();node;node=nodes.nextNode()){
                        for(const word of node.data.matchAll(/\S+/gu)){
                            const range=document.createRange();
                            range.setStart(node,word.index);
                            range.setEnd(node,word.index+word[0].length);
                            const rects=[...range.getClientRects()].filter(r=>r.width&&r.height);
                            if(new Set(rects.map(r=>Math.round(r.top))).size!==1)
                                problems.push('Split '+word[0]);
                            for(const r of rects){
                                if(r.top<bounds.top-1||r.bottom>bounds.bottom+1||r.left<bounds.left-1||r.right>bounds.right+1)
                                    problems.push('Outside '+word[0]);
                                const top=Math.round(r.top);
                                lines.set(top,Math.max(lines.get(top)??top,r.bottom));
                            }
                        }
                    }
                    const ordered=[...lines].sort(([first],[second])=>first-second);
                    if(ordered.some(([top],i)=>i>0&&top<ordered[i-1][1]-1))
                        problems.push('Overlapping lines in '+button.textContent.trim());
                }
                return problems;
            });
            if(problems.length)visualFindings.push({name,theme,width,scale,button:problems});
            const bounds=await region.boundingBox();
            if(!bounds||bounds.x< -1||bounds.x+bounds.width>width+1)
                visualFindings.push({name,theme,width,scale,regionBounds:bounds});
            if(!await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth+1))
                visualFindings.push({name,theme,width,scale,pageOverflow:true});
            if(output)await page.screenshot({path:path.join(output,[name,theme,width,scale+'x'].join('-')+'.png'),animations:'disabled'});
        }
        await textSize(region,1);
    }
    await page.setViewportSize({width:1280,height:800});
}
function selector(id) {
    return '[data-occurrence-id='+JSON.stringify(id)+']';
}
function stamp(ui) {
    return ui.page.getByText(/^Acknowledged by Avery · /);
}
function counter(ui, tab, text, attention) {
    const navigation=ui.page.locator('#gs26-sidebar-navigation').getByRole('link',{name:tab,exact:true});
    const badge=ui.page.locator('.gs26-status-count').filter({hasText:new RegExp('^'+tab+':')});
    return waitFor(async()=>{
        if(await navigation.getAttribute('data-alert')!==attention)return false;
        if(tab==='Warnings'&&text==='0'&&attention==='none')
            return await badge.count()===0 && await ui.page.locator('.gs26-warning-toast').count()===0 &&
                await ui.page.getByRole('button',{name:'Clear warnings',exact:true}).and(ui.page.locator(':enabled')).count()===0;
        return await badge.count()===1 && (await badge.textContent())?.trim()===tab+': '+text &&
            await badge.getAttribute('data-alert')===attention;
    },tab+' badge and navigation reflect '+text+' / '+attention);
}
async function header(ui,name,theme) {
    const page=ui.page;
    await page.setViewportSize({width:320,height:800});
    const shell=page.locator('.gs26-status-shell');
    await textSize(shell,2);
    try {
        const badge=shell.locator('.gs26-status-count').filter({hasText:/^Errors:/});
        // With every error acknowledged the block is hidden (msg358/359): nothing to measure.
        if(await badge.getAttribute('data-active')==='false'){
            if(output)await page.screenshot({path:path.join(output,name+'-header-'+theme+'-320-2x.png'),animations:'disabled'});
            return;
        }
        await badge.scrollIntoViewIfNeeded();
        const geometry=await badge.evaluate(button=>{
            const box=button.getBoundingClientRect(),r=document.createRange();
            r.selectNodeContents(button);
            const text=[...r.getClientRects()].filter(v=>v.width&&v.height);
            return {width:box.width,contentWidth:Math.max(0,...text.map(v=>v.width)),
                clipped:text.some(v=>v.left<box.left-1||v.right>box.right+1||v.top<box.top-1||v.bottom>box.bottom+1),
                outside:box.left<-1||box.right>innerWidth+1};
        });
        if(output)await page.screenshot({path:path.join(output,name+'-header-'+theme+'-320-2x.png'),animations:'disabled'});
        console.log('HEADER',name,theme,JSON.stringify(geometry));
        if(geometry.clipped||geometry.outside)visualFindings.push({name,theme,width:320,scale:2,header:geometry});
    }finally{await textSize(shell,1);await page.setViewportSize({width:1280,height:800});}
}
async function menuCounts(ui,pending,theme) {
    const {page}=ui;
    await page.evaluate(()=>localStorage.setItem('navigation-style','tabs'));
    await page.reload();
    const picker=page.locator('button[aria-controls="dashboard-tab-picker-panel"]');
    await picker.click();
    const entry=page.locator('#dashboard-tab-picker').getByRole('button',{name:/^Errors/});
    await entry.locator('[data-error-attention-icon=true]').waitFor();
    const count=entry.locator('[data-error-review-count]');
    if(pending) {
        await count.waitFor();
        assert.equal((await count.textContent()).trim(),'1');
        for(const width of [320,430]){
            await page.setViewportSize({width,height:800});
            for(const scale of [1,2]){
                await textSize(entry,scale);
                assert(await count.isVisible());
                const rect=await count.boundingBox();assert(rect.width>0&&rect.height>0);
                if(output)await page.screenshot({path:path.join(output,'tabs-count-'+theme+'-'+width+'-'+scale+'x.png'),animations:'disabled'});
            }
            await textSize(entry,1);
        }
    }else{
        await waitFor(async()=>await count.count()===0,'reviewed Errors tab has no unread count');
    }
    await page.evaluate(()=>localStorage.setItem('navigation-style','sidebar'));
    await page.setViewportSize({width:1280,height:800});await page.reload();await ui.tab('Errors');
}
async function icon(ui,errors,reviewState) {
    const link=ui.page.locator('#gs26-sidebar-navigation').getByRole('link',{name:'Errors',exact:true});
    const pending=reviewState==='awaiting review';
    const count=link.locator('[data-error-review-count]');
    const label=errors+' active '+(errors===1?'error':'errors')+'. 1 board outage '+reviewState+'.';
    await waitFor(async()=>await link.getAttribute('aria-description')===label &&
        await link.locator('[data-error-attention-icon=true]').getAttribute('aria-label')===label,'accessible Error icon '+label);
    if(pending){
        await count.waitFor();assert.equal((await count.textContent()).trim(),'1');
    }else assert.equal(await count.count(),0);
}
async function run(engine,theme,input,editableLifecycle,scenario='office') {
    const peer=reviewFixture(input);
    const {condition,outage,snapshot,target}=peer;
    if(baseline) {
        // The previous station emitted a distinct cause per key and advertised every active row.
        const previous=structuredClone(snapshot);
        delete previous.outage_ack_targets;
        for(const record of previous.records)record.cause_id=record.key;
        previous.active_display_occurrence_ids=previous.records.filter(r=>r.state==='active').map(r=>r.occurrence_id);
        peer.conditions=()=>previous;
    }
    const admin=await openArchive(engine,peer,theme,actor);
    let observer;
    const row=ui=>ui.page.locator(selector(condition.occurrence_id));
    const warning=ui=>ui.page.locator(selector(outage.occurrence_id));
    const ack=ui=>row(ui).getByRole('button',{name:'Acknowledge board outage',exact:true});
    const confirm=ui=>row(ui).getByRole('button',{name:'Confirm acknowledgement',exact:true});
    const activeErrors=snapshot.records.filter(r=>r.state==='active'&&r.severity==='error').length;
    const afterAck=activeErrors>1?'error':'none';
    const visibleWarnings=snapshot.records.filter(r=>r.state==='active'&&r.severity==='warning'&&snapshot.active_display_occurrence_ids.includes(r.occurrence_id)).length;
    const incomplete=snapshot.complete!==true || snapshot.awaiting_evidence?.length>0;
    const unknown=snapshot.records.filter(r=>r.state==='unknown');
    const pending=(snapshot.awaiting_evidence||[]).filter(key=>!unknown.some(r=>r.key===key));
    const expectedWarnings=visibleWarnings+unknown.filter(r=>r.severity==='warning').length+pending.length;
    const warnAttention=expectedWarnings>0||incomplete?'warning':'none';
    const warningLabel=!expectedWarnings&&incomplete?'?':String(expectedWarnings);
    try {
        observer=await openArchive(engine,peer,theme,reader);
        const clients=[admin,observer];
        peer.subscriptions.push(...clients.map(c=>c.broadcast));
        for (const client of clients) {
            await client.tab('Errors');
            await row(client).getByText(condition.message,{exact:true}).waitFor();
            assert.equal(await row(client).getAttribute('role'),'alert');
        }
        if(baseline){
            assert.equal(await ack(admin).count(),0);
            if(output)await frames(admin.page,selector(condition.occurrence_id),editableLifecycle?'before-error':scenario+'-before-error',theme,condition.message);
            await admin.tab('Warnings');
            await warning(admin).waitFor();
            if(editableLifecycle)await frames(admin.page,selector(outage.occurrence_id),'before-standalone-warning',theme);
            return;
        }
        await ack(admin).waitFor();
        await header(admin,editableLifecycle?'pending':scenario+'-pending',theme);
        assert.equal(await ack(observer).count(),0);
        assert.equal(await row(admin).locator('[data-board-notice]').getAttribute('role'),'group');
        assert.equal(await row(admin).locator('.gs-card').count(),0);
        for (const client of clients) {
            await counter(client,'Errors',activeErrors+' · 1 outage to review','error');
            await icon(client,activeErrors,'awaiting review');
            await client.tab('Warnings');
            await counter(client,'Warnings',warningLabel,warnAttention);
            assert.equal(await warning(client).count(),0);
            assert.equal(await client.page.getByText(quoted,{exact:true}).count(),0);
            await client.tab('Errors');
        }
        if(editableLifecycle)await menuCounts(observer,true,theme);
        if(editableLifecycle||output)await frames(admin.page,selector(condition.occurrence_id),editableLifecycle?'active':scenario+'-active',theme,condition.message);
        await ack(admin).click();
        await confirm(admin).waitFor();
        if(editableLifecycle)await frames(admin.page,selector(condition.occurrence_id),'confirm',theme);
        await row(admin).getByRole('button',{name:'Cancel',exact:true}).click();
        assert.equal(admin.writes.length,0);
        await ack(admin).click();
        await confirm(admin).click();
        for (const client of clients) {
            await stamp(client).waitFor();
            // Acknowledged: still listed, no longer counted (msg358/359); its blinking
            // stops on every client unless another unacknowledged error remains.
            await counter(client,'Errors',String(activeErrors-1),afterAck);
            await icon(client,activeErrors,'acknowledged');
            assert.equal(await row(client).getAttribute('role'),'alert');
            assert.equal(await row(client).getAttribute('data-condition-state'),'Active');
            assert.equal(await ack(client).count(),0);
        }
        assert.deepEqual(admin.writes.map(({body})=>body),[{authority:outage.authority,occurrence_id:outage.occurrence_id,confirm:true}]);
        assert.deepEqual(observer.writes,[]);
        if(editableLifecycle)await menuCounts(observer,false,theme);
        // A fresh browser navigation recovers the shared receipt through the station GET.
        await header(admin,editableLifecycle?'reviewed':scenario+'-reviewed',theme,condition.message);
        await observer.page.reload();
        await observer.tab('Errors');
        await stamp(observer).waitFor();
        await counter(observer,'Errors',String(activeErrors-1),afterAck);
        assert.deepEqual(observer.writes,[]);
        if(editableLifecycle||output)await frames(admin.page,selector(condition.occurrence_id),editableLifecycle?'reviewed':scenario+'-reviewed',theme,condition.message);
        if(editableLifecycle){
            const independent={...condition,occurrence_id:'office:printer',source:'Printer',key:'archive:printer',message:'Printer paper sensor unavailable.'};
            snapshot.records.push(independent);
            snapshot.evaluated.push({key:independent.key,source:independent.source});
            snapshot.active_display_occurrence_ids.push(independent.occurrence_id);
            peer.notify();
            for(const client of clients){
                await client.page.getByText(independent.message,{exact:true}).waitFor();
                await counter(client,'Errors','1','error');
            }
            // A restored related service does not recover the independently disconnected reader.
            condition.state='resolved';condition.resolved_at_ms=condition.updated_at_ms+10;
            snapshot.active_display_occurrence_ids=[outage.occurrence_id,independent.occurrence_id];
            snapshot.outage_ack_targets=[{...target,condition_authority:outage.authority,condition_occurrence_id:outage.occurrence_id}];
            peer.notify();
            for(const client of clients){
                await counter(client,'Errors','1','error');
                await client.tab('Warnings');await stamp(client).waitFor();
                assert.equal(await warning(client).getAttribute('data-condition-state'),'Active');
                // An acknowledged (outage-noted) warning stays listed, not counted.
                await counter(client,'Warnings','0','none');
            }
            outage.state='resolved';outage.resolved_at_ms=outage.updated_at_ms+20;
            snapshot.active_display_occurrence_ids=[independent.occurrence_id];snapshot.outage_ack_targets=[];
            peer.notify();
            await waitFor(async()=>await warning(admin).getAttribute('data-condition-state')==='Resolved','recovery');
            await frames(admin.page,selector(outage.occurrence_id),'recovered',theme);
            // A new appearance with the same label gets its own receipt.
            outage.state='active';outage.resolved_at_ms=null;outage.occurrence_id='office:reader-2';
            peer.reviewed=null;snapshot.active_display_occurrence_ids.push(outage.occurrence_id);
            delete snapshot.outage_ack_targets; // a previous station with a valid direct note endpoint
            peer.notify();
            const direct=()=>warning(admin).getByRole('button',{name:'Acknowledge',exact:true});
            await direct().waitFor();await counter(admin,'Warnings','1','warning');
            assert.equal(await warning(observer).getByRole('button').count(),0);
            await frames(admin.page,selector(outage.occurrence_id),'recurrence',theme);
            await direct().click();
            // A lapsed confirmation must never migrate to a later equal label.
            outage.occurrence_id='office:reader-3';
            snapshot.active_display_occurrence_ids=[outage.occurrence_id,independent.occurrence_id];peer.notify();
            await direct().waitFor();
            assert.equal(await admin.page.locator(selector('office:reader-2')).count(),0);
            assert.equal(await warning(admin).getByRole('button',{name:'Confirm acknowledgement'}).count(),0);
            assert.equal(admin.writes.length,1);
            peer.refuse=403;await direct().click();await warning(admin).getByRole('button',{name:'Confirm acknowledgement'}).click();
            await warning(admin).getByText('Review permission expired.').waitFor();
            await frames(admin.page,selector(outage.occurrence_id),'refused',theme);
            peer.allow=false;peer.refuse=0;peer.notify(false);
            await waitFor(async()=>await warning(admin).getByRole('button').count()===0,'permission refresh');
            peer.status=404;peer.notify(false);
            await warning(admin).getByText(outage.message,{exact:true}).waitFor();
            assert.equal(await warning(admin).locator('[data-board-notice]').count(),0);
            await frames(admin.page,selector(outage.occurrence_id),'older-station',theme);
            assert.equal(admin.writes.length,2);
        }
        for (const client of clients) assert.deepEqual(client.errors,[]);
        assert.deepEqual(observer.writes,[]);
        console.log('PASS',theme,scenario,editableLifecycle?'two clients, review, recurrence, permission, recovery and older service':'serialized display, exact persisted identity and unchanged Error attention');
    }finally{if(observer)await observer.close();await admin.close();}
}
async function warningHistory(engine,theme) {
    const peer=reviewFixture(officeSnapshot());
    const {outage,snapshot}=peer;
    const hiddenTime=Date.now()-3000;
    const event={severity:'warning',timestamp_ms:hiddenTime,message:'Archive reader link unavailable.',
        condition_occurrence_id:outage.occurrence_id,condition_authority:outage.authority,
        condition_key:outage.key,condition_source:outage.source,condition_snapshot_authority:snapshot.authority,
        condition_revision:snapshot.revision};
    const visible={severity:'warning',timestamp_ms:hiddenTime-1000,message:'Index queue is delayed.'};
    const viewers=new Set();
    let events=[event];
    const readNotes=peer.read.bind(peer);
    peer.read=(name,viewer)=>{
        if(name!=='/api/alerts')return readNotes(name,viewer);
        viewers.add(viewer);return {json:events};
    };
    peer.review=({method,path,body},_send,viewer)=>{
        assert.equal(viewer,actor);assert.equal(method,'POST');assert.equal(path,'/api/alerts/ack');
        assert.deepEqual(body,{warning_timestamp_ms:visible.timestamp_ms,error_timestamp_ms:0});
        const state={warning_ack_timestamp_ms:visible.timestamp_ms,error_ack_timestamp_ms:0};
        for(const send of peer.subscriptions)send('AlertAckState',state);
        return {json:state};
    };
    // Clear warnings acknowledges for every viewer: only the account with the
    // Actions permission is offered it; the reader sees the same history.
    peer.permissionsOf=viewer=>({view_data:true,send_commands:viewer===actor});
    const admin=await openArchive(engine,peer,theme,actor);
    let observer;
    try{
        observer=await openArchive(engine,peer,theme,reader);
        const clients=[admin,observer];peer.subscriptions=clients.map(c=>c.broadcast);
        const action=ui=>ui.page.locator('.gs26-message-history').filter({has:ui.page.getByRole('heading',{name:'Warnings',exact:true})})
            .getByRole('button',{name:'Clear warnings',exact:true});
        for(const client of clients)await client.tab('Warnings');
        await waitFor(()=>viewers.size===2,'each actual client read the initial warning history');
        for(const client of clients){
            if(client===admin){
                await action(client).waitFor();
                await waitFor(()=>action(client).isDisabled(),'represented warning disables Clear on the Warnings page');
            }else assert.equal(await action(client).count(),0,'no Clear warnings without the Actions permission');
            await counter(client,'Warnings','0','none');
            assert.equal(await client.page.getByText(event.message,{exact:true}).count(),0);
        }
        events=[visible,event];
        for(const client of clients)client.broadcast('Warning',visible);
        for(const client of clients){
            await client.page.getByText(visible.message,{exact:true}).waitFor();
            if(client===admin)await waitFor(()=>action(client).isEnabled(),'independent warning is actionable');
            else assert.equal(await action(client).count(),0);
            await counter(client,'Warnings','1','warning');
        }
        await action(admin).click();
        for(const client of clients){
            if(client===admin)await waitFor(()=>action(client).isDisabled(),'fresh receipt leaves no actionable warning');
            await counter(client,'Warnings','0','none');
            await client.tab('Errors');
            await client.page.getByText(peer.condition.message,{exact:true}).waitFor();
            await counter(client,'Errors','1 · 1 outage to review','error');
            assert.deepEqual(client.errors,[]);
        }
        assert.equal(admin.writes.length,1);assert.deepEqual(observer.writes,[]);
        console.log('PASS',theme,'two seeded HTTP histories, linked warning disabled, independent WS warning, exact earlier cutoff, Error retained');
    }finally{if(observer)await observer.close();await admin.close();}
}
if(output)await fs.mkdir(output,{recursive:true});
const engine=await browser();
try{
    for(const theme of themes){
        await run(engine,theme,officeSnapshot(),true);
        if(!baseline)await warningHistory(engine,theme);
    }
    const samples=[['public',process.env.GS_NOTICE_PUBLIC_FIXTURE || 'tests/fixtures/valve-board-outage.json']];
    if(process.env.GS_NOTICE_WIRE_FIXTURE)samples.push(['paired',process.env.GS_NOTICE_WIRE_FIXTURE]);
    if(process.env.GS_NOTICE_PARTIAL_FIXTURE)samples.push(['partial',process.env.GS_NOTICE_PARTIAL_FIXTURE]);
    for(const [scenario,file] of samples){
        const fixture=JSON.parse(await fs.readFile(file,'utf8'));
        for(const theme of themes)await run(engine,theme,fixture,false,scenario);
    }
    console.log('FUNCTIONAL PASS',baseline?'before':'current','all requested fixtures and both themes');
    if(output)await fs.writeFile(path.join(output,'outage-reason-geometry.json'),JSON.stringify(reasonMeasurements,null,2)+'\n');
    if(visualFindings.length){
        if(output)await fs.writeFile(path.join(output,'outage-visual-findings.json'),JSON.stringify(visualFindings,null,2)+'\n');
        console.log('VISUAL FINDINGS',JSON.stringify(visualFindings.map(({name,theme,width,scale})=>({name,theme,width,scale}))));
    }
    assert.equal(visualFindings.length,0,'full visual audit');
}finally{await engine.close();}
