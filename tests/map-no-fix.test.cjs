// No fix is no position: the maps never draw the viewer, the guide line or a
// station at (0, 0) or from a missing value, and the 2D (static/ground_map/)
// and 3D (replay-scene.js validLatLon) runtimes apply the same rule as
// src/geo_position.rs.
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
const read=(c,code)=>JSON.parse(vm.runInContext('JSON.stringify('+code+')',c));
const roles=(c,rocket,user)=>read(c,`overlayFeatureCollection(${JSON.stringify(rocket)},${JSON.stringify(user)},90,[],[]).features.map(f=>f.properties.role)`);
const NO_FIX=[null,[0,0],[NaN,-78.8],[43,Infinity],[null,null]];
const COOKE=[42.9999829,-78.7915133],FURNAS=[43.00193,-78.78707];

test('no viewer fix: no viewer marker, no heading and no guide line',()=>{
 const c=runtime();
 for(const user of NO_FIX){
  const drawn=roles(c,FURNAS,user);
  assert(!drawn.includes('user')&&!drawn.includes('user-heading')&&!drawn.includes('guide'),JSON.stringify([user,drawn]));
  assert(drawn.includes('rocket'));
 }
 assert.deepEqual(roles(c,FURNAS,COOKE).sort(),['guide','rocket','user','user-heading']);
});

test('no rocket fix: no rocket marker and no guide line',()=>{
 const c=runtime();
 for(const rocket of NO_FIX){
  const drawn=roles(c,rocket,COOKE);
  assert(!drawn.includes('rocket')&&!drawn.includes('guide'),JSON.stringify([rocket,drawn]));
 }
});

test('a (0, 0) or missing viewer never becomes the anchor the map follows or draws',()=>{
 const c=runtime();
 vm.runInContext('updateGroundMapMarkers(43.00193,-78.78707,0,0);',c);
 assert.equal(read(c,'lastUserLatLng'),null);
 assert.equal(read(c,'currentUserAnchorLatLng()'),null);
 assert.equal(read(c,'getLastUserLatLng()'),null);
 vm.runInContext('userMarkerDisplayedLatLng=[0,0];',c);
 assert.equal(read(c,'currentUserAnchorLatLng()'),null,'a stale (0, 0) visual is not an anchor');
 vm.runInContext('updateGroundMapMarkers(NaN,NaN,null,null);',c);
 assert.equal(read(c,'[lastRocketLatLng,lastUserLatLng]').every(v=>v===null),true);
});

// docs/native-map-and-gse.md "No fix, no dot": the viewer's dot (and its heading cone) shows only a
// fix of this session from the location source, and goes when the source has none.
function storedRuntime(stored){
 const c=runtime();
 const key=read(c,'MAP_STATE_STORAGE_KEY');
 c.window.localStorage={getItem:k=>k===key?JSON.stringify(stored):null,setItem(k,v){c.saved=v;}};
 return c;
}
const drawnUser=c=>{
 const anchor=read(c,'currentUserAnchorLatLng()');
 const roles=read(c,'overlayFeatureCollection(lastRocketLatLng,currentUserAnchorLatLng(),90,[],[]).features.map(f=>f.properties.role)');
 return {anchor,roles,user:read(c,'[window.__gs26_user_lat??null,window.__gs26_user_lon??null]')};
};

test('a previous session\'s position is never restored as the viewer: restart with no fix draws no dot',()=>{
 // Older builds stored the viewer's last position with the map view.
 const c=storedRuntime({lat:43,lon:-78.79,zoom:15,userLat:COOKE[0],userLon:COOKE[1]});
 vm.runInContext('loadPersistedMapState();',c);
 assert.equal(read(c,'lastUserLatLng'),null);
 assert.equal(read(c,'userMarkerHasLiveFix'),false);
 // The app starts with no fix: the 2D map, its heading cone and the window copy the 3D view reads stay empty.
 vm.runInContext('updateGroundMapMarkers(FURNAS_LAT,FURNAS_LON,NaN,NaN);'.replace('FURNAS_LAT',FURNAS[0]).replace('FURNAS_LON',FURNAS[1]),c);
 const d=drawnUser(c);
 assert.equal(d.anchor,null);
 assert(!d.roles.includes('user')&&!d.roles.includes('user-heading'),JSON.stringify(d.roles));
 assert.deepEqual(d.user,[null,null],'nothing for the 3D view to draw');
 // And the view saved again keeps no position.
 vm.runInContext('lastUserLatLng=['+COOKE+'];persistMapState();',c);
 assert(c.saved&&!('userLat' in JSON.parse(c.saved))&&!('userLon' in JSON.parse(c.saved)),c.saved);
});

