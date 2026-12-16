// Publication and its journal on the actual Stream Manager page, with an isolated station.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import {origin, browser, server, session} from './lib/stream-manager-host.mjs';
import {large} from './lib/phone-width.mjs';

const output=process.env.GS_UI_ARTIFACTS;
const before=process.env.MAIN_STREAM_BASELINE==='1';
if(output) await fs.mkdir(output,{recursive:true});
const dimensions=output?[[320,800],[375,812],[430,932],[1280,800]]:[[430,932]];
const themes=output?['light','dark']:['light'];
const control='/api/studio/main-stream';
let pictures=0;

async function exercise(theme) {
    const context=await browser.newContext({viewport:{width:1280,height:800},colorScheme:theme,timezoneId:'UTC',serviceWorkers:'block'});
    const writes=[],unexpected=[],journal=[];
    const manager={...session,username:'Desk producer',roles:['stream_master']};
    let snapshot={live:false,revision:0,instance_id:'desk-session',last_change:null};
    let refuse=false, deny=false, mediaGrant=true;
    const queued=[];
    let hold=false;
    await context.addInitScript(({origin,manager,theme})=>{
        localStorage.setItem('navigation-style','tabs');
        localStorage.setItem('gs_theme_preset',theme==='light'?'light':'default');
        localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session:manager,remember_me:true}}]}));
        Object.defineProperty(navigator,'onLine',{get:()=>true,configurable:true});
    },{origin,manager,theme});
    await context.route('**/*',async route=>{
        const req=route.request(),url=new URL(req.url());
        if(url.origin!==origin) return route.abort();
        if(url.pathname==='/api/auth/session') return route.fulfill({json:manager});
        if(url.pathname==='/api/live_streams') return route.fulfill({json:{title:'Desk studio',can_manage_stream:mediaGrant,can_preview_live:false,program_url:'',streams:[],stats:[],broadcast:{label:'Desk studio',layout:'hero',delay_seconds:3}}});
        if(url.pathname==='/api/studio') return route.fulfill({json:{revision:0,scenes:[],layouts:[],sources:[]}});
        if(url.pathname===control+'/history') return route.fulfill({json:journal});
        if(url.pathname===control) {
            if(req.method()==='GET') return route.fulfill(deny?{status:403,json:{reason:'Stream-manager access required'}}:{json:snapshot});
            if(req.method()==='POST') {
                const body=req.postDataJSON();
                writes.push(body);
                if(refuse) return route.fulfill({status:409,json:{reason:'Programme changed. Refresh before trying again.'}});
                assert.deepEqual(body,{live:!snapshot.live,expected_instance:snapshot.instance_id,expected_revision:snapshot.revision});
                if(hold) await new Promise(resolve=>queued.push(resolve));
                const change={live:body.live,revision:snapshot.revision+1,by:'Desk producer',at_ms:1700000000000+1000*snapshot.revision};
                journal.unshift(change);
                snapshot={...snapshot,revision:change.revision,live:body.live,last_change:change};
                return route.fulfill({json:snapshot});
            }
        }
        if(!['GET','HEAD'].includes(req.method())&&url.pathname!=='/api/i18n/translate') {
            unexpected.push(req.method()+' '+url.pathname);
            return route.fulfill({status:405});
        }
        return route.continue();
    });
    const page=await context.newPage();
    page.setDefaultTimeout(14000);
    try {
        await page.goto(origin);
        await page.getByRole('button',{name:/Choose tab/}).click();
        await page.getByRole('button',{name:'Stream Manager',exact:true}).click();
        const header=page.locator('.gs26-program-header').getByText('Stream Manager',{exact:true});
        await header.waitFor();
        const panel=page.locator('[data-main-stream]');
        const button=name=>panel.getByRole('button',{name,exact:true});
        async function capture(state,element=panel){
            if(!output) return;
            const selector=before?'.gs26-program-header':'[data-main-stream]';
            for(const [width,height] of dimensions){
                await page.setViewportSize({width,height});
                for(const scale of [1,2]){
                    if(scale===2) await large(page,selector,true,2);
                    await element.evaluate(e=>e.scrollIntoView({block:'center',behavior:'instant'}));
                    await page.evaluate(()=>document.fonts.ready);
                    assert.ok(await element.evaluate(e=>e.scrollWidth<=e.clientWidth+1),state+' fits '+width);
                    await page.screenshot({path:path.join(output,[state,theme,width,scale+'x'].join('-')+'.png'),animations:'disabled'});
                    pictures++;
                    if(scale===2) await large(page,selector,false);
                }
            }
        }
        if(before) {
            await capture('before',header.locator('..'));
            assert.equal(await panel.count(),0,'baseline lacks main publication control');
            return;
        }
        await panel.getByText('Stopped',{exact:true}).waitFor();
        assert.equal(writes.length,0);
        await capture('stopped');
        await button('Start main stream').click();
        const confirm=panel.getByRole('alertdialog');
        await confirm.getByRole('button',{name:'Cancel'}).waitFor();
        await capture('confirmation');
        await button('Cancel').click();
        assert.equal(writes.length,0);
        await button('Start main stream').click();
        hold=true;
        await confirm.getByRole('button',{name:'Start main stream'}).click();
        await page.waitForFunction(()=>document.querySelector('[data-main-stream] button:disabled'));
        await panel.getByText('Waiting for the station…',{exact:true}).waitFor();
        assert.equal(writes.length,1);
        hold=false;
        for(const release of queued.splice(0)) release();
        await panel.getByText('Live',{exact:true}).waitFor();
        await panel.getByText(/Started by Desk producer/).waitFor();
        await capture('live');
        await button('Stop main stream').click();
        await confirm.getByRole('button',{name:'Stop main stream'}).click();
        await panel.getByText(/Stopped by Desk producer/).waitFor();
        assert.equal(writes.length,2);
        await button('Stream history').click();
        const log=panel.getByRole('list',{name:'Stream history'});
        await log.getByText(/Started by Desk producer/).waitFor();
        const rows=await log.getByRole('listitem').allInnerTexts();
        assert.equal(rows.length,2);
        assert.match(rows[0],/Stopped by Desk producer/);
        assert.match(rows[1],/Started by Desk producer/);
        await capture('history');
        const publishedBeforeReload=writes.length;
        const reloaded=await page.reload();
        assert.ok(reloaded?.ok(),'the manager reload returns the app');
        await header.waitFor();
        await log.getByText(/Started by Desk producer/).waitFor();
        assert.equal(await button('Hide stream history').getAttribute('aria-expanded'),'true');
        assert.equal(writes.length,publishedBeforeReload,'restoring the journal sends no publication change');
        await button('Hide stream history').click();
        refuse=true;
        await button('Start main stream').click();
        await confirm.getByRole('button',{name:'Start main stream'}).click();
        await panel.getByRole('alert').getByText('The station did not confirm the change.').waitFor();
        await button('About Station response').click();
        const response=panel.getByRole('dialog',{name:'Station response'});
        await response.getByText('Programme changed. Refresh before trying again.').waitFor();
        await response.getByRole('button',{name:'Close',exact:true}).click();
        await capture('refused');
        assert.equal(snapshot.live,false);
        deny=true;
        await panel.getByText('Main stream status unavailable.').waitFor();
        assert.equal(await button('Start main stream').count(),0);
        await capture('denied');
        mediaGrant=false;
        await page.getByText('Stream-management permission is required to use these controls.').waitFor();
        assert.equal(await panel.count(),0);
        assert.deepEqual(writes.map(r=>r.live),[true,false,true]);
        assert.deepEqual(unexpected,[]);
    } finally {for(const release of queued.splice(0))release();await context.close();}
}
try {
    for(const theme of themes) await exercise(theme);
    if(before) throw new Error('Baseline has no main publication control in Stream Manager');
    console.log('Passed startup without a write, cancel, held single submit, authorised start/stop, ordered history, conflict and grant loss. '+pictures+' manager screenshots.');
} finally {await browser.close();await new Promise(resolve=>server.close(resolve));}
