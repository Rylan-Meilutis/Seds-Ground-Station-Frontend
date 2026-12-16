// Synthetic GET responses for the sealed dashboard. The browser has no real server.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';

export const origin = 'http://127.0.0.1:43210';
export const person = 'Sample reviewer';
const scope = 'gs26_dashboard_customization_v1_' + origin.replace(/[^a-z0-9]/gi, '_') + '_active_tab';
const responses = JSON.parse(await fs.readFile(new URL('./station-responses.json', import.meta.url)));
const mime = {'.html':'text/html','.js':'text/javascript','.mjs':'text/javascript','.wasm':'application/wasm','.css':'text/css','.png':'image/png','.svg':'image/svg+xml','.json':'application/json'};
const clip = {id:'desk-clip',label:'Sample desk clip',bytes:64,active:false,kind:'rolling',start_ms:1600000000000,end_ms:1600000015000};
const replay = {replay:true,read_only:true,recording:clip.id,recorded_mode:'normal',default_view:'normal',
    start_ms:clip.start_ms,end_ms:clip.end_ms,view_options:['normal']};
const checklist = {revision:1,enforce_before_launch:false,signoffs:[],checklists:[{id:'desk',title:'Desk checklist',required_before_launch:false,items:[{id:'heading',text:'Review the sample heading',checked:false}]}]};

function session(role) {
    const signed = ['reader','reviewer','admin','admin-extra'].includes(role);
    return {authenticated:signed,anonymous:!signed,session_type:signed?'session':'anonymous',username:signed?person:null,
        roles:role==='admin'?['admin']:role==='admin-extra'?['admin','stream_viewer']:[],
        permissions:{view_data:role!=='required',sign_checklists:role==='reviewer',voice_transmit:role==='reviewer',send_commands:false,camera_publish:false},
        station_name:'Sample desk',operating_mode:responses.session_mode};
}

export async function openDesk(browser,bundle,{role='guest',theme='light',viewport,tab='state',closeSocket=false}) {
    const ctx = await browser.newContext({viewport,colorScheme:theme,isMobile:viewport.width<=900,hasTouch:viewport.width<=900,
        locale:'en-US',timezoneId:'UTC',serviceWorkers:'block'});
    const state = {role,hash:'same-layout',settingRows:[],reads:{},sessions:[],definitions:[],layoutRoles:[],translationReads:0,
        sockets:0,ticks:0,writes:[],external:[],socketWrites:[],errors:[],changeMessages:[]};
    await ctx.addInitScript(({scope,origin,theme,tab,initial})=>{
        if(location.origin!==origin)return;
        Object.defineProperty(navigator,'onLine',{get:()=>true});
        localStorage.setItem('navigation-style','sidebar');
        localStorage.setItem('navigation-rail-collapsed','false');
        localStorage.setItem('gs_theme_preset',theme==='dark'?'default':'light');
        localStorage.setItem(scope,tab);
        if(initial.authenticated)localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,
            updated_at_ms:Date.now(),session:{token:'invented-offline-session',session:initial,remember_me:true}}]}));
    },{scope,origin,theme,tab,initial:session(role)});
    const sockets=new Set();
    await ctx.routeWebSocket('**/*',socket=>{
        const url=new URL(socket.url());
        if(url.host!==new URL(origin).host){state.external.push(url.origin);return socket.close();}
        if(url.pathname==='/_dioxus')return;
        if(url.pathname!=='/ws'){state.socketWrites.push('unexpected socket');return socket.close();}
        state.sockets++;
        socket.onMessage(msg=>{if(!/^(ping|pong)$/i.test(String(msg)))state.socketWrites.push('unexpected message');});
        if(closeSocket)return socket.close({code:1000,reason:'Offline fixture'});
        sockets.add(socket);socket.onClose(()=>sockets.delete(socket));
    });
    const timer=setInterval(()=>{for(const ws of sockets){state.ticks++;ws.send(JSON.stringify({ty:'NetworkTime',data:{timestamp_ms:Date.now()}}));}},250);
    await ctx.route('**/*',async route=>{
        const request=route.request(),url=new URL(request.url()),name=url.pathname;
        if(url.origin!==origin){state.external.push(url.origin);return route.abort();}
        if(!['GET','HEAD'].includes(request.method())){
            if(name==='/api/i18n/translate'&&request.method()==='POST')state.translationReads++;
            else state.writes.push(request.method()+' '+name);
            return route.fulfill({status:405,json:{reason:'Read-only fixture'}});
        }
        if(name.startsWith('/api/')){
            state.reads[name]=(state.reads[name]||0)+1;
            if(name==='/api/auth/session'){
                const stored=Boolean(request.headers().authorization);
                const status=state.role==='expired'&&stored?401:200;
                state.sessions.push({role:state.role,status,stored});
                return route.fulfill({status,json:status===200?session(state.role):{reason:'Sample session expired.'}});
            }
            if(name==='/api/definitions/version'){state.definitions.push(state.hash);return route.fulfill({json:{layout:state.hash,diagrams:'same-diagrams'}});}
            if(name==='/api/layout')state.layoutRoles.push(state.role);
            const view=session(state.role);
            if(name==='/api/checklists')return view.permissions.view_data&&!view.anonymous?route.fulfill({json:checklist}):
                route.fulfill({status:403,json:{reason:'Sign in to view these checklists.'}});
            const data = {...responses,'/api/recordings':[clip],'/api/recordings/desk-clip/replay/context':replay,
                '/api/recordings/desk-clip/replay/samples':{rows:[],seeds:[]},'/api/stream/raw/catalog':{streams:[]},'/api/station/simulator':{provider:'station'},
                '/api/station/settings/access':{version:1,settings:state.settingRows},'/api/checklists/sync':{enabled:false,ready:true},
                '/api/network_time':{timestamp_ms:1600000000000}};
            return route.fulfill({json:data[name]??[]});
        }
        const file=path.resolve(bundle,['/','/dashboard','/login'].includes(name)?'index.html':name.slice(1));
        assert(file.startsWith(bundle+path.sep));
        try{return await route.fulfill({body:await fs.readFile(file),contentType:mime[path.extname(file)]||'application/octet-stream'});}
        catch(error){if(error.code!=='ENOENT')throw error;return route.fulfill({status:404});}
    });
    const page=await ctx.newPage();page.setDefaultTimeout(8000);
    page.on('pageerror',e=>state.errors.push(e.message));page.on('console',m=>{if(/station.{0,8}layout changed/i.test(m.text()))state.changeMessages.push(m.text());});
    try{
        await page.goto(origin+'/dashboard');
        if(role==='required')await page.getByRole('heading',{name:/sign in required/i}).waitFor();
        else{await page.locator('.gs26-dashboard-shell').waitFor();await page.locator('#gs26-sidebar-navigation').waitFor({state:'attached'});}
        return {page,state,notify:frame=>{for(const socket of sockets)socket.send(JSON.stringify(frame));},close:async()=>{clearInterval(timer);await ctx.close();}};
    }catch(e){clearInterval(timer);await ctx.close();throw e;}
}
