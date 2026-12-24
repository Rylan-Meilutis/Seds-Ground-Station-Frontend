// A closed browser peer for the dashboard shell and the read-only notebook archive.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import {archiveReply, first, layout} from './archive.mjs';

const origin='http://127.0.0.1:43219';
const profile={label:'Archive',primary_interlocks:false,action_sections:[],section_labels:[],
    ground_test:'never',ground_test_settings:[],switch_note:null};
const modes=JSON.parse(await fs.readFile(new URL('../backend-contract/station-modes/snapshot.json',import.meta.url)));
const base=JSON.parse(await fs.readFile(new URL('../backend-contract/auth/session-operator.json',import.meta.url)));
modes.modes=[{id:'normal',label:'Archive',profile}];
modes.options=modes.options.filter(o=>o.id==='normal');
modes.permissions={can_change:false,can_cancel_transition:false};
const viewer={username:'Archive reader',authenticated:true,anonymous:false,roles:[],
    permissions:{view_data:true,send_commands:false},operating_mode:{...base.operating_mode,mode_profile:profile},
    can_view_calibration:false,can_edit_calibration:false,station_name:'Sample archive'};
const mime={'.html':'text/html','.js':'text/javascript','.wasm':'application/wasm','.css':'text/css',
    '.png':'image/png','.svg':'image/svg+xml','.woff2':'font/woff2','.ico':'image/x-icon','.json':'application/json'};
