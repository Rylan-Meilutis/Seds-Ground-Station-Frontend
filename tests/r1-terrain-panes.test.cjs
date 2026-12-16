const {test}=require('node:test');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const path=require('node:path');
const vm=require('node:vm');
const script=fs.readFileSync(path.resolve(__dirname,'../src/telemetry_dashboard/replay/workspace/terrain/pane.js'),'utf8');

function drawing() {
    const lines=[], dots=[], listeners=new Map();
    const context=new Proxy({moveTo:(x,y)=>lines.push(['move',x,y]),lineTo:(x,y)=>lines.push(['line',x,y]),arc:(x,y)=>dots.push([x,y])},
        {get(target,key){return target[key]??(()=>{});}});
    const canvas=()=>({style:{},clientWidth:320,clientHeight:200,getContext:()=>context,
        remove(){this.removed=true;}});
    const surface={style:{},append(c){this.canvas=c;},addEventListener:(event,fn)=>listeners.set(event,fn)};
    const caption={};
    const follow={addEventListener(name,fn){this[name]=fn;},setAttribute(name,v){this[name]=v;}};
    const root={dataset:{},ownerDocument:{getElementById:()=>follow},isConnected:true,querySelector:q=>q==='[data-terrain-surface]'?surface:
        q==='[data-terrain-note]'?caption:null};
    return {root,surface,caption,canvas,lines,dots,follow};
}

test('two panes use separate cursors and a disposed recording cannot paint a successor',async()=>{
    const west=drawing(),east=drawing();
    let current=west;
    const window={};const ctx={window,document:{createElement:()=>current.canvas()},
        getComputedStyle:()=>({color:'#182431',getPropertyValue:()=>''}),devicePixelRatio:1,
        ResizeObserver:class{observe(){} disconnect(){}}, AbortController};
    vm.runInNewContext(script,ctx);
    const row=(t,latitude,extra={})=>({timestamp_ms:t,latitude,longitude:5,altitude_m:9,...extra});
    const source=(name,generation,points)=>({recording:name,generation,points});
    const left=window.GS26RecordedTerrain.mount(west.root,source('west',1,[row(100,1),row(200,2),row(300,3,{break_before:true})]));
    current=east;
    const right=window.GS26RecordedTerrain.mount(east.root,source('east',2,[row(500,2)]));
    left.seek(200);right.seek(500);
    assert.equal(west.root.dataset.recordedFix,'200');
    assert.equal(east.root.dataset.recordedFix,'500');
    left.seek(250);assert.equal(west.root.dataset.recordedFix,'');
    assert.equal(east.root.dataset.mapCursor,'500');
    left.seek(100);assert.equal(west.root.dataset.recordedFix,'100');
    const oldCanvas=west.surface.canvas;
    current=west;
    const replacement=window.GS26RecordedTerrain.mount(west.root,source('third',3,[row(700,3)]));
    replacement.seek(700);
    left.seek(100);left.complete();
    assert.deepEqual(Array.from(await left.prepare('/app-assets',{})),[]);
    assert.equal(oldCanvas.removed,true);
    assert.equal(west.root.dataset.mapRecording,'third');
    assert.equal(west.root.dataset.recordedFix,'700');
    assert.equal(east.root.dataset.mapRecording,'east');
    right.dispose();replacement.dispose();
});

test('a file containing only missing or receiver-zero coordinates does not get a marker',()=>{
    const pane=drawing(),window={};
    vm.runInNewContext(script,{window,document:{createElement:pane.canvas},getComputedStyle:()=>({color:'blue',getPropertyValue:()=>''}),
        devicePixelRatio:1,ResizeObserver:class{observe(){}disconnect(){}},AbortController});
    const mounted=window.GS26RecordedTerrain.mount(pane.root,{recording:'empty',generation:1,
        points:[{timestamp_ms:50,latitude:0,longitude:0,altitude_m:0},null]});
    mounted.seek(50);
    assert.equal(pane.root.dataset.recordedFix,'');
    assert.equal(pane.follow.hidden,true);
    assert.equal(pane.caption.textContent,'No recorded track.');
    mounted.dispose();
});

test('Follow moves the camera to a saved fix, holds it in a gap and releases it without seeking',()=>{
    const pane=drawing(),window={};
    vm.runInNewContext(script,{window,document:{createElement:pane.canvas},getComputedStyle:()=>({color:'blue',getPropertyValue:()=>''}),
        devicePixelRatio:1,ResizeObserver:class{observe(){}disconnect(){}},AbortController});
    const points=[{timestamp_ms:100,latitude:2,longitude:3,altitude_m:5},
        {timestamp_ms:200,latitude:2,longitude:3.001,altitude_m:6},
        {timestamp_ms:500,latitude:2,longitude:3.002,altitude_m:8,break_before:true}];
    const view=window.GS26RecordedTerrain.mount(pane.root,{recording:'shelf',generation:5,points});
    view.seek(100);const centre=pane.dots.at(-1);
    view.seek(200);assert.notDeepEqual(pane.dots.at(-1),centre,'Default camera holds its initial position');
    pane.follow.click();assert.equal(pane.follow['aria-pressed'],'true');
    assert.equal(pane.root.dataset.mapCursor,'200');
    assert.deepEqual(pane.dots.at(-1),centre,'Follow centres the second saved fix');
    const count=pane.dots.length;
    view.seek(300);assert.equal(pane.follow.disabled,true);assert.equal(pane.dots.length,count);
    view.seek(500);assert.equal(pane.follow.disabled,false);assert.deepEqual(pane.dots.at(-1),centre);
    pane.follow.click();assert.equal(pane.follow['aria-pressed'],'false');
    view.seek(100);assert.notDeepEqual(pane.dots.at(-1),centre,'The released camera stays at its last anchor');
    view.dispose();
});
