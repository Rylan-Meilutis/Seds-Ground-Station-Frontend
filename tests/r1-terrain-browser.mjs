// Synthetic saved fixes and one invented rectangular footprint. The closed peer
// serves only the compiled app and its bundled modules, with no map tile server.
import assert from 'node:assert/strict';
import path from 'node:path';
import {desk} from './fixtures/replay-workspace/peer.mjs';
import {first,second,localDocument} from './fixtures/replay-workspace/archive.mjs';
import {heights,waitFor} from './fixtures/replay-workspace/screens.mjs';
import {large} from './lib/phone-width.mjs';

const width=Number(process.env.GS_REPLAY_WIDTH||430);
const theme=process.env.GS_REPLAY_THEME||'light';
assert.ok(heights[width]&&['light','dark'].includes(theme));
const {chromium}=await import(process.env.PLAYWRIGHT_MODULE||'playwright');
const browser=await chromium.launch({headless:true,executablePath:process.env.CHROME_BINARY,
    args:['--use-angle=swiftshader','--enable-unsafe-swiftshader']});

const z=15,x=17500,y=15400,n=2**z;
const tileLongitude = tileX => (tileX+.5)/n*360-180;
const longitude=tileLongitude(x);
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
// GSB1: a square extending east and south from the first fix at the tile centre.
const footprintSide=70;
const ring=[1,65,0,4,4096,4096,2*footprintSide,0,0,2*footprintSide,2*footprintSide-1,0];
const geometry=Buffer.concat([Buffer.from('GSB1'),Buffer.from(ring.flatMap(varint))]);
const buildings={available:true,format:'gs26.buildings',version:1,encoding:'gs26-bldg-v1-base64',
    tile_zoom:z,extent:4096,tiles:[{x,y,data:geometry.toString('base64')}],attribution:'Invented rectangle'};
const heightsBytes=Buffer.alloc(9*9*2);
for(let i=0;i<81;i++)heightsBytes.writeUInt16LE((i%9)+(i%3),i*2);
const terrain={available:true,format:'gs26.heightmap',version:1,encoding:'u16le-base64',size:9,
    lat_deg:latitude,lon_deg:longitude,extent_m:12000,base_m:0,scale_m:.5,
    values:heightsBytes.toString('base64'),attribution:'Invented grid'};

async function raster(page,tileX=x) {
    const png=await page.evaluate(()=>{
        const c=document.createElement('canvas');c.width=32;c.height=32;
        const g=c.getContext('2d');g.fillStyle='#82a958';g.fillRect(0,0,32,32);
        g.fillStyle='#416435';g.fillRect(0,0,16,16);g.fillRect(16,16,16,16);
        return c.toDataURL('image/png').split(',')[1];
    });
    const tiles={};
    for(let zoom=0;zoom<=19;zoom++){
        const scale=2**(zoom-z);
        tiles[[zoom,Math.floor((tileX+.5)*scale),Math.floor((y+.5)*scale)].join('/')]=png;
    }
    return tiles;
}

// The 2D view opens north-up at the first fix. This short track uses the
// minimum 240 m field of view across the shorter canvas dimension.
function measureFlatMap(canvas,sideFraction) {
    const {width,height}=canvas;
    const rgba=canvas.getContext('2d').getImageData(0,0,width,height).data;
    const close=(i,r,g,b)=>Math.abs(rgba[i]-r)<=4 && Math.abs(rgba[i+1]-g)<=4 && Math.abs(rgba[i+2]-b)<=4;
    const stroke=new Uint8Array(width*height);
    let raster=0,solidInk=0,blendedInk=0;
    for(let i=0;i<rgba.length;i+=4){
        if(rgba[i+3]!==255)continue;
        if(close(i,130,169,88)||close(i,65,100,53))raster++;
        if(close(i,37,43,50)){
            stroke[i/4]=1; solidInk++;
        }else{
            // The 1.3 px dark stroke sits on a 3 px white casing. At a pixel
            // boundary even its darkest sample can be blended with white.
            const coverage=(255-rgba[i+1])/(255-43);
            if(coverage>=.55 && coverage<=1 && close(i,255-218*coverage,rgba[i+1],255-205*coverage)){
                stroke[i/4]=1; blendedInk++;
            }
        }
    }
    const side=Math.min(width,height)*sideFraction;
    const left=width/2,top=height/2;
    const pixelRatio=width/canvas.getBoundingClientRect().width;
    // Skip the position marker at the first corner and the round joins.
    const from=Math.ceil(Math.max(side*.3,5*pixelRatio+1)),to=Math.floor(side*.85);
    function edge(horizontal,fixed){
        let hits=0;
        for(let offset=from;offset<=to;offset++){
            const along=Math.floor((horizontal?left:top)+offset);
            for(let cross=Math.floor(fixed)-1;cross<=Math.floor(fixed)+1;cross++){
                const x=horizontal?along:cross,y=horizontal?cross:along;
                if(stroke[y*width+x]){hits++;break;}
            }
        }
        return hits;
    }
    return {width,height,pixelRatio,raster,solidInk,blendedInk,left,top,side,
        samples:Math.max(0,to-from+1),edges:{top:edge(true,top),right:edge(false,left+side),
            bottom:edge(true,top+side),left:edge(false,left)}};
}

