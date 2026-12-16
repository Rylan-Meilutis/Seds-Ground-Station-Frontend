// Map layers in static/ground_map/13_layers.js: what each overlay element, marker and track
// belongs to (the Layers sheet's ids), and that a hidden layer is left out of what the 2D map
// draws while its data is kept. Data: tests/fixtures (flight-predict mocks, the recovery search
// contract fixture).
const {test}=require('node:test');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const vm=require('node:vm');
const path=require('node:path');
const source=(d=>fs.readdirSync(d).sort().map(f=>fs.readFileSync(path.join(d,f),'utf8')).join(''))(path.join(__dirname,'../static/ground_map'));
const json=p=>JSON.parse(fs.readFileSync(path.join(__dirname,'fixtures',p),'utf8'));
const plan=json('flight-predict-mock/plan.json').overlay;
const los=json('flight-predict-mock/los-predicting.json').overlay;
const search=json('backend-contract/recovery-search/status.json');
const searchOverlay=(function find(o){if(o&&typeof o==='object'){if(o.kind==='search_coverage'&&Array.isArray(o.areas))return o;for(const v of Object.values(o)){const f=find(v);if(f)return f;}}return null;})(search);

function runtime(layers){
 const listeners={};
 const window={addEventListener(t,f){(listeners[t]||=[]).push(f);},localStorage:{getItem(){return null;},setItem(){}},dispatchEvent(e){for(const f of listeners[e.type]||[])f(e);return true;},__gs26_map_layers:layers||{}};
 class CustomEvent{constructor(type,init){this.type=type;this.detail=init&&init.detail;}}
 const c=vm.createContext({window,document:{getElementById(){return null;}},navigator:{},console,Uint8Array,ArrayBuffer,URL,Headers,Response,setTimeout,clearTimeout,setInterval,clearInterval,requestAnimationFrame:()=>0,cancelAnimationFrame(){},performance,CustomEvent});
 vm.runInContext(source,c);
 return c;
}
const run=(c,code,vars={})=>{Object.assign(c,vars);return JSON.parse(JSON.stringify(vm.runInContext(code,c)));};
const layersOf=(c,overlay)=>run(c,`(()=>{const o=normalizeMapOverlays([ov])[0];const out=[];for(const [part,list] of [["track",o.tracks],["area",o.areas],["marker",o.markers]])for(const e of list)out.push(part+":"+(e.id)+"="+mapOverlayLayerId(o,part,e));return out;})()`,{ov:overlay});

test('the flight plan, a loss-of-signal prediction and a search each land under their toggles',()=>{
 const c=runtime();
 assert.deepEqual(layersOf(c,plan),['track:boost=flight_plan','track:coast=flight_plan','track:drogue=flight_plan','track:main=flight_plan','area:landing_ellipse=landing_area','marker:landing=landing_spot','marker:apogee=flight_plan']);
 assert.deepEqual(layersOf(c,los),['track:predicted_path=signal_loss','area:position_uncertainty=signal_loss','area:landing_ellipse=landing_area','marker:last_fix=signal_loss','marker:predicted_position=signal_loss','marker:landing=landing_spot']);
 assert.ok(searchOverlay,'the search fixture has a coverage overlay');
 const s=layersOf(c,searchOverlay);
 assert.ok(s.some(x=>x.endsWith('=searchers')),'searcher tracks');
 assert.ok(s.filter(x=>x.startsWith('area:')).every(x=>x.endsWith('=searched_area')),'swaths and uncovered ground');
});

test('the station\'s live predictor (the Simulator page) draws under landing_area and predicted_path',()=>{
 const c=runtime();
 const status=json('backend-contract/live-prediction/status.json');
 for(const layer of ['landing_area','predicted_path']){
  const got=run(c,`(()=>{setGroundMapOverlays(layer,[ov]);const o=mergedMapOverlays().find(x=>x.id===layer);const out=new Set();for(const [part,list] of [["track",o.tracks],["area",o.areas],["marker",o.markers]])for(const e of list)out.add(mapOverlayLayerId(o,part,e));return [...out];})()`,{layer,ov:status.overlays[layer]});
  assert.deepEqual(got,layer === 'predicted_path' ? ['predicted_path', 'landing_spot'] : [layer],layer);
 }
});

