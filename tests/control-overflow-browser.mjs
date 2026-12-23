// Scan the current main pane through the dashboard's actual sidebar. All responses come
// from the repository's local station fixture. No action or form submission is clicked.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import {paintedText,emptyDatetime,dateSegments} from './lib/painted-control-text.mjs';
import {inspectPreviewDates} from './lib/preview-date-audit.mjs';
import {controlOverflow} from './lib/control-overflow.mjs';
import {large} from './lib/phone-width.mjs';
import {launch,openStation,readJson,shots} from './lib/generic-settings-station.mjs';

const viewports=[[320,800],[375,812],[430,932],[768,1024],[1280,800]];
// The saved page is Replay (id `replay`; a layout's older `vehicle` still opens it).
const routes={
    state:'Dashboard',checklists:'Checklists','connection-status':'Connection Status',detailed:'Detailed Info',
    'network-topology':'Network Topology',map:'Map',mission:'Mission Live','crew-voice':'Voice Chat',
    'stream-manager':'Stream Manager',media:'Cameras & Recordings',replay:'Replay',messages:'Messages',
    notifications:'Notifications',warnings:'Warnings',errors:'Errors',data:'Data','data-export':'Data Export',
    'sequence-history':'Sequence history','live-diagrams':'System overview','raw-streams':'Raw streams',
    'flight-review':'Motor & flight',simulator:'Simulator',flightforge:'FlightForge',settings:'Settings',
};
const tabs=Object.keys(routes).filter(id=>!['flightforge','settings'].includes(id));
const extra=['navigation','header-title','header-startup','datetime-placeholder'];
const exclusions=['Actions','Firmware Update','Calibration'];
const allIds=[...Object.keys(routes),...extra];
const captureIds=process.env.GS_AUDIT_ONLY?process.env.GS_AUDIT_ONLY.split(','):allIds;
assert(captureIds.every(id=>allIds.includes(id)) && new Set(captureIds).size===captureIds.length);
const recording={id:'cap-b',bytes:512,active:false,kind:'capture',event_type:'manual',
    label:'Archive sample',start_ms:1600000006000,end_ms:1600000007000};
const layout={version:1,branding:{app_name:'Example desk',dashboard_title:'Dashboard'},main_tabs:tabs.filter(id=>!['checklists','data-export','sequence-history','live-diagrams','raw-streams','flight-review'].includes(id)),
    connection_tab:{sections:[]},actions_tab:{actions:[]},network_tab:{enabled:true,title:'Network',expected_boards:[]},state_tab:{states:[]},data_tab:{tabs:[]}};
const reader={...await readJson('docs/api-examples/auth-session.anonymous.json'),authenticated:true,anonymous:false,
    username:'Example reviewer',roles:['stream_master'],can_view_calibration:false,
    permissions:{view_data:true,send_commands:false,camera_publish:true,voice_transmit:true}};
const catalog={run:{allowed:false,reason:'Read-only example.'},motor_models:[
    {id:'example',label:'A long recorded example name',description:'Example catalogue entry.',default:true}]};
