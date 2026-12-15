// Invented water utility. Every network exchange is intercepted in the browser context.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import {spawnSync} from 'node:child_process';

const json = async name => JSON.parse(await fs.readFile(new URL(name, import.meta.url), 'utf8'));
export const water = await json('./water.json');
const topology = await json('./waterworks.json');
export const id = water.recording;
const prefix = `/api/recordings/${id}/replay/`;
const origin = 'http://127.0.0.1:43219';
const profile = {label:'Water utility', primary_interlocks:false, action_sections:[], section_labels:[], ground_test:'never', ground_test_settings:[]};
const mode = {effective_mode:'normal', mode_profile:profile, modes:[{id:'normal',label:'Water utility',profile}], options:[], permissions:{can_change:false}};
const manifest = {label:'Water register',event_start_ms:water.start_ms,event_end_ms:water.end_ms,window_start_ms:water.start_ms,window_end_ms:water.end_ms};
const capture = {id,event_type:'manual',title:'Water register',label:'Water register',bytes:225,manifest};
const types = {'.html':'text/html','.js':'text/javascript','.wasm':'application/wasm','.css':'text/css','.woff2':'font/woff2','.png':'image/png','.svg':'image/svg+xml'};

export function portable(hasGeometry=true) {
    const doc=structuredClone(water);
    if (hasGeometry) doc.diagram_catalog={origin:'export',diagrams:[topology]};
    else {
        delete doc.replay_context.recorded_mode;
        delete doc.layout.live_diagram;
    }
    return {name:'water.seds-replay.json',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(doc))};
}

// Build a tiny stored ZIP entirely in memory. Its manifest covers both source
// files; no existing recording or bundle file is read by the fixture.
export function zippedWater(video=null){
    const program=`import base64,hashlib,io,json,sys,zipfile
doc,layout,video=json.load(sys.stdin)
entries={"replay.json":json.dumps(doc).encode(),"config/diagrams.json":json.dumps({"diagrams":[layout]}).encode()}
if video:
 raw=base64.b64decode(video)
 name="2024-01-01_09-00-00-000000.mp4";path="media/video/desk/"+name
 entries[path]=raw
 entries["media/index.json"]=json.dumps({"version":1,"clips":[{"kind":"video","stream":"desk","file":name,"path":path,"start_ms":doc["start_ms"]+1000,"end_ms":doc["start_ms"]+11000,"bytes":len(raw),"media_type":"video/mp4"}],"video":{"requested":True,"recorded":True}}).encode()
manifest={"format":"gsreplay","version":1,"source":{"recording":doc["recording"]},"entries":[{"path":p,"sha256":hashlib.sha256(data).hexdigest()} for p,data in entries.items()]}
buf=io.BytesIO()
with zipfile.ZipFile(buf,"w",compression=zipfile.ZIP_STORED) as archive:
 for key,data in entries.items(): archive.writestr(key,data)
 archive.writestr("manifest.json",json.dumps(manifest))
sys.stdout.buffer.write(buf.getvalue())`;
    const built=spawnSync('python3',['-B','-c',program],{input:JSON.stringify([water,topology,video?.toString("base64")??null])});
    assert.equal(built.status,0,built.stderr.toString());
    return {name:'utility.gsreplay',mimeType:'application/octet-stream',buffer:built.stdout};
}

function windowPage(url) {
    const q=url.searchParams;
    assert.equal(Number(q.get('upper_id')),water.upper_id);
    const from=Number(q.get('start_ms')), to=Number(q.get('end_ms')), after=Number(q.get('after_id'));
    const wanted=new Set(JSON.parse(q.get('types')));
    const rows=water.samples.filter(s=>wanted.has(s.data_type) && s.timestamp_ms>=from && s.timestamp_ms<=to && s.id>after);
    const seeds=new Map();
    for(const s of water.samples.filter(s=>wanted.has(s.data_type) && s.timestamp_ms<from)) {
        const key=JSON.stringify([s.sender_id,s.data_type]), prior=seeds.get(key);
        if(!prior || s.timestamp_ms>prior.timestamp_ms || (s.timestamp_ms===prior.timestamp_ms && s.id>prior.id)) seeds.set(key,s);
    }
    return {seeds:[...seeds.values()],rows,next_id:rows.at(-1)?.id??after,has_more:false};
}