test('a feature added later names its layer: stable overlay ids, providers and layer fields',()=>{
 const c=runtime();
 const area={id:'zone',kind:'ellipse',polygon:[[31,-102],[31.1,-102],[31.1,-102.1]]};
 // The Simulator's predicted landing zone (stable id "landing_area") and predicted path.
 assert.deepEqual(layersOf(c,{id:'landing_area',kind:'prediction',areas:[area]}),['area:zone=landing_area']);
 assert.deepEqual(layersOf(c,{id:'sim',kind:'prediction',layer:'predicted_path',tracks:[{id:'p',points:[[31,-102,100],[31.1,-102,200]]}]}),['track:p=predicted_path']);
 assert.deepEqual(layersOf(c,{id:'sim2',kind:'whatever',tracks:[{id:'predicted_path',points:[[31,-102,100],[31.1,-102,200]]}]}),['track:predicted_path=predicted_path']);
 // The shared searched area (stable id "searched_area"), from its provider.
 assert.equal(run(c,'(()=>{setGroundMapOverlays("searched_area",[ov]);const o=mergedMapOverlays().find(x=>x.id==="merged");return mapOverlayLayerId(o,"area",o.areas[0]);})()',{ov:{id:'merged',kind:'coverage',areas:[area]}}),'searched_area');
 // Anything else gets its own toggle by kind.
 assert.deepEqual(layersOf(c,{id:'w',kind:'weather_cell',areas:[area]}),['area:zone=overlay.weather_cell']);
 assert.equal(run(c,'mapOverlayLayerId({id:"x",kind:"k"},"area",{layer:"<bad>"})'),'overlay.k','an unusable layer name is ignored');
});

test('a hidden layer is not drawn or labelled; the data stays',()=>{
 const c=runtime({landing_area:false,landing_spot:false,flight_plan:false});
 const out=run(c,'(()=>{setGroundMapOverlays("flight_plan",[ov]);const r=mapOverlayFeatureCollection(mergedMapOverlays());return {features:r.collection.features.map(f=>f.properties.role+":"+f.properties.id),labels:r.labels.length,kept:window.__gs26_map_overlays[0].tracks.length};})()',{ov:plan});
 assert.deepEqual(out.features,[],'the plan\'s tracks, apogee, landing point and ellipse are hidden');
 assert.equal(out.labels,0);
 assert.equal(out.kept,4,'the overlay is still published to the 3D view and the cards');
 // Shown again: drawn again.
 const back=run(c,'(()=>{window.__gs26_map_layers={};return mapOverlayFeatureCollection(mergedMapOverlays()).collection.features.length;})()');
 assert.equal(back,7);
});

test('the rocket, the viewer, the guide line and each station are separate',()=>{
 const c=runtime({rocket:false,'station.rrls':false});
 const r=run(c,`(()=>{setGroundMapStations([{role:"gs",lat:43,lon:-78},{role:"rrls",lat:43.1,lon:-78},{role:"pad",lat:43.2,lon:-78}]);
  const show=shownOverlaySourceParts();
  const fc=overlayFeatureCollection([43.3,-78],[43.4,-78],90,show.stations,[],NaN,show);
  return {roles:fc.features.map(f=>f.properties.role+(f.properties.station?"."+f.properties.station:"")),state:groundMapLayerState()};})()`);
 assert.deepEqual(r.roles,['station.gs','station.pad','user','user-heading','guide']);
 assert.deepEqual(r.state.stations,['gs','pad']);
 assert.equal(r.state.hidden,'rocket,station.rrls');
 // null draws everything (other callers).
 assert.equal(run(c,'overlayFeatureCollection([43.3,-78],[43.4,-78],90,[],[],NaN).features.length'),4);
});

test('the sheet hears what the map has to draw',()=>{
 const c=runtime();
 const kinds=run(c,`(()=>{setGroundMapStations([{role:"pad",lat:43.2,lon:-78}]);setGroundMapOverlays("los",[ov]);return window.gs26MapLayerKinds().map(k=>k.id);})()`,{ov:los});
 assert.deepEqual(kinds,['station.pad','signal_loss','landing_area','landing_spot']);
 assert.equal(run(c,'typeof window.gs26MapOverlayLayer'),'function');
});

