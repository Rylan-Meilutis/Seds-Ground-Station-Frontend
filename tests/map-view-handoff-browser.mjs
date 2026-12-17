// Offline imagery handoff. No station session, location service, track or replay data.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import {pathToFileURL} from 'node:url';

const repo = path.resolve(process.env.FRONTEND_ROOT || '.');
const assets = path.resolve(process.env.MAPLIBRE_ASSETS || path.join(repo, 'static/vendor/maplibre-gl'));
const output = process.env.GS_UI_ARTIFACTS;
const reference = process.argv.includes('--reference');
const origin = 'http://map-review.localhost';
const pw = await import(process.env.PLAYWRIGHT_MODULE
    ? pathToFileURL(path.resolve(process.env.PLAYWRIGHT_MODULE)).href : 'playwright');
const names = (await fs.readdir(path.join(repo, 'static/ground_map'))).filter(n => n.endsWith('.js')).sort();
const runtime = (await Promise.all(names.map(n => fs.readFile(path.join(repo, 'static/ground_map', n), 'utf8')))).join('\n');
if (output) await fs.mkdir(output, {recursive:true});
const browser = await pw.chromium.launch({executablePath:process.env.CHROME_BINARY, args:['--enable-unsafe-swiftshader','--use-angle=swiftshader','--ignore-gpu-blocklist','--enable-webgl']});
const viewport = {width:640,height:400};
const context = await browser.newContext({viewport, reducedMotion:process.env.MAP_REDUCED_MOTION==='1'?'reduce':'no-preference'});
const page = await context.newPage();
const requests = [];
const errors = [];
const scenes = [];
let tile;
page.on('pageerror', err => errors.push(err.message));
const route = async r => {
    const u = new URL(r.request().url());
    if (u.origin !== origin || r.request().method() !== 'GET') return r.abort();
    if (/^\/tiles\/\d+\/\d+\/\d+\.png$/.test(u.pathname)) {
        requests.push(u.pathname);
        await new Promise(resolve => setTimeout(resolve, 40));
        return r.fulfill({body:tile,contentType:'image/png',headers:{'Cache-Control':'no-store'}});
    }
    if (u.pathname.startsWith('/engine/') && /^\/engine\/[a-zA-Z0-9._-]+\.js$/.test(u.pathname))
        return r.fulfill({path:path.join(repo,'station_ui/rendering/three',path.basename(u.pathname)),contentType:'application/javascript'});
    if (u.pathname === '/') return r.fulfill({contentType:'text/html',body:'<meta name="viewport" content="width=device-width,initial-scale=1"><style>body{margin:0;background:#182238}#ground-map,#overlay{position:absolute;inset:0}#overlay{display:none;z-index:2}</style><div id="ground-map"></div><div id="overlay"></div>'});
    return r.fulfill({status:404,body:''});
};
await context.route('**/*', route);
try {
    await page.goto(origin);
    tile = Buffer.from(await page.evaluate(()=>{
        const c=document.createElement('canvas');c.width=c.height=256;const g=c.getContext('2d');
        g.fillStyle='#28e548';g.fillRect(0,0,256,256);g.fillStyle='#22be39';
        for(let i=0;i<256;i+=32)g.fillRect(i,i,32,32);
        return c.toDataURL('image/png').split(',')[1];
    }), 'base64');
    await page.addStyleTag({path:path.join(assets,'maplibre-gl.css')});
    await page.addScriptTag({path:path.join(assets,'maplibre-gl.js')});
    await page.addScriptTag({content:runtime});
    await page.evaluate(async ()=>{
        const [lat,lon]=[1.234,2.345]; // Arbitrary viewport for generated texture tiles.
        const overlay=document.getElementById('overlay'),underlay=document.getElementById('ground-map');
        const module=await import('/engine/map-3d.js');
        const terrain=await import('/engine/terrain.js');
        window.__gs26_tile_cache_enabled=true;
        currentTilesUrl=location.origin+'/tiles/{z}/{x}/{y}.png';window.__gs26_tiles_url=currentTilesUrl;
        const readBytes = readCachedTileArrayBuffer;
        const sharedReads = {hits:0, misses:0};
        readCachedTileArrayBuffer = async (...args) => {
            const bytes = await readBytes(...args);
            sharedReads[bytes ? 'hits' : 'misses']++;
            return bytes;
        };
        ensureMapProtocolOnce();
        const map=groundMap=new maplibregl.Map({container:underlay,center:[lon,lat],zoom:12,attributionControl:false,
            style:{version:8,sources:{[TILE_SOURCE_ID]:{type:'raster',tiles:[tileProtocolTemplate()],tileSize:256,maxzoom:14}},layers:[{id:'sample',source:TILE_SOURCE_ID,type:'raster',paint:{'raster-fade-duration':0}}]}});
        window.__gs26_ground_map=map;
        setGroundMapRuntimeActive(true);
        // The tab starts in its 2D view, as map_3d.rs view_js marks it ('2d'): only a change from it keeps 2D on screen.
        overlay.dataset.mapView='2d';
        const size=17,values=new Uint8Array(2*size*size);
        for(let i=0;i<size*size;i++)values[2*i]=(i%size)*4;
        const dem={available:true,format:'gs26.heightmap',version:1,lat_deg:lat,lon_deg:lon,size,extent_m:12000,spacing_m:750,zoom:10,min_m:10,max_m:17,encoding:'u16le-base64',base_m:10,scale_m:0.1,values:btoa(String.fromCharCode(...values))};
        const status={data_version:'invented-grid-v1',dem:{available:true},imagery:{available:true,max_zoom:14}};
        const seen=new Set(),canvas=map.getCanvas();
        let styleLoads=0;map.on('style.load',()=>styleLoads++);
        const protocol=window.gs26FetchMapTileBytes;let reads=0;
        window.gs26FetchMapTileBytes=(...args)=>{reads++;return protocol(...args);};
        const steps=[[lat,lon,12],[lat+.006,lon+.008,12],[lat+.012,lon+.019,12]];
        window.fixture={
            move(step){
                const v=overlay.__gs26Map3d;
                const [lat,lon,zoom]=steps[step];v.setViewState({lat,lon,zoom,bearing:0,follow:'idle',tilt:.4});
                v.invalidate();
            },
            map,overlay,canvas,seen,cache:terrain.tileCache,state:()=>({views:seen.size,disposed:[...seen].filter(v=>v.disposed).length,
                same2d:map===groundMap&&map.getCanvas()===canvas,styles:styleLoads,reads,sharedReads:{...sharedReads},cache:terrain.tileCache.stats()}),
            async fallbackCoverage(){
                const marker = new Image();
                marker.src = document.createElement('canvas').toDataURL();
                await marker.decode();
                underlay.append(marker);
                const tile = {complete:false};
                try {
                    rasterFallbackActive = true;
                    underlay.__gs26RasterLayers = {currentLevel:12,levels:new Map([[12,{tiles:new Map([['invented',tile]])}]])};
                    const whilePending = window.gs26GroundMapFrameReady();
                    tile.complete = true;
                    return [whilePending,window.gs26GroundMapFrameReady()];
                } finally {
                    rasterFallbackActive = false;
                    delete underlay.__gs26RasterLayers;
                    marker.remove();
                }
            },
            explicitCamera(){
                return module.setMapViewMode(overlay,'3d',{map2d:underlay,viewState:{lat,lon,zoom:12,bearing:0,follow:'idle',tilt:.74}})?.phi;
            },
            switch(mode){
                const v=module.setMapViewMode(overlay,mode,{map2d:underlay,extent_m:12000,maxTextureSize:256,lowPower:false,clipLevels:2});
                if(mode==='3d'&&v?.renderer){seen.add(v);v.setOrigin([lat,lon,10]);v.setTerrain(dem,status,[lat,lon]);}
                return !!v?.renderer;
            },
            settled(mode){
                if(mode==='2d')return map.loaded()&&getComputedStyle(underlay).visibility!=='hidden'&&(getComputedStyle(overlay).display==='none'||+getComputedStyle(overlay).opacity===0);
                const v=overlay.__gs26Map3d;
                return !!v?.terrain&&!v.terrain.placeholder&&v.terrain.source==='dem'&&v.terrain.imagerySources().length>0&&v.renderCount>0&&getComputedStyle(overlay).display!=='none'&&+getComputedStyle(overlay).opacity>0.95;
            }
        };
    });
    await page.waitForFunction(()=>fixture.map.loaded(),{},{timeout:25000});
    const framesDir=output && path.join(output,'frames');
    if(framesDir)await fs.mkdir(framesDir,{recursive:true});
    const film=[];
    const colors=async()=>{
        const png=await page.screenshot();
        if(framesDir){
            const file='frame-'+String(film.length).padStart(5,'0')+'.png';
            film.push({file,ms:await page.evaluate(()=>performance.now())});
            await fs.writeFile(path.join(framesDir,file),png);
        }
        return page.evaluate(async b64=>{
            const img=new Image();img.src='data:image/png;base64,'+b64;await img.decode();
            const c=document.createElement('canvas');c.width=140;c.height=60;const g=c.getContext('2d');g.drawImage(img,250,210,140,60,0,0,140,60);
            const p=g.getImageData(0,0,c.width,c.height).data;let green=0;
            for(let i=0;i<p.length;i+=4)if(p[i+1]>p[i]*1.25&&p[i+1]>p[i+2]*1.2&&p[i+1]>55)green++;
            return green/(p.length/4);
        },png.toString('base64'));
    };
    assert.ok(await colors()>.25,'2D draws the invented green station imagery');
    for(const [i,mode] of ['3d','2d','3d','2d'].entries()){
        const family=i<2?'cold':'warm';
        const prev=await page.evaluate(()=>fixture.state());const startRequests=requests.length;
        const started=await page.evaluate(mode=>{const t=performance.now();fixture.switch(mode);return t;},mode);
        let first=null,blank=0,last=0,firstFrame=null,settled=false;
        const frames=[];
        for(let frame=0;frame<300;frame++){
            const share=await colors();
            const sample=await page.evaluate(([m,t])=>({ms:Math.round(performance.now()-t),ready:fixture.settled(m)}),[mode,started]);
            frames.push({ms:sample.ms,green:+share.toFixed(3)});
            if(share<.25)blank+=sample.ms-last;
            if(share>=.25&&first===null)first=sample.ms;
            if(share>=.25&&sample.ready&&firstFrame===null)firstFrame=sample.ms;
            last=sample.ms;
            if(firstFrame!==null){settled=true;break;}
        }
        const state=await page.evaluate(()=>fixture.state());
        scenes.push({family,to:mode,firstVisibleSampleMs:first,firstDestinationSampleMs:firstFrame,observedBlankMs:blank,requests:requests.length-startRequests,
            threeRequests:state.reads-prev.reads,hits:state.cache.hits-prev.cache.hits,misses:state.cache.misses-prev.cache.misses,frames,state,settled});
        if(mode==='3d'&&settled&&i===0){
            const zoom=await page.evaluate(()=>{
                const v=fixture.overlay.__gs26Map3d,start=v.distance,button=v.host.querySelector('.gs26-map3d-zoom-in');
                const reduced=window.matchMedia('(prefers-reduced-motion: reduce)').matches;
                button.click();const immediately=v.distance;
                return new Promise(resolve=>{let midpoint=null;
                    const started=performance.now();
                    const tick=now=>{if(midpoint===null&&now-started>=90)midpoint=v.distance;
                        if(now-started<360)requestAnimationFrame(tick);else resolve({start,immediately,midpoint,end:v.distance,reduced});};
                    requestAnimationFrame(tick);
                });
            });
            scenes.at(-1).zoomButton=zoom;
            if(!reference){
                if(zoom.reduced)assert.ok(zoom.immediately<zoom.start,'reduced-motion zoom completes immediately');
                else {assert.equal(zoom.immediately,zoom.start,'zoom starts smoothly');assert.ok(zoom.midpoint<zoom.start&&zoom.midpoint>zoom.end,'zoom advances over multiple frames');}
            }
        }
        if(mode==='3d'&&settled){
            for(const stop of [1,2,0]){
                await page.evaluate(step=>fixture.move(step),stop);
                await page.waitForTimeout(215);
            }
        }
        if(output)await page.screenshot({path:path.join(output,family+'-'+mode+'.png')});
        if(!settled)console.log(JSON.stringify(await page.evaluate(()=>{const v=fixture.overlay.__gs26Map3d;return {source:v?.terrain?.source,settled:v?.settledImagery===v?.terrain,frames:v?.renderCount,clip:v?.clipmap?.stats,pending:v?.clipmap?.pending(),style:fixture.overlay.style.cssText,layers:v?.terrain?.imagerySources().map(l=>l.plan.z),probes:[[.33,.5],[.67,.5],[.5,.65]].map(([x,y])=>v?.imageryZoomAt(640*x,400*y)),stats:fixture.state(),errors:window.__gs26_map3d_log};})),JSON.stringify(frames.slice(-3)),errors);
        assert.ok(settled,'destination shows invented imagery in '+family+' '+mode);
    }
    if(framesDir&&film.length){
        const listing=film.map((f,i)=>"file '"+f.file+"'\nduration "+Math.max(.02,((film[i+1]?.ms ?? f.ms+600)-f.ms)/1000)).join('\n');
        await fs.writeFile(path.join(framesDir,'frames.txt'),listing+"\nfile '"+film.at(-1).file+"'\n");
    }
    const final=scenes.at(-1).state;
    const results={platform:'Linux Chromium, software WebGL',sampling:'screenshot center crop, observed intervals bounded by sample times',scenes,totalRequests:requests.length,uniqueRequests:new Set(requests).size,errors};
    if(output)await fs.writeFile(path.join(output,'measurements.json'),JSON.stringify(results,null,2)+'\n');
    console.log(JSON.stringify({requests:results.totalRequests,unique:results.uniqueRequests,scenes:scenes.map(({family,to,observedBlankMs,firstDestinationSampleMs,requests})=>({family,to,observedBlankMs,firstDestinationSampleMs,requests})),final,errors}));
    assert.deepEqual(errors,[]);assert.ok(final.same2d);
    if (!reference) {
        assert.deepEqual(await page.evaluate(()=>fixture.fallbackCoverage()),[false,true],'a marker cannot finish the raster tile handoff');
        assert.equal(await page.evaluate(()=>fixture.explicitCamera()),.74,'a caller-supplied camera tilt wins over the last interactive view');
    }
    if(!reference){assert.equal(final.views,1,'retain the same 3D renderer between toggles');assert.equal(final.disposed,0,'a toggle must keep its textures');assert.equal(final.styles,1,'the MapLibre style must load once');
        assert.ok(scenes.every(scene=>scene.observedBlankMs===0),'existing imagery remains visible throughout each sampled switch');}
} finally {await context.close();await browser.close();}
