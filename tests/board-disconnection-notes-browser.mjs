// All responses and outage identities come from this in-memory fictitious station.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import {auditText} from './lib/text-audit.mjs';
const {chromium} = await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const root=path.resolve(process.env.GS_UI_BUNDLE || 'target/dx/groundstation_frontend/debug/web/public');
const shots=process.env.GS_UI_ARTIFACTS, origin='http://127.0.0.1:43210', endpoint='/api/alerts/disconnections';
const session={...JSON.parse(await fs.readFile('docs/api-examples/auth-session.anonymous.json')),authenticated:true,anonymous:false,
    username:'reader',roles:[],permissions:{view_data:true,send_commands:false}};
const layout=JSON.parse(await fs.readFile('docs/api-examples/layout.full.json'));
const mime={'.html':'text/html','.js':'text/javascript','.wasm':'application/wasm','.css':'text/css','.svg':'image/svg+xml','.png':'image/png'};
const card='section[aria-label="Disconnected boards"]';
const makeRow=(occurrence_id,source)=>({authority:'example',occurrence_id,source,label:'Sample board',raised_at_ms:1700000000000,message:'Sample link unavailable.',connected:false,acknowledgement:null});
const original=makeRow('first','sample-a'), other={...makeRow('second','sample-b'), raised_at_ms:1700000060000};
const stamp={acknowledged_by:'Example user',acknowledged_at_ms:1700000123456};
async function run(browser,width,height,theme,scale) {
    const context=await browser.newContext({viewport:{width,height},serviceWorkers:'block',colorScheme:theme==='light'?'light':'dark'});
    const page=await context.newPage(),writes=[],foreign=[],wsWrites=[],exceptions=[];
    const sockets=new Set();
    let body={boards:[],can_acknowledge:false},status=200,error,html=false,postStatus=200,reason,held,reads=0,closed=false,checks=0,failAfterPost=false;
    let release=()=>{};
    function hold(){held=new Promise(resolve=>{release=()=>{held=undefined;resolve();};});}
    hold();
    page.setDefaultTimeout(8000);
    page.on('pageerror',err=>exceptions.push(err.message));
    await context.addInitScript(({session,origin,theme})=>{
        localStorage.setItem('gs_theme_preset',theme);
        localStorage.setItem('navigation-style','tabs');
        localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'fixture',session,remember_me:true}}]}));
    },{session,origin,theme});
    await context.routeWebSocket('**/*',socket=>{
        if(new URL(socket.url()).origin.replace(/^ws/,'http')!==origin){foreign.push(socket.url());return socket.close();}
        if(new URL(socket.url()).pathname!=='/ws')return;
        if(closed)return socket.close();
        sockets.add(socket);
        socket.onMessage(msg=>wsWrites.push(String(msg)));
        socket.onClose(()=>sockets.delete(socket));
        socket.send(JSON.stringify({ty:'NetworkTime',data:{timestamp_ms:Date.now()}}));
    });
    await context.route('**/*',async route=>{
        const req=route.request(),url=new URL(req.url()),method=req.method();
        if(url.origin!==origin){foreign.push(url.origin);return route.abort();}
        if(url.pathname===endpoint){
            if(method==='GET'){reads++;if(held)await held;return route.fulfill(html?{status:200,contentType:'text/html',body:'<!doctype html><title>Sample station</title>'}:status===200?{json:body}:{status,json:{reason:error}});}
            if(method==='POST'){
                const payload=req.postDataJSON();writes.push(payload);
                assert.deepEqual(Object.keys(payload).sort(),['authority','confirm','occurrence_id']);
                assert.equal(payload.confirm,true);
                if(postStatus!==200)return route.fulfill({status:postStatus,json:{code:'test',reason}});
                const row=body.boards.find(row=>row.authority===payload.authority&&row.occurrence_id===payload.occurrence_id);
                assert(row);row.acknowledgement=stamp;
                if(failAfterPost){status=503;error='Sample list temporarily unavailable.';failAfterPost=false;}
                return route.fulfill({json:{authority:row.authority,occurrence_id:row.occurrence_id,acknowledgement:stamp,connected:false}});
            }
        }
        if(method==='POST'&&url.pathname==='/api/i18n/translate'){
            const data=req.postDataJSON();
            return route.fulfill({json:{lang:data.target_lang,translations:Object.fromEntries(data.texts.map(t=>[t,t]))}});
        }
        if(method!=='GET'){writes.push(method+' '+url.pathname);return route.fulfill({status:405,body:''});}
        if(url.pathname.startsWith('/api/'))return route.fulfill({json:{'/api/auth/session':session,'/api/layout':layout}[url.pathname]??[]});
        const file=path.resolve(root,['/','/dashboard'].includes(url.pathname)?'index.html':url.pathname.slice(1));
        assert(file.startsWith(root+path.sep));
        try{return await route.fulfill({body:await fs.readFile(file),contentType:mime[path.extname(file)]||'application/octet-stream'});}
        catch(err){if(err.code!=='ENOENT')throw err;return route.fulfill({status:404,body:''});}
    });
    const panel=page.locator(card),refresh=panel.getByRole('button',{name:'Refresh',exact:true});
    const row=panel.getByRole('article'), button=r=>r.getByRole('button',{name:'Acknowledge',exact:true});
    async function check(name,label){
        await panel.getByText(label,{exact:true}).first().waitFor();
        if(scale===2)await panel.evaluate(el=>{
            const originals=[el,...el.querySelectorAll('*')].map(e=>[e,parseFloat(getComputedStyle(e).fontSize)]);
            for(const [e,size] of originals){e.dataset.originalSize=e.style.fontSize;e.style.fontSize=size*2+'px';}
        });
        await panel.getByText(label,{exact:true}).first().scrollIntoViewIfNeeded();
        if(shots){await fs.mkdir(shots,{recursive:true});await page.screenshot({path:path.join(shots,`note-${name}-${width}x${height}-${theme}-${scale*100}.png`)});}
        assert.deepEqual(await page.evaluate(auditText,{root:card}),{walls:[],overlaps:[]},name);
        assert(await panel.evaluate(el=>el.scrollWidth<=el.clientWidth+1),name+' card width');
        assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth+1),name+' page width');
        const heights=await panel.getByRole('button').evaluateAll(nodes=>nodes.map(n=>n.getBoundingClientRect().height));
        assert(heights.every(h=>h>=44),name+' button height');
        if(scale===2)await panel.evaluate(el=>{for(const e of [el,...el.querySelectorAll('[data-original-size]')]){e.style.fontSize=e.dataset.originalSize;delete e.dataset.originalSize;}});
        checks++;
        console.log('Checked',width,height,theme,scale,name);
    }
    try{
        await page.goto(origin+'/dashboard');
        await page.getByRole('button',{name:/Choose tab/}).click();
        await page.locator('#dashboard-tab-picker').getByRole('button',{name:'Connection',exact:true}).click();
        await check('loading','Loading disconnections…');
        release();
        await check('empty','No disconnected boards reported.');
        body={boards:[structuredClone(original),structuredClone(other)],can_acknowledge:false};
        await refresh.click();
        await check('viewer','Only administrators can acknowledge.');
        assert.equal(await row.count(),2);assert.equal(await button(panel).count(),0);
        body.can_acknowledge=true;await refresh.click();
        await button(row.nth(1)).waitFor();await check('admin','Not connected');
        await button(row.nth(1)).click();
        const dialog=panel.getByRole('dialog',{name:'Confirm acknowledgement'});
        await check('confirm','Acknowledge Sample board?');
        assert.equal(await dialog.locator('time').textContent(),await row.nth(1).locator('time').textContent(),'selected outage time');
        assert(await dialog.getByRole('button',{name:'Cancel'}).evaluate(e=>document.activeElement===e));
        await dialog.getByRole('button',{name:'Cancel'}).click();assert.deepEqual(writes,[]);
        await button(row.nth(1)).click();await dialog.getByRole('button',{name:'Record note'}).click();
        await check('acknowledged','Not connected (acknowledged)');
        assert.equal(await row.nth(1).getByText(/Example user/).count(),1);
        assert.equal(await row.nth(0).getByText('Not connected',{exact:true}).count(),1);
        assert.deepEqual(writes,[{authority:'example',occurrence_id:'second',confirm:true}]);
        body.boards.reverse();await refresh.click();await row.first().getByText(/Example user/).waitFor();
        await check('reordered','Not connected (acknowledged)');
        assert.equal(await row.nth(1).getByRole('button',{name:'Acknowledge',exact:true}).count(),1);
        body.boards.reverse();await refresh.click();await row.nth(1).getByText(/Example user/).waitFor();
        for(const [code,msg] of [[409,'This disconnection is no longer active.'],[403,'Administrator access is required.'],[503,'The acknowledgement record is unavailable.']]){
            postStatus=code;reason=msg;
            await button(row.nth(0)).click();await dialog.getByRole('button',{name:'Record note'}).click();
            await check('refused-'+code,msg);
        }
        const count=writes.length;
        await button(row.first()).click();await dialog.waitFor();
        body={boards:[{...original,occurrence_id:'later'}],can_acknowledge:true};
        await refresh.click();await dialog.waitFor({state:'detached'});
        await page.waitForFunction(selector=>document.querySelectorAll(selector+' article').length===1,card);
        await button(row.first()).waitFor();
        await check('new-occurrence','Not connected');
        assert.equal(await panel.getByText('Not connected (acknowledged)').count(),0);
        postStatus=200;failAfterPost=true;
        await button(row.first()).click();await dialog.getByRole('button',{name:'Record note'}).click();
        await panel.getByText('Sample list temporarily unavailable.',{exact:true}).waitFor();
        await check('note-saved-read-failed','Note recorded.');
        assert.deepEqual(writes.at(-1),{authority:'example',occurrence_id:'later',confirm:true});
        body={boards:[{...original,connected:true}],can_acknowledge:true};status=200;
        await refresh.click();await check('inconsistent','Board report unavailable.');
        assert.equal(await button(panel).count(),0);
        status=403;error='Sample view refused.';await refresh.click();await check('forbidden',error);assert.equal(await row.count(),0);
        status=503;error='Sample records unavailable.';await refresh.click();await check('unavailable',error);
        status=404;error='';await refresh.click();await check('older','Disconnection notes unavailable.');
        html=true;await refresh.click();await check('old-shell','No board report received.');
        closed=true;for(const socket of sockets)socket.close();
        await check('disconnected','Station disconnected. Board status unavailable.');
        assert.equal(writes.length,count+1);
        assert.deepEqual(writes,['second','first','first','first','later'].map(occurrence_id=>({
            authority:'example',occurrence_id,confirm:true,
        })), 'only the five user-confirmed accounting requests were sent');
        assert.deepEqual(wsWrites,[]);assert.deepEqual(foreign,[]);assert.deepEqual(exceptions,[]);assert(reads>=7);
        return checks;
    }finally{release();await context.close();}
}
const browser=await chromium.launch({headless:true,executablePath:process.env.CHROME_BINARY||undefined});
try{
    let count=0;for(const [width,height] of [[430,932],[375,812],[320,800],[1280,800]])for(const theme of ['default','light'])for(const scale of [1,2]){
        if(process.env.GS_UI_VARIANT&&process.env.GS_UI_VARIANT!==[width,theme,scale].join('-'))continue;
        count+=await run(browser,width,height,theme,scale);
    }
    assert(count>0);console.log(count+' board outage browser checks passed.');
}finally{await browser.close();}
