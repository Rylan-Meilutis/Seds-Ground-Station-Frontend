// A hand-authored environmental notebook. No source files or map services are read.
import {execFileSync} from 'node:child_process';
import {createHash} from 'node:crypto';
import {crc32, deflateSync} from 'node:zlib';
import {localDocument} from './archive.mjs';
import {clip as colourClip} from '../saved-video/peer.mjs';

// A four-sided inset border and an upper-left marker make frame cropping
// visible in the review pictures. Keep the timed colour change at two seconds.
const clip=execFileSync('ffmpeg',['-v','error','-threads','1','-i','pipe:0',
    '-vf','drawbox=x=2:y=2:w=60:h=44:c=white:t=1,drawbox=x=6:y=6:w=6:h=4:c=white:t=fill',
    '-an','-c:v','libx264','-threads','1','-pix_fmt','yuv420p',
    '-movflags','frag_keyframe+empty_moov+default_base_moof','-f','mp4','pipe:1'],{input:colourClip});

export const notebook = {
    id: 'willow-marsh.db', title: 'Willow Marsh survey',
    start: Date.UTC(2025, 3, 12, 14, 6), anchor: 12, gap: 18, duration: 30,
};
export const millis = seconds => notebook.start + seconds * 1000;
const seconds = [0, 3, 6, 9, 12, 15, 22, 25, 28, 30];
export const sensors = [
    {id:'west', label:'West water level', type:'WEST_LEVEL', unit:'cm', values:[67,69,71,70,72,73,74,73,72,72]},
    {id:'east', label:'East water level', type:'EAST_LEVEL', unit:'cm', values:[63,64,66,65,67,67,69,68,68,67]},
    {id:'water', label:'Water temperature', type:'WATER_TEMP', unit:'°C', values:[16.8,16.9,17.1,17.3,17.5,17.4,17.6,17.8,17.7,17.6]},
    {id:'air', label:'Air temperature', type:'AIR_TEMP', unit:'°C', values:[19.2,19.4,19.3,19.5,19.6,19.7,19.9,19.8,19.6,19.5]},
];
export const atAnchor = s => s.values[seconds.indexOf(notebook.anchor)] + ' ' + s.unit;

function diagram(crowded) {
    const channels = sensors.map(({id,label,type,unit},i) => ({
        id, label, value:{telemetry:type,sender:'Notebook'}, unit,
        x:[118,444,118,444][i], y:i<2?153:194, anchor:'middle', precision:i<2?0:1,
    }));
    const frames=[{id:'reach',label:'Marsh transect',x:5,y:4,w:550,h:235}];
    if(crowded){
        frames.push({id:'next',label:'Field book',x:330,y:250,w:225,h:65});
        channels.push({...channels[0],id:'reference',label:'Reference level',x:118,y:254});
    }
    return {schema:1,id:'wetland',title:'Wetland observation points',view_box:[0,0,560,crowded?325:246],
        frames,
        nodes:[
            {id:'west-gauge',kind:'sensor',label:'West gauge',x:46,y:57,w:144,h:55},
            {id:'east-gauge',kind:'sensor',label:'East gauge',x:370,y:57,w:144,h:55},
        ],
        edges:[{id:'walk',from:'west-gauge',to:'east-gauge',kind:'mechanical',
            points:[[190,85],[370,85]]}], readings:channels};
}

const tileX=17500, tileY=15400, zoom=15;
const lon=(tileX+.5)/2**zoom*360-180;
const lat=Math.atan(Math.sinh(Math.PI*(1-2*(tileY+.5)/2**zoom)))*180/Math.PI;

