// The shared searched area (`searched_area` overlay, backend contract fixture
// recovery-search/searched-area.json) through static/ground_map/: a fill in
// each user's own colour without an outline, one label per user, and the
// stable overlay id the map's "Searched area" layer toggles.
const {test}=require('node:test');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const vm=require('node:vm');
const path=require('node:path');
const source=(d=>fs.readdirSync(d).sort().map(f=>fs.readFileSync(path.join(d,f),'utf8')).join(''))(path.join(__dirname,'../static/ground_map'));
const doc=JSON.parse(fs.readFileSync(path.join(__dirname,'fixtures/backend-contract/recovery-search/searched-area.json'),'utf8'));
function runtime(){
 const window={addEventListener(){},localStorage:{getItem(){return null;},setItem(){}},dispatchEvent(){return true;}};
 const context=vm.createContext({window,document:{getElementById(){return null;}},navigator:{},console,Uint8Array,ArrayBuffer,URL,Headers,Response,setTimeout,clearTimeout,setInterval,clearInterval,requestAnimationFrame:()=>0,cancelAnimationFrame(){},performance,CustomEvent:class{constructor(t,i){this.type=t;this.detail=i&&i.detail;}}});
 vm.runInContext(source,context);
 return context;
}

test('two users: one fill each in the station colour, no outline, labelled once',()=>{
 const c=runtime();c.overlay=doc.overlay;
 const {collection,labels}=JSON.parse(JSON.stringify(vm.runInContext('mapOverlayFeatureCollection(normalizeMapOverlays([overlay]))',c)));
 const areas=collection.features.filter(f=>f.properties.role==='ov-area');
 assert.equal(areas.length,doc.overlay.areas.length);
 assert.deepEqual(areas.map(a=>a.properties.color).sort(),doc.users.map(u=>u.color).sort());
 assert.ok(areas.every(a=>a.properties.opacity===0&&a.properties.fillOpacity>0.2),'filled, no outline');
 assert.ok(areas.every(a=>a.properties.overlay==='searched_area'),'the stable layer id');
 assert.deepEqual(labels.map(l=>l.text).sort(),doc.users.map(u=>u.label).sort());
});

test('an invalid colour falls back to the palette; other kinds ignore area colours',()=>{
 const c=runtime();
 c.overlay={id:'searched_area',kind:'searched_area',areas:[{id:'a',kind:'searched_area',color:'red;x',polygon:[[31.7,-102],[31.71,-102],[31.71,-102.01]]},
  {id:'u',kind:'uncovered',color:'#123456',polygon:[[31.72,-102],[31.73,-102],[31.73,-102.01]]}]};
 const {collection}=JSON.parse(JSON.stringify(vm.runInContext('mapOverlayFeatureCollection(normalizeMapOverlays([overlay]))',c)));
 const [area,uncovered]=collection.features.filter(f=>f.properties.role==='ov-area');
 assert.equal(area.properties.color,'#22c55e');
 assert.equal(uncovered.properties.color,'#ef4444');
});