test('a fix draws the dot; the source losing it removes the dot, its cone and its glide',()=>{
 const c=runtime();
 // Each update applies at once (no marker-sync throttle between them).
 vm.runInContext(`lastMarkerSyncAtMs=0;updateGroundMapMarkers(${FURNAS},${COOKE});`,c);
 assert.deepEqual(read(c,'lastUserLatLng'),COOKE);
 assert.deepEqual(read(c,'[window.__gs26_user_lat,window.__gs26_user_lon]'),COOKE);
 // A held fix (the same fix again, standing still) stays.
 vm.runInContext(`lastMarkerSyncAtMs=0;updateGroundMapMarkers(${FURNAS},${COOKE});`,c);
 assert.deepEqual(read(c,'lastUserLatLng'),COOKE);
 // The source has no fix any more.
 vm.runInContext(`lastMarkerSyncAtMs=0;userMarkerDisplayedLatLng=[${COOKE}];updateGroundMapMarkers(${FURNAS},NaN,NaN);`,c);
 const d=drawnUser(c);
 assert.equal(read(c,'lastUserLatLng'),null);
 assert.equal(d.anchor,null,'no dot');
 assert(!d.roles.includes('user')&&!d.roles.includes('user-heading')&&!d.roles.includes('guide'),JSON.stringify(d.roles));
 assert.equal(read(c,'userMotionTrack.fix'),null,'nothing left to dead-reckon from');
 assert.equal(read(c,'userGpsStability'),null,'no accepted position held back for the next empty update');
 // A later empty update does not bring the old position back.
 vm.runInContext(`lastMarkerSyncAtMs=0;updateGroundMapMarkers(${FURNAS},NaN,NaN);`,c);
 assert.equal(read(c,'currentUserAnchorLatLng()'),null);
});

test('the 3D view reads the window position, which the native bridge clears with the fix',()=>{
 const bridge=fs.readFileSync(path.join(__dirname,'../src/telemetry_dashboard/map/map_tab/js_bridge.rs'),'utf8');
 assert.match(bridge,/delete window\.__gs26_user_lat; delete window\.__gs26_user_lon;/);
 const scene=fs.readFileSync(path.join(__dirname,'../station_ui/rendering/three/map-3d.js'),'utf8');
 assert.match(scene,/pair\('__gs26_user_lat', '__gs26_user_lon'\)/,'the 3D dot comes only from the window position');
});

test('stations served at (0, 0) or without coordinates are not drawn',()=>{
 const c=runtime();
 const kept=read(c,'normalizeStationMarkers([{role:"gs",lat:0,lon:0},{role:"rrls",lat:null,lon:null},{role:"pad",lat:43.00193,lon:-78.78707}])');
 assert.deepEqual(kept.map(s=>s.role),['pad']);
});

test('without a viewer or rocket fix the map centres on the pad, then the viewer\'s first fix',()=>{
 const c=runtime();const jumps=[];c.jumps=jumps;
 vm.runInContext('groundMap={getZoom(){return 7;},jumpTo(o){jumps.push(o);},getBounds(){return {getWest(){return -100;},getSouth(){return 30;},getEast(){return -98;},getNorth(){return 32;}};},getSource(){return null;},getCenter(){return {lat:31,lng:-99};},getBearing(){return 0;}};currentMaxZoom=15;',c);
 vm.runInContext('lastRocketLatLng=null;lastUserLatLng=null;followUserEnabled=false;mapMovedByViewer=false;setGroundMapStations([{role:"gs",lat:43.0,lon:-78.79},{role:"pad",lat:43.00193,lon:-78.78707}]);maybeAutoCenterOnUser();',c);
 assert.equal(jumps.length,1,'once');
 assert.deepEqual(Array.from(jumps[0].center),[-78.78707,43.00193],'the pad first');
 vm.runInContext('lastUserLatLng=[42.9999829,-78.7915133];maybeAutoCenterOnUser();',c);
 assert.equal(jumps.length,2);
 assert.deepEqual(Array.from(jumps[1].center),[-78.7915133,42.9999829]);
 const none=runtime();const quiet=[];none.jumps=quiet;
 vm.runInContext('groundMap={getZoom(){return 7;},jumpTo(o){jumps.push(o);}};lastUserLatLng=[0,0];setGroundMapStations([{role:"pad",lat:0,lon:0}]);maybeAutoCenterOnUser();',none);
 assert.equal(quiet.length,0,'never centres on (0, 0)');
});

test('the 2D and 3D runtimes share the position rule',async()=>{
 const c=runtime();
 const scene=fs.readFileSync(path.join(__dirname,'../station_ui/rendering/three/replay-scene.js'));
 const {validLatLon}=await import('data:text/javascript;base64,'+scene.toString('base64'));
 for(const [lat,lon] of [[0,0],[-0,0],[5e-7,-5e-7],[NaN,1],[1,Infinity],[null,null],['43','-78'],[43,-78.8],[0,32.5],[51.5,0],[85,180],[-85,-180],[43,181]]){
  const twoD=vm.runInContext(`isUsableLatLng(${JSON.stringify(lat)},${JSON.stringify(lon)})`,c);
  assert.equal(twoD,validLatLon(lat,lon),JSON.stringify([lat,lon]));
 }
});
