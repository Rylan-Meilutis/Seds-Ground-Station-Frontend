// Playwright intercepts the synthetic origin and every socket; no server listens.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';

export const origin = 'http://127.0.0.1:43210';
export const scope = 'gs26_dashboard_customization_v1_' + origin.replace(/[^a-z0-9]/gi, '_') + '_active_tab';
export const denied = 'Sign in with the required checklist access.';
export const lost = 'The checklist document is temporarily unavailable.';
export function session(role) {
    const signed = role !== 'signed-out';
    return {authenticated:signed, anonymous:!signed, username:signed?'fixture-reviewer':null,
        session_type:signed?'user':'anonymous', roles:role==='admin'?['admin']:[],
        permissions:{view_data:role!=='revoked', sign_checklists:false, send_commands:false,
            camera_publish:false, voice_transmit:false},
        station_name:'Permission desk', operating_mode:responses.session_mode};
}
const responses=JSON.parse(await fs.readFile(new URL('./permissions-responses.json',import.meta.url),'utf8'));
const document = {revision:1,enforce_before_launch:false,signoffs:[],checklists:[
    {id:'desk',title:'Desk checklist',required_before_launch:false,items:[
        {id:'label',text:'Verify the sample label',checked:false}]}]};
const types={'.html':'text/html','.js':'text/javascript','.mjs':'text/javascript','.wasm':'application/wasm','.css':'text/css','.png':'image/png','.svg':'image/svg+xml','.json':'application/json'};
export async function openFixture(browser,bundle,{role,theme,viewport,tab='state',navigation='sidebar',hold=false}) {
    const ctx=await browser.newContext({viewport,colorScheme:theme,hasTouch:viewport.width<=900,isMobile:viewport.width<=900,serviceWorkers:'block',locale:'en-US',timezoneId:'UTC'});
    const state={role,phase:'current',reads:{},statuses:[],sessionRoles:[],writes:[],socketWrites:[],external:[],errors:[],ticks:0,translations:0};
    let release;const held=new Promise(resolve=>{release=resolve;});
    const sockets=new Set();
    await ctx.addInitScript(({origin,scope,theme,navigation,tab,session})=>{
        if(location.origin!==origin) return;
        Object.defineProperty(navigator,'onLine',{get:()=>true});
        if(!URL.parse)URL.parse=(url,base)=>{try{return new URL(url,base);}catch{return null;}};
        localStorage.setItem('navigation-style',navigation);
        localStorage.setItem('navigation-rail-collapsed','false');
        localStorage.setItem('gs_theme_preset',theme==='dark'?'default':'light');
        localStorage.setItem(scope,tab);
        if(session.authenticated)localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'offline-test-only',session,remember_me:true}}]}));
    },{origin,scope,theme,navigation,tab,session:session(role)});
    await ctx.routeWebSocket('**/*',socket=>{
        const u=new URL(socket.url());
        if(u.host!==new URL(origin).host){state.external.push(u.origin);return socket.close();}
        if(u.pathname==='/_dioxus')return;
        if(u.pathname!=='/ws'){state.socketWrites.push('unexpected socket');return socket.close();}
        sockets.add(socket);socket.onClose(()=>sockets.delete(socket));
        socket.onMessage(msg=>{if(!/^(ping|pong)$/i.test(String(msg)))state.socketWrites.push('unexpected message');});
    });
    const pump=setInterval(()=>{for(const socket of sockets){state.ticks++;socket.send(JSON.stringify({ty:'NetworkTime',data:{timestamp_ms:Date.now()}}));}},200);
    await ctx.route('**/*',async route=>{
        const req=route.request(),u=new URL(req.url()),name=u.pathname;
        if(u.origin!==origin){state.external.push(u.origin);return route.abort();}
        if(!['GET','HEAD'].includes(req.method())){
            if(req.method()==='POST'&&name==='/api/i18n/translate')state.translations++;
            else state.writes.push(req.method()+' '+name);
            return route.fulfill({status:405,json:{reason:'Read-only fixture.'}});
        }
        if(name.startsWith('/api/')){
            state.reads[name]=(state.reads[name]||0)+1;
            if(name==='/api/auth/session'){state.sessionRoles.push(state.role);return route.fulfill({json:session(state.role)});}
            if(name==='/api/checklists'){
                if(hold)await held;
                const current=session(state.role);
                const permitted=current.permissions.view_data&&!current.anonymous;
                const code=!permitted||state.phase==='denied'?403:state.phase==='lost'?503:200;
                state.statuses.push(code);
                return route.fulfill({status:code,json:code===200?(state.phase==='empty'?{...document,checklists:[]}:document):{reason:code===403?denied:lost}});
            }
            const bodies={...responses,'/api/checklists/sync':{enabled:false,ready:true,durability_pending:false,definition_pending:false,conflict_count:0,qualification_binding_valid:true},
                '/api/station/simulator':{provider:'station'},'/api/network_time':{timestamp_ms:1600000000000},'/api/station/settings/access':{version:1,settings:[]}};
            return route.fulfill({json:bodies[name]??[]});
        }
        const requested=['/','/dashboard'].includes(name)?'index.html':name.slice(1),file=path.resolve(bundle,requested);
        assert(file.startsWith(bundle+path.sep));
        try{return await route.fulfill({body:await fs.readFile(file),contentType:types[path.extname(file)]||'application/octet-stream'});}
        catch(e){if(e.code!=='ENOENT')throw e;return route.fulfill({status:404});}
    });
    const page=await ctx.newPage();page.setDefaultTimeout(9000);state.console=[];page.on('console',m=>{if(/layout|error|reject/i.test(m.text()))state.console.push(m.text().slice(0,250));});page.on('pageerror',err=>state.errors.push(err.message));state.failed=[];page.on('requestfailed',r=>state.failed.push(new URL(r.url()).pathname+' '+r.failure()?.errorText));
    try{await page.goto(origin+'/dashboard');if(role==='revoked')await page.getByRole('heading',{name:'Sign In Required'}).waitFor();
        else await page.locator('.gs26-dashboard-shell').waitFor();
        if(role!=='revoked'&&navigation==='sidebar')await page.locator('#gs26-sidebar-navigation').waitFor({state:'attached'});
        return {page,state,release,close:async()=>{release();clearInterval(pump);await ctx.close();}};
    }catch(e){
        const diagnostics={url:page.url(),body:(await page.locator('body').innerText().catch(()=>'' )).slice(0,450),reads:state.reads,sessionRoles:state.sessionRoles,errors:state.errors,failed:state.failed,console:state.console,external:state.external};
        clearInterval(pump);await ctx.close();throw Error(e.message.split('\n')[0]+' '+JSON.stringify(diagnostics));
    }
}
