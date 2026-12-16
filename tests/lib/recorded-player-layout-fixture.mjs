import fs from 'node:fs';
import path from 'node:path';
import assert from 'node:assert/strict';

export const savedSource={id:'telemetry:recorded-replay',kind:'telemetry',view:'recorded_replay',label:'Saved recording',transparent:false,stream_id:null};
const saved='/api/media-assets/recorded-vehicle';
const origin='http://station.invalid';
const staticFiles=new Map([
    ['/api/media-assets/program','station_ui/pages/program.html'],[saved,'station_ui/pages/recorded-vehicle.html'],
    ...['program-art','program-studio','stream-sequence-visuals'].map(id=>['/assets/'+id+'.js','station_ui/scripts/'+id+'.js']),
    ...['saved-replay-player','vehicle-renderer','software-renderer','replay-scene','three.module','three.core','GLTFLoader','BufferGeometryUtils'].map(id=>['/assets/three/'+id+'.js','station_ui/rendering/three/'+id+'.js'])
]);
const inert=new Set(['/assets/stay-awake.js','/assets/hls.min.js','/assets/program-diagram.js','/assets/program-audio.js']);
export const modes={
    scene:{query:'&scene=saved',publicLive:false,expected:'Shelf A'},
    source:{query:'&source=telemetry%3Arecorded-replay',publicLive:false,expected:'Shelf A'},
    other:{query:'&scene=saved',switchPublic:true,publicLive:true,expected:'Shelf A'},
    singleOther:{query:'&source=telemetry%3Arecorded-replay',switchPublic:true,publicLive:true,expected:'Shelf A'},
    monitor:{query:'&monitor=1',publicLive:true,expected:'Lobby B'},
    audience:{query:'',publicLive:true,expected:'Lobby B'},
    stopped:{query:'',publicLive:false,expected:null},
    denied:{query:'&scene=saved',publicLive:true,denied:true,expected:null},
};
const examples={
    shelf:{name:'Shelf A',id:'reading-room.db',bytes:[38,165,230],start:946684800000},
    lobby:{name:'Lobby B',id:'lobby.db',bytes:[244,139,54],start:946771200000}
};
function marker(bytes) {
    const coords=Float32Array.from([-1,-1,0,1,-1,0,0,1,0]);
    const buffer=Buffer.from(coords.buffer);
    return {asset:{version:'2.0'},scene:0,scenes:[{nodes:[0]}],nodes:[{name:'Paper marker',mesh:0}],
        meshes:[{primitives:[{attributes:{POSITION:0},material:0}]}],materials:[{doubleSided:true,pbrMetallicRoughness:{baseColorFactor:[...bytes.map(c=>c/255),1],metallicFactor:0,roughnessFactor:1}}],
        buffers:[{byteLength:buffer.byteLength,uri:'data:application/octet-stream;base64,'+buffer.toString('base64')}],
        bufferViews:[{buffer:0,byteOffset:0,byteLength:buffer.byteLength,target:34962}],
        accessors:[{bufferView:0,componentType:5126,count:3,type:'VEC3',min:[-1,-1,0],max:[1,1,0]}]};
}
export async function attach(page,mode,{exact=false}={}) {
    const ledger={saved:[],states:[],models:[],blocked:[],errors:[],actions:[],sockets:[]};
    const seen=[];
    let onAir=mode.switchPublic?'shelf':'lobby';
    page.setDefaultTimeout(7000);
    await page.exposeFunction('unexpectedSavedPreviewAction',type=>ledger.actions.push(type));
    await page.addInitScript(()=>{
        for(const type of ['click','submit'])document.addEventListener(type,event=>{
            event.preventDefault();event.stopImmediatePropagation();void window.unexpectedSavedPreviewAction(type);
        },true);
    });
    page.on('pageerror',error=>ledger.errors.push(error.message));
    await page.context().routeWebSocket('**/*',ws=>{ledger.sockets.push('unexpected socket');ws.close();});
    const selection=q=>q.get('scene')==='saved' || q.get('source')===savedSource.id;
    const selector=q=>({scene:q.get('scene'),source:q.get('source'),ticketOK:q.get('ticket')==='EXAMPLE',extra:q.has('unrelated')});
    await page.context().route('**/*',async route=>{
        const req=route.request(),url=new URL(req.url()),p=url.pathname,q=url.searchParams;
        if(req.method()!=='GET' || url.origin!==origin) {
            ledger.blocked.push({reason:req.method()!=='GET'?'non-read request':'unexpected origin',path:p});return route.abort();
        }
        if(p==='/api/media-assets/program/state') {
            ledger.states.push({...selector(q),onAir});
            const scene={scene_id:'saved',name:'Saved reading room',mode:q.has('source')?'source':q.has('scene')?'preview':'program',
                take_seq:1,program_bar:false,transition:{kind:'cut',duration_ms:0},slots:[{id:'main',x:0,y:0,width:100,height:100,z:0,source:savedSource}]};
            return route.fulfill({json:{server_now_ms:Date.now(),main_stream:{live:mode.publicLive},broadcast:{label:'Reading room',layout:'studio',delay_seconds:0,replay:null},streams:[],studio:scene,telemetry:{stats:[],phase:'Unknown'}}});
        }
        const isPage=p===saved, kind=p.slice(saved.length+1);
        if(isPage || ['state','window','trajectory'].some(k=>p===saved+'/'+k)) {
            const key=selection(q)?'shelf':onAir,example=examples[key];
            seen.push(url);
            ledger.saved.push({kind:isPage?'document':kind,...selector(q),selected:key,recording:q.get('recording_id')});
            if(!isPage) {
                if(!exact && ((mode.denied && key==='shelf') || (!mode.publicLive && key==='lobby')))return route.fulfill({status:403,json:{reason:'Saved item unavailable'}});
                const plan={recording_id:example.id,upper_id:2,start_ms:example.start,end_ms:example.start+1000,position_ms:0,paused:true,speed:1};
                if(kind!=='state' && (q.get('recording_id')!==example.id || q.get('upper_id')!=='2')){
                    ledger.blocked.push({reason:'unmatched archive window',path:p});return route.fulfill({status:409,json:{}});
                }
                const json=kind==='state'?{plan,config:{model_url:'/fixtures/'+key+'.gltf'},server_now_ms:example.start,data_source:{label:mode.caption ?? example.name}}
                    :{recording_id:example.id,upper_id:plan.upper_id,rows:[],seeds:[],has_more:false,points:[]};
                return route.fulfill({json});
            }
        }
        if(p==='/fixtures/shelf.gltf' || p==='/fixtures/lobby.gltf'){
            const key=path.basename(p,'.gltf');ledger.models.push(key);
            return route.fulfill({contentType:'model/gltf+json',body:JSON.stringify(marker(examples[key].bytes))});
        }
        if(inert.has(p))return route.fulfill({contentType:'text/javascript',body:'/* unused in the saved-media fixture */'});
        if(staticFiles.has(p)) {
            const file=staticFiles.get(p);
            return route.fulfill({contentType:file.endsWith('.html')?'text/html':'text/javascript',body:fs.readFileSync(file)});
        }
        ledger.blocked.push({reason:'unexpected path',path:p});return route.abort();
    });
    return {ledger,seen,changePublicRecording(){assert(mode.switchPublic);onAir='lobby';},async visit(query=mode.query){await page.goto(origin+'/api/media-assets/program?ticket=EXAMPLE'+query+'&unrelated=discard');},
        isolated(){for(const k of ['blocked','errors','actions','sockets'])assert.deepEqual(ledger[k],[],k);}};
}
