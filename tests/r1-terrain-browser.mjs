// Synthetic saved fixes and one invented rectangular footprint. The closed peer
// serves only the compiled app and its bundled modules, with no map tile server.
import assert from 'node:assert/strict';
import path from 'node:path';
import {desk} from './fixtures/replay-workspace/peer.mjs';
import {first,localDocument} from './fixtures/replay-workspace/archive.mjs';
import {heights,waitFor} from './fixtures/replay-workspace/screens.mjs';
import {large} from './lib/phone-width.mjs';

const width=Number(process.env.GS_REPLAY_WIDTH||430);
const theme=process.env.GS_REPLAY_THEME||'light';
assert.ok(heights[width]&&['light','dark'].includes(theme));
const {chromium}=await import(process.env.PLAYWRIGHT_MODULE||'playwright');
const browser=await chromium.launch({headless:true,executablePath:process.env.CHROME_BINARY,
    args:['--use-angle=swiftshader','--enable-unsafe-swiftshader']});

const z=15,x=17500,y=15400,n=2**z;
const longitude=(x+.5)/n*360-180;
const latitude=Math.atan(Math.sinh(Math.PI*(1-2*(y+.5)/n)))*180/Math.PI;
const points=[0,1000,8000,12000].map((offset,i)=>({timestamp_ms:first.start_ms+offset,
    latitude:latitude+i*.0001,longitude,altitude_m:3+i,break_before:i===2,
    ...(i<2?{velocity_ned:i===0?[0,0,0]:[3,4,0]}:{})}));
const trajectory={points,events:[]};
function varint(value) {
    const result=[];
    while(value>=128){result.push(value%128+128);value=Math.floor(value/128);}
    result.push(value);return result;
}
// GSB1: a rectangle near the centre of an invented tile.
const ring=[1,65,0,4,4096,4096,140,0,0,140,139,0];
const geometry=Buffer.concat([Buffer.from('GSB1'),Buffer.from(ring.flatMap(varint))]);
const buildings={available:true,format:'gs26.buildings',version:1,encoding:'gs26-bldg-v1-base64',
    tile_zoom:z,extent:4096,tiles:[{x,y,data:geometry.toString('base64')}],attribution:'Invented rectangle'};
const heightsBytes=Buffer.alloc(9*9*2);
for(let i=0;i<81;i++)heightsBytes.writeUInt16LE((i%9)+(i%3),i*2);
const terrain={available:true,format:'gs26.heightmap',version:1,encoding:'u16le-base64',size:9,
    lat_deg:latitude,lon_deg:longitude,extent_m:12000,base_m:0,scale_m:.5,
    values:heightsBytes.toString('base64'),attribution:'Invented grid'};

async function raster(page) {
    const png=await page.evaluate(()=>{
        const c=document.createElement('canvas');c.width=32;c.height=32;
        const g=c.getContext('2d');g.fillStyle='#82a958';g.fillRect(0,0,32,32);
        g.fillStyle='#416435';g.fillRect(0,0,16,16);g.fillRect(16,16,16,16);
        return c.toDataURL('image/png').split(',')[1];
    });
    const tiles={};
    for(let zoom=0;zoom<=19;zoom++){
        const scale=2**(zoom-z);
        tiles[[zoom,Math.floor((x+.5)*scale),Math.floor((y+.5)*scale)].join('/')]=png;
    }
    return tiles;
}

async function chooseMap(page,pane=1) {
    const button=page.getByRole('button',{name:'Choose view for pane '+pane,exact:true});
    await button.click();
    const dialog=page.getByRole('dialog',{name:'Choose view'});
    await dialog.getByLabel('View',{exact:true}).selectOption({label:'3D flight'});
    await dialog.getByRole('button',{name:'Use view',exact:true}).click();
    return page.locator('[data-replay-pane]').filter({has:button}).locator('[data-r1-terrain]');
}

