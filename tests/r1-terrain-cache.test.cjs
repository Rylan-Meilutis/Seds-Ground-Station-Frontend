// The ordinary static map and R1 share the same local raster cache reader.
const {test}=require('node:test');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const vm=require('node:vm');
const path=require('node:path');
const reader=fs.readFileSync(path.resolve(__dirname,'../static/ground_map/18_cached_tiles.js'),'utf8');

test('explicit replay source stays independent of the current map and the legacy one-argument API',async()=>{
    const west='https://desk.invalid/west/tiles/{z}/{x}/{y}.jpg';
    const east=west.replace('/west/','/east/');
    const reads=[];
    const image=Uint8Array.of(137,80,78,71);
    const ctx={window:{},Uint8Array,btoa,effectivePrefetchTilesUrl:()=>east,
        tileCacheName:src=>src,resolvePrefetchTileUrl:(src,z,x,y)=>src.replace('{z}',z).replace('{x}',x).replace('{y}',y),
        readCachedTileArrayBuffer:async(source,url)=>{reads.push({source,url});return source===west?image.buffer:null;},
        isRasterTileData:buffer=>buffer.byteLength>0};
    vm.runInNewContext(reader,ctx);
    const cached=ctx.window.GS26.cachedTileDataUrls;
    assert.deepEqual(Array.from(await cached([[3,2,1]],west)),['data:image/png;base64,iVBORw==']);
    assert.deepEqual(Array.from(await cached([[3,2,1]])),[null]);
    assert.deepEqual(reads,[{source:west,url:'https://desk.invalid/west/tiles/3/2/1.jpg'},
        {source:east,url:'https://desk.invalid/east/tiles/3/2/1.jpg'}]);
    assert.deepEqual(Array.from(await cached([[3,2,1]],'')),[null]);
    assert.equal(reads.length,2);
});