const results=[],errors=[],navigation=[];
const browser=await launch();
async function selfTest() {
    const p=await browser.newPage();
    try {
        await p.setContent(`<main><select aria-label="Example" style="width:70px"><option>A long example entry</option></select>
          <button style="height:20px;width:60px">Read the example entry</button>
          <span class="gs-badge" style="display:block;width:12px;white-space:nowrap">Published</span>
          <article class="gs-card"><span style="display:block;width:20px;overflow:hidden;white-space:nowrap">Example title</span></article>
          <button hidden style="width:1px">invisible</button><select aria-label="Fits" style="width:220px"><option>Short</option></select></main>`);
        const {controls,failures}=await p.locator('main').evaluate(controlOverflow);
        assert.equal(controls.length,5);
        for(const [kind,reason] of [['select','selected label clipped'],['button','caption taller than button'],
                                    ['badge','horizontal overflow'],['card','clipped child text']])
            assert(failures.some(f=>f.kind===kind && f.reason===reason),kind+': '+reason);
        assert(failures.every(f=>f.label!=='Fits' && f.label!=='invisible'));
        await p.setContent(`<style>
          .gs26-sim-select {display:grid;width:130px}
          .gs26-sim-select>* {grid-area:1/1}
          .gs26-sim-select select {width:100%;height:100%;color:transparent}
          .gs26-sim-caption {pointer-events:none;padding:4px 22px 4px 4px;font:16px/1.5 sans-serif}
        </style><main></main>`);
        const options=['Matching caption which wraps inside the control','An unexpected caption',
            'Caption which should be visible','Narrow caption which overflows the control'];
        await p.locator('main').evaluate((root,options)=>{
            for(const [i,label] of options.entries()) {
                const box=document.createElement('label');box.className='gs26-sim-select';
                const select=document.createElement('select');select.setAttribute('aria-label','Example '+i);
                select.add(new Option(label));const face=document.createElement('span');
                face.className='gs26-sim-caption';face.setAttribute('aria-hidden','true');
                face.textContent=i===1?'Different label':label;
                if(i===2)face.hidden=true;
                if(i===3){face.style.whiteSpace='nowrap';face.style.overflow='hidden';}
                box.append(select,face);root.append(box);
            }
        },options);
        const faces=(await p.locator('main').evaluate(controlOverflow)).failures;
        assert(!faces.some(f=>f.label==='Example 0'),'A visible matching wrapped face must fit');
        for(const [id,reason] of [[1,'selected caption mismatch'],[2,'selected caption hidden'],[3,'selected caption scrolls past its box']])
            assert(faces.some(f=>f.label==='Example '+id && f.reason===reason),reason);

        await p.setContent(`<main style="width:320px">
          <article class="gs-card"><span style="display:block;width:25px;overflow:hidden;white-space:nowrap">Visible card caption</span></article>
          <span class="gs-pill" style="display:inline-block;width:15px;white-space:nowrap">Tall qualifier</span>
          <span class="gs-chip">Short</span><span hidden class="gs-pill">Hidden qualifier</span></main>`);
        const small=await p.locator('main').evaluate(controlOverflow);
        for(const kind of ['card','pill','chip'])assert(small.controls.some(c=>c.kind===kind),kind);
        assert(small.failures.some(f=>f.kind==='pill'));
        assert(small.failures.some(f=>f.kind==='card'));
        assert(!small.failures.some(f=>f.kind==='chip' || f.label==='Hidden qualifier'));
        await p.setContent(`<main data-qa-geometry-example style="position:relative;height:115px">
            <button style="position:absolute;left:0;top:0;width:80px;height:30px;outline:4px solid blue">Choice</button>
            <label style="position:absolute;left:78px;top:6px">Adjacent text</label>
            <span style="position:absolute;left:5px;top:6px;opacity:0">Unpainted text</span>
            <select aria-hidden="true" tabindex="-1" style="opacity:0;width:1px;position:absolute"><option>Invisible native mirror with a very long value</option></select>
            <label style="position:absolute;top:55px">Date <input type="datetime-local" style="width:50px"></label></main>`);
        const overlap=await p.locator('main').evaluate(paintedText);
        assert(overlap.failures.some(f=>f.reason==='control overlaps adjacent text' && f.caption==='Adjacent text'));
        assert(overlap.failures.some(f=>f.reason==='focus outline overlaps adjacent text' && f.caption==='Adjacent text'));
        assert(!overlap.failures.some(f=>/Unpainted|Invisible native/.test(JSON.stringify(f))));
        assert(!(await p.locator('main').evaluate(controlOverflow)).controls.some(c=>c.kind==='select'));
        await p.locator('label').first().evaluate(el=>el.style.left='135px');
        const separated=await p.locator('main').evaluate(paintedText);
        assert(!separated.failures.some(f=>f.caption==='Adjacent text'),'Separated label should clear focused control');
        const date=p.locator('input[type=datetime-local]');
        assert((await date.evaluate(emptyDatetime)).clipped,'A narrow native placeholder must fail');
        const nativeSession=await p.context().newCDPSession(p);
        try {
            const cut=await dateSegments(nativeSession,'input[type=datetime-local]');
            assert(cut.fields.some(f=>f.clipped),'Narrow date segments visibly exceed their field');
            await date.evaluate(el=>el.style.width='400px');
            assert(!(await date.evaluate(emptyDatetime)).clipped,'A roomy native placeholder must fit');
            const fit=await dateSegments(nativeSession,'input[type=datetime-local]');
            assert(fit.fields.every(f=>!f.clipped),'Roomy date segments all fit');
        } finally {await nativeSession.detach();}
        await p.setContent(`<main style="overflow:hidden;height:60px"><div style="overflow:auto;height:60px">
            <div style="height:160px"></div><label>Reachable text</label></div></main>`);
        const reachable=await p.locator('main').evaluate(paintedText,{focus:false});
        assert(!reachable.failures.some(f=>f.caption==='Reachable text'),'Scrolling exposes this label');
        await p.setContent(`<main><nav style="height:40px;overflow:auto"><div style="height:45px"></div>
          <a href="#x" style="display:block;width:120px;height:30px">Page below</a></nav><footer>Settings</footer></main>`);
        const footer=await p.locator('main').evaluate(paintedText);
        assert(!footer.failures.some(f=>f.caption==='Settings'),'Clipped navigation cannot cover its separate footer');
    } finally {await p.close();}
}
const main='[data-workspace-pane="primary"]';
const embedded={'crew-voice':['gs26-crew-voice','/radio'],media:['gs26-media','/media']};
const stationFiles={'/media':'pages/media.html','/radio':'pages/voice.html','/assets/voice.js':'scripts/voice.js',
    '/assets/media-login.js':'scripts/media-login.js','/assets/stay-awake.js':'scripts/stay-awake.js','/assets/voice-worklet.js':'scripts/voice-worklet.js'};