// Small archived map rasters depicting the same invented stream across tile edges and zooms.
// The player itself must decode these PNGs, project the terrain, and draw the building meshes.
function chunk(name, body) {
    const tag=Buffer.from(name);
    const prefix=Buffer.alloc(4), suffix=Buffer.alloc(4);
    prefix.writeUInt32BE(body.length);
    suffix.writeUInt32BE(crc32(Buffer.concat([tag,body])));
    return Buffer.concat([prefix,tag,body,suffix]);
}
function mapTile(z, tx, ty) {
    const side=96, stride=1+3*side, rows=Buffer.alloc(side*stride);
    for(let j=0;j<side;j++)for(let i=0;i<side;i++){
        const x=(tx+(i+.5)/side)*2**(zoom-z)-tileX-.5;
        const y=(ty+(j+.5)/side)*2**(zoom-z)-tileY-.5;
        const stream=Math.abs(y-.095*Math.sin(5.1*x)+.34*x-.012);
        const grove=Math.sin(x*9+y*4)+.8*Math.cos(y*13-x*3);
        const path=Math.abs(y+.105+.17*x);
        const rgb=stream<.032?[43,115,157]:stream<.048?[200,184,124]:path<.008?[198,167,118]:
            grove>.6?[69,114,79]:grove<-.6?[132,154,91]:[162,177,113];
        const offset=j*stride+1+i*3;
        rgb.forEach((v,k)=>rows[offset+k]=v);
    }
    const header=Buffer.alloc(13);
    header.writeUInt32BE(side);header.writeUInt32BE(side,4);header[8]=8;header[9]=2;
    return Buffer.concat([Buffer.from([137,80,78,71,13,10,26,10]),chunk('IHDR',header),
        chunk('IDAT',deflateSync(rows)),chunk('IEND',Buffer.alloc(0))]).toString('base64');
}
function uint(value) {
    const bytes=[];
    while(value>=128){bytes.push((value%128)+128);value=Math.floor(value/128);}
    return [...bytes,value];
}
function ground() {
    const side=33, heights=Buffer.alloc(side*side*2);
    for(let row=0;row<side;row++)for(let col=0;col<side;col++){
        const v=38+18*Math.sin(col/6)*Math.cos(row/5)+7*Math.sin((col+row)/4);
        heights.writeUInt16LE(Math.round(v),2*(row*side+col));
    }
    const terrain={available:true,format:'gs26.heightmap',version:1,encoding:'u16le-base64',size:side,
        lat_deg:lat,lon_deg:lon,extent_m:12000,base_m:0,scale_m:.5,values:heights.toString('base64'),
        attribution:'Illustrative marsh relief'};
    // Three full-size survey buildings on the two banks. The v2 appearance records supply
    // two-storey profiles and warm wall colours against the cool water and vegetation.
    const sheds=[[2040,1730,135,90,105],[2290,1755,148,80,110],[1780,2300,115,100,97]];
    const rings=sheds.flatMap(([x,y,w,h,top])=>[top,0,4,2*x,2*y,2*w,0,0,2*h,2*w-1,0]);
    const finishes=[[184,112,75],[194,155,98],[174,98,76]].flatMap(rgb=>
        [255,7,2,1,5,1,2,...rgb,131,80,61]);
    const bytes=Buffer.concat([Buffer.from('GSB2'),Buffer.from([sheds.length,...rings].flatMap(uint)),Buffer.from(finishes)]);
    const buildings={available:true,format:'gs26.buildings',version:1,encoding:'gs26-bldg-v2-base64',
        tile_zoom:zoom,extent:4096,tiles:[{x:tileX,y:tileY,data:bytes.toString('base64')}],
        attribution:'Three survey buildings'};
    const terrain_tiles={};
    for(let z=12;z<=17;z++){
        const cx=Math.floor((tileX+.5)*2**(z-zoom)), cy=Math.floor((tileY+.5)*2**(z-zoom));
        const radius=z>=13&&z<=16?2:1;
        for(let dx=-radius;dx<=radius;dx++)for(let dy=-radius;dy<=radius;dy++){
            terrain_tiles[[z,cx+dx,cy+dy].join('/')]=mapTile(z,cx+dx,cy+dy);
        }
    }
    const transect=[[0,0],[12,12],[27,23],[45,29],[64,21],[79,10],[93,-5],[103,-17],[104,-29],[96,-39]];
    const points=seconds.map((s,i)=>({timestamp_ms:millis(s),latitude:lat+transect[i][1]/111320,
        longitude:lon+transect[i][0]/(111320*Math.cos(lat*Math.PI/180)),
        altitude_m:19+Math.round(Math.sin(i/3)*2),break_before:s===22}));
    const events=[[3,'West gauge noted'],[12,'Water sample logged'],[22,'East gauge noted']].map(
        ([s,label])=>({kind:'note',t_ms:millis(s),label}));
    return {terrain,buildings,terrain_tiles,trajectory:{points,events}};
}

