// Two invented utility logbooks with different IDs, times, values and configuration.
export const winter = {id:'ledger-winter', label:'Winter register', start_ms:300000, end_ms:310000};
export const summer = {id:'ledger-summer', label:'Summer register', start_ms:1200000, end_ms:1210000};
export const rows = [winter, summer].map(row => ({
    ...row, bytes:230, active:false, kind:'capture', event_type:'hitl',
}));
export const pathFor = (row, resource) => '/api/recordings/'+row.id+'/replay/'+resource;
const attachment = {...rows[0], id:'sidecar', kind:'attachment', label:'Paper sidecar'};
const layout = {version:1, main_tabs:['state','vehicle','data'], connection_tab:{sections:[]},
    actions_tab:{actions:[]}, state_tab:{states:[]}, data_tab:{tabs:[]}};
const catalog = {origin:'capture', diagrams:[['flight','Journal sheet'],['test_fire','Shelf sheet']].map(([id,title]) => ({
    schema:1, id, title, view_box:[0,0,400,180], readings:[{
        id:'meter', label:'Meter', x:80, y:70, value:{telemetry:'LEVEL',sender:'West'}, unit:'cm', precision:0,
    }],
}))};

export function gate() {
    let release;
    const pending = new Promise(resolve => { release = resolve; });
    return {pending, release};
}

export function peer({list=rows, listCode=200, listWait, contextCode=200, wrongIdentity=false, hold}={}) {
    return {async read(path) {
        if (path === '/api/recordings') {
            if (listWait) await listWait;
            return listCode === 200 ? {json:[...list,attachment]} : {status:listCode,json:{reason:'Archive unavailable.'}};
        }
        if (path === '/api/recordings/store') return {json:{groups:[{captures:list.map(row => ({
            ...row, manifest:{station_mode:'hitl', result:'Register complete', event_start_ms:row.start_ms}, attachments:[],
        }))}]}};
        if (path === '/api/flight_review/live') return {json:{}};
        if (path === '/api/burn_reports') return {json:{reports:[]}};
        if (hold?.path === path) {
            await hold.pending;
            hold.released = true;
        }
        for (const row of rows) {
            const prefix = pathFor(row,'');
            if (!path.startsWith(prefix)) continue;
            switch (path.slice(prefix.length)) {
            case 'context':
                if (contextCode !== 200) return {status:contextCode,json:{reason:'Archive unavailable.'}};
                return {json:{recording:wrongIdentity?'other-ledger':row.id, replay:true, read_only:true,
                    source_kind:'recording', recorded_mode:'hitl', configuration_id:row.id===summer.id?'Register revision B':null,
                    hitl:true, mode_source:'manifest', default_view:'normal', view_options:['normal','test_fire'],
                    view_profiles:[{id:'normal',label:'Journal',tabs:['overview']},{id:'test_fire',label:'Shelf',tabs:['overview']}],
                    start_ms:row.start_ms, end_ms:row.end_ms, upper_id:2, diagram_catalog:catalog,
                    series:[{data_type:'LEVEL',sender_id:'West',rows:2}]}};
            case 'layout': return {json:layout};
            case 'overlays': return {json:{}};
            case 'events': return {json:{recording:row.id,events:[],next:null}};
            case 'alerts': return {json:{alerts:[]}};
            case 'trajectory': return {json:{recording:row.id,points:[],events:[]}};
            case 'video': return {json:{recording:row.id,start_ms:row.start_ms,end_ms:row.end_ms,clips:[]}};
            case 'window': return {json:{rows:(row.id===summer.id ? [17,28] : [7,13]).map((value,i) => ({
                id:i+1, timestamp_ms:row.start_ms+i*5000, valid_until_ms:row.end_ms, sender_id:'West', data_type:'LEVEL', values:[value],
            })), seeds:[], has_more:false, next_id:2}};
            }
        }
    }};
}