async function checkLayout(page,holder){
    const selector='[data-replay-pane]:has([data-r1-terrain])';
    const follow=holder.locator('[data-terrain-follow]');
    const fontSize=()=>follow.evaluate(el=>parseFloat(getComputedStyle(el).fontSize));
    const normal=await fontSize();
    for(const factor of [1,2]){
        try{
            if(factor===2)await large(page,selector,true,2);
            await page.evaluate(()=>new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(done))));
            assert.ok(Math.abs(await fontSize()/normal-factor)<.015,'Measured Follow caption scale');
            const geometry=await holder.evaluate(pane=>{
                const rect=el=>el.getBoundingClientRect();
                const paneBox=rect(pane),frame=rect(pane.querySelector('[data-terrain-frame]'));
                const follow=rect(pane.querySelector('[data-terrain-follow]'));
                const chooser=rect(pane.querySelector('.gs-section-header'));
                const credits=rect(pane.querySelector('[data-terrain-credits]'));
                const chips=[...pane.querySelectorAll('[data-terrain-chip]')].filter(e=>!e.hidden).map(rect);
                return {sameRow:Math.min(follow.bottom,chooser.bottom)>Math.max(follow.top,chooser.top) && chooser.right<=follow.left+1,
                    frameFits:frame.width>0 && frame.height>0 && frame.top>=Math.max(follow.bottom,chooser.bottom)-1 &&
                        frame.bottom<=paneBox.bottom+1 && frame.bottom<=credits.top+1,
                    chipsFit:chips.length===3 && chips.every(c=>c.top>=frame.top-1 && c.bottom<=frame.bottom+1 && c.left>=frame.left-1 && c.right<=frame.right+1),
                    creditFits:credits.bottom<=paneBox.bottom+1 && credits.right<=paneBox.right+1};
            });
            assert.deepEqual(geometry,{sameRow:true,frameFits:true,chipsFit:true,creditFits:true},'Map, controls and attribution fit at '+factor+'×');
            if(process.env.GS_UI_ARTIFACTS)await holder.screenshot({path:path.join(process.env.GS_UI_ARTIFACTS,['saved-terrain',theme,width,factor+'x'].join('-')+'.png')});
        }finally{if(factor===2)await large(page,selector,false);}
    }
}