const settle=frame=>frame.evaluate(()=>new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(done))));
async function capture(page,frame,scope,id,theme,inspect) {
    const initialUrl=page.url();
    const region=frame.locator(scope);
    await region.waitFor({state:'attached'});
    for(const [width,height] of viewports) {
        await page.setViewportSize({width,height});
        if(id==='navigation') {
            const show=page.getByRole('button',{name:'Show navigation sidebar',exact:true});
            if(await show.isVisible())await show.click();
            const collapse=page.locator('#gs26-sidebar-navigation').getByRole('button',{name:'Expand sidebar',exact:true});
            if(await collapse.isVisible())await collapse.click();
            await region.getByRole('link',{name:'Data Export',exact:true}).waitFor({state:'visible'});
        }
        await region.waitFor({state:'visible'});
        await settle(frame);
        const baseline=await region.evaluate(el=>parseFloat(getComputedStyle(el).fontSize));
        for(const scale of [1,2]) {
            try {
                if(scale===2) {
                    await large(page,'body',true,2);
                    if(frame!==page)await large(frame,'body',true,2);
                }
                await settle(frame);
                const actual=await region.evaluate(el=>parseFloat(getComputedStyle(el).fontSize));
                assert(Math.abs(actual/baseline-scale)<0.005,'Text scale for '+id);
                if(!await region.isVisible())throw new Error('Destination became hidden');
                const record={id,theme,width,height,scale,checked:0,failures:[]};
                if(inspect)Object.assign(record,await inspect(region,width,scale));
                else {
                    await page.keyboard.press('Shift');
                    const base=await region.evaluate(controlOverflow);
                    const painted=await region.evaluate(paintedText);
                    record.checked=base.controls.length;
                    record.kinds=base.controls.reduce((counts,c)=>({...counts,[c.kind]:(counts[c.kind]||0)+1}),{});
                    record.focus=painted.samples; record.fragments=painted.paintedFragments;
                    record.failures=[...base.failures,...painted.failures];
                }
                if(shots) {
                    if(inspect)await region.evaluate(el=>el.scrollIntoView({block:'center',behavior:'instant'}));
                    record.file=[id,theme,width,scale*100].join('-')+'.png';
                    await page.screenshot({path:path.join(shots,record.file),animations:'disabled'});
                }
                assert.equal(page.url(),initialUrl,'No top-level navigation during measurement');
                assert.equal(await region.count(),1,'Measured destination remained mounted');
                results.push(record);
            } catch(error) { errors.push({id,theme,width,scale,message:String(error)}); }
            finally {
                if(scale===2) {
                    if(frame!==page)await large(frame,'body',false);
                    await large(page,'body',false);
                }
            }
        }
    }
}
async function destination(page,id) {
    const name=routes[id],nav=page.getByRole('navigation',{name:'Mission navigation'});
    if(id==='settings') {
        await page.locator('#gs26-sidebar-navigation').getByRole('link',{name,exact:true}).click();
        await page.locator('.gs26-settings-dialog').waitFor();
        return {scope:'.gs26-settings-dialog'};
    }
    const link=nav.getByRole('link',{name,exact:true});
    await link.waitFor({state:'visible'});
    if(await link.getAttribute('aria-current')!=='page')await link.click();
    if(id==='mission' || id==='stream-manager') {
        const scope='.gs26-program-shell[data-program-only="'+(id==='mission')+'"]';
        await page.getByTestId('stream-surface-leave').waitFor();
        await page.locator(scope).waitFor();
        if(id==='stream-manager')await page.locator(scope).getByText('Stream Manager',{exact:true}).waitFor();
        assert.equal(await page.locator(main+':visible').count(),0,'Dedicated destination');
        return {scope};
    }
    const scope=main+'[data-workspace-tab="'+id+'"]';
    // Media/voice are persistent page-level documents. Their workspace marker
    // is intentionally hidden while the active frame is visible in its own slot.
    await page.locator(scope).waitFor({state:embedded[id]?'attached':'visible'});
    assert.equal(await page.locator(main).count(),1,'Exactly one primary workspace identity');
    assert.equal(await link.getAttribute('aria-current'),'page','Selected navigation link for '+id);
    if(id==='simulator'){
        await page.locator(scope+' [data-flight-sim]').waitFor();
        // A catalogue without engines or radio loss choices: no empty "What to run"
        // box, and the radio loss select shows the default.
        const form=page.locator(scope+' [data-sim-run-form]');
        await form.waitFor({timeout:5000}).catch(()=>{});
        if(await form.count()){
            assert.equal(await form.locator('[data-sim-engines]').count(),0,'Empty "What to run" box shown');
            const loss=form.locator('[data-sim-field="radio_loss_pct"]');
            assert.deepEqual(await loss.locator('option').evaluateAll(o=>o.map(x=>x.textContent.trim())),['0 %']);
            assert.equal(await loss.inputValue(),'0');
        }
    }
    if(id==='flightforge')await page.locator(scope).getByRole('heading',{name:'FlightForge',exact:true}).waitFor();
    if(id==='data-export')await page.locator(scope).getByRole('heading',{name:'Data Export',exact:true}).waitFor();
    if(embedded[id]) {
        const [key,pathname]=embedded[id];
        const iframe=page.locator('iframe#'+key);
        await iframe.waitFor({state:'visible'});
        const frame=await (await iframe.elementHandle()).contentFrame();
        assert(frame,'Expected an embedded document for '+id);
        await frame.locator('body[data-embedded=true]').waitFor();
        assert.equal(new URL(frame.url()).pathname,pathname);
        return {scope:'body[data-embedded=true]',frame};
    }
    return {scope};
}
async function historical(page,id,theme) {
    if(id==='navigation') {
        await capture(page,page,'#gs26-sidebar-navigation',id,theme);
        return;
    }
    if(id==='datetime-placeholder') {
        const reportRequests=[];
        const observe=request=>{
            if(new URL(request.url()).pathname==='/api/recordings/report')reportRequests.push(request.method());
        };
        page.on('request',observe);
        const trigger=page.getByRole('button',{name:'Recording to download',exact:true});
        await trigger.click();
        const picker=page.getByRole('dialog',{name:'Choose a recording'});
        await picker.getByRole('searchbox').fill('Archive sample');
        await picker.locator('[data-recording-id="cap-b"]').click();
        await picker.waitFor({state:'hidden'});
        const studio=page.getByRole('heading',{name:'2. Select data and export',exact:true}).locator('xpath=ancestor::section[1]');
        // The studio names the recording by its label, not its id.
        await studio.getByText('Recording: '+recording.label,{exact:true}).waitFor();
        await studio.evaluate(el=>el.dataset.qaStudio='cap-b');
        const scope='[data-qa-studio="cap-b"]';
        const session=await page.context().newCDPSession(page);
        try {
            const ordinaryFonts=new Map();
            await capture(page,page,scope,id,theme,(region,width,scale)=>
                inspectPreviewDates(page,region,session,scope,ordinaryFonts,width,scale));
            assert.deepEqual(reportRequests,[],'Editing the optional preview period is passive');
        } finally {
            page.off('request',observe);
            await session.detach();
        }
        return;
    }
    // Sidebar navigation shows the desktop-title span on narrow screens too.
    // This shares the exact status/title code used in the Linux cap-b frame.
    const title=id==='header-title';
    const selector=title?'.gs26-header-title .gs26-desktop-tab-title':'.gs26-status-phase-label';
    await capture(page,page,selector,id,theme,async region=>{
        const expected=title?'Data Export':'Startup';
        assert.equal((await region.innerText()).trim(),expected);
        const painted=await region.evaluate(paintedText,{requireText:true,focus:false});
        assert(painted.paintedFragments>0 || painted.failures.length,'Expected painted '+expected);
        return {checked:1,text:expected,fragments:painted.paintedFragments,failures:painted.failures};
    });
}
async function inspect(theme,id) {
    const route=extra.includes(id)?'data-export':id;
    const provider=route==='flightforge'?'flightforge':'station';
    const fixture=await openStation(browser,{theme,reply:async(request,name)=>{
        if(!['GET','HEAD'].includes(request.method()))return {status:405,json:{reason:'Read only.'}};
        const values={'/api/auth/session':reader,'/api/layout':layout,'/api/station/simulator':{provider},
            '/api/sim/catalog':catalog,'/api/sim/runs':{runs:[],storage:{runs:0}},'/api/recordings':[recording],
            '/api/recordings/flights':{flights:[]},'/api/live_streams':{title:'Reading room',program_url:'',can_manage_stream:false,streams:[]}};
        if(Object.hasOwn(values,name))return {json:values[name]};
    }});
    try {
        const {page}=fixture,origin=new URL(page.url()).origin;
        const unexpectedLoads=[],foreignRequests=[],historyChanges=[],initialUrl=page.url();
        page.on('request',req=>{
            const url=new URL(req.url());
            if(['http:','https:'].includes(url.protocol) && url.origin!==origin)foreignRequests.push(url.origin);
            if(req.resourceType()==='document' && req.isNavigationRequest() && req.frame()===page.mainFrame())unexpectedLoads.push(new URL(req.url()).pathname);
        });
        page.on('framenavigated',frame=>{if(frame===page.mainFrame())historyChanges.push(frame.url());});
        await page.evaluate(({route,id})=>{
            window.__auditClicks=[];
            document.addEventListener('click',event=>{
                // Above the mobile breakpoint the app dismisses its now-obsolete
                // overlay via the backdrop and pops a same-URL history marker.
                const resizeDismiss=id==='navigation' && !event.isTrusted && innerWidth>900 &&
                    event.target.matches('.gs26-navigation-backdrop');
                const hit=event.target.closest('a,button,input');
                const label=hit?.getAttribute('aria-label');
                const expected=resizeDismiss || hit && ((hit.matches('a[data-desktop-page]') && label===route) ||
                    (hit.matches('a[data-desktop-settings]') && route==='Settings') ||
                    (hit.matches('button') && ['Show navigation sidebar','Expand sidebar'].includes(label)) ||
                    (route==='Data Export' && (hit.id==='recording-picker-export' || hit.dataset.recordingId==='cap-b' ||
                        hit.matches('input[type=search]'))));
                window.__auditClicks.push({target:resizeDismiss?'Responsive sidebar dismissal':label || hit?.dataset.recordingId || hit?.id || hit?.localName,allowed:!!expected});
                if(!expected){event.preventDefault();event.stopImmediatePropagation();}
            },true);
        },{route:routes[route],id});
        await page.context().route(url=>url.origin===origin && Object.hasOwn(stationFiles,url.pathname),async intercept=>{
            assert.equal(intercept.request().method(),'GET');
            const name=new URL(intercept.request().url()).pathname;
            await intercept.fulfill({body:await fs.readFile(path.join('station_ui',stationFiles[name])),
                contentType:name.startsWith('/assets/')?'text/javascript':'text/html'});
        });
        if(id==='state') {
            const nav=page.getByRole('navigation',{name:'Mission navigation'});
            await nav.getByRole('link',{name:'Simulator',exact:true}).waitFor();
            const labels=await nav.locator('a[data-desktop-page]').evaluateAll(els=>els.map(el=>el.getAttribute('aria-label')).sort());
            const permitted=tabs.map(key=>routes[key]).sort();
            assert.deepEqual(labels,permitted,'Every visible navigation destination must have its own matrix');
        }
        const {scope,frame}=await destination(page,route);
        if(extra.includes(id))await historical(page,id,theme);
        else await capture(page,frame || page,scope,id,theme);
        const clicks=await page.evaluate(()=>window.__auditClicks);
        navigation.push({id,theme,clicks,unexpectedLoads,foreignRequests,historyChanges});
        assert.deepEqual(foreignRequests,[],'Only the synthetic station origin may be requested');
        // Replay writes its own canonical address (?tab=replay) in place: same document, same page.
        const ownAddress=url=>{const next=new URL(url),first=new URL(initialUrl);
            return next.origin===first.origin && next.pathname===first.pathname && [...next.searchParams.keys()].join()==='tab' && next.searchParams.get('tab')===route;};
        assert(clicks.every(c=>c.allowed) && !unexpectedLoads.length && historyChanges.every(url=>url===initialUrl || ownAddress(url)),'Unexpected navigation/activation');
        if(extra.includes(id))assert.equal(await page.locator(main).getAttribute('data-workspace-tab'),'data-export');
    } finally {
        try {fixture.assertIsolated();assert.deepEqual(fixture.puts,[]);assert.deepEqual(fixture.records,[]);}
        finally {await fixture.close();}
    }
}
const key=(id,theme,width,scale)=>[id,theme,width,scale].join('/');
try {
    if(shots)await fs.mkdir(shots,{recursive:true});
    await selfTest();
    for(const theme of ['light','dark'])for(const id of captureIds) {
        try {await inspect(theme,id);}
        catch(error) {errors.push({id,theme,message:String(error)});}
        console.log('Destination',theme,id,results.filter(r=>r.id===id && r.theme===theme).length,
            errors.filter(e=>e.id===id && e.theme===theme).map(e=>e.message).slice(0,1));
        if(shots)await fs.writeFile(path.join(shots,'progress.json'),JSON.stringify({errors,results}));
    }
} finally {
    await browser.close();
    if(shots)await fs.writeFile(path.join(shots,'control-overflow.json'),JSON.stringify({captureIds,exclusions,errors,navigation,results},null,2)+'\n');
}
const expected=captureIds.flatMap(id=>['light','dark'].flatMap(t=>viewports.flatMap(([w])=>[1,2].map(s=>key(id,t,w,s)))));
const observed=results.map(r=>key(r.id,r.theme,r.width,r.scale));
const failures=results.flatMap(row=>row.failures.map(f=>({sample:key(row.id,row.theme,row.width,row.scale),...f})));
console.log(JSON.stringify({measured:observed.length,expected:expected.length,missing:expected.filter(k=>!observed.includes(k)),errors,findings:failures.length}));
for(const f of failures)console.log(JSON.stringify(f));
assert.deepEqual(errors,[],'Each destination must resolve on its own independent fixture');
assert.deepEqual(observed.sort(),expected.sort(),'Every identified destination, theme, size and scale exactly once');
assert.equal(failures.length,0,'Visible captions and controls must fit');
