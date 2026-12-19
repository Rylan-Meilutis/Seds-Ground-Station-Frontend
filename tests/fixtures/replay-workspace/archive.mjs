// Invented, dated notebook readings. All ordinary, rolling and attachment identities differ.
import assert from 'node:assert/strict';

const start = Date.UTC(2025, 3, 12, 14, 6, 0);
function entry(id, label, offset, type, kind = 'capture') {
    const start_ms = start + offset;
    return {id, label, title:label, kind, event_type:type, active:false, bytes:240,
        start_ms, end_ms:start_ms + 12000};
}
export const first = entry('west-register.db', 'West register', 0, 'manual');
export const second = entry('east-register.db', 'East register', 86400000, 'last_five_minutes');
export const empty = entry('empty-register.db', 'Empty register', 172800000, 'manual');
export const savedRun = entry('shelf-study.db', 'Shelf study', -86400000, 'hitl');
export const active = {...entry('open-register.db', 'Open register', 345600000, 'manual'),active:true};
export const rolling = entry('rolling-register.db', 'Rolling register', 259200000, '', 'rolling');
export const attachment = entry('index-card.db', 'Index card', 0, '', 'attachment');
export const saved = [empty, second, first, savedRun];
const archives = new Map(saved.map(row => [row.id, row]));
export const mark = 'Shelf count recorded';

export function readings(row) {
    if (row.id === empty.id) return [];
    const startValue = row.id === first.id ? 17 : 34;
    return [0, 6000, 12000].map((offset,i) => ({
        id:i+1, timestamp_ms:row.start_ms+offset, valid_until_ms:row.start_ms+offset+1500,
        sender_id:'Shelf', data_type:'BOOK_DEPTH', values:[startValue + i*5],
    }));
}
function context(row) {
    const samples = readings(row);
    const diagrams = samples.length ? [{schema:1,id:'meter-desk',title:'Register desk',view_box:[0,0,400,180],
        readings:[{id:'depth',label:'Shelf depth',x:50,y:65,value:{telemetry:'BOOK_DEPTH',sender:'Shelf'},unit:'cm',precision:0}]}] : [];
    return {recording:row.id,replay:true,read_only:true,source_kind:'recording',recorded_mode:'normal',
        default_view:'normal',view_options:['normal'],view_profiles:[{id:'normal',label:'Archive',tabs:['overview','data']}],
        mode_source:'manifest',start_ms:row.start_ms,end_ms:row.end_ms,upper_id:samples.length,
        diagram_catalog:{origin:'capture',diagrams},
        series:samples.length ? [{data_type:'BOOK_DEPTH',sender_id:'Shelf',rows:samples.length}] : []};
}
export const layout = {version:1,branding:{app_name:'Sample archive',dashboard_title:'Sample archive'},
    main_tabs:['state','vehicle','data'],connection_tab:{sections:[]},actions_tab:{actions:[]},state_tab:{states:[]},
    data_tab:{tabs:[{id:'BOOK_DEPTH',label:'Shelf depth',channels:['Depth'],unit:'cm'}]}};
const events = row => row.id===empty.id ? [] : [{id:'shelf-note',timestamp_ms:row.start_ms+6000,
    kind:'note',label:mark,provenance:'Archive notebook'}];

export function localDocument() {
    return {name:'reading-room.seds-replay.json',mimeType:'application/json',
        buffer:Buffer.from(JSON.stringify({format:'seds-replay',version:1,recording:first.id,
            start_ms:first.start_ms,end_ms:first.end_ms,upper_id:3,replay_context:context(first),
            layout,boards:[{sender_id:'Shelf',board_label:'Shelf meter'}],samples:readings(first),alerts:[],overlays:{}}))};
}
function recordingStore() {
    const groups=[
        ['manual','Notebook recordings'],
        ['last_five_minutes','Last 5 minutes'],
        ['hitl','Saved studies'],
    ].map(([event_type,title])=>({
        event_type,title,captures:saved.filter(row=>row.event_type===event_type).map(row=>({
            id:row.id,event_type:row.event_type,title:row.title,label:row.label,bytes:row.bytes,
            manifest:{label:row.label,station_mode:'normal',event_start_ms:row.start_ms,event_end_ms:row.end_ms,
                window_start_ms:row.start_ms,window_end_ms:row.end_ms},
            attachments:row.id===first.id ? [{id:attachment.id,bytes:attachment.bytes}] : [],
        })),
    }));
    return {always_on:false,is_admin:false,groups,legacy:[],in_progress:[],
        captures_bytes:saved.reduce((bytes,row)=>bytes+row.bytes,attachment.bytes)};
}
export function archiveReply(url, state) {
    const path=url.pathname;
    if(path==='/api/recordings')return {json:[rolling,...saved,active,attachment]};
    if(path==='/api/recordings/store')return {json:recordingStore()};
    const match=/^\/api\/recordings\/([^/]+)\/replay(?:\/(context|layout|window|overlays|alerts|trajectory|video|events))?$/.exec(path);
    if(!match)return null;
    const row=archives.get(decodeURIComponent(match[1]));
    assert.ok(row,'An attachment or non-saved recording was opened');
    if(!state.viewData || (state.denied && state.denied===row.id))return {status:403,json:{reason:'Access to this notebook was withdrawn.'}};
    const data=readings(row);
    switch(match[2]){
    case 'context': return {json:context(row)};
    case 'layout': return {json:layout};
    case 'window': {
        const q=url.searchParams;
        assert.ok(q.has('start_ms')&&q.has('end_ms')&&q.has('upper_id'),'Recorded window requires explicit bounds');
        const from=Number(q.get('start_ms')),to=Number(q.get('end_ms')),after=Number(q.get('after_id')??0);
        assert.ok(Number.isSafeInteger(from)&&Number.isSafeInteger(to)&&from<=to);
        const types=JSON.parse(q.get('types')??'["BOOK_DEPTH"]');
        const eligible=data.filter(r=>r.id<=Number(q.get('upper_id'))&&types.includes(r.data_type));
        const rows=eligible.filter(r=>r.timestamp_ms>=from&&r.timestamp_ms<=to&&r.id>after);
        return {json:{rows,seeds:eligible.filter(r=>r.timestamp_ms<from).slice(-1),has_more:false,next_id:rows.at(-1)?.id??after}};
    }
    case 'overlays': return {json:{series:data.length ? [{label:'Shelf depth',unit:'cm',points:data.flatMap((r,i)=>i===data.length-1?[[r.timestamp_ms,r.values[0]]]:[[r.timestamp_ms,r.values[0]],[r.valid_until_ms+1,null]])}] : []}};
    case 'alerts': return {json:[]};
    case 'trajectory': return {json:{recording:row.id,points:[],events:[]}};
    case 'video': return {json:{recording:row.id,start_ms:row.start_ms,end_ms:row.end_ms,clips:[]}};
    case 'events': return {json:{recording:row.id,events:events(row),next:null}};
    default: return {json:{recording:row.id,start_ms:row.start_ms,end_ms:row.end_ms,upper_id:data.length}};
    }
}