let peer;
try {
    peer=await desk(browser,{width,height:heights[width],theme});
    const page=peer.page;
    await page.addInitScript(()=>localStorage.setItem('gs_map_distance_units','metric'));
    await peer.open(first.id);
    await page.locator('[data-r1-scrubber]').waitFor();
    const tiles=await raster(page);
    const missedTiles=peer.state.cacheMisses;
    async function openFile(name,extras) {
        if(!await page.locator('[data-replay-file]').count())await page.locator('[data-replay-choose]').click();
        const input=page.locator('[data-replay-file]');
        const file=localDocument(), body=JSON.parse(file.buffer);
        body.recording=name;body.replay_context.recording=name;body.replay_extras={trajectory,...extras};
        file.name=name+'.seds-replay.json';file.buffer=Buffer.from(JSON.stringify(body));
        if(await input.evaluate(e=>e.matches('input[type=file]')))await input.setInputFiles(file);
        else{
            const next=page.waitForEvent('filechooser');await input.click();
            await(await next).setFiles(file);
        }
        await waitFor(async()=>await page.locator('[data-replay-workspace]').getAttribute('data-recording')===name,
            'The workspace selected the new local file');
        const map=await chooseMap(page);
        await map.waitFor();
        await waitFor(async()=>Number(await map.getAttribute('data-recorded-fix'))===first.start_ms,
            'The pane drew the first saved fix from this file');
        return map;
    }
    const start=peer.state.reads.length;
    for(const [name,extras] of [
        ['no-cache',{}],['no-buildings',{terrain,terrain_tiles:tiles}],
        ['empty-buildings',{terrain,terrain_tiles:tiles,buildings:{...buildings,tiles:[]}}],
        ['no-raster',{terrain,buildings}]]){
        const map=await openFile(name,extras);
        await waitFor(async()=>await map.getAttribute('data-scenery-state')==='unavailable','Finished examining '+name);
        assert.equal(await map.getAttribute('data-terrain-mode'),'wireframe');
        await map.getByText('Map unavailable. Showing recorded track.',{exact:true}).waitFor();
        assert.equal(await map.locator('canvas:visible').count(),1);
        assert.equal(await map.locator('[data-terrain-credits]').isVisible(),false);
    }
    const map=await openFile('complete-scenery',{terrain,buildings,terrain_tiles:tiles});
    await waitFor(async()=>await map.getAttribute('data-scenery-state')==='ready','Actual DEM, raster and footprint rendered',20000);
    assert.equal(await map.getAttribute('data-terrain-mode'),'cached');
    assert.equal(await map.locator('canvas:visible').count(),1);
    await map.getByRole('note',{name:'Map attribution',exact:true}).waitFor({state:'visible'});
    assert.match(await map.locator('[data-terrain-sources]').innerText(),/Invented grid/);
    assert.match(await map.locator('[data-terrain-sources]').innerText(),/Invented rectangle/);
    const holder=page.locator('[data-replay-pane]').filter({has:page.locator('[data-r1-terrain]')}).first();
    const follow=holder.getByRole('button',{name:'Follow',exact:true});
    assert.equal(await follow.getAttribute('aria-pressed'),'false');
    await map.getByText('Altitude 3 m',{exact:true}).waitFor();
    await map.getByText('Speed 0 m/s',{exact:true}).waitFor();
    const surface=map.getByRole('img',{name:'Recorded 3D track'});
    const before=await surface.screenshot();
    await surface.focus();await surface.press('ArrowRight');
    assert.notDeepEqual(await surface.screenshot(),before,'Rotating the rendered scene changes the pixels');
    assert.equal(await map.getAttribute('data-map-cursor'),String(first.start_ms));
    const scrub=page.locator('[data-r1-scrubber]');
    await scrub.press('ArrowRight');
    await map.getByText('Altitude 4 m',{exact:true}).waitFor();
    await map.getByText('Speed 5 m/s',{exact:true}).waitFor();
    const freeCamera=await surface.screenshot();
    await follow.click();assert.equal(await follow.getAttribute('aria-pressed'),'true');
    assert.notDeepEqual(await surface.screenshot(),freeCamera,'Following the second saved fix moves the 3D camera');
    assert.equal(await map.getAttribute('data-map-cursor'),String(first.start_ms+1000),'Follow leaves replay time unchanged');
    await checkLayout(page,holder);
    await scrub.press('ArrowRight');
    await waitFor(async()=>await map.getAttribute('data-map-cursor')===String(first.start_ms+2000),'The external cursor advanced');
    assert.equal(await map.getAttribute('data-recorded-fix'),'','No marker across an explicit recording break');
    assert.equal(await follow.isDisabled(),true);
    for(const key of ['altitude','speed'])assert.equal(await map.locator('[data-terrain-chip="'+key+'"]').isVisible(),false);
    await scrub.press('End');
    await map.getByText('Altitude 6 m',{exact:true}).waitFor();
    assert.equal(await map.locator('[data-terrain-chip="speed"]').isVisible(),false,'Missing recorded velocity stays absent');
    await follow.click();assert.equal(await follow.getAttribute('aria-pressed'),'false');
    await scrub.press('Home');
    await waitFor(async()=>await map.getAttribute('data-recorded-fix')===String(first.start_ms),'The recorded marker rewound');
    // Run the same complete bundle in a webview without WebGL. Count actual image
    // and footprint pixels in its canvas so a wireframe cannot pass on status alone.
    await page.evaluate(()=>{
        const get=HTMLCanvasElement.prototype.getContext;
        HTMLCanvasElement.prototype.getContext=function(kind,...args){
            if(['webgl','webgl2','experimental-webgl'].includes(kind))return null;
            return get.call(this,kind,...args);
        };
    });
    const flat=await openFile('flat-scenery',{terrain,buildings,terrain_tiles:tiles});
    await waitFor(async()=>await flat.getAttribute('data-terrain-mode')==='flat','A device without WebGL drew the geographic 2D map',20000);
    await flat.getByText('Showing the saved map in 2D.',{exact:true}).waitFor();
    const pixels=await flat.locator('canvas:visible').evaluate(c=>{
        const rgba=c.getContext('2d').getImageData(0,0,c.width,c.height).data;
        let raster=0,outline=0;
        const close=(i,r,g,b)=>Math.abs(rgba[i]-r)<=4 && Math.abs(rgba[i+1]-g)<=4 && Math.abs(rgba[i+2]-b)<=4;
        for(let i=0;i<rgba.length;i+=4){
            if(close(i,130,169,88)||close(i,65,100,53))raster++;
            if(close(i,37,43,50))outline++;
        }
        return {raster,outline};
    });
    assert.ok(pixels.raster>100 && pixels.outline>2,'Saved imagery and the synthetic footprint are painted');
    await scrub.press('ArrowRight');
    await flat.getByText('Altitude 4 m',{exact:true}).waitFor();
    const flatSurface=flat.getByRole('img',{name:'Recorded 2D map'}),unlocked=await flatSurface.screenshot();
    await follow.click();
    assert.notDeepEqual(await flatSurface.screenshot(),unlocked,'Following the same saved fix moves the 2D map');
    assert.equal(await flat.getAttribute('data-map-cursor'),String(first.start_ms+1000));
    const distant=points.map((p,i)=>i===points.length-1?{...p,latitude:p.latitude+.5}:p);
    const edge=await openFile('coverage-edge',{terrain,buildings,terrain_tiles:tiles,trajectory:{points:distant}});
    await waitFor(async()=>await edge.getAttribute('data-terrain-mode')==='flat','First fix lies within the saved map',20000);
    await scrub.press('End');
    await waitFor(async()=>await edge.getAttribute('data-terrain-mode')==='wireframe','The last saved fix has no scenery coverage');
    assert.equal(await edge.getAttribute('data-recorded-fix'),String(first.end_ms));
    await scrub.press('Home');
    await waitFor(async()=>await edge.getAttribute('data-terrain-mode')==='flat','Rewinding restores the retained map without another read');
    assert.equal(peer.state.cacheMisses,missedTiles,'The local file never requested raster tiles');
    assert.ok(!peer.state.reads.slice(start).some(p=>/^\/api\/(?:terrain|buildings|recordings\/[^/]+\/replay)/.test(p)),
        'A local file never reads terrain, buildings or recordings from a station');
    await peer.close();
    peer=await desk(browser,{width,height:heights[width],theme});
    const station=peer.page;
    // Seed the real C13 stores while the one saved trajectory reply is held.
    const savedRoute='/api/recordings/'+first.id+'/replay/trajectory';
    await station.route(u=>u.hostname==='127.0.0.1' && u.pathname===savedRoute,async route=>{
        assert.equal(route.request().method(),'GET');
        const ok=await station.evaluate(async({terrain,buildings,tiles})=>{
            const owner=location.origin, version='synthetic-shelf';
            const lat=terrain.lat_deg.toFixed(6),lon=terrain.lon_deg.toFixed(6);
            const centre='lat='+lat+'&lon='+lon;
            const path='/api/terrain/heightmap?'+centre+'&extent_m=12000&size=129';
            const keys=[
                [owner+'||replay-ground-coverage-v1',[{lat:Number(lat),lon:Number(lon),version,path}]],
                [owner+'|'+version+'|'+path,terrain],
                [owner+'|'+version+'|/api/buildings?'+centre+'&radius_m=6000&max_buildings=40000&encoding=gs26-bldg-v2',buildings],
            ];
            for(const [key,value] of keys){
                if(!await window.gs26TerrainReplyCache.put(key,JSON.stringify(value)))return false;
            }
            const provider=owner+'/tiles/{z}/{x}/{y}.jpg';
            for(const [key,encoded] of Object.entries(tiles)){
                const tile=key.split('/').map(Number),target=cachedTileTarget(...tile,provider);
                writeTileMemoryCache(target.cacheName,target.url,Uint8Array.from(atob(encoded),c=>c.charCodeAt(0)).buffer);
            }
            return true;
        },{terrain,buildings,tiles});
        assert.equal(ok,true,'The actual C13 cache accepted the synthetic fixture');
        await route.fulfill({json:{recording:first.id,...trajectory}});
    });
    await peer.open(first.id);
    await station.locator('[data-r1-scrubber]').waitFor();
    const ready=await chooseMap(station);
    await waitFor(async()=>await ready.getAttribute('data-scenery-state')==='ready','Station-owned persistent DEM and cached raster reached the renderer',20000);
    assert.equal(await ready.getAttribute('data-map-recording'),first.id);
    await ready.getByText('Altitude 10 ft',{exact:true}).waitFor();
    await ready.getByText('Speed 0 ft/s',{exact:true}).waitFor();
    assert.equal(peer.state.cacheMisses,0,'An offline R1 station replay made no raster GET');
    assert.ok(!peer.state.reads.some(p=>/^\/api\/(?:terrain|buildings)/.test(p)),'Cached terrain never made an API read');
    console.log('R1 map passed file and station cache reuse, missing imagery/buildings, rotation, gap and rewind at '+width+' px in '+theme+'.');
}finally{
    try{await peer?.close();}
    finally{await browser.close();}
}