test('the visibility a style layer starts with follows the choices',()=>{
 const c=runtime({me:false,actual_path:false});
 const style=run(c,'makeMapStyle("https://t/{z}/{x}/{y}.png",12).layers.filter(l=>l.layout&&l.layout.visibility).map(l=>l.id+"="+l.layout.visibility)');
 assert.ok(style.includes('gs26-user-layer=none')&&style.includes('gs26-user-heading-layer=none'));
 assert.ok(style.includes('gs26-rocket-layer=visible')&&style.includes('gs26-guide-layer=visible'));
 assert.equal(run(c,'styleLayerMapLayerId({id:"gs26-flight-track-line"})'),'actual_path');
 assert.equal(run(c,'styleLayerMapLayerId({id:"landing_area-fill"})'),'landing_area','another feature\'s layer named after its id');
 assert.equal(run(c,'styleLayerMapLayerId({id:"x",metadata:{"gs26:layer":"predicted_path"}})'),'predicted_path');
 assert.equal(run(c,'styleLayerMapLayerId({id:"gs26-raster-layer"})'),'','the base map is never hidden');
});

test('the guide line is a thin rounded accent line over a soft halo, recoloured with the theme',()=>{
 const c=runtime();
 const guide=run(c,'makeMapStyle("https://t/{z}/{x}/{y}.png",12).layers.filter(l=>l.id==="gs26-guide-halo-layer"||l.id==="gs26-guide-layer")');
 assert.deepEqual(guide.map(l=>l.id),['gs26-guide-halo-layer','gs26-guide-layer'],'the halo under the line');
 const [halo,line]=guide;
 for(const l of guide){assert.equal(l.layout['line-cap'],'round');assert.equal(l.layout['line-join'],'round');assert.equal(l.layout.visibility,'visible');}
 assert.equal(line.paint['line-color'],'#7cc6ff','the default accent (no theme yet), not a status red');
 assert.ok(line.paint['line-width']<=2,'thin');
 assert.ok(Array.isArray(line.paint['line-dasharray']),'softly dashed');
 assert.ok(halo.paint['line-width']>line.paint['line-width']&&halo.paint['line-blur']>0&&halo.paint['line-opacity']<1,'a wider, blurred, translucent halo');
 assert.equal(run(c,'styleLayerMapLayerId({id:"gs26-guide-halo-layer"})'),'guide','the halo hides with the guide switch');
 // The theme's colours: the accent and the page background as the halo.
 const themed=runtime();
 themed.getComputedStyle=()=>({getPropertyValue:n=>({'--gs26-info-accent':' #1d4ed8','--gs26-app-background':'#f8fafc '})[n]||''});
 themed.document.documentElement={};
 const colours=run(themed,'guideLineColors()');
 assert.deepEqual(colours,{accent:'#1d4ed8',halo:'#f8fafc'});
 // A theme change re-colours the drawn line.
 const painted=run(themed,`(()=>{const out=[];groundMap={getLayer:()=>true,setPaintProperty:(id,k,v)=>out.push(id+"."+k+"="+v)};guideLineThemeKey="";applyGuideLineTheme();applyGuideLineTheme();return out;})()`);
 assert.deepEqual(painted,['gs26-guide-layer.line-color=#1d4ed8','gs26-guide-halo-layer.line-color=#f8fafc'],'once per change');
});

test('an area, point and path in one supplied overlay switch independently with their labels', () => {
 const c = runtime();
 const overlay = {id:'predicted_path', kind:'prediction',
  tracks:[{id:'way', points:[[1,1],[1,2]]}],
  areas:[{id:'zone', kind:'landing_zone', label:'Example area', polygon:[[1,1],[2,1],[1,2]]}],
  markers:[{id:'point', kind:'landing', label:'Example spot', lat_deg:1, lon_deg:2}]};
 const inspect = choices => run(c, `(() => {
  window.__gs26_map_layers = choices;
  const out = mapOverlayFeatureCollection(normalizeMapOverlays([input]));
  return [out.collection.features.map(f=>f.properties.id).sort(),out.labels.map(l=>l.text).sort()];
 })()`, {choices,input:overlay});
 assert.deepEqual(inspect({landing_area:false}), [['point','way'], ['Example spot']]);
 assert.deepEqual(inspect({landing_spot:false}), [['way','zone'], ['Example area']]);
 assert.deepEqual(inspect({predicted_path:false}), [['point','zone'], ['Example area','Example spot']]);
});