export async function openPeer(browser, source, theme, state='normal', mayCommand=false, selectedId=water.recording, fixtureOnline) {
    const id=selectedId, prefix='/api/recordings/'+id+'/replay/';
    assert.ok(process.env.GS_UI_BUNDLE,'Set GS_UI_BUNDLE to the immutable compiled app');
    const bundle=await fs.realpath(process.env.GS_UI_BUNDLE);
    const viewer={authenticated:true,anonymous:false,username:mayCommand?'Water supervisor':'Water reader',
        permissions:{view_data:true,send_commands:mayCommand},operating_mode:mode};
    const context=await browser.newContext({colorScheme:theme,timezoneId:'UTC',serviceWorkers:'block',viewport:{width:1280,height:800}});
    const writes=[],external=[],live=[],errors=[],windows=[],replayGets=[],timers=new Set();
    let inspecting=false, unblock;
    const heldWindow=new Promise(resolve=>{unblock=resolve;});
    const socketEvents=[];
    await context.addInitScript(({origin,viewer,theme,source,fixtureOnline})=>{
        if(location.origin!==origin)return;
        if(typeof fixtureOnline==='boolean'){
            window.fixtureStationOnline=fixtureOnline;
            Object.defineProperty(navigator,'onLine',{configurable:true,get:()=>window.fixtureStationOnline});
        }
        localStorage.setItem('navigation-style','sidebar');
        localStorage.setItem('gs_theme_preset',theme==='light'?'light':'default');
        if(source==='station') localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'invented-water-fixture',session:viewer,remember_me:true}}]}));
    },{origin,viewer,theme,source,fixtureOnline});
    await context.routeWebSocket('**/*',socket=>{
        socketEvents.push(['open',new URL(socket.url()).pathname,Date.now()]);
        if(source==='local'||new URL(socket.url()).pathname!=='/ws'){
            if(inspecting)live.push('WebSocket '+new URL(socket.url()).pathname);socket.close({code:1000,reason:'Local file'});return;
        }
        socket.onMessage(payload=>{
            try {const msg=JSON.parse(String(payload));if(inspecting||msg.cmd||msg.command)writes.push('WebSocket message');}
            catch {writes.push('Unknown WebSocket message');}
        });
        // The connected shell reconnects on silence. This empty utility peer supplies
        // only its unrelated current clock, never measurements or a device status.
        const timer=setInterval(()=>socket.send(JSON.stringify({ty:'NetworkTime',data:{timestamp_ms:Date.now()}})),700);
        timers.add(timer);socket.onClose(()=>{socketEvents.push(['closed','/ws',Date.now()]);clearInterval(timer);timers.delete(timer);});
    });
    await context.route('**/*',async route=>{
        const request=route.request(), url=new URL(request.url()), name=url.pathname;
        if(url.origin!==origin){external.push(url.origin);return route.abort();}
        if(!name.startsWith('/api/')){
            const relative=['/','/dashboard'].includes(name)?'index.html':name.slice(1);
            const file=path.resolve(bundle,relative);
            assert.ok(file.startsWith(bundle+path.sep));
            try{return await route.fulfill({body:await fs.readFile(file),contentType:types[path.extname(file)]||'application/octet-stream'});}
            catch(e){if(e.code!=='ENOENT')throw e;return route.fulfill({status:404});}
        }
        if(name==='/api/i18n/translate'&&source==='station'&&request.method()==='POST'){
            const {texts,target_lang}=request.postDataJSON();
            return route.fulfill({json:{lang:target_lang,translations:Object.fromEntries(texts.map(t=>[t,t]))}});
        }
        if(!['GET','HEAD'].includes(request.method())){writes.push(request.method()+' '+name);return route.fulfill({status:405});}
        if(source==='local'){if(inspecting)live.push(name);return route.abort('connectionfailed');}
        if(name.startsWith(prefix)){
            replayGets.push(name);
            if(name===prefix+'context' && state==='context-refused') return route.fulfill({status:403,json:{reason:'History access ended.'}});
            if(name===prefix+'context' && state==='context-held') await heldWindow;
            if(name===prefix+'context')return route.fulfill({json:{...water.replay_context,recording:id,diagram_catalog:{origin:'mode_template',diagrams:state==='empty'?[]:[topology]}}});
            if(name===prefix+'layout')return route.fulfill({json:water.layout});
            if(name===prefix+'window'){
                windows.push(url.search);
                if(state==='held' && Number(url.searchParams.get('start_ms'))>=water.start_ms+30000)await heldWindow;
                if(state==='refused')return route.fulfill({status:403,json:{reason:'Water history is restricted.'}});
                return route.fulfill({json:windowPage(url)});
            }
            return route.fulfill({json:name.endsWith('/alerts')?[]:{}});
        }
        if(inspecting && ['/api/diagrams','/api/telemetry','/api/board_status','/api/data','/api/action_policy','/api/network_topology'].includes(name))live.push(name);
        const common={'/api/auth/session':viewer,'/api/layout':{...water.layout,main_tabs:['state']},'/api/station-modes':mode,
            '/api/station_mode':mode,'/api/action_policy':{controls:[]},'/api/recording_status':{mode:'recording',always_on:true,captures:[]},
            '/api/recordings/store':{always_on:true,ring:{enabled:true},is_admin:false,groups:[{event_type:'manual',title:'Utility notes',captures:[{...capture,id}]}]}};
        return route.fulfill({json:common[name]??[]});
    });
    const page=await context.newPage();page.setDefaultTimeout(8000);page.on('pageerror',e=>errors.push(e.message));
    await page.goto(origin+'/dashboard');
    async function selectTab(label){
        const nav=page.locator('#gs26-sidebar-navigation').getByRole('link',{name:label,exact:true});
        if(!await nav.isVisible())await page.getByRole('button',{name:'Show navigation sidebar',exact:true}).click();
        await nav.click();
    }
    if(source==='station'){
        await page.getByRole('navigation',{name:'Mission navigation'}).waitFor({timeout:30000});
        await selectTab('Data Export');await page.locator('[data-replay-open="'+id+'"]').click();
        if(state.startsWith('context-')) await page.locator('.gs26-saved-replay').waitFor();
        else await page.getByRole('slider',{name:'Replay position',exact:true}).waitFor();
    } else {
        const pick=page.getByLabel('Open replay file',{exact:true});await pick.first().waitFor({state:'attached',timeout:45000});
        inspecting=true;await pick.first().setInputFiles(portable(state!=='empty'));
        await page.getByText('Replay: water.seds-replay.json',{exact:true}).waitFor({timeout:20000});
        const pause=page.getByRole('toolbar',{name:'Playback'}).getByRole('button',{name:'Pause',exact:true});
        const toolbar=page.getByRole('toolbar',{name:'Playback'});
            await toolbar.waitFor();if(await pause.isVisible())await pause.click();
            await toolbar.getByRole('button',{name:'Play',exact:true}).waitFor();
    }
    return {page,source,selectTab,windows,replayGets,socketEvents,mayCommand,release:unblock,startChecks(){inspecting=true;},
        assertReadOnly(){
            assert.deepEqual(writes,[],'Unexpected write');
            assert.deepEqual(external,[],'External request');
            // Isolated idle-shell snapshots for both app revisions observed these
            // exact paths. Replay must not add other reads or any mutation.
            const background = new Set(['WebSocket /_dioxus']);
            if(source==='station'){
                background.add('/api/action_policy');
                background.add('/api/network_topology');
            }
            assert.deepEqual(live.filter(name=>!background.has(name)),[],'Unexpected replay request');
            assert.deepEqual(errors,[],'Runtime error');
        },
        close(){unblock();for(const timer of timers)clearInterval(timer);return context.close();}};
}
