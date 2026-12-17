// Public dashboard and provider previews with empty map tiles and a fictional read-only station.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import {archive} from './fixtures/simulator-places/reader.mjs';
import {large} from './lib/phone-width.mjs';
import {auditText} from './lib/text-audit.mjs';

const {chromium}=await import(process.env.PLAYWRIGHT_MODULE||'playwright');
assert.ok(process.env.GS_UI_BUNDLE && process.env.GS_UI_ARTIFACTS);
const bundle=path.resolve(process.env.GS_UI_BUNDLE),out=path.resolve(process.env.GS_UI_ARTIFACTS);
const origin='http://reading-room.invalid',probe='/__fixture__/denied',commandProbe='/__fixture__/commands/denied';
const before=process.env.GS_MAP_LAYERS_BEFORE==='1';
const sizes=new Map([[320,568],[375,812],[430,932],[768,1024],[1280,800]]);
const sheet='[data-map-layers-sheet]',buttons='.gs26-map-view-buttons',preview='[data-sim-map-preview]';
const group=preview+' [role="group"][aria-label="Map layers"]';
const storedView='gs26_map_layer_v1.view_3d';
const always=['buildings','rocket','me','flight_plan','predicted_path','actual_path','landing_area','landing_spot','searched_area'];
const overlays=[...always,'guide','searchers','sim_track','signal_loss'];
const previewIds=['predicted_path','landing_area','landing_spot','preview_distances'];
const layout={version:1,branding:{app_name:'Archive desk',dashboard_title:'Archive desk'},
    main_tabs:['map','simulator'],connection_tab:{sections:[]},actions_tab:{actions:[]},state_tab:{states:[]},data_tab:{tabs:[]}};
const proof={before,frames:[],contexts:[],issues:[]};

async function closedPeer(peer,surface){
    const {page}=peer;
    // A routed socket can disappear with its context without a close frame.
    // Stop its clock even if Chromium never delivers the socket event.
    const clocks=new Set();
    peer.context.once('close',()=>{
        for(const clock of clocks)clearInterval(clock);
        clocks.clear();
    });
    const transport={forcedHttp:0,forcedCommandGet:0,forcedSocket:0,unexpected:[],tiles:0};
    const config={map_title:'Archive map',tracked_asset_label:'Bookmark',default_center_lat:1,default_center_lon:1,
        default_zoom:8,max_native_zoom:12,max_display_zoom:14};
    await page.addInitScript(({surface,origin,storedView})=>{
        if(location.origin!==origin)return;
        localStorage.setItem('gs_map_prefetch_enabled','off');
        if(surface==='main' && !sessionStorage.getItem('map-control-started')){
            // Older devices may already index the former switch.
            localStorage.setItem('gs26_map_layer_v1._ids','view_3d');
            localStorage.setItem(storedView,'0');
            sessionStorage.setItem('map-control-started','1');
        }
        const denied=(_success,error)=>{error?.({code:1,message:'Location unavailable'});return 0;};
        Object.defineProperty(navigator,'geolocation',{value:{getCurrentPosition:denied,watchPosition:denied,clearWatch(){}}});
    },{surface,origin,storedView});
    await page.route('**/*',route=>{
        const r=route.request(),u=new URL(r.url()),method=r.method();
        if(u.origin!==origin){transport.unexpected.push('Foreign HTTP');return route.abort();}
        if((!['GET','HEAD'].includes(method) && !(method==='POST'&&u.pathname==='/api/i18n/translate')) ||
           /(?:^|\/)(?:commands?|dispatch|execute|run_simulation)(?:\/|$)/i.test(u.pathname)){
            if(u.pathname===probe && method==='POST')transport.forcedHttp++;
            else if(u.pathname===commandProbe && method==='GET')transport.forcedCommandGet++;
            else transport.unexpected.push(method+' '+u.pathname);
            return route.fulfill({status:403,body:''});
        }
        if(u.pathname==='/api/layout')return route.fulfill({json:layout});
        if(u.pathname==='/api/map_config')return route.fulfill({json:config});
        if(u.pathname.startsWith('/tiles/')){transport.tiles++;return route.fulfill({status:404,body:''});}
        if(['/api/terrain/status','/api/terrain/heightmap','/api/buildings'].includes(u.pathname))
            return route.fulfill({json:{available:false,tiles:[]}});
        return route.fallback(); // The archive fixture serves only its invented replies and local bundle.
    });
    await page.routeWebSocket('**/*',socket=>{
        const url=new URL(socket.url());
        if(url.host!==new URL(origin).host || !['/ws','/_dioxus',probe].includes(url.pathname)){
            transport.unexpected.push('Foreign or unexpected socket');return socket.close({code:1008});
        }
        if(url.pathname==='/_dioxus')return;
        const interval=url.pathname==='/ws'?setInterval(()=>socket.send(JSON.stringify({
            ty:'NetworkTime',data:{timestamp_ms:Date.now()}
        })),500):undefined;
        if(interval)clocks.add(interval.unref());
        const stop=()=>{clearInterval(interval);clocks.delete(interval);};
        socket.onClose(stop);
        socket.onMessage(message=>{
            if(url.pathname==='/ws' && /^(ping|pong)$/i.test(String(message)))return;
            if(url.pathname===probe && message==='deny-fixture-write')transport.forcedSocket++;
            else transport.unexpected.push('Blocked socket write');
            stop();socket.close({code:1008,reason:'Read-only fixture'});
        });
    });
    return transport;
}