// These are reads made by the shared shell while the dashboard is visible.
// They supply no observations to the archived page.
const shellReads=new Set([
    '/api/action_policy','/api/alerts','/api/alerts/reviews','/api/boards','/api/burn_reports',
    '/api/calibration_config','/api/checklists','/api/checklists/sync','/api/fill_targets','/api/fire_archive',
    '/api/gse/status','/api/i18n/catalog','/api/igt','/api/launch_clock','/api/messages','/api/network_topology',
    '/api/notifications','/api/proximity','/api/radio/reject-test','/api/recent','/api/recording_status',
    '/api/recovery','/api/recovery_search','/api/recovery_search/searched_area','/api/sd_download',
    '/api/station/motor-prediction','/api/station/settings/access','/api/station/simulator','/api/stream/raw/catalog',
]);
function deferred() {
    let resolve;
    const promise=new Promise(ok=>{resolve=ok});
    return {promise,resolve};
}
// Give the existing notebook two 30-second pages without changing any saved
// samples, events or media times. Only the selected notebook's second page fails.
function windowScenario(status) {
    assert.ok([401,403,503].includes(status));
    const state={status,reads:[]};
    const base='/api/recordings/'+first.id+'/replay/';
    let withdrawn=false;
    function reply(url,usual,connection){
        if(!url.pathname.startsWith(base)||!usual)return usual;
        const route=url.pathname.slice(base.length);
        if(route==='context'&&!withdrawn)return {json:{...usual.json,start_ms:first.start_ms-28000}};
        if(route==='window'){
            const from=Number(url.searchParams.get('start_ms'));
            const code=withdrawn||from>=first.start_ms+2000 ? state.status : 200;
            state.reads.push({from,status:code,connection});
            withdrawn=code===401||code===403;
            if(code===503)return {status:503,json:{reason:'Notebook readings are temporarily unavailable.'}};
        }
        return withdrawn?{status:state.status,json:{reason:'Access to this notebook was withdrawn.'}}:usual;
    }
    return {state,reply};
}
export async function desk(browser,{theme,width,height,publishedBase=false,savedCameraAccess=false,windowStatus=null}){
    const bundle=await fs.realpath(process.env.GS_UI_BUNDLE);
    const session=savedCameraAccess?{...viewer,roles:['stream_admin']}:viewer;
    const ctx=await browser.newContext({viewport:{width,height},colorScheme:theme,timezoneId:'UTC',
        locale:'en-US',serviceWorkers:'block',hasTouch:width<=768});
    const state={cacheMisses:0,embeddedShell:0,allowArchiveEntry:false,viewData:true,denied:null,holds:new Map(),reads:[],violations:[],pageErrors:0,connections:0,closed:0};
    const started=performance.now();
    const elapsed=()=>Math.round(performance.now()-started);
    const contextReads=[],socketEvents=[];
    const scenario=windowStatus===null?null:windowScenario(windowStatus);
    const sockets=new Set();
    await ctx.addInitScript(({origin,viewer,theme})=>{
        if(location.origin!==origin)return;
        // The private network namespace has no uplink. The browser can reach this synthetic station.
        Object.defineProperty(navigator,'onLine',{configurable:true,get:()=>true});
        localStorage.setItem('gs_theme_preset',theme==='light'?'light':'default');
        localStorage.setItem('navigation-style','sidebar');
        localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),
            session:{token:'synthetic-notebook-reader',session:viewer,remember_me:true}}]}));
    },{origin,viewer:session,theme});
    await ctx.routeWebSocket('**/*',socket=>{
        const u=new URL(socket.url());
        if(u.origin===origin.replace('http:','ws:')&&u.pathname==='/_dioxus'){
            socket.close({code:1000,reason:'Closed fixture'});return;
        }
        if(u.origin!==origin.replace('http:','ws:')||u.pathname!=='/ws'){
            state.violations.push('unexpected socket');socket.close({code:1000,reason:'Closed fixture'});return;
        }
        const connection=++state.connections;
        sockets.add(socket);
        socketEvents.push({event:'open',connection,ms:elapsed()});
        socket.onMessage(message=>{
            if(!['ping','pong'].includes(String(message).toLowerCase()))state.violations.push('unexpected outbound socket frame');
        });
        socket.onClose(()=>{
            state.closed++;sockets.delete(socket);
            socketEvents.push({event:'closed',connection,ms:elapsed()});
        });
    });
    const interval=setInterval(()=>{
        for(const socket of sockets)socket.send(JSON.stringify({ty:'NetworkTime',data:{timestamp_ms:1893456000000}}));
    },350);
    await ctx.route('**/*',async route=>{
        const req=route.request(),u=new URL(req.url()),p=u.pathname;
        const reject=(why)=>{state.violations.push(why);return route.abort('blockedbyclient');};
        if(u.origin!==origin)return reject('foreign origin');
        if(req.method()==='POST'&&p==='/api/i18n/translate'){
            const b=req.postDataJSON();
            if(Object.keys(b??{}).sort().join()!=='target_lang,texts'||typeof b.target_lang!=='string'||
                !Array.isArray(b.texts)||b.texts.some(t=>typeof t!=='string'))return reject('unexpected translation shape');
            return route.fulfill({json:{lang:b.target_lang,translations:Object.fromEntries(b.texts.map(t=>[t,t]))}});
        }
        if(!['GET','HEAD'].includes(req.method()))return reject('unexpected mutation');
        if(p==='/flightstate'){
            state.embeddedShell++;
            return route.fulfill({contentType:'text/html',body:'<!doctype html><title>Archive desk</title>'});
        }
        // The old map and the new shared terrain cache may look for a local, unavailable tile.
        if(/^\/tiles\/\d{1,2}\/\d+\/\d+\.jpg$/.test(p)){
            state.cacheMisses++;return route.fulfill({status:404,body:'No saved tile.'});
        }
        if(!p.startsWith('/api/')){
            const pathname=['/','/dashboard','/login'].includes(p)?'index.html':p.slice(1);
            const file=path.resolve(bundle,pathname);
            if(!file.startsWith(bundle+path.sep))return reject('non-bundle asset');
            try{return await route.fulfill({body:await fs.readFile(file),contentType:mime[path.extname(file)]||'application/octet-stream'});}
            catch(e){if(e.code!=='ENOENT')throw e; return reject('unpackaged static asset '+p);}
        }
        state.reads.push(p);
        const recording=/^\/api\/recordings\/([^/]+)\/replay\/context$/.exec(p);
        const contextRead=recording && {recording:recording[1],connection:state.connections,requestedMs:elapsed()};
        if(contextRead)contextReads.push(contextRead);
        const gate=state.holds.get(p);
        if(gate){gate.arrived.resolve();await gate.release.promise;}
        let response;
        try{response=archiveReply(u,state);}
        catch{state.violations.push('invalid archive read '+p);return route.fulfill({status:400,json:{reason:'Unknown archive read.'}});}
        if(scenario)response=scenario.reply(u,response,state.connections);
        if(response){
            if(contextRead)Object.assign(contextRead,{status:response.status??200,repliedMs:elapsed()});
            return route.fulfill(response);
        }
        const common={
            '/api/auth/session':state.viewData?session:{authenticated:false,anonymous:true,permissions:{view_data:false}},
            '/api/terrain/status':{available:false},'/api/map_config':{},'/api/antenna/status':{},
            '/api/layout':layout,'/api/station-modes':modes,'/api/station_mode':modes,
            '/api/definitions/version':{layout:'notebook-layout',diagrams:'notebook-diagram'},
            '/api/action_policy':{controls:[],key_enabled:false,software_buttons_enabled:false},
            '/api/network_time':{timestamp_ms:1893456000000},'/api/system/time':{utc_ms:1893456000000},
            '/api/recording_status':{always_on:false,captures:[]},'/api/recordings/flights':{flights:[]},
            // The Dashboard's live predicted apogee card reads the predictor's status. An archive
            // desk has no prediction: every section absent, so no card and no map layers.
            '/api/live_prediction':{},
        };
        if(Object.hasOwn(common,p))return route.fulfill({json:common[p]});
        if(state.allowArchiveEntry && p==='/api/flight_review/live')return route.fulfill({json:{}});
        if(shellReads.has(p))return route.fulfill({json:[]});
        // The former 3D entry requested a current track. Only the baseline receives an empty reply.
        if(publishedBase && p==='/api/flight_phases')return route.fulfill({json:{points:[],events:[]}});
        return reject('unexpected API read '+p);
    });
    const page=await ctx.newPage();page.setDefaultTimeout(5500);
    page.on('pageerror',()=>state.pageErrors++);
    return {page,state,contextReads,socketEvents,windowScenario:scenario?.state,
        async open(recording=null){
            const url=new URL('/dashboard',origin);if(recording!==null)url.searchParams.set('replay',recording);
            await page.goto(url.href,{waitUntil:'domcontentloaded'});
            await page.locator('#gs26-sidebar-navigation').waitFor({state:'attached',timeout:30000});
        },
        async tab(label){
            const item=page.locator('#gs26-sidebar-navigation').getByRole('link',{name:label,exact:true});
            if(!await item.isVisible())await page.getByRole('button',{name:'Show navigation sidebar',exact:true}).click();
            await item.click();
        },
        hold(pathname){
            const arrived=deferred(),release=deferred();
            state.holds.set(pathname,{arrived,release});
            return {arrived:arrived.promise,release:()=>{state.holds.delete(pathname);release.resolve();}};
        },
        closeSockets(){
            socketEvents.push({event:'requested close',connection:state.connections,ms:elapsed()});
            for(const socket of [...sockets]){sockets.delete(socket);socket.close({code:1000,reason:'Archive desk reconnected'});}
        },
        async close(){
            clearInterval(interval);for(const h of state.holds.values())h.release.resolve();
            await ctx.close();
            assert.deepEqual(state.violations,[],'Only sealed assets and known read-only routes may be requested');
            assert.equal(state.pageErrors,0,'Browser did not raise an exception');
        },
    };
}
