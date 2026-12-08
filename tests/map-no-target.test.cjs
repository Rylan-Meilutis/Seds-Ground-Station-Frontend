// The 2D map with no tracked target: a metric grid base under the tiles and
// a one-time centre on the rocket's first fix, else the viewer's own position (static/ground_map/).
const {test}=require('node:test');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const vm=require('node:vm');
const path=require('node:path');
const source=(d=>fs.readdirSync(d).sort().map(f=>fs.readFileSync(path.join(d,f),'utf8')).join(''))(path.join(__dirname,'../static/ground_map'));
function runtime(){
 const window={addEventListener(){},localStorage:{getItem(){return null;},setItem(){}},dispatchEvent(){return true;}};
 const context=vm.createContext({window,document:{getElementById(){return null;}},navigator:{},console,Uint8Array,ArrayBuffer,URL,Headers,Response,setTimeout,clearTimeout,setInterval,clearInterval,requestAnimationFrame:()=>0,cancelAnimationFrame(){},performance,CustomEvent:class{}});
 vm.runInContext(source,context);
 return context;
}
function fakeMap(c){
 const jumps=[];
 c.jumps=jumps;
 vm.runInContext('groundMap={getZoom(){return 7;},jumpTo(o){jumps.push(o);},getBounds(){return {getWest(){return -100;},getSouth(){return 30;},getEast(){return -98;},getNorth(){return 32;}};},getSource(){return null;},getCenter(){return {lat:31,lng:-99};},getBearing(){return 0;}};currentMaxZoom=15;',c);
 return jumps;
}

test('the style always has a grid layer under the raster tiles',()=>{
 const c=runtime();
 const style=JSON.parse(JSON.stringify(vm.runInContext('makeMapStyle("/tiles/{z}/{x}/{y}.jpg",12)',c)));
 const ids=style.layers.map(l=>l.id);
 assert(ids.indexOf('gs26-graticule-layer')>ids.indexOf('gs26-map-background-layer'));
 assert(ids.indexOf('gs26-graticule-layer')<ids.indexOf('gs26-raster-layer'),'tiles cover the grid where they exist');
 assert(style.sources['gs26-graticule-source']);
});

test('grid lines: one every grid step, a handful across any view',()=>{
 const c=runtime();
 for(const [w,s,e,n,z] of [[-100,30,-98,32,9],[-78.8,43,-78.79,43.01,15],[-170,15,-50,72,3]]){
  const lines=vm.runInContext(`plainGridFeatures(${w},${s},${e},${n},plainGridStep(${(s+n)/2},${z}).stepM)`,c);
  assert(lines.length>=4&&lines.length<=400,`${lines.length} lines for ${w},${s},${e},${n}`);
 }
 assert.equal(vm.runInContext('plainGridFeatures(0,0,0,0,NaN).length',c),0);
});

test('the first fix centres the map on the viewer when there is no target',()=>{
 const c=runtime();const jumps=fakeMap(c);
 vm.runInContext('lastRocketLatLng=null;lastUserLatLng=[43.0008,-78.789];followUserEnabled=false;maybeAutoCenterOnUser();maybeAutoCenterOnUser();',c);
 assert.equal(jumps.length,1,'only once per map');
 assert.deepEqual(Array.from(jumps[0].center),[-78.789,43.0008]);
 assert.equal(jumps[0].zoom,13);
});

test('the target\'s first fix centres the map on it once, not on the viewer',()=>{
 // The station's default view (map_config) a continent away showed none of the flight, in 2D
 // and in the 3D view that takes the 2D map's view.
 const c=runtime();const jumps=fakeMap(c);
 vm.runInContext('lastUserLatLng=[43,-78.8];lastRocketLatLng=[31.7,-102.0];followUserEnabled=false;mapMovedByViewer=false;maybeAutoCenterOnUser();maybeAutoCenterOnUser();',c);
 assert.equal(jumps.length,1,'only once per map');
 assert.deepEqual(Array.from(jumps[0].center),[-102.0,31.7]);
 assert.equal(jumps[0].zoom,13,'at street zoom, not the default view\'s');
 vm.runInContext('lastRocketLatLng=null;maybeAutoCenterOnUser();',c);
 assert.equal(jumps.length,1,'the viewer\'s fix does not move it again');
});

test('a gesture or follow mode keeps the camera where it is',()=>{
 for(const setup of ['lastRocketLatLng=[31.7,-102.0];mapMovedByViewer=true;','mapMovedByViewer=true;','followUserEnabled=true;']){
  const c=runtime();const jumps=fakeMap(c);
  vm.runInContext(`lastRocketLatLng=null;followUserEnabled=false;mapMovedByViewer=false;${setup}lastUserLatLng=[43,-78.8];maybeAutoCenterOnUser();`,c);
  assert.equal(jumps.length,0,setup);
 }
 const c=runtime();const jumps=fakeMap(c);
 vm.runInContext('lastRocketLatLng=null;lastUserLatLng=null;maybeAutoCenterOnUser();',c);
 assert.equal(jumps.length,0,'no position: the configured default view stays');
});