async function verifyDenials(page){
    const result=await page.evaluate(async ({path,commandProbe})=>{
        const http=await fetch(path,{method:'POST',body:'deny-fixture-write'});
        const command=await fetch(commandProbe);
        const socket=await new Promise((resolve,reject)=>{
            const ws=new WebSocket('ws://'+location.host+path);
            const timeout=setTimeout(()=>reject(new Error('Missing mock refusal')),5000);
            ws.onopen=()=>ws.send('deny-fixture-write');
            ws.onclose=e=>{clearTimeout(timeout);resolve(e.code);};
        });
        return [http.status,command.status,socket];
    },{path:probe,commandProbe});
    assert.deepEqual(result,[403,403,1008],'The isolated fixture actively refuses mutations and command paths on both transports');
}

async function openPage(page,surface,width){
    await page.goto(origin+'/dashboard');
    // Wait for WASM and the station layout to load before timing the controls themselves.
    const link=page.getByRole('navigation',{name:'Mission navigation'}).getByRole('link',{
        name:{main:'Map',station:'Simulator',flightforge:'FlightForge'}[surface],exact:true
    });
    if(width<=900){
        const menu=page.getByRole('button',{name:'Show navigation sidebar',exact:true});
        await menu.waitFor({timeout:60000});
        await menu.click();
    }
    await link.waitFor({timeout:60000});
    await link.click();
    await page.locator(surface==='main'?'[data-map-layers-button]':'[data-sim-open-map]').waitFor();
}

async function checkMode(page,mode){
    const target=mode==='3d'?'2d':'3d';
    const control=page.locator(buttons+' button[data-map-view]');
    assert.equal(await control.count(),1);
    await page.waitForFunction(({mode,target})=>{
        const map=document.querySelector('#gs26-map-3d'),control=document.querySelector('button[data-map-view]');
        return map?.dataset.mapView===mode && control?.dataset.mapView===target &&
            (mode==='3d' ? !!window.__gs26Map3dView?.renderer?.domElement?.isConnected && map.clientWidth>0 :
                getComputedStyle(map).display==='none' && document.querySelector('#ground-map')?.clientWidth>0);
    },{mode,target},{timeout:30000});
    assert.equal(await control.getAttribute('aria-label'),'Show the '+target.toUpperCase()+' map');
    return {mode,target:await control.getAttribute('data-map-view'),stored:await page.evaluate(key=>localStorage.getItem(key),storedView)};
}

