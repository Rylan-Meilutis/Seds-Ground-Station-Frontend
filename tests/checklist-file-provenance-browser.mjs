// Use only invented document metadata and the ordinary station viewer. No files are opened.
import assert from 'node:assert/strict';
import {capture, deferred, launch, navigate, openStation, readJson, themes} from './lib/generic-settings-station.mjs';

const endpoint = '/api/station/motor-prediction';
const digest = '0123456789abcdef'.repeat(4);
const lists = {revision:1,enforce_before_launch:false,checklists:[
    {id:'cabinet',title:'Desk inventory',required_before_launch:false,items:[{id:'paper',text:'Paper entry',checked:false}]},
    {id:'folder',title:'Library notes',required_before_launch:false,items:[]}
]};
const example = await readJson('tests/fixtures/station-choice-readout.json');
const input = (grain,grain_source,motor) => ({...example, setup:{...example.setup,grain,grain_source,motor}});
const before = process.env.GS_PROVENANCE_BEFORE === '1';
const browser = await launch();
try {
    for (const theme of themes) {
        const held = deferred();
        let response = {json:example};
        let wait = held.promise;
        let replacementSession; const renewed = deferred();
        const client = await openStation(browser,{theme,reply:async(request,name)=>{
            if(name==='/api/checklists')return {json:lists};
            if(name==='/api/auth/session' && replacementSession){renewed.resolve();return {json:replacementSession};}
            if(name===endpoint){assert.equal(request.method(),'GET');const reply=response;await wait;return reply;}
        }});
        const {page} = client;
        const reads = () => client.gets.filter(p=>p===endpoint).length;
        try {
            assert.equal(reads(),0,'other pages do not read this metadata');
            await navigate(page,'Checklists');
            const main = page.getByRole('main',{name:'Shared checklists'});
            await main.getByText('Paper entry',{exact:true}).waitFor();
            const panel = main.getByRole('region',{name:'File details'});
            if(before){
                await capture(page,'main[aria-label="Shared checklists"]','before-checklists',theme);
                assert.equal(await panel.count(),0,'Before image unexpectedly contains File details');
                console.log('BASELINE '+theme+' · original checklist mounted, File details missing');
                continue;
            }
            await panel.getByText('Loading file details…',{exact:true}).waitFor();
            const picture = async name=>capture(page,'[data-checklist-file-details]',name,theme,panel);
            await picture('loading');
            held.resolve();wait=undefined;
            const field = async(label,value)=>{
                const term=panel.getByText(label,{exact:true});
                assert.equal(await term.count(),1,label);
                assert.equal(await term.evaluate(el=>el.tagName),'DT',label);
                assert.equal((await term.locator('xpath=following-sibling::*[1][self::dd]').textContent()).trim(),value,label);
            };
            await panel.getByText('Sample entry',{exact:true}).waitFor();
            await field('Grain','Sample entry');await field('Grain source','Station setting');
            await field('Motor file','sample-catalogue.txt');await field('File version (SHA-256)',digest);
            assert.doesNotMatch(await panel.innerText(),/0\.1\.0-example|Notebook entries|Filed/);
            await picture('configured');
            await main.getByRole('button',{name:'Read only',exact:true}).click();
            await main.getByRole('button',{name:'Library notes',exact:true}).click();
            await main.getByRole('heading',{name:'Library notes',exact:true}).waitFor();
            await panel.getByText('Sample entry',{exact:true}).waitFor();
            assert.equal(reads(),1,'view and list switches reuse the same read');
            const refresh=async(body,verify)=>{
                const initial=reads();response=body;
                const delivered=page.waitForResponse(r=>new URL(r.url()).pathname===endpoint && r.request().method()==='GET');
                await panel.getByRole('button',{name:'Refresh',exact:true}).click();
                await delivered;
                await verify();assert.equal(reads(),initial+1);
            };
            await refresh({json:input('Recorded entry','record',{name:'plain.txt',sha256:null})},async()=>{
                await panel.getByText('Recorded entry',{exact:true}).waitFor();await field('Grain source','Record');await field('File version (SHA-256)','Not provided');
            });await picture('recorded');
            await refresh({json:input('Default entry','motor_file_default',null)},async()=>{
                await panel.getByText('Default entry',{exact:true}).waitFor();await field('Grain source','Motor file default');await field('Motor file','Not provided');
            });await picture('file-default');
            await refresh({json:input(null,null,{name:'retained.txt',sha256:'invalid'})},async()=>{
                await panel.getByText('retained.txt',{exact:true}).waitFor();await field('Grain','Not provided');await field('Grain source','Not provided');await field('File version (SHA-256)','Not provided');
            });await picture('partial');
            await refresh({status:404,body:'Missing route'},()=>panel.getByText('This station does not provide file details.',{exact:true}).waitFor());
            await picture('older-station');
            await refresh({json:{settings:[]}},()=>panel.getByText('This station does not provide file details.',{exact:true}).waitFor());
            await refresh({contentType:'text/html',body:'<!DOCTYPE html><html><body>Private fixture shell</body></html>'},()=>panel.getByText('This station does not provide file details.',{exact:true}).waitFor());
            assert.equal(await panel.getByText('Private fixture shell').count(),0);
            await refresh({json:{setup:'invalid'}},()=>panel.getByText('The station’s file details could not be read.',{exact:true}).waitFor());
            await picture('malformed');
            const refusal='The sample entry has no recorded source.';
            await refresh({json:{setup:{grain:null,refusal,motor:{name:'notes.txt',sha256:null}}}},async()=>{
                await panel.getByText(refusal,{exact:true}).waitFor();await field('Grain','Not provided');
                await field('Motor file','notes.txt');await field('File version (SHA-256)','Not provided');
            });await picture('station-note');
            const longReason='This sample was archived before the catalogue supplied an entry for this page.';
            await refresh({json:{setup:{refusal:longReason}}},()=>panel.getByRole('button',{name:'About Station note',exact:true}).waitFor());
            await panel.getByRole('button',{name:'About Station note',exact:true}).click();
            const note=page.getByRole('dialog',{name:'Station note',exact:true});
            await note.getByText(longReason,{exact:true}).waitFor();
            await note.getByRole('button',{name:'Close',exact:true}).click();
            await refresh({status:403,json:{reason:'Archive access denied.'}},()=>panel.getByText('Archive access denied.',{exact:true}).waitFor());
            assert.equal(await panel.getByText('retained.txt',{exact:true}).count(),0);
            await picture('denied');
            // Check unmount while this viewer is still current. Replacing a login can
            // independently remount the dashboard and return it to its default tab.
            const pending=deferred();wait=pending.promise;
            const count=reads();await panel.getByRole('button',{name:'Refresh',exact:true}).click();
            await panel.getByText('Loading file details…',{exact:true}).waitFor();assert.equal(reads(),count+1);
            await navigate(page,'Dashboard');pending.resolve();await panel.waitFor({state:'detached'});
            assert.equal(reads(),count+1);
            wait=undefined;response={json:example};
            await navigate(page,'Checklists');
            await panel.getByText('Sample entry',{exact:true}).waitFor();
            assert.equal(reads(),count+2,'returning to the checklist starts a new viewer read');
            const previous=deferred();wait=previous.promise;
            response={json:input('Earlier entry','setting',{name:'earlier.txt',sha256:digest})};
            await panel.getByRole('button',{name:'Refresh',exact:true}).click();
            await panel.getByText('Loading file details…',{exact:true}).waitFor();
            const oldCount=reads();
            const fixtureSession=await page.evaluate(()=>JSON.parse(localStorage.getItem('auth_session_v1')).entries[0].session.session);
            assert.ok(fixtureSession.username && fixtureSession.username!=='Second sample viewer');
            replacementSession={...fixtureSession,username:'Second sample viewer'};
            response={json:input('Replacement entry','setting',{name:'second.txt',sha256:null})};wait=undefined;
            await Promise.race([renewed.promise,page.waitForTimeout(12000).then(()=>{throw new Error('The authenticated session was never refreshed');})]);
            await page.waitForFunction(()=>JSON.parse(localStorage.getItem('auth_session_v1')).entries[0].session.session.username==='Second sample viewer');
            // A host may remount its entire dashboard on sign-in. If it chooses the default tab,
            // return through the ordinary navigation; the reader must request the new owner itself.
            await page.waitForTimeout(350);
            if(!await main.isVisible())await navigate(page,'Checklists');
            await panel.getByText('Replacement entry',{exact:true}).waitFor();
            assert.ok(reads()>oldCount,'a replacement viewer got an automatic read');
            previous.resolve();
            await field('Motor file','second.txt');assert.equal(await panel.getByText('Earlier entry',{exact:true}).count(),0);
            await picture('replacement');
            client.assertIsolated();assert.deepEqual(client.puts,[]);assert.deepEqual(client.records,[]);
            console.log('PASS '+theme+' · ten states and source/permission checks, no writes');
        } finally {held.resolve();await client.close();}
    }
    assert.ok(!before,'The visible checklist is missing its read-only File details');
} finally {await browser.close();}
