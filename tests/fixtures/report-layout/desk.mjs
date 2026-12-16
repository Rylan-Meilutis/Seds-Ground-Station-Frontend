// The native fixture adapter can serve the same route catalogue on isolated loopback.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import {createHash} from 'node:crypto';
const read = async name => fs.readFile(new URL(name, import.meta.url));
const caseBytes=await read('cases.json'), responseBytes=await read('responses.json');
export const cases=JSON.parse(caseBytes), responses=JSON.parse(responseBytes);
export const digests=Object.fromEntries([['cases',caseBytes],['responses',responseBytes]].map(([name,b])=>[name,createHash('sha256').update(b).digest('hex')]));
const origin='http://127.0.0.1:43718';
const types={'.html':'text/html','.js':'text/javascript','.css':'text/css','.wasm':'application/wasm','.svg':'image/svg+xml','.png':'image/png','.woff2':'font/woff2','.ico':'image/x-icon','.webp':'image/webp'};
export async function openReports(browser,bundle,theme,options={}) {
    const ctx=await browser.newContext({colorScheme:theme,locale:'en-US',timezoneId:'UTC',serviceWorkers:'block',viewport:{width:1280,height:800}});
    const log={reads:{},socketOpened:0,socketClosed:0,ticks:0,uncataloguedReads:[],blockedTranslations:0,foreign:[],writes:[],socketWrites:[],errors:[]};
    const gates=new Map(),timers=new Map();
    const started=Date.now();
    let confirmSocket;
    const socketReady=new Promise(resolve=>{confirmSocket=resolve;});
    const overrides=new Map(Object.entries(options.responses||{}));
    await ctx.addInitScript(({theme,viewer,origin})=>{
        if(location.origin!==origin)return;
        Object.defineProperty(navigator,'onLine',{get:()=>true});
        localStorage.setItem('navigation-style','sidebar');localStorage.setItem('gs_theme_preset',theme==='light'?'light':'default');
        localStorage.setItem('auth_session_v1', JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'synthetic-archive-reader',session:viewer,remember_me:true}}]}));
    },{theme,viewer:(overrides.get('/api/auth/session') || responses['/api/auth/session']).body,origin});
    await ctx.routeWebSocket('**/*', ws=>{
        const url=new URL(ws.url());
        if(url.host!==new URL(origin).host){log.foreign.push(url.origin);return ws.close();}
        if(url.pathname==='/_dioxus')return;
        if(url.pathname!=='/ws'){log.socketWrites.push(url.pathname);return ws.close();}
        ws.onMessage(msg=>{if(!/^(ping|pong)$/i.test(String(msg)))log.socketWrites.push('unexpected message');});
        log.socketOpened++;let ticks=0;
        const timer=setInterval(()=>{
            ws.send(JSON.stringify({ty:'NetworkTime',data:{timestamp_ms:cases.stationUtcMs+Date.now()-started}}));
            log.ticks++;if(++ticks===3)confirmSocket();
        },500);
        timers.set(timer,ws);ws.onClose(()=>{log.socketClosed++;clearInterval(timer);timers.delete(timer);});
    });
    await ctx.route('**/*',async route=>{
        const req=route.request(),url=new URL(req.url()),name=url.pathname;
        if(url.origin!==origin){log.foreign.push(url.origin);return route.abort();}
        if(url.search.includes('synthetic-archive-reader')){log.errors.push('Fixture credential in URL');return route.abort();}
        if(req.method()!=='GET' && req.method()!=='HEAD'){
            if(req.method()==='POST' && name==='/api/i18n/translate') log.blockedTranslations++;
            else log.writes.push(req.method()+' '+name);
            return route.fulfill({status:405,json:{reason:'Read-only fixture.'}});
        }
        if(name.startsWith('/api/')){
            log.reads[name]=(log.reads[name]||0)+1;
            if(/^\/api\/recordings\/[^/]+\/replay\/export$/.test(name)){
                log.errors.push('Unexpected replay export request');
                return route.fulfill({status:405,json:{reason:'Read-only format selection.'}});
            }
            const gate=gates.get(name);if(gate)await gate.promise;
            const response=overrides.get(name) || responses[name];
            if(!response&&!log.uncataloguedReads.includes(name))log.uncataloguedReads.push(name);
            if(name==='/api/recordings/report'){
                const query=JSON.parse(url.searchParams.get('request'));
                if(query?.format!=='preview'){log.writes.push('unexpected export format');return route.fulfill({status:405});}
            }
            return route.fulfill({status:response?.status??200,json:response?.body??[]});
        }
        const file=path.resolve(bundle,['/','/dashboard'].includes(name)?'index.html':name.slice(1));
        assert(file.startsWith(bundle+path.sep));
        try{return await route.fulfill({body:await fs.readFile(file),contentType:types[path.extname(file)]||'application/octet-stream'});}
        catch(error){if(error.code!=='ENOENT')throw error;return route.fulfill({status:404});}
    });
    const page=await ctx.newPage();page.setDefaultTimeout(9000);
    page.on('pageerror',e=>log.errors.push(e.message));
    async function tab(id) {
        await page.setViewportSize({width:1280,height:800});
        const name={'data-export':'Data Export','flight-review':'Motor & flight'}[id];
        assert(name,'Unsupported page');
        await page.getByRole('navigation',{name:'Mission navigation'}).getByRole('link',{name,exact:true}).click();
        const selector='[data-workspace-pane="primary"][data-workspace-tab="'+id+'"]';
        await page.locator(selector).getByRole('heading',{name,exact:true}).waitFor();
        return selector;
    }
    try{await page.goto(origin+'/dashboard');await page.getByRole('navigation',{name:'Mission navigation'}).waitFor();
        await Promise.race([socketReady,new Promise((_,reject)=>{const deadline=setTimeout(()=>reject(Error('Fixture socket failed to open')),12000);deadline.unref();})]);}
    catch(e){await ctx.close();throw e;}
    return {page,log,tab,
        sessionChanged(){
            assert.equal(timers.size,1,'Expected one open session');
            for(const ws of timers.values())ws.send(JSON.stringify({ty:'SessionChanged'}));
        },
        hold(name) {let release;const promise=new Promise(resolve=>{release=resolve;});gates.set(name,{promise,release});return ()=>{gates.delete(name);release();};},
        async close(){for(const g of gates.values())g.release();for(const t of timers.keys())clearInterval(t);await ctx.close();}
    };
}