async function mainRows(page,mode){
    await page.locator('[data-map-layers-button]').click();
    const menu=page.locator(sheet);
    const switches=menu.getByRole('switch');
    await switches.first().waitFor();
    const ids=await switches.evaluateAll(nodes=>nodes.map(n=>n.dataset.mapLayer));
    assert.equal(new Set(ids).size,ids.length);
    for(const id of always)assert.ok(ids.includes(id),'Missing overlay '+id);
    assert.deepEqual(ids.filter(id=>!overlays.includes(id)&&!id.startsWith('station.')),before?['view_3d']:[]);
    assert.equal(await menu.locator('button,input,select').count(),ids.length+1,'Layer switches and the close button');
    assert.equal(await menu.locator('[data-map-layers-close]').count(),1);
    const duplicate=menu.getByRole('switch',{name:'3D view',exact:true});
    assert.equal(await duplicate.count(),before?1:0);
    if(before)assert.equal(await duplicate.isChecked(),mode==='3d');
    return ids;
}

async function run(browser,surface,width,height,theme){
    const peer=await archive(browser,bundle,theme,surface==='flightforge'?'flightforge':'station');
    const {page}=peer;
    const transport=await closedPeer(peer,surface);
    const details={};
    async function capture(state,scope,subject){
        const root=page.locator(scope),target=root.locator(subject);
        await target.waitFor({state:'visible'});
        const font=()=>target.evaluate(e=>parseFloat(getComputedStyle(e).fontSize));
        const normal=await font();
        for(const scale of [1,2]){
            try{
                if(scale===2)await large(page,scope,true,2);
                await target.scrollIntoViewIfNeeded();
                const actualScale=await font()/normal;
                const frame=await target.evaluate(e=>{
                    const r=e.getBoundingClientRect(),hit=document.elementFromPoint(r.left+r.width/2,r.top+r.height/2);
                    const range=document.createRange();range.selectNodeContents(e);
                    const glyphs=[...range.getClientRects()].filter(b=>b.width&&b.height);
                    return {width:r.width,height:r.height,hit:e.contains(hit)||hit?.contains(e),
                        visible:r.left>=-1&&r.right<=innerWidth+1&&r.top>=-1&&r.bottom<=innerHeight+1,
                        textFits:glyphs.length>0&&glyphs.every(b=>b.left>=r.left-1&&b.right<=r.right+1&&b.top>=r.top-1&&b.bottom<=r.bottom+1)};
                });
                if(scope===buttons)assert.ok(frame.width>=44 && frame.height>=44,'Keep the map view touch target');
                const audit=await page.evaluate(auditText,{root:scope});
                const overflow=await root.evaluate(e=>e.scrollWidth-e.clientWidth);
                const issues=[];
                if(Math.abs(actualScale-scale)>.015||!frame.visible||!frame.hit||!frame.textFits)issues.push('Control geometry or text scale');
                if(overflow>1||audit.error||audit.walls.length||audit.overlaps.length)issues.push('Layer panel text or width');
                const filename=[surface,state,theme,width,scale+'x'].join('-')+'.png';
                await page.screenshot({path:path.join(out,filename),animations:'disabled',scale:'css'});
                proof.frames.push({filename,surface,state,width,height,theme,scale,actualScale,frame,audit,overflow,issues});
                for(const issue of issues)proof.issues.push(filename+': '+issue);
            }finally{if(scale===2)await large(page,scope,false);}
        }
    }
    try{
        await page.setViewportSize({width,height});
        await openPage(page,surface,width);
        await verifyDenials(page);
        if(surface==='main'){
            details.initial=await checkMode(page,'2d');
            await capture('controls-2d',buttons,'button[data-map-view]');
            details.rows2d=await mainRows(page,'2d');
            const first='label:has([data-map-layer="'+(before?'view_3d':'buildings')+'"]) > span:not([data-layer-icon])';
            await capture('layers-2d',sheet,first);
            const area=page.locator('[data-map-layer="landing_area"]');
            await area.uncheck();
            assert.equal((await checkMode(page,'2d')).stored,'0');
            await page.locator('[data-map-layers-close]').click();
            await page.getByRole('button',{name:'Show the 3D map',exact:true}).click();
            details.switched=await checkMode(page,'3d');
            assert.equal(details.switched.stored,'1');
            await openPage(page,surface,width); // Reload the dashboard in the same device context.
            details.reloaded3d=await checkMode(page,'3d');
            assert.equal(details.reloaded3d.stored,'1');
            await capture('controls-3d',buttons,'button[data-map-view]');
            details.rows3d=await mainRows(page,'3d');
            assert.equal(await area.isChecked(),false,'The overlay choice survives the 3D transition and reload');
            await capture('layers-3d',sheet,first);
            await page.locator('[data-map-layers-close]').click();
            await page.getByRole('button',{name:'Show the 2D map',exact:true}).click();
            assert.equal((await checkMode(page,'2d')).stored,'0');
            await openPage(page,surface,width);
            details.reloaded2d=await checkMode(page,'2d');
            assert.equal(details.reloaded2d.stored,'0');
        }else{
            await page.locator('[data-sim-open-map]').click();
            const panel=page.locator(preview);
            await panel.getByRole('img',{name:/^Map preview/}).waitFor();
            await panel.locator('[data-preview-layers]').click();
            const rows=page.locator(group).getByRole('switch');
            await rows.first().waitFor();
            details.rows=await rows.evaluateAll(nodes=>nodes.map(n=>n.dataset.previewLayer));
            assert.deepEqual(details.rows,previewIds);
            assert.equal(await page.locator(group).locator('button,input,select').count(),previewIds.length);
            await capture('layers',group,'label:has([data-preview-layer="predicted_path"]) span');
            const area=page.locator(group+' [data-preview-layer="landing_area"]');
            await area.uncheck();
            await openPage(page,surface,width);
            await area.waitFor();
            details.restoredOverlay=await area.isChecked();
            assert.equal(details.restoredOverlay,false,'The archived preview remembers its own overlay switch');
        }
        const {errors,writes,socketWrites,foreign}=peer.findings;
        assert.deepEqual([errors,writes,socketWrites,foreign,transport.unexpected],[[],[],[],[],[]]);
        assert.deepEqual([transport.forcedHttp,transport.forcedCommandGet,transport.forcedSocket],[1,1,1]);
        proof.contexts.push({surface,width,height,theme,transport,details});
    }finally{await peer.context.close();}
}

