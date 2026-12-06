// A synthetic station for the map browser tests (tests/map-teardown-browser.mjs,
// tests/drawer-navigation-browser.mjs): the real web bundle at /, the real 3D
// modules (station_ui/rendering/three) at /assets/three, synthetic imagery
// tiles (each answered after a settable delay), heightmaps and buildings, the
// nominal 10k flight's recording and an admin session. Loopback only, GET only.
//
//   const station = await startMapStation(root);  // station.origin, station.counts
//   station.tileDelayMs = 600;                    // slower imagery from now on
//   await station.close();
import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';
import zlib from 'node:zlib';

const rendering=path.resolve('station_ui/rendering');
const example=name=>JSON.parse(fs.readFileSync(`docs/api-examples/${name}.json`,'utf8'));
const fixture=name=>JSON.parse(fs.readFileSync(`tests/fixtures/backend-contract/${name}.json`,'utf8'));
export const session={...example('auth-session.anonymous'),authenticated:true,anonymous:false,username:'ui-test',roles:['admin'],permissions:{view_data:true,send_commands:true}};
const layout=example('layout.full');layout.main_tabs=[...new Set([...layout.main_tabs,'vehicle'])];
export const trajectory=fixture('replay-trajectory/flight'),exported=fixture('replay-export/flight'),phases=fixture('flight-phases/live');
const terrainStatus=fixture('terrain/status-empty');
const samples=exported.samples,firstMs=samples[0].timestamp_ms,lastMs=samples.at(-1).timestamp_ms,upperId=samples.length;