export function wetlandFile({crowded=false}={}) {
    const doc=JSON.parse(localDocument().buffer);
    const samples=seconds.flatMap((s,i)=>sensors.map((channel,j)=>({
        id:1+i*sensors.length+j,timestamp_ms:millis(s),valid_until_ms:s===15?millis(17):millis(seconds[i+1]??notebook.duration+1)-1,
        sender_id:'Notebook',data_type:channel.type,values:[channel.values[i]]})));
    const makeTab=c=>({id:c.type,label:c.label,channels:[c.label],unit:c.unit});
    Object.assign(doc,{recording:crowded?notebook.id+'-margin':notebook.id,label:notebook.title,start_ms:notebook.start,end_ms:millis(notebook.duration),
        upper_id:samples.length,samples,boards:[{sender_id:'Notebook',board_label:'Marsh notebook'}],
        replay_extras:ground()});
    Object.assign(doc.replay_context,{recording:doc.recording,start_ms:doc.start_ms,end_ms:doc.end_ms,
        upper_id:samples.length,diagram_catalog:{origin:'capture',diagrams:[diagram(crowded)]},
        series:sensors.map(c=>({data_type:c.type,sender_id:'Notebook',rows:seconds.length}))});
    doc.layout.data_tab.tabs=sensors.map(makeTab);
    const series=[sensors[0],sensors[2]].map(c=>({label:c.label,source:'Marsh notebook',unit:c.unit,
        points:seconds.flatMap((s,i)=>s===15?[[millis(s),c.values[i]],[millis(17)+1,null]]:[[millis(s),c.values[i]]])}));
    const json=value=>Buffer.from(JSON.stringify(value));
    // The same timed calibration recording used in the historical-camera suite, at two
    // different source offsets. Both are decoded as real MP4 files by the replay player.
    const clips=[['Bank',9],['Marsh',5]].map(([stream,start])=>({stream,file:'1.mp4',kind:'video',
        path:'media/video/'+stream+'/1.mp4',media_type:'video/mp4',bytes:clip.length,
        start_ms:millis(start),end_ms:millis(start+12),timing:'name_local_time_and_last_write'}));
    const parts={'replay.json':json(doc),'derived/overlays.json':json({series}),
        'media/index.json':json({version:1,clips,video:{requested:true,recorded:true}})};
    for(const c of clips)parts[c.path]=clip;
    parts['manifest.json']=json({format:'gsreplay',version:1,source:{recording:doc.recording},
        time_range:{start_ms:doc.start_ms,end_ms:doc.end_ms},entries:Object.entries(parts).map(([name,bytes])=>({
            path:name,bytes:bytes.length,sha256:createHash('sha256').update(bytes).digest('hex'),
            ...(name==='derived/overlays.json'?{route:'/api/recordings/'+doc.recording+'/replay/overlays'}:{}),
        }))});
    // In-memory standard ZIP with fixed metadata so screenshots on both desks use identical inputs.
    const pack=[
        'import base64, io, json, sys, zipfile','buf = io.BytesIO()',
        'with zipfile.ZipFile(buf, "w") as archive:',
        '    for name, encoded in json.load(sys.stdin):',
        '        archive.writestr(zipfile.ZipInfo(name), base64.b64decode(encoded))',
        'sys.stdout.buffer.write(buf.getvalue())',
    ].join('\n');
    const buffer=execFileSync('python3',['-B','-c',pack],{
        input:JSON.stringify(Object.entries(parts).map(([name,bytes])=>[name,bytes.toString('base64')])),
        maxBuffer:8*1024*1024});
    return {name:crowded?'marsh-margin.gsreplay':'willow-marsh.gsreplay',mimeType:'application/octet-stream',buffer};
}
