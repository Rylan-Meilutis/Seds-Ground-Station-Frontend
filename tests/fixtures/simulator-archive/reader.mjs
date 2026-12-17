// A local reader with two invented, already-saved catalog entries. No provider service.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
export const origin = 'http://catalog.invalid';
export const longReason = 'This archived listing belongs to another reading room. Ask its catalog librarian for access to the complete listing.';
const view = JSON.parse(await fs.readFile('docs/api-examples/auth-session.anonymous.json','utf8'));
const session = {...view,authenticated:true,anonymous:false,username:'Library reader',roles:[],permissions:{view_data:true,send_commands:false}};
const layout = {version:1,branding:{app_name:'Library desk',dashboard_title:'Library desk'},main_tabs:['state','simulator','flightforge'],connection_tab:{sections:[]},actions_tab:{actions:[]},state_tab:{states:[]},data_tab:{tabs:[]}};
const types = {'.html':'text/html','.js':'text/javascript','.wasm':'application/wasm','.css':'text/css','.svg':'image/svg+xml','.png':'image/png','.woff2':'font/woff2'};
export const rows = [
    {id:'note-west',name:'Reading room',created_by:'West desk',created_ms:1706702400000},
    {id:'note-east',name:'Reading room',created_by:'East desk',created_ms:1706616000000},
];
export async function reader(browser,bundle,theme) {
    const context=await browser.newContext({viewport:{width:1280,height:800},colorScheme:theme,locale:'en-US',serviceWorkers:'block'});
    const errors=[],mutations=[],foreign=[],unhandled=[];
    const clockTimers=new Set();
    let scenario='denied', release, active=true, reads=0;
    await context.addInitScript(({origin,session,theme})=>{
        // The synthetic station is reachable inside the network-isolated browser.
        Object.defineProperty(navigator,'onLine',{get:()=>true});
        localStorage.setItem('navigation-style','sidebar');
        localStorage.setItem('gs_theme_preset',theme==='dark'?'default':'light');
        localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'synthetic-reader',session,remember_me:true}}]}));
    },{origin,session,theme});
    await context.routeWebSocket('**/*',ws=>{
        const socketPath=new URL(ws.url()).pathname;
        // Closing the Dioxus development socket makes the bundled app reload the page.
        if(socketPath==='/_dioxus')return;
        if(socketPath!=='/ws'){ws.close();return;}
        ws.onMessage(value=>{
            const text=String(value).trim();
            if(/^(ping|pong)$/i.test(text))return;
            let type='unrecognized';
            try{const parsed=JSON.parse(text);type=String(parsed.ty??parsed.type??Object.keys(parsed).join(','));}catch{}
            mutations.push('Blocked WebSocket frame: '+type);
        });
        const timer=setInterval(()=>{if(active)ws.send(JSON.stringify({ty:'NetworkTime',data:{timestamp_ms:Date.now()}}));},500);
        clockTimers.add(timer);
        ws.onClose(()=>{clearInterval(timer);clockTimers.delete(timer);});
    });
    const held=()=>new Promise(resolve=>{release=resolve;});
    await context.route('**/*',async route=>{
        const req=route.request(),url=new URL(req.url()),p=url.pathname;
        if(url.origin!==origin){foreign.push(url.origin);return route.abort();}
        if(req.method()==='POST' && p==='/api/i18n/translate'){
            const body=req.postDataJSON();
            assert.deepEqual(Object.keys(body).sort(),['target_lang','texts']);
            return route.fulfill({json:{lang:body.target_lang,translations:Object.fromEntries(body.texts.map(t=>[t,t]))}});
        }
        if(!['GET','HEAD'].includes(req.method())) {mutations.push(req.method()+' '+p);return route.abort();}
        if(p==='/api/auth/session')return route.fulfill({json:session});
        if(p==='/api/layout')return route.fulfill({json:layout});
        if(p==='/api/station/simulator')return route.fulfill({json:{provider:scenario==='alternate'?'flightforge':'station'}});
        if(p==='/api/sim/catalog') {
            reads++;
            if(scenario==='loading')await held();
            if(scenario==='offline')return route.abort();
            if(scenario==='denied'||scenario==='long')return route.fulfill({status:403,json:{reason:scenario==='long'?longReason:'Archive listing is restricted.'}});
            if(scenario==='missing')return route.fulfill({status:404,body:''});
            if(scenario==='outage')return route.fulfill({status:503,contentType:'text/html',body:'<html>Invented proxy page</html>'});
            if(scenario==='invalid')return route.fulfill({json:[]});
            return route.fulfill({json:{run:{allowed:false,reason:'This catalog is read only.'}}});
        }
        if(p==='/api/sim/runs') {
            if(scenario==='list-loading')await held();
            if(scenario==='list-denied')return route.fulfill({status:403,json:{reason:'The reading room catalog is restricted.'}});
            if(scenario==='list-invalid')return route.fulfill({json:{status:'unknown'}});
            const entries=scenario==='list-data'?rows:scenario==='list-single'?rows.slice(0,1):[];
            return route.fulfill({json:{runs:entries,storage:{runs:entries.length}}});
        }
        // The neighboring status panel receives an in-memory refusal on every read.
        if(p==='/api/live_prediction')return route.fulfill({status:403,json:{reason:'Only the archive is available.'}});
        if(/^\/api\/(sim\/|simulator\/|flightforge|predict)/.test(p)) {unhandled.push(p);return route.abort();}
        if(p.startsWith('/api/'))return route.fulfill({json:[]});
        const file=path.resolve(bundle,p==='/dashboard'?'index.html':p.slice(1));
        assert.ok(file.startsWith(bundle+path.sep));
        try{return await route.fulfill({body:await fs.readFile(file),contentType:types[path.extname(file)]??'application/octet-stream'});}
        catch(e){if(e.code!=='ENOENT')throw e;return route.fulfill({status:404,body:''});}
    });
    const page=await context.newPage();page.setDefaultTimeout(8000);
    page.on('pageerror',e=>errors.push(e.message));
    return {page,errors,mutations,foreign,unhandled,get reads(){return reads;},
        async visit(name){
            release?.();release=undefined;scenario=name;
            await page.setViewportSize({width:1280,height:800});
            await page.goto(origin+'/dashboard?fixture='+name);
            await page.getByRole('navigation',{name:'Mission navigation'}).waitFor();
            if(name==='alternate'){await page.getByRole('link',{name:'FlightForge',exact:true}).waitFor();return;}
            await page.getByRole('link',{name:'Simulator',exact:true}).click();
        },
        async close(){
            active=false;
            release?.();
            // A browser context can disappear without a synthetic socket close event.
            try{await context.close();}
            finally{
                for(const timer of clockTimers)clearInterval(timer);
                clockTimers.clear();
            }
        }
    };
}