// Runs in the closed station page, using the same stores and readers as the app.
async function seedStationCache({areas,tiles}) {
    const owner=location.origin,version='synthetic-shelf';
    const cache=window.gs26TerrainReplyCache;
    const index=[],entries=[];
    for(const {terrain,buildings} of areas){
        const lat=terrain.lat_deg.toFixed(6),lon=terrain.lon_deg.toFixed(6);
        const centre='lat='+lat+'&lon='+lon;
        const path='/api/terrain/heightmap?'+centre+'&extent_m=12000&size=129';
        index.push({lat:Number(lat),lon:Number(lon),version,path});
        entries.push(['heightmap',owner+'|'+version+'|'+path,terrain],
            ['buildings',owner+'|'+version+'|/api/buildings?'+centre+'&radius_m=6000&max_buildings=40000&encoding=gs26-bldg-v2',buildings]);
    }
    entries.push(['index',owner+'||replay-ground-coverage-v1',index]);
    for(const [label,key,value] of entries){
        const text=JSON.stringify(value);
        if(!await cache.put(key,text) || await cache.get(key)!==text)throw Error('C13 fixture readback failed for '+label);
    }
    const provider=owner+'/tiles/{z}/{x}/{y}.jpg',minZoom=effectiveMinZoom();
    const saved=[],belowMinimum=[];
    for(const [key,encoded] of Object.entries(tiles)){
        const tile=key.split('/').map(Number),zoom=tile[0],target=cachedTileTarget(...tile,provider);
        if(zoom<minZoom){
            if(target!==null)throw Error('C13 accepted a fixture tile below its minimum zoom at '+key);
            belowMinimum.push(zoom);
            continue;
        }
        if(!target)throw Error('C13 rejected supported fixture tile '+key+' (minimum zoom '+minZoom+')');
        writeTileMemoryCache(target.cacheName,target.url,Uint8Array.from(atob(encoded),c=>c.charCodeAt(0)).buffer);
        const [image]=await window.GS26.cachedTileDataUrls([tile],provider);
        if(image!=='data:image/png;base64,'+encoded)throw Error('C13 fixture raster readback failed at '+key);
        saved.push(zoom);
    }
    return {minZoom,saved,belowMinimum};
}

async function expectStationGround(map,at,area) {
    await waitFor(async()=>map.evaluate((el,{at,area})=>{
        if(el.dataset.recordedFix!==String(at) || el.dataset.mapCursor!==String(at))return false;
        const credits=el.querySelector('[data-terrain-credits]');
        if(!area)return el.dataset.sceneryState==='unavailable' && el.dataset.terrainMode==='wireframe' && credits.hidden;
        return el.dataset.sceneryState==='ready' && ['cached','flat'].includes(el.dataset.terrainMode) &&
            !credits.hidden && credits.innerText.includes(area);
    },{at,area}), 'Expected '+(area || 'wireframe without saved scenery')+' at '+at,20000);
}