await fs.mkdir(out,{recursive:true});assert.deepEqual(await fs.readdir(out),[],'Use a new artifact directory');
const browser=await chromium.launch({headless:true,executablePath:process.env.CHROME_BINARY||undefined,
    args:['--enable-unsafe-swiftshader','--use-angle=swiftshader','--ignore-gpu-blocklist','--enable-webgl']});
try{
    const widths=process.env.GS_MAP_LAYERS_WIDTH?[Number(process.env.GS_MAP_LAYERS_WIDTH)]:[...sizes.keys()];
    const themes=process.env.GS_MAP_LAYERS_THEME?[process.env.GS_MAP_LAYERS_THEME]:['light','dark'];
    assert.ok(widths.every(w=>sizes.has(w)) && themes.every(t=>['light','dark'].includes(t)));
    for(const theme of themes)for(const width of widths)for(const surface of ['main','station','flightforge']){
        await run(browser,surface,width,sizes.get(width),theme);
    }
    assert.equal(proof.frames.length,widths.length*themes.length*12);
    assert.deepEqual(proof.issues,[],'Map controls and layer captions fit at both text sizes');
    console.log('PASS '+proof.contexts.length+' map and preview contexts, '+proof.frames.length+' frames');
}finally{
    try{await fs.writeFile(path.join(out,'layers.json'),JSON.stringify(proof,null,2)+'\n');}
    finally{await browser.close();}
}
