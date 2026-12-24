// Use only invented document metadata and the ordinary station viewer. No files are opened.
import assert from 'node:assert/strict';
import {capture, deferred, launch, navigate, openStation, readJson, themes} from './lib/generic-settings-station.mjs';

// The full digest and arbitrary unbroken identifiers may wrap. These ordinary
// fixture words and filename segments fit in the phone settings surface.
function metadataFit(panel, state) {
    const problems = [];
    const bounds = panel.getBoundingClientRect();
    const value = state === 'configured' ? 'sample-catalogue.txt' : 'Replacement entry';
    const td = [...panel.querySelectorAll('dd')].find(el=>el.textContent.trim()===value);
    const text = td && document.createTreeWalker(td,NodeFilter.SHOW_TEXT).nextNode();
    if (!text || text.textContent.trim() !== value) return ['Expected metadata value is missing'];
    for (const match of text.textContent.matchAll(/[^\s-]+/g)) {
        const range = document.createRange();
        range.setStart(text,match.index);
        range.setEnd(text,match.index+match[0].length);
        const boxes = [...range.getClientRects()].filter(r=>r.width && r.height);
        if (new Set(boxes.map(r=>r.top)).size !== 1 || boxes.some(r=>r.left<bounds.left-1 || r.right>bounds.right+1)) {
            problems.push('Word breaks or leaves the file details: '+match[0]);
        }
    }
    if (state === 'configured') {
        const copy = panel.querySelector('[data-file-copy]').getBoundingClientRect();
        const details = panel.querySelector('button[aria-expanded]').getBoundingClientRect();
        if (Math.max(details.left-copy.right, details.top-copy.bottom) < 4) problems.push('File detail buttons touch');
    }
    return problems;
}
const fitFindings = [];
const endpoint = '/api/station/motor-prediction';
const digest = '0123456789abcdef'.repeat(4);
const lists = {revision:1,enforce_before_launch:false,checklists:[
    {id:'cabinet',title:'Desk inventory',required_before_launch:false,items:[{id:'paper',text:'Paper entry',checked:false}]},
    {id:'folder',title:'Library notes',required_before_launch:true,items:[]},
    {id:'index',title:'Index notes',required_before_launch:true,items:[]}
]};
const example = await readJson('tests/fixtures/station-choice-readout.json');
const input = (grain,grain_source,motor) => ({...example, setup:{...example.setup,grain,grain_source,motor}});
const before = process.env.GS_PROVENANCE_BEFORE === '1';
const region = '[data-station-file-details]';
const status = '[data-station-select-status]';
const isRead = request => new URL(request.url()).pathname===endpoint && request.method()==='GET';
const browser = await launch();
try {
    for (const theme of themes) {
        const held = deferred();
        let response = {json:example};
        let wait = held.promise;
        let fixtureStarted, fixtureReturned;
        let replacementSession; const renewed = deferred();
        const client = await openStation(browser,{theme,reply:async(request,name)=>{
            if(name==='/api/checklists')return {json:lists};
            if(name==='/api/station/settings/access')return {json:{version:1,settings:[]}};
            if(name==='/api/auth/session' && replacementSession){renewed.resolve();return {json:replacementSession};}
            if(name===endpoint){
                assert.equal(request.method(),'GET');
                const reply=response,returned=fixtureReturned;
                fixtureStarted?.resolve();
                await wait;returned?.resolve();return reply;
            }
        }});
        const {page} = client;
        const reads = () => client.gets.filter(p=>p===endpoint).length;
        try {
            assert.equal(reads(),0,'other pages do not read this metadata');
            await navigate(page,'Checklists');
            const main = page.getByRole('main',{name:'Shared checklists'});
            await main.getByText('Paper entry',{exact:true}).waitFor();
            const checklistPanel = main.getByRole('region',{name:'File details'});
            const panel = page.locator(region);
            const scope = page.getByRole('navigation',{name:'Settings scope'});
            const motor = page.locator('[data-station-section="motor"]');
            const motorHeading = page.getByRole('heading',{name:'Motor',level:2,exact:true});
            const clientTab = scope.getByRole('button',{name:'Client',exact:true});
            const stationTab = scope.getByRole('button',{name:'Ground Station',exact:true});
            if(before){
                await capture(page,'main[aria-label="Shared checklists"]','before-checklists',theme);
                assert.equal(await checklistPanel.count(),0,'Before image unexpectedly contains File details');
                console.log('BASELINE '+theme+' · original checklist mounted, File details missing');
                continue;
            }
            await main.getByRole('button',{name:'Read only',exact:true}).click();
            const summary=main.locator('[data-checklist-file-summary]');
            assert.equal(await checklistPanel.count(),0);
            assert.equal(await summary.count(),0);
            assert.equal(reads(),0);
            await main.getByRole('button',{name:'Library notes',exact:true}).click();
            await summary.getByText('Loading file details…',{exact:true}).waitFor();
            await capture(page,'[data-checklist-file-summary]','checklist-loading',theme,summary);
            held.resolve();wait=undefined;
            await summary.getByText('Motor grain: Sample entry, from the station setting',{exact:true}).waitFor();
            await main.getByRole('button',{name:'Index notes',exact:true}).click();
            await main.getByRole('heading',{name:'Index notes',exact:true}).waitFor();
            await main.getByRole('button',{name:'Update progress',exact:true}).click();
            const link=summary.getByRole('link',{name:'View file details',exact:true});
            await link.waitFor();
            assert.equal(await checklistPanel.count(),0);
            assert.doesNotMatch(await main.innerText(),/sample-catalogue\.txt|[a-f0-9]{64}/i);
            assert.equal(reads(),1,'two relevant checklists and the view switch reuse the current metadata');
            await page.evaluate(()=>{
                Object.defineProperty(navigator,'clipboard',{configurable:true,value:{
                    writeText:async value=>{window.__deskClipboard=value;}
                }});
            });
            await link.click();
            await motorHeading.waitFor();
            await panel.waitFor();
            const picture = name=>capture(page,region,name,theme,panel,undefined,async ({width,scale})=>{
                if (name !== 'configured' && name !== 'replacement') return;
                for (const problem of await panel.evaluate(metadataFit,name)) fitFindings.push({theme,name,width,scale,problem});
            });
            const fieldText = async label=>{
                const term=panel.getByText(label,{exact:true});
                assert.equal(await term.count(),1,label);
                assert.equal(await term.evaluate(el=>el.tagName),'DT',label);
                return (await term.locator('xpath=following-sibling::*[1][self::dd]').textContent()).trim();
            };
            const field = async(label,value)=>assert.equal(await fieldText(label),value,label);
            const missingFields = async (...labels)=>{
                for (const label of labels) assert.equal(await panel.getByText(label,{exact:true}).count(),0,label);
                assert.equal(await panel.getByText('Not provided',{exact:true}).count(),0);
            };
            const refusalStatus = panel.locator('[data-file-refusal][role="status"]');
            const settingsLink = panel.locator('[data-file-settings-link]');
            const verifyRefusal = async message=>{
                await refusalStatus.waitFor({state:'visible'});
                const reason=panel.getByText(message,{exact:true});
                assert.ok(await reason.isVisible(),'the station reason is visible without opening anything');
                assert.ok(await reason.evaluate(el=>Boolean(el.closest('[data-file-refusal][role="status"]'))));
                assert.ok(await refusalStatus.evaluate(node=>[...node.closest('[data-station-file-details]').querySelectorAll('dt')]
                    .every(term=>Boolean(node.compareDocumentPosition(term)&Node.DOCUMENT_POSITION_FOLLOWING))),
                    'the refusal precedes all file details');
                assert.equal(await panel.getByRole('button',{name:'About Station note',exact:true}).count(),0);
                assert.equal(await settingsLink.count(),0);
                assert.ok(await panel.evaluate(el=>el===el.parentElement.lastElementChild));
            };
            await panel.getByText('Sample entry',{exact:true}).waitFor();
            await field('Grain','Sample entry');await field('Grain source','Station setting');
            await field('Motor file','sample-catalogue.txt');await field('File version (SHA-256)',digest.slice(0,12));
            const provider=await fieldText('Motor model');
            assert.ok(provider.includes(example.provider.label) && provider.includes(example.provider.program_version));
            assert.ok(!provider.includes(digest.slice(0,12)),'the provider build and file digest are separate');
            assert.equal(await refusalStatus.count(),0);
            const copy=panel.getByRole('button',{name:'Copy full hash',exact:true});
            assert.ok(!(await panel.innerText()).includes(digest));
            await copy.click();
            await page.waitForFunction(expected=>window.__deskClipboard===expected,digest);
            const disclosure=panel.getByRole('button',{name:'Details',exact:true});
            await disclosure.click();await panel.getByText(digest,{exact:true}).waitFor();
            assert.equal(await disclosure.getAttribute('aria-expanded'),'true');
            await disclosure.click();await panel.getByText(digest,{exact:true}).waitFor({state:'detached'});
            assert.equal(await disclosure.getAttribute('aria-expanded'),'false');
            assert.doesNotMatch(await panel.innerText(),/Notebook entries|Filed/);
            await picture('configured');
            assert.equal(reads(),2,'Motor settings used its single catalogue GET for rows and metadata');
            // Keep the underlying dashboard free of checklist reads during the owner checks.
            await page.getByRole('button',{name:'Close',exact:true}).click();
            await navigate(page,'Dashboard');
            await navigate(page,'Settings');
            // Up to the first page (the Client / Ground Station choice), then into Client.
            const toChoice=async()=>{
                for(let i=0;i<3&&!(await scope.isVisible());i++){
                    const up=page.locator('[data-settings-to-choice]');
                    if(await up.isVisible())await up.click();else await page.locator('[data-settings-header] nav button').first().click();
                    await page.waitForTimeout(150);
                }
            };
            const beginRead=async (body,heldOpen=false)=>{
                await toChoice();
                await clientTab.click();
                await toChoice();
                await panel.waitFor({state:'detached'});
                const initial=reads();
                response=body;
                fixtureStarted=deferred();
                const event=heldOpen?page.waitForRequest(isRead):page.waitForResponse(r=>isRead(r.request()));
                await stationTab.click();
                await event;
                await fixtureStarted.promise;
                fixtureStarted=undefined;
                assert.equal(reads(),initial+1,'entering Ground Station makes exactly one catalogue GET');
                return initial+1;
            };
            const refresh=async(body,verify,openMotor=true)=>{
                // Re-enter Ground Station to remount its catalogue reader after each fixture change.
                const expected=await beginRead(body);
                if(openMotor)await motor.click();
                await verify();
                assert.equal(reads(),expected,'file identity uses the same read as the settings rows');
            };
            await refresh({json:input('Recorded entry','record',{name:'plain.txt',sha256:null})},async()=>{
                await panel.getByText('Recorded entry',{exact:true}).waitFor();await field('Grain source','Record');await field('Motor file','plain.txt');
                await missingFields('File version (SHA-256)');
            });await picture('recorded');
            await refresh({json:input('Default entry','motor_file_default',null)},async()=>{
                await panel.getByText('Default entry',{exact:true}).waitFor();await field('Grain source','Motor file default');
                await missingFields('Motor file','File version (SHA-256)');
            });await picture('file-default');
            await refresh({json:input(null,null,{name:'retained.txt',sha256:'invalid'})},async()=>{
                await panel.getByText('retained.txt',{exact:true}).waitFor();await field('Motor file','retained.txt');
                await missingFields('Grain','Grain source','File version (SHA-256)');
                assert.equal(await copy.count(),0);assert.equal(await disclosure.count(),0);
            });await picture('partial');
            const absent=async()=>{
                await page.locator('[data-settings-access="none"]').filter({hasText:'No editable settings.'}).waitFor();
                await page.locator(status).waitFor({state:'detached'});
                assert.equal(await panel.count(),0);
                assert.equal(await page.locator('[data-station-select-group]').count(),0);
            };
            await refresh({status:404,body:'Missing route'},absent,false);
            await capture(page,'[data-settings-access="none"]','older-station',theme);
            await refresh({json:{settings:[]}},absent,false);
            const {setup:unusedSetup,provider:unusedProvider,...choicesOnly}=example;
            await refresh({json:choicesOnly},async()=>{
                await page.locator('[data-station-select-group]').getByRole('heading',{name:'Notebook entries'}).waitFor();
                assert.equal(await panel.count(),0,'offered settings alone do not establish file identity');
            });
            await refresh({contentType:'text/html',body:'<!DOCTYPE html><html><body>Stationery index shell</body></html>'},absent,false);
            assert.equal(await page.getByText('Stationery index shell',{exact:true}).count(),0);
            const unreadable=panel.getByRole('status').filter({hasText:/^Could not read file details\.$/});
            await refresh({json:{...example,setup:'invalid'}},()=>unreadable.waitFor());
            await capture(page,region,'malformed',theme,panel,undefined,async ({width,scale})=>{
                const lines=await unreadable.evaluate(element=>{
                    const range=document.createRange();
                    range.selectNodeContents(element);
                    return new Set([...range.getClientRects()].filter(rect=>rect.width>0).map(rect=>rect.top)).size;
                });
                assert(lines>0 && lines<=3,
                    `Unreadable status uses ${lines} lines at ${width}px and ${scale}× text`);
            });
            const refusal='The sample entry has no recorded source.';
            await refresh({json:{version:1,settings:[],setup:{grain:null,refusal,motor:{name:'notes.txt',sha256:null}}}},async()=>{
                await verifyRefusal(refusal);await field('Motor file','notes.txt');
                await missingFields('Motor model','Grain','Grain source','File version (SHA-256)');
            });
            // Preserve the original capture name for comparison with the former popover.
            await capture(page,region,'station-note',theme,panel,undefined,()=>verifyRefusal(refusal));
            const longReason='This sample was archived before the catalogue supplied an entry for this page.';
            await refresh({json:{...example,setup:{grain:'Retained entry',grain_source:'future_source',refusal:longReason}}},async()=>{
                await verifyRefusal(longReason);
                await field('Grain','Retained entry');await field('Grain source','Source not identified');
                await missingFields('Motor file','File version (SHA-256)');
                assert.ok(!(await panel.innerText()).includes('future_source'));
            });
            const unrelated={...example.settings[0],id:'document_format',section:'mission',group:'Notebook appearance'};
            const formatRow=page.locator('[data-station-select-id="document_format"]');
            await refresh({json:{settings:[unrelated],setup:{refusal}}},async()=>{
                await verifyRefusal(refusal);
                assert.equal(await formatRow.count(),0);
                await (async b=>{if(await b.count()&&await b.isVisible())await b.click();})(page.getByRole('button',{name:'Back to all Ground Station settings'}));
                await page.locator('[data-station-section="mission"]').click();
                await formatRow.waitFor();
                assert.equal(await panel.count(),0,'file metadata appears only in Motor');
            });
            await refresh({status:403,json:{reason:'Archive access denied.',setup:{refusal:longReason}}},async()=>{
                await page.locator(status).filter({hasText:'Archive access denied.'}).waitFor();
                assert.equal(await panel.count(),0);
                assert.equal(await page.locator('[data-file-refusal],[data-file-settings-link]').count(),0);
                assert.equal(await page.getByText(longReason,{exact:true}).count(),0);
                assert.equal(await page.getByText('retained.txt',{exact:true}).count(),0);
            },false);
            await capture(page,status,'denied',theme);
            const pending=deferred(), detachedReply=deferred();
            wait=pending.promise;fixtureReturned=detachedReply;
            await beginRead({json:input('Detached entry','record',{name:'detached.txt',sha256:digest})},true);
            await page.locator(status).filter({hasText:'Reading station choices…'}).waitFor();
            await capture(page,status,'loading',theme);
            const count=reads();
            await toChoice();
            await clientTab.click();
            pending.resolve();await detachedReply.promise;
            assert.equal(await panel.count(),0);
            assert.equal(reads(),count,'unmounted settings do not start another read');
            wait=undefined;fixtureReturned=undefined;
            await refresh({json:example},()=>panel.getByText('Sample entry',{exact:true}).waitFor());
            assert.equal(reads(),count+1,'returning to Ground Station starts a new read');
            const previous=deferred(), oldReply=deferred();
            wait=previous.promise;fixtureReturned=oldReply;
            await beginRead({json:input('Earlier entry','setting',{name:'earlier.txt',sha256:digest})},true);
            await page.locator(status).filter({hasText:'Reading station choices…'}).waitFor();
            const oldCount=reads();
            const fixtureSession=await page.evaluate(()=>JSON.parse(localStorage.getItem('auth_session_v1')).entries[0].session.session);
            assert.ok(fixtureSession.username && fixtureSession.username!=='Second sample viewer');
            replacementSession={...fixtureSession,username:'Second sample viewer'};
            response={json:input('Replacement entry','setting',{name:'second.txt',sha256:null})};wait=undefined;fixtureReturned=undefined;
            await Promise.race([renewed.promise,page.waitForTimeout(12000).then(()=>{throw new Error('The authenticated session was never refreshed');})]);
            await page.waitForFunction(()=>JSON.parse(localStorage.getItem('auth_session_v1')).entries[0].session.session.username==='Second sample viewer');
            // A sign-in change may remount the whole dashboard. Reopen Settings only
            // if it closed; an already-mounted reader must adopt the new owner itself.
            await page.evaluate(()=>new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(done))));
            if(!await page.locator('[data-settings-header]').isVisible())await navigate(page,'Settings');
            if(await stationTab.isVisible())await stationTab.click();
            await page.waitForSelector('[data-station-section="motor"],[data-station-file-details]');
            if(await motor.isVisible())await motor.click();
            await motorHeading.waitFor();
            await panel.getByText('Replacement entry',{exact:true}).waitFor();
            assert.ok(reads()>oldCount,'a replacement viewer got an automatic read');
            previous.resolve();await oldReply.promise;
            await page.evaluate(()=>new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(done))));
            await field('Motor file','second.txt');
            assert.equal(await panel.getByText('Earlier entry',{exact:true}).count(),0);
            assert.equal(await panel.getByText('earlier.txt',{exact:true}).count(),0);
            assert.equal(await copy.count(),0);
            await picture('replacement');
            client.assertIsolated();assert.deepEqual(client.puts,[]);assert.deepEqual(client.records,[]);
            console.log('PASS '+theme+' · read-only checklist and settings provenance, failure and owner changes, no writes');
        } finally {held.resolve();await client.close();}
    }
    assert.ok(!before,'Historical baseline only: the original checklist had no file provenance readout');
} finally {await browser.close();}
assert.deepEqual(fitFindings, [], 'Metadata fits at each captured width and text size');