// Let the next actual raster read finish after a later seek. Wait for its
// containing paint to settle before inspecting which map stayed visible.
function holdNextRaster(root) {
    const pane=root.r1Terrain, tiles=window.GS26;
    const read=tiles.cachedTileDataUrls, paint=pane.paintGround;
    const gate={started:false};
    const blocked=new Promise(release=>{gate.release=release;});
    const settled=new Promise(resolve=>{
        pane.paintGround=async function(...args){
            pane.paintGround=paint;
            try{return await paint.apply(this,args);}finally{resolve();}
        };
    });
    tiles.cachedTileDataUrls=async function(...args){
        tiles.cachedTileDataUrls=read;
        const result=await read.apply(this,args);
        gate.started=true;
        await blocked;
        return result;
    };
    gate.settled=settled;
    window.fixtureHeldRaster=gate;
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
    let original;
    for(const factor of [1,2]){
        try{
            if(factor===2)await large(page,selector,true,2);
            await page.evaluate(()=>new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(done))));
            assert.ok(Math.abs(await fontSize()/normal-factor)<.015,'Measured Follow caption scale');
            const readGeometry=()=>holder.evaluate(pane=>{
                const rect=el=>el.getBoundingClientRect();
                const paneBox=rect(pane),frame=rect(pane.querySelector('[data-terrain-frame]'));
                const follow=rect(pane.querySelector('[data-terrain-follow]'));
                const chooser=rect(pane.querySelector('.gs-section-header'));
                const source=pane.querySelector('[data-terrain-credits]');
                const credits=rect(source), ink=document.createRange();
                ink.selectNodeContents(source);
                // A flex item can shrink below its text. Test the actual last line,
                // including any wrap below the rectangle assigned to the credit.
                const lines=Array.from(ink.getClientRects()).filter(r=>r.width>0 && r.height>0);
                const chips=[...pane.querySelectorAll('[data-terrain-chip]')].filter(e=>!e.hidden).map(rect);
                const peers=[...pane.parentElement.querySelectorAll(':scope > [data-replay-pane], :scope > [data-replay-divider]')]
                    .filter(el=>el!==pane).map(rect);
                const checks={sameRow:Math.min(follow.bottom,chooser.bottom)>Math.max(follow.top,chooser.top) && chooser.right<=follow.left+1,
                    frameFits:frame.width>0 && frame.height>0 && frame.top>=Math.max(follow.bottom,chooser.bottom)-1 &&
                        frame.bottom<=paneBox.bottom+1 && frame.bottom<=credits.top+1,
                    chipsFit:chips.length===3 && chips.every(c=>c.top>=frame.top-1 && c.bottom<=frame.bottom+1 && c.left>=frame.left-1 && c.right<=frame.right+1),
                    creditFits:credits.bottom<=paneBox.bottom+1 && credits.right<=paneBox.right+1 &&
                        lines.length>0 && lines.every(r=>r.top>=frame.bottom-1 && r.left>=paneBox.left-1 &&
                            r.right<=paneBox.right+1 && r.bottom<=Math.min(paneBox.bottom,credits.bottom)+1),
                    peersFit:peers.every(r=>Math.min(r.right,paneBox.right)-Math.max(r.left,paneBox.left)<=1 ||
                        Math.min(r.bottom,paneBox.bottom)-Math.max(r.top,paneBox.top)<=1)};
                return {checks,pane:paneBox.toJSON(),frame:frame.toJSON(),credits:credits.toJSON(),
                    creditLines:lines.map(r=>r.toJSON()),peers:peers.map(r=>r.toJSON())};
            });
            let geometry;
            try {
                // A text resize can change a split's minimum after the wrapped credit is painted.
                await waitFor(async()=>{
                    geometry=await readGeometry();
                    return Object.values(geometry.checks).every(Boolean);
                },'Map, controls and attribution fit at '+factor+'×');
            } catch(error) {
                throw new Error(error.message+' · '+JSON.stringify(geometry),{cause:error});
            }
            assert.deepEqual(geometry.checks,{sameRow:true,frameFits:true,chipsFit:true,creditFits:true,peersFit:true});
            if(factor===1)original=geometry.pane;
            if(process.env.GS_UI_ARTIFACTS)await holder.screenshot({path:path.join(process.env.GS_UI_ARTIFACTS,['saved-terrain',theme,width,factor+'x'].join('-')+'.png')});
        }finally{if(factor===2)await large(page,selector,false);}
    }
    await waitFor(async()=>{
        const restored=await holder.boundingBox();
        return restored && Math.abs(restored.width-original.width)<=1 && Math.abs(restored.height-original.height)<=1;
    },'Restoring normal text restores the original split size');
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
    assert.match(await map.locator('[data-terrain-sources]').innerText(),/Imagery: Esri/);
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
    const supplied={terrain,buildings,terrain_tiles:tiles,imagery_attribution:'Marsh tiles <survey>'};
    async function checkSource(map){
        const sources=map.locator('[data-terrain-sources]');
        assert.match(await sources.innerText(),/Marsh tiles <survey>/);
        assert.doesNotMatch(await sources.innerText(),/Esri/);
        assert.equal(await sources.locator('survey').count(),0,'File credits are plain text');
    }
    const custom=await openFile('local-imagery',supplied);
    await waitFor(async()=>await custom.getAttribute('data-terrain-mode')==='cached','The custom tiles rendered in 3D',20000);
    await checkSource(custom);
    // Run the same complete bundle in a webview without WebGL. Count actual image
    // and footprint pixels in its canvas so a wireframe cannot pass on status alone.
    await page.evaluate(()=>{
        const get=HTMLCanvasElement.prototype.getContext;
        HTMLCanvasElement.prototype.getContext=function(kind,...args){
            if(['webgl','webgl2','experimental-webgl'].includes(kind))return null;
            return get.call(this,kind,...args);
        };
    });
    const flat=await openFile('flat-scenery',supplied);
    await waitFor(async()=>await flat.getAttribute('data-terrain-mode')==='flat','A device without WebGL drew the geographic 2D map',20000);
    await checkSource(flat);
    await flat.getByText('Showing the saved map in 2D.',{exact:true}).waitFor();
    const tileMetres=2*Math.PI*6371008.8*Math.cos(latitude*Math.PI/180)/n;
    const sideFraction=tileMetres*(footprintSide/buildings.extent)/240;
    const pixels=await flat.locator('canvas:visible').evaluate(measureFlatMap,sideFraction);
    console.log('Saved 2D map pixels',JSON.stringify(pixels));
    assert.ok(pixels.raster>100,'Saved checkerboard colours appear in the 2D map');
    assert.ok(pixels.samples>=3,'The saved footprint is large enough to inspect');
    for(const [edge,hits] of Object.entries(pixels.edges)){
        assert.ok(hits>=pixels.samples*.75,'Dark footprint ink follows the '+edge+' edge at its saved position');
    }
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
    const peerOrigin=new URL(page.url()).origin;
    await peer.close();
    peer=await desk(browser,{width,height:heights[width],theme});
    const station=peer.page;
    const eastX=x+32, eastLon=tileLongitude(eastX), uncoveredLon=tileLongitude(x-32);
    const eastTerrain={...terrain,lon_deg:eastLon,attribution:'Invented east grid'};
    const eastBuildings={...buildings,tiles:[{...buildings.tiles[0],x:eastX}],attribution:'Invented east rectangle'};
    const stationTiles={...tiles,...await raster(station,eastX)};
    const westToEast=points.map((p,i)=>i===points.length-1?{...p,longitude:eastLon,break_before:true}:p);
    const startsOutside=westToEast.map((p,i)=>({...p,timestamp_ms:second.start_ms+(p.timestamp_ms-first.start_ms),
        longitude:i===0?uncoveredLon:p.longitude,break_before:i===1 || p.break_before}));
    const trajectoryReads=[];
    for(const [record,savedPoints] of [[first,westToEast],[second,startsOutside]]){
        await station.route(u=>u.origin===peerOrigin && u.pathname==='/api/recordings/'+record.id+'/replay/trajectory',route=>{
            if(route.request().method()!=='GET'){
                peer.state.violations.push('Unexpected saved trajectory request method');
                return route.abort('blockedbyclient');
            }
            trajectoryReads.push(record.id);
            return route.fulfill({json:{recording:record.id,points:savedPoints,events:[]}});
        });
    }
    // Keep cache setup in the test flow. Release the saved context only after its real stores can be read back.
    const replayRoute='/api/recordings/'+first.id+'/replay';
    const held=peer.hold(replayRoute+'/context');
    await peer.open(first.id);
    await station.waitForFunction(()=>window.gs26TerrainReplyCache?.get && window.GS26?.cachedTileDataUrls && typeof effectiveMinZoom==='function');
    const seeded=await station.evaluate(seedStationCache,{
        areas:[{terrain,buildings},{terrain:eastTerrain,buildings:eastBuildings}],tiles:stationTiles,
    });
    const levels=Object.keys(stationTiles).map(key=>Number(key.split('/')[0]));
    assert.deepEqual(seeded.belowMinimum,levels.filter(level=>level<seeded.minZoom));
    assert.deepEqual(seeded.saved,levels.filter(level=>level>=seeded.minZoom));
    assert.ok(seeded.saved.length>0 && seeded.belowMinimum.length>0,'Fixture exercised supported and below-minimum zooms');
    console.log('C13 cache verified index, heightmap, buildings and '+seeded.saved.length+' raster tiles at or above zoom '+seeded.minZoom+'. Tiles below the minimum: '+seeded.belowMinimum.length+'.');
    // Track actual C13 reads after the fixture's own readback. The distant DEM
    // must stay on disk until the cursor goes there.
    await station.evaluate(()=>{
        const cache=window.gs26TerrainReplyCache, get=cache.get.bind(cache);
        window.fixtureDemReads=[];
        cache.get=key=>{
            if(key.includes('/api/terrain/heightmap?'))window.fixtureDemReads.push(key);
            return get(key);
        };
    });
    held.release();
    await station.locator('[data-r1-scrubber]').waitFor();
    const ready=await chooseMap(station);
    try{
        await waitFor(async()=>await ready.getAttribute('data-scenery-state')==='ready','Station-owned persistent DEM and cached raster reached the renderer',20000);
    }catch(error){
        const state=await ready.evaluate(el=>({mode:el.dataset.terrainMode,scenery:el.dataset.sceneryState,hasFix:!!el.dataset.recordedFix}));
        console.error('C13 renderer state after verified cache seed',state,'tile requests',peer.state.cacheMisses);
        throw error;
    }
    assert.equal(await ready.getAttribute('data-map-recording'),first.id);
    await ready.getByText('Altitude 10 ft',{exact:true}).waitFor();
    await ready.getByText('Speed 0 ft/s',{exact:true}).waitFor();
    await expectStationGround(ready,first.start_ms,terrain.attribution);
    const demWasRead=lon=>station.evaluate(lon=>window.fixtureDemReads.some(key=>key.includes('lon='+lon.toFixed(6)+'&')),lon);
    assert.equal(await demWasRead(longitude),true,'The initial area came from the persistent cache');
    assert.equal(await demWasRead(eastLon),false,'A distant area was not read ahead of the cursor');
    const stationScrubber=station.locator('[data-r1-scrubber]');
    const firstReadCount=trajectoryReads.length;
    await stationScrubber.press('End');
    await expectStationGround(ready,first.end_ms,eastTerrain.attribution);
    assert.equal(await demWasRead(eastLon),true,'Seeking to the other area read its own DEM');
    await stationScrubber.press('Home');
    await expectStationGround(ready,first.start_ms,terrain.attribution);
    assert.equal(trajectoryReads.length,firstReadCount,'Crossing areas used the already opened track');

    await station.locator('[data-replay-choose]').click();
    await station.locator('[data-replay-pick="'+second.id+'"]').click();
    await station.locator('[data-replay-workspace][data-recording="'+second.id+'"]').waitFor();
    const later=await chooseMap(station);
    await expectStationGround(later,second.start_ms,null);
    const secondReadCount=trajectoryReads.length;
    const secondPane=station.locator('[data-replay-pane]').filter({has:station.getByRole('button',{name:'Choose view for pane 1',exact:true})});
    const stationFollow=secondPane.getByRole('button',{name:'Follow',exact:true});
    await stationFollow.click();
    assert.equal(await stationFollow.getAttribute('aria-pressed'),'true','Map follows the recorded fix through a cache boundary');
    await later.evaluate(holdNextRaster);
    await stationScrubber.press('ArrowRight');
    await station.waitForFunction(()=>window.fixtureHeldRaster.started,null,{timeout:20000});
    await stationScrubber.press('End');
    try{
        await expectStationGround(later,second.end_ms,eastTerrain.attribution);
    }finally{
        await station.evaluate(()=>window.fixtureHeldRaster.release());
    }
    await station.waitForFunction(()=>window.fixtureHeldRaster.settled.then(()=>true),null,{timeout:20000});
    await expectStationGround(later,second.end_ms,eastTerrain.attribution);
    await stationScrubber.press('Home');
    await expectStationGround(later,second.start_ms,null);
    await stationScrubber.press('ArrowRight');
    await expectStationGround(later,second.start_ms+1000,terrain.attribution);
    await stationScrubber.press('Home');
    await expectStationGround(later,second.start_ms,null);
    assert.equal(trajectoryReads.length,secondReadCount,'Entering cached coverage did not reload the track');
    assert.equal(peer.state.cacheMisses,0,'An offline R1 station replay made no raster GET');
    assert.ok(!peer.state.reads.some(p=>/^\/api\/(?:terrain|buildings)/.test(p)),'Cached terrain never made an API read');
    console.log('R1 map passed file and station cache reuse, cross-area seeks, late raster, missing imagery/buildings, rotation, gap and rewind at '+width+' px in '+theme+'.');
}finally{
    try{await peer?.close();}
    finally{await browser.close();}
}
