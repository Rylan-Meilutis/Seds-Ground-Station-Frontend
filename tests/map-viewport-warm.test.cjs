// Two foreground renderers share the existing imagery fetch; replacement plans never start old queued tiles.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

test('visible imagery warmup is bounded, replaces pending camera work, and stops when hidden', async () => {
    const pending = [], reads = [], timers = new Map();
    let id=0, maxConcurrent=0;
    const env = {
        window:{}, document:{hidden:false}, mapRuntimeRequested:true, mapPrefetchEnabled:()=>true, tileCacheEnabled:()=>true,
        effectivePrefetchTilesUrl:()=>'/tiles/{z}/{x}/{y}.png', effectiveMinZoom:()=>0, effectivePrefetchMaxNativeZoom:()=>12,
        latLonToTileXY:(lat,lon)=>({x:Math.round(lon),y:Math.round(lat)}),
        setTimeout(fn){const key=++id;timers.set(key,fn);return key;},clearTimeout:key=>timers.delete(key),
        fetchGroundMapTileBytes(z,x,y){
            reads.push([z,x,y]);
            return new Promise(resolve=>{pending.push(resolve);maxConcurrent=Math.max(maxConcurrent,pending.length);});
        },
    };
    vm.runInNewContext(fs.readFileSync('static/ground_map/05_prefetch.js','utf8'),env);
    const runTimers=()=>{for(const [id,fn] of timers){timers.delete(id);fn();}};
    const advance=async()=>{if(pending.length)pending.shift()();await new Promise(setImmediate);};
    const warm=env.window.gs26WarmViewportTiles;
    assert.equal(typeof warm,'function','a settled visible viewport can warm shared imagery');
    warm({lat:10,lon:10,zoom:8});runTimers();
    assert.equal(pending.length,2);
    warm({lat:24,lon:24,zoom:8});runTimers();
    for(let n=0;n<25;n++)await advance();
    assert.equal(reads.length,20,'two already-started reads plus 18 current neighbours');
    assert.equal(maxConcurrent,2);
    assert.ok(reads.slice(2).every(([,x,y])=>x>=23&&x<=25&&y>=23&&y<=25),'old pending viewport is retired');
    warm({lat:25,lon:25,zoom:8},true);runTimers();
    while(pending.length)await advance();
    assert.equal(reads.length,29,'flat surface warms nine coarser neighbours');
    warm({lat:27,lon:27,zoom:8});env.document.hidden=true;runTimers();
    assert.equal(reads.length,29);
});