// A 256 px PNG per tile (zlib-compressed scanlines), a pattern that varies with z/x/y.
const crcTable=Array.from({length:256},(_,n)=>{let c=n;for(let k=0;k<8;k++)c=c&1?0xedb88320^(c>>>1):c>>>1;return c>>>0;});
const crc=buf=>{let c=0xffffffff;for(const b of buf)c=crcTable[(c^b)&255]^(c>>>8);return (c^0xffffffff)>>>0;};
const chunk=(type,data)=>{const len=Buffer.alloc(4);len.writeUInt32BE(data.length);const td=Buffer.concat([Buffer.from(type),data]);const c=Buffer.alloc(4);c.writeUInt32BE(crc(td));return Buffer.concat([len,td,c]);};
const pngCache=new Map();
function tilePng(z,x,y){
 const key=(x*7+y*13+z)%6;if(pngCache.has(key))return pngCache.get(key);
 const base=[[125,138,90],[140,124,88],[95,122,78],[154,144,112],[110,130,96],[132,118,84]][key],raw=Buffer.alloc(256*(1+256*3));
 for(let r=0;r<256;r++){raw[r*(1+768)]=0;for(let c=0;c<256;c++){const o=r*(1+768)+1+c*3,road=Math.abs(r-c-key*20)<4,v=((r>>4)+(c>>4))%2?12:0;
  raw[o]=road?214:base[0]+v;raw[o+1]=road?211:base[1]+v;raw[o+2]=road?200:base[2]+v;}}
 const ihdr=Buffer.alloc(13);ihdr.writeUInt32BE(256,0);ihdr.writeUInt32BE(256,4);ihdr[8]=8;ihdr[9]=2;
 const png=Buffer.concat([Buffer.from([137,80,78,71,13,10,26,10]),chunk('IHDR',ihdr),chunk('IDAT',zlib.deflateSync(raw)),chunk('IEND',Buffer.alloc(0))]);
 pngCache.set(key,png);return png;
}
/** A synthetic heightmap around a point (hills, 100 m of relief) in the station's encoding. */
function heightmap(lat,lon,extent,size){
 const bytes=Buffer.alloc(size*size*2),base=850;
 for(let r=0;r<size;r++)for(let c=0;c<size;c++){const e=-extent/2+c*extent/(size-1),n=extent/2-r*extent/(size-1);
  bytes.writeUInt16LE(Math.round((40+35*Math.sin(e/900)*Math.cos(n/1100)+25*Math.exp(-(((e-1500)/1400)**2+((n+800)/1000)**2)))/0.1),(r*size+c)*2);}
 return {available:true,format:'gs26.heightmap',version:1,lat_deg:lat,lon_deg:lon,extent_m:extent,size,spacing_m:extent/(size-1),zoom:12,min_m:base,max_m:base+110,
  encoding:'u16le-base64',base_m:base,scale_m:0.1,values:bytes.toString('base64'),exact_fraction:1,coverage:1,source:'synthetic',attribution:'Terrain: synthetic'};
}
/** Synthetic buildings around a point (z15 tiles of blocks, gs26-bldg-v1). */
function buildings(lat,lon){
 const z=15,n=2**z,r=lat*Math.PI/180,fx=(lon+180)/360*n,fy=(1-Math.log(Math.tan(r)+1/Math.cos(r))/Math.PI)/2*n,tiles=[];let total=0;
 for(let dx=-1;dx<=1;dx++)for(let dy=-1;dy<=1;dy++){
  const out=[0x47,0x53,0x42,0x31],varint=v=>{while(v>=0x80){out.push((v&0x7f)|0x80);v=Math.floor(v/128);}out.push(v);},zig=v=>(v<0?-2*v-1:2*v),list=[];
  for(let i=0;i<6;i++)for(let j=0;j<6;j++){const x=300+i*600,y=300+j*600;list.push({top:8+((i+j)%4)*6,ring:[[x,y],[x+300,y],[x+300,y+220],[x,y+220]]});}
  varint(list.length);for(const b of list){varint(b.top*10);varint(0);varint(b.ring.length);let px=0,py=0;for(const [x,y] of b.ring){varint(zig(x-px));varint(zig(y-py));px=x;py=y;}}
  tiles.push({x:Math.floor(fx)+dx,y:Math.floor(fy)+dy,count:list.length,data:Buffer.from(out).toString('base64')});total+=list.length;
 }
 return {available:true,format:'gs26.buildings',version:1,encoding:'gs26-bldg-v1-base64',tile_zoom:z,extent:4096,lat_deg:lat,lon_deg:lon,radius_m:6000,buildings:total,truncated:false,tiles,source:'synthetic'};
}
/** Serves the bundle at `root` and the synthetic station; resolves once listening. */
export async function startMapStation(root){
 root=path.resolve(root);
 const counts={tiles:0,terrain:0,buildings:0};
 // Each imagery tile answers after tileDelayMs: slow enough that a ground can be left mid-load.
 const station={counts,tileDelayMs:40,session,trajectory,samples};
 const status={...terrainStatus,dem:{...terrainStatus.dem,available:true}};

 const replayWindow=url=>{const start=Number(url.searchParams.get('start_ms')),end=Number(url.searchParams.get('end_ms')),types=(url.searchParams.get('types')||'').split(',').filter(Boolean);
  const keep=r=>!types.length||types.includes(r.data_type),rows=samples.filter(r=>keep(r)&&r.timestamp_ms>=start&&r.timestamp_ms<=end),seeds=[];
  for(const type of new Set(samples.map(r=>r.data_type)))if(keep({data_type:type})){const row=samples.filter(r=>r.data_type===type&&r.timestamp_ms<start).at(-1);if(row)seeds.push(row);}
  return {upper_id:upperId,next_id:upperId,has_more:false,rows,seeds};};

 const server=http.createServer((req,res)=>{
  const url=new URL(req.url,'http://localhost'),pathname=url.pathname,json=data=>{res.setHeader('Content-Type','application/json');res.end(JSON.stringify(data));};
  if(req.method!=='GET'){res.statusCode=405;res.end();return;}
  if(pathname.startsWith('/tiles/')){counts.tiles++;const [z,x,y]=pathname.replace(/\.\w+$/,'').split('/').slice(2).map(Number);setTimeout(()=>{res.setHeader('Content-Type','image/png');res.end(tilePng(z,x,y));},station.tileDelayMs);return;}
  if(pathname.startsWith('/assets/three/')||pathname.startsWith('/assets/models/')){const file=path.resolve(rendering,pathname.slice('/assets/'.length));
   if(file.startsWith(rendering+path.sep)&&fs.existsSync(file)){res.setHeader('Content-Type',file.endsWith('.js')?'text/javascript':'model/gltf-binary');res.end(fs.readFileSync(file));return;}}
  if(pathname==='/api/terrain/heightmap'){counts.terrain++;return json(heightmap(Number(url.searchParams.get('lat')),Number(url.searchParams.get('lon')),Number(url.searchParams.get('extent_m'))||12000,Number(url.searchParams.get('size'))||129));}
  if(pathname==='/api/terrain/status')return json(status);
  if(pathname==='/api/buildings'){counts.buildings++;return json(buildings(Number(url.searchParams.get('lat')),Number(url.searchParams.get('lon'))));}
  if(pathname==='/api/flight_phases')return json(phases);
  if(pathname==='/api/map_config')return json({...example('map-config'),default_center_lat:trajectory.points[0].latitude,default_center_lon:trajectory.points[0].longitude,default_zoom:14,max_native_zoom:17});
  if(pathname==='/api/vehicle_visualization')return json(example('vehicle-visualization'));
  if(pathname==='/api/recordings')return json([{id:'flight.db',bytes:1000,active:false}]);
  if(/^\/api\/recordings\/[^/]+\/replay$/.test(pathname))return json({upper_id:upperId,start_ms:firstMs,end_ms:lastMs});
  if(pathname.endsWith('/replay/trajectory'))return json(trajectory);
  if(pathname.endsWith('/replay/window'))return json(replayWindow(url));
  if(pathname.endsWith('/replay/export'))return json(exported);
  if(pathname.startsWith('/api/')){
   return json(pathname==='/api/auth/session'?session:pathname==='/api/layout'?layout:pathname==='/api/action_policy'?example('action-policy')
    :pathname==='/api/vehicle'||pathname==='/api/dashboard_status'?{}:[]);
  }
  const relative=pathname==='/'||pathname==='/dashboard'?'index.html':pathname.slice(1),file=path.resolve(root,relative);
  if(!file.startsWith(root+path.sep)||!fs.existsSync(file)||!fs.statSync(file).isFile()){res.statusCode=404;res.end();return;}
  const mime={'.html':'text/html','.js':'text/javascript','.wasm':'application/wasm','.css':'text/css','.svg':'image/svg+xml','.png':'image/png','.json':'application/json'};
  res.setHeader('Content-Type',mime[path.extname(file)]||'application/octet-stream');res.end(fs.readFileSync(file));
 });
 await new Promise(resolve=>server.listen(0,'127.0.0.1',resolve));
  station.origin=`http://127.0.0.1:${server.address().port}`;
  station.close=()=>new Promise(resolve=>server.close(resolve));
  return station;
}
