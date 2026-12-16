// The application and chart samples are local. No station or provider receives requests.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';

const origin='http://127.0.0.1:41737';
const mime={'.html':'text/html','.js':'text/javascript','.css':'text/css','.wasm':'application/wasm','.woff2':'font/woff2','.svg':'image/svg+xml','.png':'image/png'};
const profile={label:'Library desk',primary_interlocks:false,action_sections:[],section_labels:[],ground_test:'never',ground_test_settings:[],switch_note:null};
const read=async name=>JSON.parse(await fs.readFile(name,'utf8'));
export async function openDesk(chromium,bundle,theme) {
    const viewer={...await read('docs/api-examples/auth-session.anonymous.json'),username:'Library reader',authenticated:true,
        anonymous:false,roles:[],permissions:{view_data:true,send_commands:false},station_name:'Library desk',
        operating_mode:{mode:'normal',mode_profile:profile}};
    const modes=await read('tests/fixtures/backend-contract/station-modes/snapshot.json');
    modes.modes=[{id:'normal',label:'Library desk',profile}]; modes.options=modes.options.filter(x=>x.id==='normal');
    modes.permissions={can_change:false,can_cancel_transition:false};
    const layout={version:1,branding:{app_name:'Library desk',dashboard_title:'Library desk'},
        main_tabs:['state','data','connection-status'],actions_tab:{actions:[]},state_tab:{states:[]},
        connection_tab:{sections:[{kind:'latency',title:'Desk packet intervals'}]},
        data_tab:{tabs:[{id:'LIBRARY_COPIES',label:'Library copies',channels:['Copies on shelf'],chart:{enabled:true},
            chart_groups:[{title:'Copies on shelf',data_type:'LIBRARY_COPIES',channels:[0]}]}]}};
    const since=Date.now()-15000;
    const rows=Array.from({length:81},(_,i)=>({data_type:'LIBRARY_COPIES',sender_id:'DESK',timestamp_ms:since+i*100,
        received_timestamp_ms:since+i*100,values:[(i%13)+3]}));
    const context=await chromium.newContext({viewport:{width:1280,height:800},colorScheme:theme,hasTouch:true,serviceWorkers:'block',locale:'en-US'});
    const errors=[],writes=[],translations=[],sockets=new Set(),timers=new Set();
    await context.addInitScript(({viewer,origin,theme})=>{
        localStorage.setItem('navigation-style','sidebar');localStorage.setItem('gs_theme_preset',theme==='light'?'light':'default');
        localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),
            session:{token:'library-fixture',session:viewer,remember_me:true}}]}));
    },{viewer,origin,theme});
    await context.routeWebSocket('**/*',s=>{
        if(new URL(s.url()).pathname!=='/ws'){s.close();return;}
        sockets.add(s);
        s.onMessage(data=>{if(JSON.parse(String(data))?.cmd) writes.push('socket command');});
        const timer=setInterval(()=>{s.send(JSON.stringify({ty:'NetworkTime',data:{timestamp_ms:Date.now()}}));},500);
        timers.add(timer);s.onClose(()=>{sockets.delete(s);clearInterval(timer);});
    });
    await context.route('**/*',async route=>{
        const req=route.request(),url=new URL(req.url());
        if(url.origin!==origin)return route.abort();
        if(url.pathname.startsWith('/api/')) {
            // The normal dashboard looks up display strings with a read-only POST.
            if(req.method()==='POST' && url.pathname==='/api/i18n/translate') {
                const body=req.postDataJSON();
                assert.deepEqual(Object.keys(body).sort(),['target_lang','texts']);
                assert.equal(typeof body.target_lang,'string');
                assert.ok(Array.isArray(body.texts) && body.texts.every(text=>typeof text==='string'));
                translations.push(body.texts.length);
                return route.fulfill({json:{lang:body.target_lang,translations:Object.fromEntries(body.texts.map(text=>[text,text]))}});
            }
            if(req.method()!=='GET' && req.method()!=='HEAD') {writes.push(req.method()+' '+url.pathname);return route.fulfill({status:405,body:'Read-only library history'});}
            const replies={'/api/auth/session':viewer,'/api/layout':layout,'/api/station-modes':modes,'/api/recent':rows,
                '/api/network_time':{timestamp_ms:Date.now()},'/api/alerts':[]};
            return route.fulfill({json:replies[url.pathname]??[]});
        }
        const file=path.resolve(bundle,url.pathname==='/dashboard'?'index.html':url.pathname.slice(1));
        assert.ok(file.startsWith(bundle+path.sep));
        try{return route.fulfill({body:await fs.readFile(file),contentType:mime[path.extname(file)]??'application/octet-stream'});}
        catch(error){if(error.code!=='ENOENT')throw error;return route.fulfill({status:404,body:'File unavailable'});}
    });
    const page=await context.newPage();page.setDefaultTimeout(12000);page.on('pageerror',e=>errors.push(e.message));
    await page.goto(origin+'/dashboard');
    await page.getByRole('navigation',{name:'Mission navigation'}).waitFor();
    async function tab(name) {
        const link=page.getByRole('link',{name,exact:true}).first();
        if(!await link.isVisible())await page.getByRole('button',{name:'Show navigation sidebar',exact:true}).click();
        await link.click();
    }
    const send=(ty,data)=>{for(const s of sockets)s.send(JSON.stringify({ty,data}));};
    return {page,errors,writes,translations,tab,
        samples() {
            let index=0;
            const sample=()=>{
                const now=Date.now();
                const values=[4,7,9,11,7,5,3,6];
                send('Telemetry',{data_type:'LIBRARY_COPIES',sender_id:'DESK',timestamp_ms:now,
                    received_timestamp_ms:now,values:[values[index++%values.length]]});
            };
            // Keep the actual short-history window populated while the viewport matrix runs.
            sample();const id=setInterval(sample,100);timers.add(id);
        },
        async intervals() {
            for(const offset of [0,100,200,300,400,2500,2600,2700,5100,5200]) {
                send('BoardStatus',{boards:[{board:'DESK',board_label:'Library desk',sender_id:'DESK',seen:true,
                    packet_count:1,last_seen_ms:since+offset,age_ms:0}]});await page.waitForTimeout(115);
            }
        },
        async close(){for(const timer of timers)clearInterval(timer);await context.close();}
    };
}
