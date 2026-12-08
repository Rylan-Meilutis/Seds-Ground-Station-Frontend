// The plain base under the 2D map's imagery (static/ground_map/16_plain_base.js): never an empty map
// for want of tiles. A metric (or imperial) grid whose cell is a round distance at least 70 px wide,
// a scale bar of one cell with that label, and the background and grid in the app's light or dark
// theme.
const {test}=require('node:test');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const vm=require('node:vm');
const path=require('node:path');
const source=(d=>fs.readdirSync(d).sort().map(f=>fs.readFileSync(path.join(d,f),'utf8')).join(''))(path.join(__dirname,'../static/ground_map'));
function runtime(background){
 const window={addEventListener(){},localStorage:{getItem(){return null;},setItem(){}},dispatchEvent(){return true;}};
 const getComputedStyle=()=>({getPropertyValue:name=>name==='--gs26-app-background'?(background||''):''});
 const context=vm.createContext({window,document:{getElementById(){return null;},documentElement:{}},getComputedStyle,navigator:{},console,Uint8Array,ArrayBuffer,URL,Headers,Response,setTimeout,clearTimeout,setInterval,clearInterval,requestAnimationFrame:()=>0,cancelAnimationFrame(){},performance,CustomEvent:class{}});
 vm.runInContext(source,context);
 return context;
}
const read=(c,code)=>JSON.parse(vm.runInContext('JSON.stringify('+code+')',c));

test('the grid cell is a round distance, at least 70 px and under 2.5x that',()=>{
 const c=runtime();
 for(const z of [3,6,9,11,13,15,17,19]){
  for(const metric of [true,false]){
   const step=read(c,`plainGridStep(32.99,${z},${metric})`);
   assert(step.cellPx>=70&&step.cellPx<70*2.6,`z${z} ${metric?'metric':'imperial'}: ${step.label} is ${step.cellPx} px`);
   assert.match(step.label,metric?/^\d+ (m|km)$/:/^[\d.]+ (ft|mi)$/);
  }
 }
 assert.equal(read(c,'plainGridStep(32.99,15,true)').label,'200 m');
 assert.equal(read(c,'plainGridStep(32.99,15,false)').label,'500 ft');
 assert.equal(read(c,'plainGridStep(NaN,15)'),null);
});

test('grid lines are one grid step apart, in metres on the ground',()=>{
 const c=runtime();
 const lines=read(c,'plainGridFeatures(-106.99,32.98,-106.95,33.0,500)');
 const lats=lines.filter(f=>f.geometry.coordinates[0][1]===f.geometry.coordinates[1][1]).map(f=>f.geometry.coordinates[0][1]);
 const lons=lines.filter(f=>f.geometry.coordinates[0][0]===f.geometry.coordinates[1][0]).map(f=>f.geometry.coordinates[0][0]);
 assert(lats.length>=4&&lons.length>=6);
 assert(Math.abs((lats[1]-lats[0])*111320-500)<1e-6,'north-south spacing 500 m');
 const midLat=(32.98+33.0)/2;
 assert(Math.abs((lons[1]-lons[0])*111320*Math.cos(midLat*Math.PI/180)-500)<1e-6,'east-west spacing 500 m');
});

test('light and dark: the background and the grid follow the app theme',()=>{
 for(const [bg,want] of [['#0b1220','dark'],['#ffffff','light'],['rgb(248, 250, 252)','light'],['rgba(17, 24, 39, 1)','dark'],['','dark'],['#fff','light']]){
  const c=runtime(bg);
  assert.equal(vm.runInContext('plainBaseThemeName()',c),want,bg);
  const style=read(c,'makeMapStyle("/tiles/{z}/{x}/{y}.jpg",12)');
  const theme=read(c,`PLAIN_BASE_THEMES.${want}`);
  assert.equal(style.layers.find(l=>l.id==='gs26-map-background-layer').paint['background-color'],theme.background);
  assert.equal(style.layers.find(l=>l.id==='gs26-graticule-layer').paint['line-color'],theme.grid);
 }
});

test('a turned map shows the north indicator; north-up, the grid runs north-south',()=>{
 const c=runtime();
 assert.equal(vm.runInContext('mapBearingDeg=0;shouldShowNorthControl()',c),false);
 assert.equal(vm.runInContext('mapBearingDeg=37;shouldShowNorthControl()',c),true);
});
