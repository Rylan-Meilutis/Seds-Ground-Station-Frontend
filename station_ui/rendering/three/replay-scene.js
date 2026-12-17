// Recorded GPS uses a mean-radius Earth reference; this is not a terrain survey.
export const EARTH_RADIUS_M = 6371008.8;
// The app's one position rule (src/geo_position.rs; isUsableLatLng in static/ground_map/):
// finite, within ±90/±180 and not (0, 0), which is what a receiver without a fix reports.
export function validLatLon(lat,lon) {
 return typeof lat==='number'&&typeof lon==='number'&&Number.isFinite(lat)&&Number.isFinite(lon)&&Math.abs(lat)<=90&&Math.abs(lon)<=180&&!(Math.abs(lat)<1e-6&&Math.abs(lon)<1e-6);
}
// Geometry only (any finite point, the local frame's maths): where a position enters from a
// receiver or the station, validLatLon decides whether it is a fix at all.
export function validGps(p) {
 return Array.isArray(p)&&p.length>=3&&p.slice(0,3).every(Number.isFinite)&&Math.abs(p[0])<=90&&Math.abs(p[1])<=180&&p[2]>=-20000&&p[2]<=10000000;
}
export function gpsToLocal(p,origin) {
 if(!validGps(p)||!validGps(origin))return null;
 const rad=Math.PI/180,lat=p[0]*rad,lon=p[1]*rad,a=origin[0]*rad,b=origin[1]*rad;
 const r=EARTH_RADIUS_M+p[2],r0=EARTH_RADIUS_M+origin[2];
 const dx=r*Math.cos(lat)*Math.cos(lon)-r0*Math.cos(a)*Math.cos(b);
 const dy=r*Math.cos(lat)*Math.sin(lon)-r0*Math.cos(a)*Math.sin(b);
 const dz=r*Math.sin(lat)-r0*Math.sin(a);
 // Three.js: east +X, up +Y, north -Z.
 return [-Math.sin(b)*dx+Math.cos(b)*dy,Math.cos(a)*Math.cos(b)*dx+Math.cos(a)*Math.sin(b)*dy+Math.sin(a)*dz,
  Math.sin(a)*Math.cos(b)*dx+Math.sin(a)*Math.sin(b)*dy-Math.cos(a)*dz];
}
export function recordedPath(points,origin,maxGapMs=5000) {
 const positions=[],times=[];let previous=null;
 for(const row of (Array.isArray(points)?points:[]).slice(0,8192)) {
  const gps=[row.latitude,row.longitude,row.altitude_m],position=gpsToLocal(gps,origin);
  if(!position||!Number.isFinite(row.timestamp_ms)){previous=null;continue;}
  if(previous&&row.timestamp_ms>previous.time&&row.break_before!==true&&(typeof row.break_before==='boolean'||row.timestamp_ms-previous.time<=maxGapMs)){
   positions.push(...previous.position,...position);times.push(row.timestamp_ms);
  }
  previous={position,time:row.timestamp_ms};
 }
 return {positions,times};
}
export function recordedSegments(points,origin,maxGapMs=5000) {return recordedPath(points,origin,maxGapMs).positions;}
export function visibleSegmentCount(times,at) {
 if(!Number.isFinite(at))return 0;
 let lo=0,hi=times.length;while(lo<hi){const mid=(lo+hi)>>>1;if(times[mid]<=at)lo=mid+1;else hi=mid;}return lo;
}

// Shared saved-replay geometry. Dimensions are illustrative, never a survey or
// a claim about hardware plumbing. No asset fetches or live data are used here.
export const REPLAY_VALVE_LIMIT=16,REPLAY_TANK_LIMIT=8;
export function configuredTankFraction(c){
 if(!c||typeof c!=='object')return null;
 const unit=typeof c.unit==='string'?c.unit.trim().toLowerCase():'';
 if(c.kind!=='tank'||!['%','percent','kg','g'].includes(unit)||!c.binding||typeof c.binding.data_type!=='string'||!c.binding.data_type.trim()||!Number.isFinite(c.value)||!Number.isFinite(c.min)||!Number.isFinite(c.max)||c.max<=c.min)return null;
 return Math.max(0,Math.min(1,(c.value-c.min)/(c.max-c.min)));
}
// Raw validity is authoritative; only saved canonical position words orient a handle.
export function replayValveState(value,row){
 if(value!==0&&value!==1)return 'unknown';
 const state=row?.state!==undefined?row.state:row?.[value===1?'true_label':'false_label'];
 if(state===undefined)return value===1?'open':'closed';
 const canonical=typeof state==='string'?state.trim().toLowerCase():'';
 return canonical==='open'||canonical==='closed'?canonical:'unknown';
}
// Station vehicle geometry (GET /api/vehicle/geometry, docs/vehicle-geometry.md):
// metres along the axis from the nose tip; the station generates it from its
// OpenRocket design, so nothing here is specific to one vehicle. Without it a
// neutral generic rocket is drawn.
export const VEHICLE_GEOMETRY_SCHEMA='gs26.vehicle_geometry',VEHICLE_GEOMETRY_VERSION=1;
const finiteAll=a=>Array.isArray(a)&&a.every(Number.isFinite);
export function vehicleGeometry(value){
 let g=value;if(typeof g==='string'){try{g=JSON.parse(g);}catch{return null;}}
 if(!g||typeof g!=='object'||g.schema!==VEHICLE_GEOMETRY_SCHEMA||g.version!==VEHICLE_GEOMETRY_VERSION)return null;
 const L=g.length_m,D=g.diameter_m;if(!Number.isFinite(L)||L<.1||L>200||!Number.isFinite(D)||D<=0||D>=L)return null;
 if(!Array.isArray(g.profile)||g.profile.length<2||g.profile.length>4096)return null;
 let last=-Infinity;for(const p of g.profile){if(!finiteAll(p)||p.length<2||p[1]<0||p[0]<last-1e-9||p[0]>L+1e-3)return null;last=p[0];}
 for(const f of g.fins||[])if(!f||!(f.count>=1&&f.count<=16)||!Array.isArray(f.planform)||f.planform.length>64||!f.planform.every(finiteAll)||!Number.isFinite(f.x_m))return null;
 return g;
}
export function genericVehicleGeometry(){
 const len=3,r=.075,nose=.6,rho=(r*r+nose*nose)/(2*r),profile=[];
 for(let i=0;i<=16;i++){const x=nose*i/16;profile.push([x,Math.max(0,Math.sqrt(Math.max(0,rho*rho-(nose-x)**2))+r-rho)]);}profile.push([len,r]);
 return {schema:VEHICLE_GEOMETRY_SCHEMA,version:VEHICLE_GEOMETRY_VERSION,source:{kind:'generic'},length_m:len,diameter_m:2*r,span_m:2*(r+.15),profile,
  sections:[{name:'Nose',role:'nose',kind:'nosecone',x0_m:0,x1_m:nose},{name:'Body',role:'airframe',kind:'bodytube',x0_m:nose,x1_m:len}],
  fins:[{name:'Fins',count:4,x_m:len-.32,root_radius_m:r,root_chord_m:.3,span_m:.15,thickness_m:.006,cant_deg:0,angle_offset_deg:45,planform:[[0,0],[.15,.15],[.27,.15],[.3,0]]}],
  internals:[],tanks:[],recovery:[{name:'Parachute',role:'main',diameter_m:1.5,line_length_m:2,separation_x_m:1.4}],separations:[{x_m:1.4}],rail_guides:[],
  nozzle:{x_m:len,exit_radius_m:.05,throat_radius_m:.022,length_m:.11,estimated:true},
  parts:[{name:'airframe-join',x0_m:1.35,x1_m:1.45}]};
}
const MATERIAL_COLORS=[[/carbon/i,0x2a2e33],[/alumin|steel|titanium|metal/i,0xb9c1c9],[/glass/i,0xe9e5dc],[/cardboard|paper|wood|ply/i,0xc9a878]];
function sectionColor(s){if(typeof s?.color==='string'&&/^#[0-9a-f]{6}$/i.test(s.color))return parseInt(s.color.slice(1),16);for(const [re,c] of MATERIAL_COLORS)if(re.test(s?.material||''))return c;return 0xcbd5e1;}
function radiusAt(profile,x){for(let i=1;i<profile.length;i++){const [a,ra]=profile[i-1],[b,rb]=profile[i];if(x>=a&&x<=b)return b-a>1e-12?ra+(rb-ra)*(x-a)/(b-a):Math.max(ra,rb);}return profile[profile.length-1][1];}
function clipProfile(profile,x0,x1){const out=[[x0,radiusAt(profile,x0)]];for(const p of profile)if(p[0]>x0&&p[0]<x1)out.push(p);out.push([x1,radiusAt(profile,x1)]);return out;}
// Builds the vehicle nose up (+Y), its axis on Y, centred on its length.
// Node names follow the bundled vehicle.glb, which motions and clips address:
// stage-1, nose, airframe-upper/-join/-lower, gimbal-pivot, engine, motor-flame,
// fin-pivot-N > fin, drogue-parachute, main-parachute.
export function buildVehicle(T,value,options={}){
 const g=vehicleGeometry(value)||genericVehicleGeometry(),opacity=options.opacity??1,segments=options.segments||32;
 const L=g.length_m,y=x=>L/2-x,profile=g.profile;
 const material=(color,o=opacity,metal=.15,rough=.55)=>new T.MeshStandardMaterial({color,roughness:rough,metalness:metal,transparent:o<1,opacity:o,depthWrite:o===1,side:T.DoubleSide});
 const lathe=(points,mat,name)=>{const v=points.map(([x,r])=>new T.Vector2(Math.max(r,1e-4),y(x))).reverse();const m=new T.Mesh(new T.LatheGeometry(v,segments),mat);m.name=name;return m;};
 const root=new T.Group();root.name='stage-1';root.userData={geometry:g,length_m:L};
 const parts=new Map((g.parts||[]).map(p=>[p.name,p]));
 const sections=Array.isArray(g.sections)&&g.sections.length?g.sections:[{name:'Body',role:'airframe',x0_m:0,x1_m:L}];
 const nose=sections.find(s=>s.role==='nose'),noseEnd=nose?nose.x1_m:0;
 const split=g.separations?.[0]?.x_m??L/2;
 const upper=new T.Group(),lower=new T.Group();upper.name='airframe-upper';lower.name='airframe-lower';
 for(const s of sections){
  if(s===nose){const m=lathe(clipProfile(profile,s.x0_m,s.x1_m),material(sectionColor(s)),'nose');m.userData={section:s.name,role:s.role};root.add(m);continue;}
  for(const [owner,a,b] of [[upper,s.x0_m,Math.min(s.x1_m,split)],[lower,Math.max(s.x0_m,split),s.x1_m]]){
   if(b-a<1e-6)continue;const m=lathe(clipProfile(profile,a,b),material(sectionColor(s)),s.name);m.userData={section:s.name,role:s.role};owner.add(m);
  }
 }
 root.add(upper,lower);
 const joinPart=parts.get('airframe-join'),j0=Math.max(noseEnd,Math.min(split-.004,joinPart?.x0_m??split)),j1=Math.min(L,Math.max(split+.004,joinPart?.x1_m??split));
 // The joint: a thin seam band at the separation (the coupler itself is inside).
 const jr=radiusAt(profile,split)*1.006,join=new T.Mesh(new T.CylinderGeometry(jr,jr,.012,segments,1,true),material(0x11161b,opacity,.2,.4));join.name='airframe-join';join.position.y=y(split);join.userData={x0_m:j0,x1_m:j1};root.add(join);
 for(const f of (g.fins||[]).slice(0,4)){
  const shape=new T.Shape(f.planform.map(([u,v])=>new T.Vector2(v,-u)));const t=Math.max(f.thickness_m||.004,.001);
  const rounded=f.cross_section==='rounded'||f.cross_section==='airfoil';
  const geom=new T.ExtrudeGeometry(shape,{depth:rounded?t*.4:t,bevelEnabled:rounded,bevelThickness:t*.3,bevelSize:Math.min(t*.3,.003),bevelSegments:2});geom.translate(0,0,-(rounded?t*.2:t/2));
  const chord=f.root_chord_m||Math.max(...f.planform.map(p=>p[0])),mat=material(sectionColor(f));
  for(let k=0;k<f.count;k++){
   const a=(f.angle_offset_deg||0)*Math.PI/180+k*2*Math.PI/f.count,pivot=new T.Group();pivot.name='fin-pivot-'+(root.children.filter(n=>n.name.startsWith('fin-pivot-')).length);
   pivot.position.set((f.root_radius_m||radiusAt(profile,f.x_m))*Math.cos(a),y(f.x_m+chord/2),(f.root_radius_m||radiusAt(profile,f.x_m))*Math.sin(a));pivot.rotation.y=-a;
   const fin=new T.Mesh(k?geom.clone():geom,k?mat.clone():mat);fin.name='fin';fin.position.y=chord/2;fin.rotation.x=(f.cant_deg||0)*Math.PI/180;pivot.add(fin);root.add(pivot);
  }
 }
 for(const [i,rb] of (g.rail_guides||[]).slice(0,4).entries()){
  const a=Math.PI/((g.fins?.[0]?.count)||3),r=radiusAt(profile,rb.x_m),m=new T.Mesh(new T.BoxGeometry(.016,.022,.016),material(0x1f2933));m.name='rail-button';m.userData={index:i};m.position.set((r+.006)*Math.cos(a),y(rb.x_m),(r+.006)*Math.sin(a));root.add(m);
 }
 const n=g.nozzle||{x_m:L,exit_radius_m:radiusAt(profile,L)*.7,throat_radius_m:radiusAt(profile,L)*.3,length_m:radiusAt(profile,L)*1.5};
 const throatX=n.x_m-(n.length_m||.1),gimbal=new T.Group();gimbal.name='gimbal-pivot';gimbal.position.y=y(throatX);root.add(gimbal);
 const nozzle=new T.Mesh(new T.LatheGeometry([new T.Vector2(n.exit_radius_m,-(n.length_m||.1)),new T.Vector2(n.throat_radius_m||n.exit_radius_m*.45,0),new T.Vector2((n.throat_radius_m||n.exit_radius_m*.45)*1.3,(n.length_m||.1)*.35)],segments),material(0x3b434b,opacity,.7,.35));nozzle.name='engine';gimbal.add(nozzle);
 const flameLength=Math.max(.6,L*.25),flame=new T.Mesh(new T.ConeGeometry(n.exit_radius_m*.95,flameLength,16,1,true),new T.MeshStandardMaterial({color:0xff7a26,emissive:0xff6a10,emissiveIntensity:.8,roughness:.8,metalness:0,transparent:true,opacity:.85,depthWrite:false,side:T.DoubleSide}));
 flame.name='motor-flame';flame.rotation.x=Math.PI;flame.position.y=-(n.length_m||.1)-flameLength/2;gimbal.add(flame);
 if(options.internals){
  const inner=new T.Group();inner.name='internals';root.add(inner);
  for(const i of (g.internals||[]).filter(i=>['motor_mount','tank'].includes(i.role)).slice(0,8)){const m=new T.Mesh(new T.CylinderGeometry(i.outer_radius_m,i.outer_radius_m,i.x1_m-i.x0_m,20),material(i.role==='tank'?0x9fd8f5:0x8a96a3,1,.5,.4));m.name=i.role==='tank'?'InternalTank':'MotorMount';m.position.y=y((i.x0_m+i.x1_m)/2);inner.add(m);}
  for(const t of (g.tanks||[]).filter(t=>t.external).slice(0,4)){const m=new T.Mesh(new T.CylinderGeometry(t.radius_m*.96,t.radius_m*.96,t.x1_m-t.x0_m,20),material(0x9fd8f5,1,.3,.4));m.name='InternalTank';m.position.y=y((t.x0_m+t.x1_m)/2);inner.add(m);}
 }
 const group=new T.Group();group.name='vehicle';group.add(root);
 if(options.parachutes!==false){
  for(const role of ['drogue','main']){
   const r=(g.recovery||[]).find(d=>d.role===role);if(!r)continue;
   const chute=new T.Group();chute.name=role+'-parachute';chute.position.y=y(r.separation_x_m??split);
   const radius=Math.max(.2,(r.diameter_m||1)/2),lift=Math.max(.5,(r.line_length_m||radius*2.5)*.9);
   const canopy=new T.Mesh(new T.SphereGeometry(radius,20,6,0,Math.PI*2,0,Math.PI*.42),new T.MeshStandardMaterial({color:role==='main'?0xe8eef3:0xf59e0b,roughness:.8,metalness:0,side:T.DoubleSide}));
   canopy.name=role+'-canopy';canopy.scale.y=.55;canopy.position.y=lift;chute.add(canopy);
   const rim=radius*Math.sin(Math.PI*.42),rimY=lift+radius*Math.cos(Math.PI*.42)*.55;
   for(let k=0;k<8;k++){const a=k*Math.PI/4,end=new T.Vector3(rim*Math.cos(a),rimY,rim*Math.sin(a)),len=end.length(),line=new T.Mesh(new T.CylinderGeometry(.006,.006,len,4),new T.MeshStandardMaterial({color:0x8b98a5}));line.name=role+'-line';line.position.copy(end).multiplyScalar(.5);line.quaternion.setFromUnitVectors(new T.Vector3(0,1,0),end.clone().normalize());chute.add(line);}
   group.add(chute);
  }
 }
 return group;
}

export function createReplayAssembly(T,mode='flight',geometry=null){
 const group=new T.Group();group.name=mode==='test_fire'?'ReplayMotorStand':'ReplayFlightVehicle';
 const moving=new T.Group();moving.name='RecordedAttitude';group.add(moving);
 const material=(color,opacity=1)=>new T.MeshStandardMaterial({color,roughness:.7,metalness:.12,transparent:opacity<1,opacity,depthWrite:opacity===1});
 const solid=(owner,name,geometry,color,position,rotation,opacity=1)=>{
  const mesh=new T.Mesh(geometry,material(color,opacity));mesh.name=name;mesh.position.set(...position);if(rotation)mesh.rotation.set(...rotation);owner.add(mesh);return mesh;
 };
 const box=(owner,name,size,color,position)=>solid(owner,name,new T.BoxGeometry(...size),color,position);
 const cylinder=(owner,name,radius,height,color,position,rotation,opacity=1)=>solid(owner,name,new T.CylinderGeometry(radius,radius,height,16),color,position,rotation,opacity);
 const vehicle=vehicleGeometry(geometry)||genericVehicleGeometry();group.userData.vehicleSource=vehicle.source?.kind||'generic';
 if(mode==='test_fire'){
  // The motor alone on the stand (its tank and chamber from the vehicle geometry), the rocket apart.
  const tankRow=(vehicle.tanks||[])[0],mount=(vehicle.internals||[]).find(i=>i.role==='motor_mount');
  const pieces=[tankRow&&{name:'StandOxidizerTank',x0:tankRow.x0_m,x1:tankRow.x1_m,r:tankRow.radius_m,color:0xcbd5e1},mount&&{name:'StandChamber',x0:mount.x0_m,x1:mount.x1_m,r:mount.outer_radius_m,color:0x94a3b8}].filter(Boolean);
  if(!pieces.length)pieces.push({name:'StandChamber',x0:0,x1:1.6,r:.08,color:0xcbd5e1});
  const x0=Math.min(...pieces.map(p=>p.x0)),x1=Math.max(...pieces.map(p=>p.x1)),span=x1-x0,mid=(x0+x1)/2,height=Math.max(...pieces.map(p=>p.r));
  const motor=new T.Group();motor.name='HorizontalMotor';motor.rotation.z=Math.PI/2;motor.position.set(0,.1,0);group.add(motor);
  for(const p of pieces)cylinder(motor,p.name,p.r,p.x1-p.x0,p.color,[0,mid-(p.x0+p.x1)/2,0]);
  const nozzleRow=vehicle.nozzle||{exit_radius_m:height*.7,length_m:height*1.4};
  solid(motor,'MotorNozzle',new T.CylinderGeometry(nozzleRow.throat_radius_m||nozzleRow.exit_radius_m*.45,nozzleRow.exit_radius_m,nozzleRow.length_m||.1,16),0x475569,[0,-span/2-(nozzleRow.length_m||.1)/2,0]);
  const base=span+1;box(group,'StandBase',[base,.15,1.4],0x64748b,[0,-1.5,0]);
  const cradle=.1-height-.03,baseTop=-1.425,column=cradle-.03-baseTop;
  for(const x of [-span*.35,span*.35]){box(group,'StandColumn',[.15,column,.15],0x94a3b8,[x,baseTop+column/2,0]);box(group,'MotorCradle',[.22,.06,height*4],0x64748b,[x,cradle,0]);}
  box(group,'InstrumentRail',[span*.9,.07,.1],0x38bdf8,[0,-.5,.65]);
  // The airframe apart from the stand, lying beside it, translucent.
  const apart=buildVehicle(T,vehicle,{opacity:.3,parachutes:false,segments:20});apart.name='AirframeReference';apart.rotation.z=Math.PI/2;apart.position.set(0,-1.5+.075+vehicle.diameter_m/2+(vehicle.span_m-vehicle.diameter_m)/2,-1.6);
  apart.getObjectByName('motor-flame').visible=false;group.add(apart);
  // The plume out of the stand nozzle, its length set by the recorded thrust or chamber pressure.
  const plumeLength=Math.max(1.2,span*.9),plume=new T.Group();plume.name='StandPlume';plume.position.y=-span/2-(nozzleRow.length_m||.1);motor.add(plume);
  const plumeGeometry=new T.ConeGeometry(nozzleRow.exit_radius_m*.95,1,16,1,true);plumeGeometry.rotateX(Math.PI);plumeGeometry.translate(0,-.5,0);
  const flameMesh=new T.Mesh(plumeGeometry,new T.MeshBasicMaterial({color:0xffb347,transparent:true,opacity:.9,depthWrite:false,blending:T.AdditiveBlending,side:T.DoubleSide}));flameMesh.name='StandPlumeCore';flameMesh.scale.y=plumeLength;plume.add(flameMesh);plume.visible=false;
  group.userData.plume={node:plume,core:flameMesh,length:plumeLength};
 }else{
  const rocket=buildVehicle(T,vehicle,{opacity:.4,internals:true,parachutes:true,segments:24});rocket.name='FlightVehicle';
  rocket.getObjectByName('nose').name='Nose';const flame=rocket.getObjectByName('motor-flame');flame.visible=false;moving.add(rocket);
  for(const role of ['drogue','main']){const chute=rocket.getObjectByName(role+'-parachute');if(chute)chute.visible=false;}
  group.userData.plume={node:flame,core:flame,length:1,flight:true,baseY:flame.position.y,flameLength:flame.geometry.parameters.height};
 }
 const plumeState=group.userData.plume,flightRocket=group.getObjectByName('FlightVehicle');
 const valves=[],tanks=[];
 function setLabel(owner,text){
  if(owner.labelText===text||typeof document==='undefined')return;
  if(!owner.labelCanvas){
   const canvas=document.createElement('canvas');canvas.width=384;canvas.height=64;
   const context=canvas.getContext('2d');if(!context)return;
   const texture=new T.CanvasTexture(canvas),sprite=new T.Sprite(new T.SpriteMaterial({map:texture,transparent:true,depthTest:false}));
   sprite.scale.set(1.3,.217,1);sprite.position.set(0,.3,.25);sprite.renderOrder=10;owner.part.add(sprite);
   Object.assign(owner,{labelCanvas:canvas,labelContext:context,labelTexture:texture});
  }
  const ctx=owner.labelContext;ctx.clearRect(0,0,384,64);ctx.fillStyle='#142534ed';ctx.fillRect(0,0,384,64);ctx.font='600 24px system-ui';ctx.fillStyle='#e4eff8';ctx.fillText(text.slice(0,27),8,41,368);owner.labelTexture.needsUpdate=true;owner.labelText=text;
 }
 function setRows(state){
  const valveRows=Array.isArray(state.valves)?state.valves.slice(0,REPLAY_VALVE_LIMIT):[];
  const tankRows=(Array.isArray(state.components)?state.components:[]).filter(c=>c&&c.kind==='tank').slice(0,REPLAY_TANK_LIMIT);
  while(valves.length<valveRows.length){
   const part=new T.Group(),index=valves.length;part.name='ValveIndicator'+index;
   part.position.set(mode==='test_fire'?-1.4+(index%4)*.9:1.05+(index%2)*.8,mode==='test_fire'?-1.05-Math.floor(index/4)*.4:1.5-Math.floor(index/2)*.47,.8);
   cylinder(part,'ValveBody',.13,.2,0x94a3b8,[0,0,0],[Math.PI/2,0,0]);
   const handle=box(part,'ValveHandle',[.42,.07,.07],0x64748b,[0,.05,.15]);group.add(part);valves.push({part,handle});
  }
  while(tanks.length<tankRows.length){
   const part=new T.Group(),index=tanks.length;part.name='SavedTankIndicator'+index;
   part.position.set(mode==='test_fire'?-2.2-index*.65:-.95-index*.65,mode==='test_fire'?-.55:.1,0);
   cylinder(part,'TankShell',.24,1.45,0xcbd5e1,[0,0,0],null,.22);
   const fluid=cylinder(part,'ConfiguredFillRange',.22,1.4,0x38bdf8,[0,-.7,0]);
   const unknown=box(part,'UnknownTankLevel',[.3,.07,.3],0x64748b,[0,0,0]);group.add(part);tanks.push({part,fluid,unknown});
  }
  for(let i=0;i<valves.length;i++){
   const row=valveRows[i],v=valves[i];v.part.visible=!!row;if(!row)continue;
   const status=replayValveState(row.value,row);v.part.userData={label:String(row.label||row.id||'Valve').slice(0,128),state:status};
   setLabel(v,`${v.part.userData.label}: ${typeof row.state==='string'?row.state:status}`);
   v.handle.rotation.z=status==='open'?Math.PI/2:status==='closed'?0:Math.PI/4;
   v.handle.material.color.setHex(status==='open'?0x22c55e:status==='closed'?0xf59e0b:0x64748b);
  }
  for(let i=0;i<tanks.length;i++){
   const row=tankRows[i],t=tanks[i];t.part.visible=!!row;if(!row)continue;
   const fraction=configuredTankFraction(row);t.part.userData={label:String(row.label||row.id||'Tank').slice(0,128),fraction};
   setLabel(t,`${t.part.userData.label}: ${fraction===null?'fill unknown':['kg','g'].includes(String(row.unit).trim().toLowerCase())?'configured mass':'configured fill'}`);
   t.fluid.visible=fraction!==null&&fraction>0;t.unknown.visible=fraction===null;
   if(fraction!==null){t.fluid.scale.y=Math.max(.0001,fraction);t.fluid.position.y=-.7+.7*fraction;}
  }
  const attitude=state.attitude;
  const known=Array.isArray(attitude)&&attitude.length===3&&attitude.every(Number.isFinite);
  moving.rotation.set(...(known&&mode!=='test_fire'?attitude.map(v=>T.MathUtils.degToRad(v)):[0,0,0]));
  // Flight state on the model: plume (0..1.25 of nominal), chutes deployed.
  const flight=state.flight&&typeof state.flight==='object'?state.flight:{};const plume=Number.isFinite(flight.plume)?Math.max(0,flight.plume):0;
  plumeState.node.visible=plume>0;
  if(plume>0){if(plumeState.flight){plumeState.core.scale.y=plume;plumeState.core.position.y=plumeState.baseY-(plume-1)*plumeState.flameLength/2;}else plumeState.core.scale.y=plumeState.length*plume;}
  for(const role of ['drogue','main']){const chute=flightRocket?.getObjectByName(role+'-parachute');if(chute)chute.visible=flight[role]===true;}
  group.userData={vehicleSource:group.userData.vehicleSource,plume:plumeState,flightState:{plume,drogue:flight.drogue===true,main:flight.main===true,phase:typeof flight.phase==='string'?flight.phase:null},mode:mode==='test_fire'?'test_fire':'flight',attitudeKnown:known,omittedValves:Math.max(0,(state.valves?.length||0)-REPLAY_VALVE_LIMIT),omittedTanks:Math.max(0,(Array.isArray(state.components)?state.components:[]).filter(c=>c&&c.kind==='tank').length-REPLAY_TANK_LIMIT)};
 }
 function dispose(){group.traverse(n=>{n.geometry?.dispose();for(const m of Array.isArray(n.material)?n.material:n.material?[n.material]:[]){m.map?.dispose();m.dispose();}});}
 return {group,valves,tanks,update:setRows,dispose};
}

// Standalone replay and the configured viewer share the same assembly. This
// small camera owns its listeners/RAF and redraws only after a seek or gesture.
export function mountReplayCanvas(T,SoftwareRenderer,container,mode,onStatus=()=>{},geometry=null){
 let renderer,software=false;
 try{renderer=new T.WebGLRenderer({alpha:false,antialias:false});}catch{renderer=new SoftwareRenderer();software=true;}
 renderer.setPixelRatio(Math.min(globalThis.devicePixelRatio||1,1.5));
 const canvas=renderer.domElement;canvas.style.cssText='display:block;width:100%;height:100%;touch-action:none;';canvas.tabIndex=0;canvas.dataset.scene=mode;canvas.setAttribute('aria-label','Drag to orbit the illustrative saved '+(mode==='test_fire'?'motor stand':'flight vehicle'));container.append(canvas);
 const scene=new T.Scene();scene.background=new T.Color(0x0f172a);scene.add(new T.HemisphereLight(0xffffff,0x334155,2.8));
 const light=new T.DirectionalLight(0xffffff,3);light.position.set(4,7,6);scene.add(light);
 const assembly=createReplayAssembly(T,mode,geometry);scene.add(assembly.group);
 const camera=new T.PerspectiveCamera(45,1,.05,100),target=new T.Vector3(0,0,0);
 let theta=.65,phi=1.15,distance=mode==='test_fire'?11:10,dirty=true,disposed=false,raf=0,drag=null,width=0,height=0,contextLost=false;
 const listeners=[];const listen=(target,name,fn,options)=>{target.addEventListener(name,fn,options);listeners.push(()=>target.removeEventListener(name,fn,options));};
 function redraw(){if(disposed||contextLost||!dirty||!container.isConnected||document.hidden)return;const w=Math.max(1,container.clientWidth),h=Math.max(1,container.clientHeight);if(w!==width||h!==height){width=w;height=h;renderer.setSize(w,h);camera.aspect=w/h;camera.updateProjectionMatrix();}camera.position.set(target.x+distance*Math.sin(phi)*Math.sin(theta),target.y+distance*Math.cos(phi),target.z+distance*Math.sin(phi)*Math.cos(theta));camera.lookAt(target);renderer.render(scene,camera);canvas.dataset.rendered='true';dirty=false;}
 function request(){dirty=true;canvas.dataset.rendered='false';if(!raf)raf=requestAnimationFrame(()=>{raf=0;redraw();});}
 listen(canvas,'pointerdown',e=>{drag={id:e.pointerId,x:e.clientX,y:e.clientY};canvas.setPointerCapture?.(e.pointerId);});
 listen(canvas,'pointermove',e=>{if(drag?.id!==e.pointerId)return;theta-=(e.clientX-drag.x)*.007;phi=Math.max(.15,Math.min(Math.PI-.15,phi+(e.clientY-drag.y)*.007));drag={id:e.pointerId,x:e.clientX,y:e.clientY};request();});
 listen(canvas,'pointerup',()=>{drag=null;});listen(canvas,'pointercancel',()=>{drag=null;});
 listen(canvas,'wheel',e=>{e.preventDefault();distance=Math.max(3,Math.min(30,distance*Math.exp(e.deltaY*.001)));request();},{passive:false});
 listen(canvas,'keydown',e=>{if(['ArrowLeft','ArrowRight','ArrowUp','ArrowDown','+','-','r','R'].includes(e.key)){e.preventDefault();if(e.key==='ArrowLeft')theta-=.15;if(e.key==='ArrowRight')theta+=.15;if(e.key==='ArrowUp')phi=Math.max(.15,phi-.15);if(e.key==='ArrowDown')phi=Math.min(Math.PI-.15,phi+.15);if(e.key==='+')distance=Math.max(3,distance/1.2);if(e.key==='-')distance=Math.min(30,distance*1.2);if(e.key.toLowerCase()==='r')reset();request();}});
 listen(document,'visibilitychange',request);
 listen(canvas,'webglcontextlost',e=>{e.preventDefault();contextLost=true;canvas.dataset.rendered='false';canvas.style.opacity='.25';onStatus('lost');});
 listen(canvas,'webglcontextrestored',()=>{contextLost=false;canvas.style.opacity='1';onStatus('ready');request();});
 const resize=new ResizeObserver(request);resize.observe(container);
 function reset(){theta=.65;phi=1.15;distance=mode==='test_fire'?11:10;request();}
 request();
 return {assembly,canvas,software,update:state=>{assembly.update(state);request();},reset,dispose:()=>{disposed=true;cancelAnimationFrame(raf);resize.disconnect();for(const remove of listeners)remove();assembly.dispose();renderer.dispose();renderer.forceContextLoss?.();canvas.remove();}};
}

// ---------------------------------------------------------------------------
// Flight replay engine: flight state on the model, the track by phase, terrain
// placement, overlays and camera modes. The vocabulary and the palette are the
// shared flight-plan contract (docs/recorded-vehicle-replay.md, "Flight state").
// The vehicle always comes from the station geometry; nothing here names one.
export const FLIGHT_PHASES=['pad','boost','coast','drogue','main','landed'];
// The landing area as on the Map tab (map-3d.js LANDING_COLOR / LANDING_FILL): a lavender outline and point, a purple tint.
const LANDING_COLOR='#d8b4fe',LANDING_FILL='#a855f7';
export const PHASE_COLORS={pad:'#94a3b8',boost:'#f97316',coast:'#facc15',apogee:'#ffffff',drogue:'#38bdf8',main:'#22c55e',landed:'#a78bfa',unknown:'#64748b'};
// FLIGHT_STATE numbers (network values plus the FC's detailed values).
export const FLIGHT_STATE_NAMES=['Startup','Idle','PreFill','FillTest','NitrogenFill','NitrousFill','Armed','Launch','Ascent','Coast','Apogee','Descent','Reefing','Landed','Recovery','Aborted','InFlight'];
const STATE_PHASE={startup:'pad',idle:'pad',prefill:'pad',fill:'pad',filltest:'pad',nitrogenfill:'pad',nitrousfill:'pad',armed:'pad',launch:'boost',ascent:'boost',coast:'coast',apogee:'coast',descent:'drogue',parachutedeploy:'drogue',reefing:'main',landed:'landed',recovery:'landed'};
// The phase of a station flight state (a name or its number), given the phase before it.
export function flightPhaseOf(state,previous='pad'){
 const name=typeof state==='number'?FLIGHT_STATE_NAMES[state]:state;
 const key=String(name??'').replace(/[^a-z]/gi,'').toLowerCase();
 if(key==='aborted')return previous;
 if(key==='inflight')return ['boost','coast','drogue','main'].includes(previous)?previous:'boost';
 return STATE_PHASE[key]||previous;
}
const clamp=(v,a,b)=>Math.max(a,Math.min(b,v));
// Attitude from a velocity (local frame, m/s): the quaternion [x,y,z,w] that
// turns the vehicle axis (+Y) onto the direction of travel, or null when slower than minSpeed.
export function attitudeFromVelocity(v,minSpeed=3){
 if(!Array.isArray(v)||v.length<3||!v.slice(0,3).every(Number.isFinite))return null;
 const speed=Math.hypot(v[0],v[1],v[2]);if(!(speed>=minSpeed))return null;
 const [x,y,z]=[v[0]/speed,v[1]/speed,v[2]/speed];
 let q=y<-0.999999?[1,0,0,0]:[z,0,-x,1+y];const n=Math.hypot(...q);q=q.map(c=>c/n);
 return {quaternion:q,pitch_deg:Math.asin(clamp(y,-1,1))*180/Math.PI,heading_deg:(Math.atan2(x,-z)*180/Math.PI+360)%360,speed_mps:speed};
}
// A track sampled at times (ms) with local positions [x,y,z]: the interpolated
// position at t, and a velocity that blends the segment velocities around t.
export function trackSampler(times,positions,breaks=[],windowMs=2500){
 const n=Math.min(times.length,positions.length),cut=new Set(breaks);
 const index=t=>{let lo=0,hi=n;while(lo<hi){const m=(lo+hi)>>>1;if(times[m]<=t)lo=m+1;else hi=m;}return lo-1;};
 const segmentVelocity=i=>{if(i<0||i+1>=n||cut.has(i+1))return null;const dt=(times[i+1]-times[i])/1000;if(!(dt>0))return null;return [0,1,2].map(k=>(positions[i+1][k]-positions[i][k])/dt);};
 function position(t){
  if(!n||!Number.isFinite(t))return null;const i=index(t);if(i<0)return null;
  if(i+1>=n||cut.has(i+1))return positions[i].slice();
  const f=clamp((t-times[i])/Math.max(1,times[i+1]-times[i]),0,1);return [0,1,2].map(k=>positions[i][k]+(positions[i+1][k]-positions[i][k])*f);
 }
 function velocity(t){
  if(n<2||!Number.isFinite(t))return null;const i=index(t);if(i<0)return null;
  // A central difference over a window damps single bad fixes; a break or the
  // track's end falls back to the segment's own velocity.
  const ta=Math.max(times[0],t-windowMs),tb=Math.min(times[n-1],t+windowMs),ia=index(ta),ib=index(tb);
  let crossesBreak=false;for(let j=ia+1;j<=ib;j++)if(cut.has(j)){crossesBreak=true;break;}
  if(!crossesBreak&&tb-ta>=200){const a=position(ta),b=position(tb);if(a&&b)return [0,1,2].map(k=>(b[k]-a[k])/((tb-ta)/1000));}
  return segmentVelocity(i)||segmentVelocity(i-1);
 }
 return {position,velocity,count:n};
}
// Plume length as a fraction of its nominal length: from the recorded thrust,
// else the chamber pressure, each against its own recorded maximum; at the phase
// alone, nominal. Zero outside powered flight or the burn.
export function plumeScale({phase,burning,thrust,thrustMax,chamber,chamberMax}={}){
 const lit=burning===true||(burning!==false&&phase==='boost');if(!lit)return {scale:0,source:'none'};
 for(const [value,max,source] of [[thrust,thrustMax,'thrust'],[chamber,chamberMax,'chamber']]){
  if(Number.isFinite(value)&&Number.isFinite(max)&&max>0){const f=value/max;return {scale:f<.03?0:clamp(f,.15,1.25),source};}
 }
 return {scale:phase==='boost'||burning===true?1:0,source:'phase'};
}
// Parachutes at their real sizes, from the station geometry (`recovery`).
export function chuteSizes(value){
 const g=vehicleGeometry(value)||genericVehicleGeometry(),split=g.separations?.[0]?.x_m??g.length_m/2,out={drogue:null,main:null};
 for(const role of ['drogue','main']){
  const r=(g.recovery||[]).find(d=>d.role===role);if(!r||!(r.diameter_m>0))continue;
  out[role]={name:r.name||role,diameter_m:r.diameter_m,radius_m:r.diameter_m/2,line_length_m:r.line_length_m>0?r.line_length_m:r.diameter_m*1.25,line_count:r.line_count||8,separation_x_m:r.separation_x_m??split,cd:Number.isFinite(r.cd)?r.cd:null,deploy_altitude_m:r.deploy_altitude_m??null};
 }
 return out;
}
// What the model shows for a phase: plume, chutes, the airframe parted at its joint.
export function phaseVisual(phase,{plume=0}={}){
 return {phase,plume:phase==='boost'?plume:0,drogue:['drogue','main','landed'].includes(phase),main:['main','landed'].includes(phase),separated:['drogue','main','landed'].includes(phase),landed:phase==='landed',upright:['pad','drogue','main'].includes(phase)};
}
export const CAMERA_MODES=['follow','chase','pad','station','orbit','top'];
// 'orbit' is the free view: the camera stays where it was put and the rocket flies through the scene.
export const CAMERA_LABELS={follow:'Follow',chase:'Chase',pad:'Pad view',station:'Ground station',orbit:'Free view',top:'Top-down'};
const add=(a,b,s=1)=>[a[0]+b[0]*s,a[1]+b[1]*s,a[2]+b[2]*s];
// Camera position and target for a mode. ctx: {rocket, direction (unit, or null),
// pad, station (or null), theta, phi, distance, target (the free view's)}.
export function cameraPose(mode,ctx){
 const rocket=ctx.rocket||[0,0,0],d=Math.max(.5,ctx.distance||15),theta=ctx.theta??.6,phi=ctx.phi??1.25;
 const orbit=target=>add(target,[d*Math.sin(phi)*Math.sin(theta),d*Math.cos(phi),d*Math.sin(phi)*Math.cos(theta)]);
 let resolved=CAMERA_MODES.includes(mode)?mode:'follow';
 if(resolved==='station'&&!ctx.station)resolved='pad';
 if(resolved==='chase'){
  let dir=ctx.direction&&ctx.direction.every(Number.isFinite)&&Math.hypot(...ctx.direction)>.5?ctx.direction:[0,1,0];
  const n=Math.hypot(...dir);dir=dir.map(v=>v/n);
  // Behind and a little above; a vertical path is offset sideways so the vehicle stays in view.
  const side=Math.abs(dir[1])>.95?[Math.sin(theta),0,Math.cos(theta)]:[0,1,0];
  return {mode:resolved,position:add(add(rocket,dir,-d),side,d*.3),target:add(rocket,dir,d*.15),up:[0,1,0]};
 }
 if(resolved==='pad'){const pad=ctx.pad||[0,0,0],back=Math.max(30,d*2);return {mode:resolved,position:add(pad,[back*Math.sin(theta),1.7,back*Math.cos(theta)]),target:rocket,up:[0,1,0]};}
 if(resolved==='station')return {mode:resolved,position:add(ctx.station,[0,2,0]),target:rocket,up:[0,1,0]};
 if(resolved==='top')return {mode:resolved,position:add(rocket,[0,Math.max(40,d*3),0]),target:rocket,up:[0,0,-1]};
 if(resolved==='orbit'){const target=ctx.target||rocket;return {mode:resolved,position:orbit(target),target,up:[0,1,0]};}
 return {mode:'follow',position:orbit(rocket),target:rocket,up:[0,1,0]};
}
// MapOverlay (the flight-plan contract) to local geometry. Points with a null
// altitude, markers and areas sit on the ground (heightAt); offset lifts the
// GPS-altitude points by the terrain correction at the pad.
export function overlayGeometry(overlays,origin,heightAt=()=>0,offset=0){
 const out={tracks:[],markers:[],areas:[]};if(!Array.isArray(overlays)||!validGps(origin))return out;
 const local=(lat,lon,alt)=>{const p=gpsToLocal([lat,lon,Number.isFinite(alt)?alt:origin[2]],origin);if(!p)return null;const ground=heightAt(p[0],p[2]);p[1]=Number.isFinite(alt)?Math.max(ground,p[1]+offset):ground;return p;};
 for(const overlay of overlays.slice(0,16)){
  if(!overlay||typeof overlay!=='object')continue;const predicted=overlay.predicted!==false,los=overlay.kind==='los_prediction';
  for(const track of (Array.isArray(overlay.tracks)?overlay.tracks:[]).slice(0,32)){
   const points=(Array.isArray(track?.points)?track.points:[]).slice(0,4096).map(p=>Array.isArray(p)?local(p[0],p[1],p[2]):null).filter(Boolean);
   if(points.length<2)continue;
   out.tracks.push({id:String(track.id??''),phase:track.phase||'unknown',label:String(track.label||overlay.label||''),overlay:String(overlay.id??''),color:los?'#f472b6':PHASE_COLORS[track.phase]||PHASE_COLORS.unknown,dashed:predicted||track.style==='predicted',opacity:predicted?.55:1,points});
  }
  for(const m of (Array.isArray(overlay.markers)?overlay.markers:[]).slice(0,32)){const p=m&&local(m.lat_deg,m.lon_deg,m.kind==='apogee'?m.alt_msl_m:null);if(p)out.markers.push({id:String(m.id??''),kind:m.kind||'event',label:String(m.label||''),color:los?'#f472b6':m.kind==='apogee'?PHASE_COLORS.apogee:m.kind==='landing'?LANDING_COLOR:'#e2e8f0',position:p});}
  for(const a of (Array.isArray(overlay.areas)?overlay.areas:[]).slice(0,16)){
   const ring=(Array.isArray(a?.polygon)?a.polygon:[]).slice(0,72).map(p=>Array.isArray(p)?local(p[0],p[1],null):null).filter(Boolean);
   if(ring.length<3)continue;out.areas.push({id:String(a.id??''),kind:a.kind||'area',label:String(a.label||''),color:los?'#f472b6':a.kind==='landing_ellipse'?LANDING_COLOR:a.kind==='search_swath'?'#22c55e':a.kind==='uncovered'?'#ef4444':'#a78bfa',fillColor:!los&&a.kind==='landing_ellipse'?LANDING_FILL:null,fill:los?.15:a.kind==='landing_ellipse'?.25:a.kind==='search_swath'?.3:.25,ring});
  }
 }
 return out;
}
// The renderer's budget: the software renderer and small or weak devices get fewer effects.
export function renderQuality({software=false,cores=globalThis.navigator?.hardwareConcurrency,memory=globalThis.navigator?.deviceMemory,width=globalThis.innerWidth,forced}={}){
 if(forced==='low'||forced==='high')return forced;
 return software||(Number.isFinite(cores)&&cores<=4)||(Number.isFinite(memory)&&memory<=2)||(Number.isFinite(width)&&width<=480)?'low':'high';
}
function hexColor(T,hex){return new T.Color(hex);}
function lineSegmentsFrom(T,points,{color,dashed=false,opacity=1,colors=null,width=1}){
 const pos=[],col=[];for(let i=1;i<points.length;i++){pos.push(...points[i-1],...points[i]);if(colors)col.push(...colors[i-1],...colors[i]);}
 const g=new T.BufferGeometry();g.setAttribute('position',new T.Float32BufferAttribute(pos,3));if(colors)g.setAttribute('color',new T.Float32BufferAttribute(col,3));
 const options={color:colors?0xffffff:color,vertexColors:!!colors,transparent:opacity<1,opacity,linewidth:width,depthWrite:opacity===1};
 const m=dashed?new T.LineDashedMaterial({...options,dashSize:25,gapSize:15}):new T.LineBasicMaterial(options);
 const line=new T.LineSegments(g,m);if(dashed)line.computeLineDistances();return line;
}
// A text label that always faces the camera; size in metres at 1 km scales with distance in the scene loop.
export function makeLabel(T,text,{color='#e4eff8',background='#142534e6',border=null}={}){
 if(typeof document==='undefined')return null;
 const canvas=document.createElement('canvas'),ctx=canvas.getContext('2d');if(!ctx)return null;
 canvas.width=512;canvas.height=96;ctx.fillStyle=background;ctx.fillRect(0,0,512,96);if(border){ctx.strokeStyle=border;ctx.lineWidth=6;ctx.strokeRect(3,3,506,90);}
 ctx.font='600 44px system-ui,sans-serif';ctx.fillStyle=color;ctx.textBaseline='middle';ctx.fillText(String(text).slice(0,24),18,50,476);
 const sprite=new T.Sprite(new T.SpriteMaterial({map:new T.CanvasTexture(canvas),transparent:true,depthTest:false}));sprite.renderOrder=20;sprite.userData.label=String(text);sprite.userData.aspect=512/96;return sprite;
}
export function buildOverlayGroup(T,overlays,origin,heightAt,offset=0){
 const g=overlayGeometry(overlays,origin,heightAt,offset),group=new T.Group();group.name='ReplayOverlays';group.userData={tracks:g.tracks.length,markers:g.markers.length,areas:g.areas.length};
 for(const t of g.tracks){const line=lineSegmentsFrom(T,t.points,{color:hexColor(T,t.color),dashed:t.dashed,opacity:t.opacity});line.name='OverlayTrack';line.userData={phase:t.phase,dashed:t.dashed,opacity:t.opacity,overlay:t.overlay};group.add(line);}
 for(const a of g.areas){
  const ring=a.ring.map(p=>[p[0],p[1]+.6,p[2]]),outline=lineSegmentsFrom(T,[...ring,ring[0]],{color:hexColor(T,a.color),dashed:true,opacity:.9});outline.name='OverlayAreaOutline';outline.userData={kind:a.kind};group.add(outline);
  const c=ring.reduce((s,p)=>add(s,p,1/ring.length),[0,0,0]),pos=[];for(let i=0;i<ring.length;i++){const b=ring[(i+1)%ring.length];pos.push(...c,...ring[i],...b);}
  const geom=new T.BufferGeometry();geom.setAttribute('position',new T.Float32BufferAttribute(pos,3));geom.computeVertexNormals();
  const fill=new T.Mesh(geom,new T.MeshBasicMaterial({color:hexColor(T,a.fillColor||a.color),transparent:true,opacity:a.fill,side:T.DoubleSide,depthWrite:false}));fill.name='OverlayAreaFill';fill.userData={kind:a.kind,overlayArea:true};group.add(fill);
 }
 for(const m of g.markers){
  const marker=new T.Mesh(new T.SphereGeometry(1,12,8),new T.MeshBasicMaterial({color:hexColor(T,m.color),transparent:true,opacity:.75}));marker.name='OverlayMarker';marker.position.set(...m.position);marker.userData={kind:m.kind,scaleWithDistance:.006};group.add(marker);
  const label=m.label&&makeLabel(T,m.label,{border:m.color});if(label){label.position.set(...m.position);label.userData.scaleWithDistance=.03;label.userData.lift=1.6;group.add(label);}
 }
 return group;
}
// The vehicle with flight state: plume, chutes at their real sizes, the airframe
// parted at its real joint. Built from the station geometry (buildVehicle).
export function createFlightVehicle(T,geometry,{quality='high'}={}){
 const g=vehicleGeometry(geometry)||genericVehicleGeometry(),L=g.length_m,low=quality==='low';
 const group=buildVehicle(T,g,{segments:low?16:28,parachutes:true}),stage=group.getObjectByName('stage-1');
 const split=g.separations?.[0]?.x_m??L/2,ySplit=L/2-split;
 // Fore (nose to the joint) and aft groups, so the joint can open.
 const fore=new T.Group(),aft=new T.Group();fore.name='flight-fore';aft.name='flight-aft';
 for(const child of [...stage.children]){(['nose','airframe-upper'].includes(child.name)?fore:aft).add(child);}
 stage.add(fore,aft);
 const sizes=chuteSizes(g),chutes={};
 for(const role of ['drogue','main']){const c=group.getObjectByName(role+'-parachute');if(c){c.visible=false;chutes[role]=c;c.userData.size=sizes[role];}}
 // The plume: a bright core and, on capable devices, a soft outer glow; length set per frame.
 const nozzle=g.nozzle||{exit_radius_m:.05,length_m:.1},flame=group.getObjectByName('motor-flame'),gimbal=group.getObjectByName('gimbal-pivot');
 if(flame){flame.parent.remove(flame);flame.geometry.dispose();flame.material.dispose();}
 const r=Math.max(.01,nozzle.exit_radius_m||.05),nominal=Math.max(L*.9,1.5),plume=new T.Group();plume.name='motor-flame';plume.position.y=-(nozzle.length_m||.1);gimbal.add(plume);
 const cone=(radius,opacity,color)=>{const geom=new T.ConeGeometry(radius,1,low?10:20,1,true);geom.rotateX(Math.PI);geom.translate(0,-.5,0);const m=new T.Mesh(geom,new T.MeshBasicMaterial({color,transparent:true,opacity,depthWrite:false,blending:T.AdditiveBlending,side:T.DoubleSide}));return m;};
 const core=cone(r*1.2,.95,0xffd27a);core.name='plume-core';plume.add(core);
 let glow=null;if(!low){glow=cone(r*2.8,.35,0xff6a10);glow.name='plume-glow';plume.add(glow);}
 plume.visible=false;
 const state={phase:null,plume:0,separated:false};
 function setState(v,t=0){
  const scale=Math.max(0,v.plume||0);plume.visible=scale>0;
  if(scale>0){const flicker=low?1:1+.06*Math.sin(t*.031)+.04*Math.sin(t*.017);core.scale.set(1,nominal*scale*flicker,1);if(glow)glow.scale.set(1,nominal*scale*1.35*flicker,1);}
  const gap=v.separated?Math.min(2,Math.max(.4,L*.25)):0;fore.position.y=gap;
  for(const role of ['drogue','main']){const c=chutes[role];if(!c)continue;c.visible=!!v[role]&&!v.landed;c.position.y=ySplit+gap*.5;}
  Object.assign(state,{phase:v.phase,plume:scale,separated:!!v.separated});group.userData.flightState={...state,drogue:!!chutes.drogue?.visible,main:!!chutes.main?.visible};
 }
 setState(phaseVisual('pad'));
 group.userData.length_m=L;group.userData.radius_m=g.diameter_m/2;group.userData.chutes=sizes;
 return {group,setState,chutes,plume,fore,aft,length_m:L,radius_m:g.diameter_m/2,nominalPlume_m:nominal};
}
// Curved ground at the pad's altitude (no terrain): the fallback when terrain.js is absent.
function fallbackGround(T,extent){
 const positions=[],rings=24,slices=64,R=EARTH_RADIUS_M;
 const point=(ring,i)=>{const r=ring===0?0:Math.exp(Math.log(5)+(Math.log(Math.min(R*.9,extent*40))-Math.log(5))*(ring-1)/(rings-1));const a=i/slices*Math.PI*2;return [r*Math.cos(a),Math.sqrt(R*R-r*r)-R-.05,r*Math.sin(a)];};
 for(let ring=0;ring<rings;ring++)for(let i=0;i<slices;i++){const a=point(ring,i),b=point(ring+1,i),c=point(ring+1,i+1),d=point(ring,i+1);positions.push(...a,...b,...c,...a,...c,...d);}
 const geometry=new T.BufferGeometry();geometry.setAttribute('position',new T.Float32BufferAttribute(positions,3));
 const ground=new T.Mesh(geometry,new T.MeshBasicMaterial({color:0x4a6b4f,side:T.DoubleSide}));ground.userData.referenceGround=true;ground.name='PadAltitudeGround';
 const group=new T.Group();group.add(ground);
 const grid=new T.GridHelper(Math.min(20000,Math.max(2000,extent*2)),Math.min(200,Math.max(20,Math.round(extent/50))),0x7f9c84,0x5d7a62);grid.position.y=0;grid.material.transparent=true;grid.material.opacity=.35;grid.name='ScaleGrid';group.add(grid);
 return {group,heightAt:(x,z)=>{const r2=x*x+z*z;return r2<R*R?Math.sqrt(R*R-r2)-R:0;},source:'pad-altitude',attribution:'',dispose(){group.traverse(n=>{n.geometry?.dispose();n.material?.dispose?.();});}};
}
export async function loadTerrainModule(loader){try{const m=await (loader?loader():import('./terrain.js'));return typeof m?.loadTerrain==='function'?m:null;}catch{return null;}}
export async function loadBuildingsModule(loader){try{const m=await (loader?loader():import('./buildings.js'));return typeof m?.BuildingsLayer==='function'?m:null;}catch{return null;}}
// The 3D flight replay: the vehicle at its recorded position and attitude over the
// ground (terrain when terrain.js is present), its track coloured by phase, the pad,
// the stations and the overlays, with camera modes. The player drives it with
// setTrack / update(frame); it redraws only when something changed.
// With terrain it uses the 3D map's ground (terrain.js: the same DEM, the finer near grid when
// options.terrainBundle.nearHeightmap has it, the same imagery) under the same light
// (TERRAIN_LIGHT), and the station's buildings (options.buildings, GET /api/buildings) drawn by
// the 3D map's buildings.js with their facades and imagery roofs. WebGL only: the software
// renderer draws no buildings.
export function mountFlightScene(T,SoftwareRenderer,container,options={}){
 let renderer,software=false;
 try{renderer=new T.WebGLRenderer({alpha:false,antialias:false,logarithmicDepthBuffer:true,powerPreference:'low-power'});}catch{renderer=new SoftwareRenderer();software=true;}
 const quality=renderQuality({software,forced:options.quality});
 renderer.setPixelRatio(Math.min(globalThis.devicePixelRatio||1,quality==='low'?1:1.5));
 const canvas=renderer.domElement;canvas.style.cssText='display:block;width:100%;height:100%;touch-action:none;';canvas.tabIndex=0;canvas.dataset.scene='flight-replay';canvas.dataset.quality=quality;canvas.setAttribute('aria-label','Flight replay scene. The camera follows the rocket; pinch, scroll or double-tap to zoom. Drag, twist two fingers or slide two fingers up or down for a free view that stays where you put it (right-drag or Ctrl-drag turns and tilts); the follow button returns to following. Keys 1 to 6 change the camera, F follows.');container.append(canvas);
 const scene=new T.Scene();scene.background=new T.Color(0x7aa3c2);const hemi=new T.HemisphereLight(0xffffff,0x3b4a3f,2.6);scene.add(hemi);
 const sun=new T.DirectionalLight(0xffffff,2.6);sun.position.set(400,900,300);scene.add(sun);
 let buildings=null,buildingsDoc=options.buildings||null,buildingsToken=0;
 const vehicle=createFlightVehicle(T,options.geometry,{quality});scene.add(vehicle.group);
 // A locator for far views (pad, station, top-down): the model keeps its true size.
 const locator=new T.Mesh(new T.SphereGeometry(1,12,8),new T.MeshBasicMaterial({color:0xffffff,transparent:true,opacity:.85,depthTest:false}));locator.name='RocketLocator';locator.renderOrder=30;locator.userData.scaleWithDistance=.005;scene.add(locator);
 const world=new T.Group();world.name='FlightWorld';scene.add(world);
 const camera=new T.PerspectiveCamera(50,1,.05,4e6);
 const view={mode:'follow',theta:.75,phi:1.25,distance:Math.max(12,vehicle.length_m*3.2),target:new T.Vector3(),stationIndex:0};
 let origin=null,times=[],positions=[],sampler=null,track=null,trackColors=null,terrain=null,offset=0,stations=[],overlays=[],overlayGroup=null,pad=null,eventMarkers=null;
 let lookAt=[0,0,0],controls=null;
 let frame={t:NaN},rocket=[0,0,0],direction=null,dirty=true,disposed=false,raf=0,width=0,height=0,contextLost=false,terrainToken=0,clipmap=null,clipDirty=false;
 const listeners=[],listen=(target,name,fn,opts)=>{target.addEventListener(name,fn,opts);listeners.push(()=>target.removeEventListener(name,fn,opts));};
 // Tile loads wait while the page is hidden and stop when the scene is disposed (lifecycle, below).
 const life=new AbortController();
 const heightAt=(x,z)=>{const h=terrain?.heightAt?.(x,z);return Number.isFinite(h)?h:0;};
 function clearWorld(){for(const child of [...world.children]){world.remove(child);child.traverse(n=>{n.geometry?.dispose();for(const m of Array.isArray(n.material)?n.material:n.material?[n.material]:[]){m.map?.dispose();m.dispose();}});}track=null;overlayGroup=null;pad=null;eventMarkers=null;}
 function phaseColorAt(t){const seg=(options.timeline?.segments||[]).find(s=>t>=s.from&&t<s.to)||(options.timeline?.segments||[]).at(-1);return hexColor(T,PHASE_COLORS[seg?.phase]||PHASE_COLORS.unknown);}
 function buildWorld(){
  clearWorld();if(!origin)return;
  const extent=Math.max(1500,...positions.map(p=>Math.hypot(p[0],p[2])*1.3));
  if(!terrain){terrain=fallbackGround(T,extent);terrain.fallback=true;}
  world.add(terrain.group);offset=heightAt(0,0);
  // Pad and rail at the first fix, on the ground.
  pad=new T.Group();pad.name='LaunchPad';pad.position.set(0,offset,0);
  const slab=new T.Mesh(new T.BoxGeometry(3,.15,3),new T.MeshStandardMaterial({color:0x8b8f94,roughness:.9}));slab.position.y=.075;pad.add(slab);
  const railLength=Math.max(options.railLength_m||0,vehicle.length_m*1.2),rail=new T.Mesh(new T.BoxGeometry(.04,railLength,.04),new T.MeshStandardMaterial({color:0x5b6570,metalness:.6,roughness:.4}));rail.name='LaunchRail';rail.position.set(vehicle.radius_m+.04,railLength/2+.15,0);pad.add(rail);world.add(pad);
  // The track, coloured by phase.
  if(positions.length>1){
   const pts=positions.map(p=>[p[0],Math.max(p[1]+offset,heightAt(p[0],p[2])),p[2]]);trackColors=times.map(t=>{const c=phaseColorAt(t);return [c.r,c.g,c.b];});
   track=lineSegmentsFrom(T,pts,{colors:trackColors,opacity:1});track.name='FlightTrack';track.userData.segments=pts.length-1;world.add(track);
   track.userData.times=times.slice(1);
  }
  // Event markers on the track.
  eventMarkers=new T.Group();eventMarkers.name='EventMarkers';
  for(const e of options.timeline?.events||[]){const p=sampler?.position(e.t);if(!p)continue;const color=PHASE_COLORS[e.kind==='apogee'?'apogee':e.phase]||'#e2e8f0';
   const m=new T.Mesh(new T.SphereGeometry(1,10,8),new T.MeshBasicMaterial({color:hexColor(T,color)}));m.name='EventMarker';m.userData={kind:e.kind,scaleWithDistance:.005};m.position.set(p[0],Math.max(p[1]+offset,heightAt(p[0],p[2])),p[2]);eventMarkers.add(m);
   if(e.kind==='apogee'){const ring=new T.Mesh(new T.SphereGeometry(1.25,10,8),new T.MeshBasicMaterial({color:0x111827,side:T.BackSide}));ring.userData.scaleWithDistance=.005;ring.position.copy(m.position);eventMarkers.add(ring);}
  }
  world.add(eventMarkers);
  for(const s of stations){const p=gpsToLocal([s.lat,s.lon,Number.isFinite(s.alt)?s.alt:origin[2]],origin);if(!p)continue;const y=heightAt(p[0],p[2]);
   const mast=new T.Group();mast.name='GroundStation';mast.userData={id:s.id,label:s.label};mast.position.set(p[0],y,p[2]);
   const pole=new T.Mesh(new T.CylinderGeometry(.08,.08,3,8),new T.MeshStandardMaterial({color:0xe2e8f0}));pole.position.y=1.5;mast.add(pole);
   const dish=new T.Mesh(new T.ConeGeometry(.6,.3,16,1,true),new T.MeshStandardMaterial({color:0xf8fafc,side:T.DoubleSide}));dish.position.y=3.1;dish.rotation.x=-Math.PI/3;mast.add(dish);
   const label=makeLabel(T,s.label||s.id,{border:'#38bdf8'});if(label){label.position.y=5;label.userData.scaleWithDistance=.03;label.userData.lift=0;mast.add(label);}
   world.add(mast);s.local=[p[0],y,p[2]];
  }
  if(overlays.length){overlayGroup=buildOverlayGroup(T,overlays,origin,heightAt,offset);world.add(overlayGroup);}
  canvas.dataset.terrain=terrain.source||'generic';placeBuildings();request();
 }
 // The station's buildings on this ground (outside `world`, so a rebuild keeps their material).
 function placeBuildings(){
  if(!buildings)return;
  buildings.setData(origin?buildingsDoc:null,(lat,lon)=>gpsToLocal([lat,lon,origin[2]],origin),heightAt);buildings.setImagery(terrain?.imagery);
  canvas.dataset.buildings=String(buildings.stats.buildings);canvas.dataset.buildingsStyled=String(buildings.stats.styled||0);
  options.onBuildings?.(buildings.stats);
 }
 async function startBuildings(){
  if(software||!buildingsDoc||buildings)return;
  const token=++buildingsToken,module=await loadBuildingsModule(options.loadBuildings);if(disposed||token!==buildingsToken||!module||buildings)return;
  buildings=new module.BuildingsLayer(T,{lowPower:quality==='low'});scene.add(buildings.group);placeBuildings();request();
 }
 function setBuildings(doc){buildingsDoc=doc&&typeof doc==='object'?doc:null;if(buildings)placeBuildings();else startBuildings();request();}
 async function startTerrain(){
  const token=++terrainToken,module=await loadTerrainModule(options.loadTerrain);if(disposed||token!==terrainToken||!module||!origin)return;
  try{
   const extent=Math.min(30000,Math.max(3000,...positions.map(p=>Math.hypot(p[0],p[2])*1.4)));
   // Detail under the camera (terrain.js ImageryClipmap, as the 3D map): with a live tile source and
   // WebGL; a standalone export draws only the tiles it carries.
   if(!clipmap&&!software&&module.ImageryClipmap&&(options.fetchTile||options.fetchImage)&&!options.terrainBundle?.offline)clipmap=new module.ImageryClipmap(T,{levels:quality==='low'?3:4,paused:pageHidden,onUpdate:()=>{clipDirty=true;request();}});
   clipmap?.configure(origin,{fetchTile:options.fetchTile,fetchImage:options.fetchImage,bundle:options.terrainBundle?.tiles?{tiles:options.terrainBundle.tiles}:undefined});
   const loaded=await module.loadTerrain(T,origin,{clipmap,extent_m:extent,fetchJson:options.fetchJson||(path=>fetch(path,{credentials:'same-origin'}).then(r=>r.ok?r.json():Promise.reject(Error(r.status)))),fetchImage:options.fetchImage,fetchTile:options.fetchTile,bundle:options.terrainBundle,maxTriangles:quality==='low'?20000:120000,maxTextureSize:quality==='low'?1024:4096,onUpdate:request,signal:life.signal,gate:()=>whenVisible(life.signal)});
   // A ground that arrives after the scene was disposed or replaced is freed, its tile loads with it.
   if(disposed||token!==terrainToken||!loaded?.group){loaded?.dispose?.();return;}
   // The 3D map's light with its ground, so the replay looks like the map.
   const L=module.TERRAIN_LIGHT;if(L){hemi.intensity=L.sky;hemi.groundColor.set(L.ground);sun.intensity=L.sun;sun.position.set(...L.direction);}
   if(terrain?.fallback)terrain.dispose();terrain=loaded;clipmap?.setFloor(loaded.group.userData?.imageryZooms?.at(-1));options.onTerrain?.(loaded);buildWorld();
  }catch{}
 }
 function setTrack(points,trackOrigin,opts={}){
  const valid=(Array.isArray(points)?points:[]).filter(p=>Number.isFinite(p.t)&&validGps([p.lat,p.lon,p.alt])).slice(0,20000);
  origin=validGps(trackOrigin)?trackOrigin:valid[0]?[valid[0].lat,valid[0].lon,valid[0].alt]:null;
  times=[];positions=[];const breaks=[];
  for(const p of valid){const local=gpsToLocal([p.lat,p.lon,p.alt],origin);if(!local)continue;if(times.length&&p.t<=times.at(-1))continue;if(p.break_before&&times.length)breaks.push(times.length);times.push(p.t);positions.push(local);}
  sampler=trackSampler(times,positions,breaks);if(opts.timeline)options.timeline=opts.timeline;
  if(terrain&&!terrain.fallback){buildWorld();}else{terrain?.dispose?.();terrain=null;buildWorld();startTerrain();}
  startBuildings();
 }
 function setOverlays(list){overlays=Array.isArray(list)?list.filter(o=>o&&typeof o==='object').slice(0,16):[];if(origin)buildWorld();}
 function setStations(list){stations=(Array.isArray(list)?list:[]).filter(s=>s&&Number.isFinite(s.lat)&&Number.isFinite(s.lon)).slice(0,8).map(s=>({...s}));if(origin)buildWorld();}
 function setTimeline(timeline){options.timeline=timeline;if(origin)buildWorld();}
 // frame: {t, phase, visual (phaseVisual), attitude: {quaternion}|null, recordedAttitude: [roll,pitch,yaw] degrees | null}
 const q=new T.Quaternion(),upright=new T.Quaternion(),lying=new T.Quaternion().setFromAxisAngle(new T.Vector3(0,0,1),Math.PI/2);
 function update(next){
  frame={...next};const phase=frame.phase||'pad',visual=frame.visual||phaseVisual(phase);
  let p=phase==='pad'?[0,0,0]:sampler?.position(frame.t);const v=sampler?.velocity(frame.t)||null;
  if(!p)p=sampler?.count?(frame.t<times[0]?[0,0,0]:positions.at(-1).slice()):[0,0,0];
  const ground=heightAt(p[0],p[2]),L=vehicle.length_m;
  let y=p[1]+offset;
  if(visual.landed)y=ground+vehicle.radius_m*1.2;else y=Math.max(y,ground+L/2+(phase==='pad'?.15:0));
  rocket=[p[0],y,p[2]];vehicle.group.position.set(...rocket);locator.position.set(...rocket);locator.material.color.set(PHASE_COLORS[phase]||PHASE_COLORS.unknown);
  const fromVelocity=attitudeFromVelocity(v);direction=v&&Math.hypot(...v)>1?v.map(c=>c/Math.hypot(...v)):null;
  let source='reference';
  if(visual.landed){vehicle.group.quaternion.copy(lying);source='landed';}
  else if(visual.upright){vehicle.group.quaternion.copy(upright);source=phase==='pad'?'pad':'hanging';}
  else if(Array.isArray(frame.recordedAttitude)&&frame.recordedAttitude.every(Number.isFinite)){vehicle.group.rotation.set(...frame.recordedAttitude.map(d=>d*Math.PI/180));source='recorded';}
  else if(fromVelocity){q.set(...fromVelocity.quaternion);vehicle.group.quaternion.copy(q);source='velocity';}
  else vehicle.group.quaternion.copy(upright);
  vehicle.setState(visual,performance.now());
  if(track){const n=visibleSegmentCount(track.userData.times,frame.t);track.geometry.setDrawRange(0,n*2);canvas.dataset.trailSegments=String(n);}
  canvas.dataset.attitudeSource=source;canvas.dataset.phase=phase;
  request();return {position:rocket,attitudeSource:source,velocity:v};
 }
 const tmp=new T.Vector3();
 function placeCamera(){
  const station=stations.length?stations[view.stationIndex%stations.length]?.local:null;
  // Under canopy, frame the vehicle and its chute together.
  const chute=vehicle.chutes.main?.visible?vehicle.chutes.main.userData.size:vehicle.chutes.drogue?.visible?vehicle.chutes.drogue.userData.size:null;
  // The free view (orbit) keeps its own target and distance: the rocket flies through it.
  const free=view.mode==='orbit',lift=chute&&!free?chute.line_length_m*.55:0,focus=[rocket[0],rocket[1]+lift,rocket[2]],distance=chute&&!free?Math.max(view.distance,chute.line_length_m*2.6+chute.diameter_m):view.distance;
  const pose=cameraPose(view.mode,{rocket:focus,direction,pad:[0,offset,0],station,theta:view.theta,phi:view.phi,distance,target:free?view.target.toArray():null});
  camera.position.set(...pose.position);camera.up.set(...pose.up);camera.lookAt(...pose.target);
  // A camera cannot sit under the ground.
  const floor=heightAt(camera.position.x,camera.position.z)+1;if(camera.position.y<floor){camera.position.y=floor;camera.lookAt(...pose.target);}
  camera.updateMatrixWorld();lookAt=pose.target;
  canvas.dataset.cameraMode=pose.mode;canvas.dataset.follow=free?'idle':'follow';return pose;
 }
 function scaleMarkers(){scene.traverse(n=>{const s=n.userData?.scaleWithDistance;if(!s)return;const d=Math.max(1,camera.position.distanceTo(n.getWorldPosition(tmp)));if(n.isSprite)n.scale.set(d*s*n.userData.aspect,d*s,1);else n.scale.setScalar(Math.max(.3,d*s));});}
 function redraw(){
  if(disposed||contextLost||!dirty||!container.isConnected||document.hidden)return;
  const w=Math.max(1,container.clientWidth),h=Math.max(1,container.clientHeight);if(w!==width||h!==height){width=w;height=h;renderer.setSize(w,h);camera.aspect=w/h;camera.updateProjectionMatrix();}
  const pose=placeCamera();scaleMarkers();let uploads=false;
  // The clipmap's new tiles go into its textures a few a frame (terrain.js ImageryClipmap.upload).
  if(clipmap&&terrain&&!terrain.fallback){const e=camera.position,moved=clipmap.update({eye:[e.x,e.y,e.z],target:pose.target,ground:heightAt(e.x,e.z),fovDeg:camera.fov,heightPx:h*renderer.getPixelRatio()});
   if((moved||clipDirty)&&buildings){const slot=clipmap.slotAt(pose.target[0],pose.target[2]),own=terrain.imagery||[];buildings.setImagery(slot?[slot,own.at(-1)].filter(Boolean):own);}clipDirty=false;const zooms=clipmap.info().map(l=>l.z).join(',');if(canvas.dataset.clipZooms!==zooms)canvas.dataset.clipZooms=zooms;uploads=clipmap.upload(renderer);}locator.visible=camera.position.distanceTo(vehicle.group.position)>vehicle.length_m*25;const far=Math.max(4e6,camera.position.y*20);if(camera.far!==far){camera.far=far;camera.updateProjectionMatrix();}
  // Buildings around what the camera looks at, a few tiles more per frame until done.
  const centre={x:pose.target[0],z:pose.target[2]},pending=buildings?buildings.update(centre,camera.position.distanceTo(tmp.set(...pose.target))):false;
  if(buildings)canvas.dataset.buildingsShown=String(buildings.group.visible?buildings.stats.shown:0);
  renderer.render(scene,camera);canvas.dataset.rendered='true';dirty=false;
  if(pending||uploads)request();
 }
 function request(){dirty=true;canvas.dataset.rendered='false';controls?.update(view.mode!=='orbit',replayBearing(view.theta));if(!raf)raf=requestAnimationFrame(()=>{raf=0;redraw();});}
 // Follow (the default) and the other tracking cameras keep the rocket in view; the free view
 // (orbit) stays where it was put. A pan, turn or tilt leaves tracking for the free view from
 // where the camera is, so the picture does not jump; zooming keeps tracking.
 let lastTracking='follow';
 function enterFree(){
  if(view.mode==='orbit')return;
  lastTracking=view.mode;placeCamera();const o=orbitFromPose(camera.position.toArray(),lookAt);
  if(o){view.target.set(...lookAt);view.theta=o.theta;view.phi=clamp(o.phi,.08,Math.PI-.08);view.distance=clamp(o.distance,1,2e5);}else view.target.set(...rocket);
  view.mode='orbit';request();options.onCamera?.('orbit');
 }
 function setCameraMode(mode){
  if(!CAMERA_MODES.includes(mode))return view.mode;
  if(mode==='orbit'){enterFree();return view.mode;}
  gestures.stop();
  if(mode==='station'&&view.mode==='station'&&stations.length)view.stationIndex=(view.stationIndex+1)%stations.length;
  view.mode=mode;request();options.onCamera?.(mode);return mode;
 }
 /** The follow button: a free view back to the camera it left (follow by default), tracking to the free view. */
 function toggleFollow(){gestures.stop();if(view.mode==='orbit')setCameraMode(lastTracking);else enterFree();}
 const gestureView=replayGestureView(T,view,{camera,place:placeCamera,following:()=>view.mode!=='orbit',release:enterFree,phi:[.08,Math.PI-.08],distance:[1,2e5],
  invalidate:request,disposed:()=>disposed,focus:()=>canvas.focus({preventScroll:true})});
 const gestures=attachMapGestures(canvas,gestureView,{listen});
 controls=sceneControls(container,{onZoom:f=>{gestures.stop();zoom(f);},onFollow:toggleFollow,onNorth:()=>{gestures.stop();view.theta=0;request();}});
 if(globalThis.getComputedStyle?.(container)?.position==='static')container.style.position='relative';
 listen(canvas,'keydown',e=>{if(e.ctrlKey||e.metaKey||e.altKey)return;gestures.stop();const n=Number(e.key);if(n>=1&&n<=6){e.preventDefault();setCameraMode(CAMERA_MODES[n-1]);return;}
  if(e.key==='f'||e.key==='F'){e.preventDefault();toggleFollow();return;}
  const k=e.key;if(['ArrowLeft','ArrowRight','ArrowUp','ArrowDown','+','=','-'].includes(k)){e.preventDefault();if(k==='ArrowLeft')view.theta-=.15;if(k==='ArrowRight')view.theta+=.15;if(k==='ArrowUp')view.phi=clamp(view.phi-.12,.08,Math.PI-.08);if(k==='ArrowDown')view.phi=clamp(view.phi+.12,.08,Math.PI-.08);if(k==='+'||k==='=')view.distance=Math.max(1,view.distance/1.3);if(k==='-')view.distance=Math.min(2e5,view.distance*1.3);request();}});
 listen(document,'visibilitychange',()=>{if(pageHidden())return;clipmap?.pump();request();});
 listen(canvas,'webglcontextlost',e=>{e.preventDefault();contextLost=true;canvas.dataset.rendered='false';options.onStatus?.('lost');});
 listen(canvas,'webglcontextrestored',()=>{contextLost=false;options.onStatus?.('ready');request();});
 const resize=typeof ResizeObserver==='function'?new ResizeObserver(request):null;resize?.observe(container);
 function reset(){gestures.stop();Object.assign(view,{mode:'follow',theta:.75,phi:1.25,distance:Math.max(12,vehicle.length_m*3.2)});lastTracking='follow';request();options.onCamera?.('follow');}
 function zoom(f){view.distance=clamp(view.distance*f,1,2e5);request();}
 request();
 return {canvas,software,quality,vehicle,scene,camera,setTrack,setOverlays,setStations,setTimeline,update,setCameraMode,reset,zoom,toggleFollow,controls,view,
  setBuildings,get buildings(){return buildings;},get buildingsAttribution(){return buildings?.stats.tiles?buildings.data?.attribution||'':'';},
  get cameraMode(){return view.mode;},get following(){return view.mode!=='orbit';},get terrainSource(){return terrain?.source||'none';},get terrainAttribution(){return terrain?.attribution||'';},get overlayGroup(){return overlayGroup;},get origin(){return origin;},heightAt,
  dispose(){disposed=true;life.abort();terrainToken++;buildingsToken++;buildings?.dispose();buildings=null;cancelAnimationFrame(raf);resize?.disconnect();gestures.stop();for(const remove of listeners)remove();controls.element.remove();clearWorld();terrain?.dispose?.();clipmap?.dispose();vehicle.group.traverse(n=>{n.geometry?.dispose();n.material?.dispose?.();});renderer.dispose();renderer.forceContextLoss?.();canvas.remove();}};
}

// ---------------------------------------------------------------------------
// Map gestures, shared by the 3D map (map-3d.js, which re-exports these) and the
// replay views (the flight scene above, <gs-vehicle-viewer>): a navigation app's
// (Google Maps, Apple Maps) and the 2D map's (MapLibre's own handlers). The pure
// helpers are tested in tests/map-3d-gestures.test.cjs, the replay cameras in
// tests/replay-camera.test.mjs. This module imports nothing, so the standalone
// replay file can carry it as it is.

/** Mouse turn (right- or Ctrl/Shift-drag): radians of bearing per pixel sideways (MapLibre's 0.8 degrees). */
export const ORBIT_RAD_PER_PX = 0.8 * Math.PI / 180;
/** Tilt: radians per pixel up or down, for a mouse drag and two fingers alike (MapLibre's 0.5 degrees). */
export const TILT_RAD_PER_PX = 0.5 * Math.PI / 180;
/** Per-finger pixels a two-finger gesture moves before it is decided (pinch, twist, tilt or slide). */
export const GESTURE_DECIDE_PX = 10;
/** A twist counts this much against a slide or a pinch, so a sloppy slide never turns the map. */
export const ROTATE_WEIGHT = 0.75;
/** Once decided, a pinch also turns past this twist (arc pixels) and a twist also zooms past this spread (log2), as MapLibre. */
export const ROTATE_JOIN_PX = 25, ZOOM_JOIN_LOG2 = 0.1;
/** Taps (MapLibre's): a tap moves under 10 px and lasts under 500 ms; a second within 500 ms and 30 px is a double tap. */
export const TAP_SLOP_PX = 10, TAP_MAX_MS = 500, DOUBLE_TAP_MS = 500, DOUBLE_TAP_PX = 30;
/** A double tap held and dragged: 128 px down zooms in one level (MapLibre's), up zooms out. */
export const TAP_DRAG_PX_PER_LEVEL = 128;
/** Double tap, two-finger tap and the zoom buttons ease over this many milliseconds. */
export const ZOOM_EASE_MS = 300;
/** Scroll: pixels per zoom level for a wheel and for a trackpad pinch (ctrlKey), as MapLibre. */
export const WHEEL_PX_PER_LEVEL = 450, PINCH_WHEEL_PX_PER_LEVEL = 100;
/** Historical export retained for embedded consumers. Scroll gestures now zoom only. */
export const WHEEL_ROTATE_DEG_PER_PX = 0.18;
/**
 * Fling after a pan: the release speed (px/ms, measured over the last FLING_SAMPLE_MS and capped
 * like MapLibre's 1400 px/s) decays exponentially with FLING_TAU_MS; a release slower than
 * FLING_MIN_SPEED, or after the finger rested FLING_REST_MS, does not fling.
 */
export const FLING = Object.freeze({sampleMs: 100, restMs: 50, minSpeed: 0.08, maxSpeed: 1.4, tauMs: 250, stopSpeed: 0.01});
/** Midpoint, spacing and angle (screen radians, y down) of two fingers [[x, y], [x, y]]. */
export function fingerPair(fingers) {
  const [a, b] = fingers;
  return {mid: [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2], d: Math.hypot(b[0] - a[0], b[1] - a[1]), angle: Math.atan2(b[1] - a[1], b[0] - a[0])};
}
/**
 * How far two fingers moved, from `from` to `to`, as each finger's own travel in pixels: pan (the
 * midpoint), pinch (half the change in spacing) and rotate (the arc of the twist); with the zoom
 * factor (the camera distance multiplies by it) and the twist (screen radians, clockwise positive).
 */
export function twoFingerMotion(from, to) {
  const p = fingerPair(from), q = fingerPair(to);
  const turn = Math.atan2(Math.sin(q.angle - p.angle), Math.cos(q.angle - p.angle));
  return {pan: Math.hypot(q.mid[0] - p.mid[0], q.mid[1] - p.mid[1]), pinch: Math.abs(q.d - p.d) / 2, rotate: Math.abs(turn) * Math.max(p.d, q.d) / 2,
    zoom: Math.max(1, p.d) / Math.max(1, q.d), turn, from: p, to: q};
}
/**
 * Two fingers sliding to tilt, as MapLibre's touchPitch: side by side (further apart across than
 * up and down), each moving more up or down than sideways, both the same way.
 */
export function isTiltSlide(from, to) {
  const a = [to[0][0] - from[0][0], to[0][1] - from[0][1]], b = [to[1][0] - from[1][0], to[1][1] - from[1][1]];
  const sideBySide = Math.abs(from[1][0] - from[0][0]) >= Math.abs(from[1][1] - from[0][1]);
  const vertical = v => Math.abs(v[1]) > Math.abs(v[0]);
  return sideBySide && vertical(a) && vertical(b) && (a[1] > 0) === (b[1] > 0);
}
/**
 * What a two-finger gesture is, decided once from the fingers' motion since they went down:
 * 'zoom' (a pinch), 'rotate' (a twist), 'tilt' (sliding up or down together) or 'pan' (sliding
 * any other way), whichever moved the fingers most (a tie is a pinch: one finger held while the
 * other moves away is a zoom); null until one passes threshold.
 * Touch screens report each finger's move on its own: the view decides once both fingers have
 * moved, or one alone has gone well past the threshold (gestureSettled).
 */
export function classifyTwoFinger(from, to, threshold = GESTURE_DECIDE_PX) {
  const m = twoFingerMotion(from, to), rotate = m.rotate * ROTATE_WEIGHT, best = Math.max(m.pan, m.pinch, rotate);
  if (!(best >= threshold)) return null;
  if (best === m.pinch) return 'zoom';
  if (best === m.pan) return isTiltSlide(from, to) ? 'tilt' : 'pan';
  return 'rotate';
}
/**
 * What joins a decided gesture (pinch, twist or slide) since the fingers went down: zoom past a
 * ZOOM_JOIN_LOG2 spread, a turn past a ROTATE_JOIN_PX twist (measured, as MapLibre, on the
 * smaller spacing). A tilt is never joined.
 */
export function twoFingerJoins(from, to) {
  const m = twoFingerMotion(from, to);
  return {zoom: Math.abs(Math.log2(m.zoom)) >= ZOOM_JOIN_LOG2, rotate: Math.abs(m.turn) * Math.min(m.from.d, m.to.d) / 2 >= ROTATE_JOIN_PX};
}
/** Whether a two-finger gesture can be decided: both fingers reported a move, or one went 3x the threshold. */
export function gestureSettled(from, to, threshold = GESTURE_DECIDE_PX) {
  const moved = from.map((p, i) => Math.hypot(to[i][0] - p[0], to[i][1] - p[1]));
  return (moved[0] > 0 && moved[1] > 0) || Math.max(...moved) >= 3 * threshold;
}
/** Whether a second tap (down at `at`, `ms` timestamp) makes a double tap with the last tap. */
export function isDoubleTap(lastTap, at, ms, pointerType) {
  return !!lastTap && lastTap.type === pointerType && ms - lastTap.t <= DOUBLE_TAP_MS && Math.hypot(at[0] - lastTap.x, at[1] - lastTap.y) <= DOUBLE_TAP_PX;
}
/** The camera distance factor for a scroll of dy pixels (a trackpad pinch when pinch): scrolling down zooms out. */
export function wheelZoomFactor(dy, pinch = false) {return 2 ** (dy / (pinch ? PINCH_WHEEL_PX_PER_LEVEL : WHEEL_PX_PER_LEVEL));}
/** The camera distance factor for a double tap held and dragged dy pixels: down zooms in. */
export function tapDragZoomFactor(dy) {return 2 ** (-dy / TAP_DRAG_PX_PER_LEVEL);}
/**
 * The release velocity of a pan, [vx, vy] px/ms, from samples [[ms, x, y], ...]: over the last
 * FLING.sampleMs, capped at FLING.maxSpeed; null when too slow or the finger rested before lifting.
 */
export function releaseVelocity(samples, nowMs) {
  if (!samples?.length) return null;
  const last = samples[samples.length - 1];
  if (nowMs - last[0] > FLING.restMs) return null;
  const first = samples.find(s => last[0] - s[0] <= FLING.sampleMs) || last, dt = last[0] - first[0];
  if (!(dt > 0)) return null;
  let vx = (last[1] - first[1]) / dt, vy = (last[2] - first[2]) / dt;
  const speed = Math.hypot(vx, vy);
  if (!(speed >= FLING.minSpeed)) return null;
  if (speed > FLING.maxSpeed) {vx *= FLING.maxSpeed / speed;vy *= FLING.maxSpeed / speed;}
  return [vx, vy];
}
/** How far a fling at velocity v has carried the ground after t ms: v * tau * (1 - e^(-t/tau)); it never passes v * tau. */
export function flingOffset(v, tMs) {
  const k = FLING.tauMs * (1 - Math.exp(-Math.max(0, tMs) / FLING.tauMs));
  return [v[0] * k, v[1] * k];
}
/** Whether a fling at velocity v is still moving t ms after the release. */
export function flingMoving(v, tMs) {return Math.hypot(v[0], v[1]) * Math.exp(-tMs / FLING.tauMs) > FLING.stopSpeed;}
/**
 * Where a ray from `origin` along `dir` ([x, y, z], scene metres) meets the ground plane y = groundY,
 * as [x, z]. A ray that never meets it (at or above the horizon) or meets it farther than maxRange
 * (horizontal metres) stops at maxRange, so a drag near the horizon moves the map a bounded amount.
 * With `below` a camera under the plane meets it looking up too (the replay's free view from below).
 */
export function rayGround(origin, dir, groundY, maxRange, below = false) {
  const across = Math.hypot(dir[0], dir[2]);
  let t = dir[1] < -1e-9 || (below && dir[1] > 1e-9) ? (groundY - origin[1]) / dir[1] : Infinity;
  if (!(t >= 0) || t * across > maxRange) t = across > 1e-9 ? maxRange / across : 0;
  return [origin[0] + dir[0] * t, origin[2] + dir[2] * t];
}

// ---- the follow (locate) button: identical in the 2D map (static/ground_map/06_controls_and_sources.js),
// the 3D map and the replay views (tests/map-3d.test.mjs checks they stay identical)
/** Not following: an outline arrow. Following: the same arrow filled. Heading up: an upright arrow. */
export const LOCATE_ICON_IDLE = '<svg viewBox="0 0 24 24" width="22" height="22" aria-hidden="true" focusable="false"><path d="M20.5 3.5L3.5 10.6L10.7 13.3L13.4 20.5Z" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linejoin="round"/></svg>';
export const LOCATE_ICON_FOLLOW = '<svg viewBox="0 0 24 24" width="22" height="22" aria-hidden="true" focusable="false"><path d="M20.5 3.5L3.5 10.6L10.7 13.3L13.4 20.5Z" fill="currentColor" stroke="currentColor" stroke-width="2.2" stroke-linejoin="round"/></svg>';
export const LOCATE_ICON_USER_UP = '<svg viewBox="0 0 24 24" width="22" height="22" aria-hidden="true" focusable="false"><path d="M12 2.5L19.5 20.5L12 16.6L4.5 20.5Z" fill="currentColor" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round"/></svg>';
export const LOCATE_ICONS = Object.freeze({idle: LOCATE_ICON_IDLE, follow: LOCATE_ICON_FOLLOW, 'user-up': LOCATE_ICON_USER_UP});
/** Following: white on a solid blue button with a light ring, in light and dark themes alike. */
export const LOCATE_ACTIVE_BACKGROUND = '#1d4ed8', LOCATE_ACTIVE_TEXT = '#ffffff', LOCATE_ACTIVE_RING = '#93c5fd';

// ---- the 3D map's camera and follow mode, and the view kept across the 2D/3D switch (map-3d.js)
/** The tilt range: from nearly straight down to nearly level (radians from straight down). */
export const PHI_MIN = 0.12, PHI_MAX = 1.52;
export const normalizeDeg = d => ((d % 360) + 360) % 360;
/** Update the viewer's compass-up camera and request another frame only while turning. */
export function advanceDeviceCameraHeading(view, now, step) {
    if (view.follow !== 'user-up' || !Number.isFinite(view.heading)) {
        view.userCameraFrameAt = null;
        return false;
    }
    const elapsed = view.userCameraFrameAt == null ? 16 : now - view.userCameraFrameAt;
    const next = step?.(view.bearing, view.heading, elapsed);
    view.bearing = next?.deg ?? view.heading;
    const turning = next?.settled === false;
    view.userCameraFrameAt = turning ? now : null;
    return turning;
}
/** The camera's compass bearing (the direction it looks, degrees from north) for an orbit angle. */
export function bearingOfTheta(theta) {return normalizeDeg(theta * 180 / Math.PI - 90);}
export function thetaOfBearing(bearing) {return Math.PI / 2 + bearing * Math.PI / 180;}
export const clampPhi = phi => Math.max(PHI_MIN, Math.min(PHI_MAX, phi));
/**
 * Mouse turn and tilt: dragging right raises the bearing, as MapLibre's rotate does, so the ground
 * under the cursor follows it; dragging down tilts the view towards straight down.
 */
export function orbitAngles(theta, phi, dx, dy) {
  return {theta: theta + dx * ORBIT_RAD_PER_PX, phi: clampPhi(phi - dy * TILT_RAD_PER_PX)};
}
/** Two fingers sliding together by dy pixels (up is negative): up tilts towards the horizon. */
export function tiltAngle(phi, dy) {return clampPhi(phi - dy * TILT_RAD_PER_PX);}

/** The camera distance kept within what the view can show (80 m to 250 km). */
export const clampDistance = d => Math.max(80, Math.min(250000, d));
/** The locate button's next mode: off -> follow -> heading up (when a compass can answer) -> off. */
export function nextFollowMode(mode, compass) {
  if (mode === 'follow') return compass ? 'user-up' : 'idle';
  return mode === 'user-up' ? 'idle' : 'follow';
}
/** What the locate button says in each mode (its label and tooltip). */
export function locateLabel(mode, compass) {
  if (mode === 'user-up') return 'Following your location, heading up. Tap to stop following';
  if (mode === 'follow') return compass ? 'Following your location. Tap for heading up' : 'Following your location. Tap to stop following';
  return 'Not following your location. Tap to follow';
}

// ---- keeping the view across the 2D/3D switch
/** MapLibre's ground resolution (512 px tiles): metres per pixel at a latitude and zoom. */
export function metresPerPixel(lat, zoom) {return 40075016.686 * Math.cos(lat * Math.PI / 180) / (512 * 2 ** zoom);}
/** The camera distance that shows the ground at the target at the 2D map's scale for that zoom. */
export function distanceForZoom(zoom, lat, heightPx, fovDeg = 50) {
  return metresPerPixel(lat, zoom) * heightPx / (2 * Math.tan(fovDeg * Math.PI / 360));
}
/** The 2D zoom with the ground scale the 3D camera shows at its target. */
export function zoomForDistance(distance, lat, heightPx, fovDeg = 50) {
  return Math.log2(40075016.686 * Math.cos(lat * Math.PI / 180) * heightPx / (512 * 2 * Math.tan(fovDeg * Math.PI / 360) * distance));
}
const FOLLOW_MODES = new Set(['idle', 'follow', 'user-up']);
/** A view state is {lat, lon, zoom, bearing, follow} (the 2D map's, or this view's); null when unusable. */
export function normalizeViewState(state) {
  if (!state || typeof state !== 'object') return null;
  const lat = Number(state.lat), lon = Number(state.lon), zoom = Number(state.zoom), bearing = Number(state.bearing);
  if (!Number.isFinite(lat) || !Number.isFinite(lon) || Math.abs(lat) > 90 || Math.abs(lon) > 180 || !Number.isFinite(zoom)) return null;
  return {lat, lon, zoom, bearing: Number.isFinite(bearing) ? normalizeDeg(bearing) : 0, follow: FOLLOW_MODES.has(state.follow) ? state.follow : 'idle'};
}

/**
 * The gesture handling of the 3D map, on `el`, for any view that provides these steps (screen
 * points are client pixels, `rect` the element's box read when the gesture started):
 *   pan(from, to, rect)                  grab-the-ground pan
 *   orbit(dx, dy)                        mouse turn (sideways) and tilt (up and down)
 *   tilt(dy)                             two fingers sliding up or down together
 *   twoFingerStep(prev, now, rect, {zoom, rotate})   a pinch or twist step about the midpoint
 *   zoomAround(p, f, rect)               camera distance times f, about p (or the centre while following)
 *   release()                            a pan, turn or tilt began: stop following
 *   invalidate(), clock() (ms), disposed() and focus() (all optional but invalidate)
 * One finger (or a left mouse drag) pans with a fling; a pinch zooms about the fingers and a twist
 * turns about them; two fingers sliding up or down tilt; double tap zooms in, a two-finger tap
 * zooms out, a double tap held zooms while dragging; scroll zooms at the cursor; right- or
 * Ctrl/Shift-drag turns and tilts. Panning, turning and tilting call release(); zooming does not.
 * Returns {stop()} (stops a fling or an eased zoom).
 */
export function attachMapGestures(el, view, {listen = (t, n, f, o) => t.addEventListener(n, f, o)} = {}) {
  const pointers = new Map();
  // One pointer: {id, kind: pan | orbit | tapzoom, start, t0, rect, samples, moved, multi, second, twoTap}.
  // Two: {start, prev, mode, zoom, rotate, rect, t0, moved, tap}.
  let drag = null, pair = null, lastTap = null, frame = null;
  const clock = () => (typeof view.clock === 'function' ? view.clock() : performance.now());
  // The element's box, read when a gesture starts (never during one).
  const box = () => el.getBoundingClientRect();
  const stamp = e => (Number.isFinite(e.timeStamp) && e.timeStamp > 0 ? e.timeStamp : clock());
  const stop = () => {if (frame != null) {globalThis.cancelAnimationFrame?.(frame);frame = null;}};
  /** Runs a gesture animation (a fling, an eased zoom): step(ms) each frame until it returns false. */
  const run = step => {
    stop();
    const raf = globalThis.requestAnimationFrame;if (typeof raf !== 'function') return;
    const tick = () => {
      frame = null;if (view.disposed?.()) return;
      const more = step(clock());view.invalidate();
      if (more) frame = raf(tick);
    };
    frame = raf(tick);
  };
  /** An eased zoom by f about the screen point `p` (double tap, two-finger tap, double click). */
  const zoomEased = (p, f, rect, button = false) => {
    const t0 = clock();let done = 0;
    run(ms => {
      const t = Math.min(1, (ms - t0) / (button ? 240 : ZOOM_EASE_MS));
      const e = button ? (t < 0.5 ? 4 * t ** 3 : 1 - (-2 * t + 2) ** 3 / 2) : 1 - (1 - t) ** 3;
      view.zoomAround(p, f ** (e - done), rect);done = e;
      return t < 1;
    });
  };
  /**
   * The map carries on after a pan released at `at` with velocity v (px/ms), slowing down: as if
   * the finger went on moving, so the ground it held stays under where the finger would be.
   */
  const fling = (at, v, rect) => {
    const t0 = clock();let off = [0, 0];
    run(ms => {
      const t = ms - t0, next = flingOffset(v, t);
      view.pan([at[0] + off[0], at[1] + off[1]], [at[0] + next[0], at[1] + next[1]], rect);off = next;
      return flingMoving(v, t);
    });
  };
  const startDrag = (id, at, ms, kind, extra = {}) => ({id, kind, start: at.slice(), t0: ms, rect: box(), samples: [[ms, at[0], at[1]]], moved: false, ...extra});
  listen(el, 'pointerdown', e => {
    if (e.pointerType === 'mouse' && e.button !== 0 && e.button !== 2) return;
    stop();view.focus?.();
    el.setPointerCapture?.(e.pointerId);
    const at = [e.clientX, e.clientY], ms = stamp(e);pointers.set(e.pointerId, at);
    if (pointers.size === 1) {
      const type = e.pointerType || 'mouse', second = isDoubleTap(lastTap, at, ms, type);
      // Right- or Ctrl/Shift-drag turns and tilts; a second tap held on a touch screen zooms.
      const kind = e.button === 2 || e.ctrlKey || e.shiftKey ? 'orbit' : second && type !== 'mouse' ? 'tapzoom' : 'pan';
      drag = startDrag(e.pointerId, at, ms, kind, {second, type});
      if (!second) lastTap = null;
    } else if (pointers.size === 2) {
      // Two fingers: a new gesture, decided from how they move (classifyTwoFinger).
      const f = [...pointers.values()].map(p => p.slice());
      pair = {start: f, prev: f, mode: null, zoom: false, rotate: false, rect: box(), t0: ms, moved: false, tap: !!drag && !drag.moved && ms - drag.t0 < TAP_MAX_MS};
      if (drag) drag.multi = true;lastTap = null;
    }
  });
  listen(el, 'pointermove', e => {
    if (!pointers.has(e.pointerId)) return;
    const prev = pointers.get(e.pointerId), at = [e.clientX, e.clientY];pointers.set(e.pointerId, at);
    if (pointers.size >= 2) {
      if (!pair) return;
      const now = [...pointers.values()].slice(0, 2).map(p => p.slice());
      if (now.some((p, i) => Math.hypot(p[0] - pair.start[i][0], p[1] - pair.start[i][1]) > TAP_SLOP_PX)) pair.moved = true;
      // Undecided, nothing moves; once decided, the motion so far is applied, so none is lost.
      if (!pair.mode && gestureSettled(pair.start, now)) pair.mode = classifyTwoFinger(pair.start, now);
      if (!pair.mode) return;
      if (pair.mode === 'tilt') {
        // A tilt does only that: the average slide up (negative) tilts towards the horizon.
        view.release();view.tilt((now[0][1] - pair.prev[0][1] + now[1][1] - pair.prev[1][1]) / 2);
      } else {
        const joins = twoFingerJoins(pair.start, now);
        pair.zoom ||= pair.mode === 'zoom' || joins.zoom;pair.rotate ||= pair.mode === 'rotate' || joins.rotate;
        if (pair.mode === 'pan' || pair.rotate) view.release();
        view.twoFingerStep(pair.prev, now, pair.rect, {zoom: pair.zoom, rotate: pair.rotate});
      }
      pair.prev = now;
    } else if (drag && drag.id === e.pointerId) {
      const dx = at[0] - prev[0], dy = at[1] - prev[1], ms = stamp(e);
      if (!dx && !dy) return;
      drag.samples.push([ms, at[0], at[1]]);if (drag.samples.length > 32) drag.samples.splice(0, 16);
      if (Math.hypot(at[0] - drag.start[0], at[1] - drag.start[1]) > TAP_SLOP_PX) drag.moved = true;
      if (drag.kind === 'orbit') {view.release();view.orbit(dx, dy);}
      // A double tap held: dragging down zooms in about where it was tapped (until it moves, it may still be a double tap).
      else if (drag.kind === 'tapzoom') {if (drag.moved) view.zoomAround(drag.start, tapDragZoomFactor(dy), drag.rect);}
      else {view.release();view.pan(prev, at, drag.rect);}
    } else return;
    view.invalidate();
  });
  const up = (e, cancelled) => {
    if (!pointers.has(e.pointerId)) return;
    const at = pointers.get(e.pointerId), ms = stamp(e);pointers.delete(e.pointerId);
    if (pair) {
      // A two-finger tap zooms out once both fingers are up (nothing decided, nothing moved, quick).
      const twoTap = !cancelled && pair.tap && !pair.mode && !pair.moved && ms - pair.t0 < TAP_MAX_MS ? {mid: fingerPair(pair.start).mid, rect: pair.rect, t0: pair.t0} : null;
      if (pointers.size === 1) {
        // The finger left goes on panning; no tap or fling comes of it.
        const [id, rest] = [...pointers.entries()][0];
        drag = {...startDrag(id, rest, ms, 'pan'), rect: pair.rect, multi: true, twoTap};
      } else if (!pointers.size) drag = null;
      if (pointers.size < 2) pair = null;
      return;
    }
    if (pointers.size || !drag || drag.id !== e.pointerId) {if (!pointers.size) drag = null;return;}
    const d = drag;drag = null;
    if (cancelled) return;
    const quick = !d.moved && ms - d.t0 < TAP_MAX_MS;
    if (d.twoTap) {if (quick && ms - d.twoTap.t0 < TAP_MAX_MS) zoomEased(d.twoTap.mid, 2, d.twoTap.rect);return;}
    if (d.multi) return;
    if (d.second && quick && d.kind !== 'orbit') {
      // Double tap (or double click): zoom in one level at the point.
      lastTap = null;zoomEased(d.start, 0.5, d.rect);return;
    }
    if (quick && d.kind === 'pan') {lastTap = {x: at[0], y: at[1], t: ms, type: d.type};return;}
    lastTap = null;
    if (d.kind === 'pan' && d.moved) {const v = releaseVelocity(d.samples, ms);if (v) fling(at, v, d.rect);}
  };
  listen(el, 'pointerup', e => up(e, false));listen(el, 'pointercancel', e => up(e, true));
  listen(el, 'contextmenu', e => e.preventDefault());
  listen(el, 'wheel', e => {
    e.preventDefault();stop();
    const unit = e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? 120 : 1;
    const dy = (e.deltaY || 0) * unit;
    if (dy) view.zoomAround([e.clientX, e.clientY], wheelZoomFactor(dy, e.ctrlKey), box());
    view.invalidate();
  }, {passive: false});
  return {stop, zoomEased};
}

// ---- the replay views' camera: follow the rocket, or a free view
const validRect = r => !!r && r.width > 0 && r.height > 0;
/** The bearing (degrees from north, the way the camera looks) of a replay camera's orbit angle (cameraPose's theta). */
export const replayBearing = theta => ((-theta * 180 / Math.PI % 360) + 360) % 360;
/**
 * A replay camera's spherical pose from where the camera is and what it looks at ([x, y, z]):
 * {theta, phi, distance} as cameraPose's orbit takes them, so a view can leave a tracking camera
 * for a free view without the picture moving.
 */
export function orbitFromPose(position, target) {
  const o = [position[0] - target[0], position[1] - target[1], position[2] - target[2]], d = Math.hypot(...o);
  if (!(d > 1e-9)) return null;
  return {theta: Math.atan2(o[0], o[2]), phi: Math.acos(Math.max(-1, Math.min(1, o[1] / d))), distance: d};
}
/**
 * The 3D map's gestures for a replay camera that orbits `s.target` (a T.Vector3) at s.theta,
 * s.phi, s.distance (cameraPose's orbit). In the free view the grabbed plane is the level
 * through the target: the point under a finger on it stays under it, also from below.
 *   o.camera              the T camera
 *   o.place()             places the camera for the current state (its matrices current)
 *   o.following()         whether the camera tracks the rocket (zoom only, about it)
 *   o.release()           leave following for the free view (the camera staying where it is)
 *   o.phi, o.distance     [min, max] limits
 *   o.invalidate(), o.clock(), o.disposed(), o.focus()
 * Returns the view attachMapGestures takes (with its own pan, zoomAround and so on).
 */
export function replayGestureView(T, s, o) {
  const clampPhi = phi => Math.max(o.phi[0], Math.min(o.phi[1], phi)), clampD = d => Math.max(o.distance[0], Math.min(o.distance[1], d));
  const ray = (p, rect) => {
    const c = o.camera, at = c.position, v = new T.Vector3((p[0] - rect.left) / rect.width * 2 - 1, 1 - (p[1] - rect.top) / rect.height * 2, 0.5).unproject(c).sub(at);
    return [[at.x, at.y, at.z], [v.x, v.y, v.z]];
  };
  const range = () => Math.max(50, s.distance * 8);
  const hit = (p, rect) => rayGround(...ray(p, rect), s.target.y, range(), true);
  const screenOf = (point, rect) => {
    o.place();
    const v = new T.Vector3(point[0], point[1], point[2]).project(o.camera);
    if (!(v.z < 1) || !Number.isFinite(v.x) || !Number.isFinite(v.y)) return null;
    return [rect.left + (v.x + 1) / 2 * rect.width, rect.top + (1 - v.y) / 2 * rect.height];
  };
  const view = {
    /** Grab-the-plane pan: the point under `from` moves to `to`. */
    pan(from, to, rect) {
      if (!validRect(rect)) return;
      o.place();const grabbed = hit(from, rect);
      for (let i = 0; i < 3; i++) {
        if (i) o.place();
        const seen = hit(to, rect), dx = grabbed[0] - seen[0], dz = grabbed[1] - seen[1];
        if (!Number.isFinite(dx) || !Number.isFinite(dz)) return;
        s.target.x += dx;s.target.z += dz;
        if (Math.hypot(dx, dz) < 1e-4) break;
      }
    },
    reanchor(point, p, rect) {const q = screenOf(point, rect);if (q && Math.hypot(q[0] - p[0], q[1] - p[1]) > 1e-6) view.pan(q, p, rect);},
    zoomAround(p, f, rect) {
      const next = clampD(s.distance * f);
      if (o.following() || !p || !validRect(rect)) {s.distance = next;return;}
      o.place();const g = hit(p, rect);
      s.distance = next;view.reanchor([g[0], s.target.y, g[1]], p, rect);
    },
    twoFingerStep(prev, now, rect, {zoom = false, rotate = false} = {}) {
      const m = twoFingerMotion(prev, now);let at = null;
      if (!o.following() && validRect(rect)) {o.place();const g = hit(m.from.mid, rect);at = [g[0], s.target.y, g[1]];}
      if (zoom) s.distance = clampD(s.distance * m.zoom);
      // The scene turns with the fingers (a clockwise twist turns it clockwise).
      if (rotate) s.theta += m.turn;
      if (at) view.reanchor(at, m.to.mid, rect);
    },
    // Dragging right raises the bearing, as on the map (the ground follows the cursor).
    orbit(dx, dy) {s.theta -= dx * ORBIT_RAD_PER_PX;s.phi = clampPhi(s.phi - dy * TILT_RAD_PER_PX);},
    tilt(dy) {s.phi = clampPhi(s.phi - dy * TILT_RAD_PER_PX);},
    turn(deg) {s.theta -= deg * Math.PI / 180;},
    release() {if (o.following()) o.release();},
    invalidate: () => o.invalidate(), clock: () => (o.clock ? o.clock() : performance.now()), disposed: () => !!o.disposed?.(), focus: () => o.focus?.(),
  };
  return view;
}
const SCENE_CONTROL_CSS = `
.gs26-scene-controls{position:absolute;right:8px;bottom:28px;display:flex;flex-direction:column;align-items:flex-end;gap:8px;z-index:5;pointer-events:none}
.gs26-scene-controls-middle{top:50%;bottom:auto;transform:translateY(-50%)}
.gs26-scene-ctrl-group{pointer-events:auto;background:var(--gs26-panel-background,#142033);border:1px solid var(--gs26-border,#46566e);border-radius:10px;overflow:hidden;box-shadow:0 3px 12px #0003}
.gs26-scene-ctrl-group[hidden]{display:none}
.gs26-scene-ctrl-group button{position:relative;display:grid;place-items:center;box-sizing:border-box;width:44px;min-width:44px;height:44px;min-height:44px;padding:0;margin:0;border:0;border-radius:0;background:var(--gs26-button-background,#1e293b);color:var(--gs26-button-text,#e2e8f0);font:500 25px/1 system-ui,sans-serif;cursor:pointer;touch-action:manipulation}
.gs26-scene-ctrl-group button+button{border-top:1px solid var(--gs26-border,#46566e)}
.gs26-scene-ctrl-group button:hover:not(:disabled){filter:brightness(1.15)}
.gs26-scene-ctrl-group button:focus-visible{outline:2px solid #60a5fa;outline-offset:-3px}
.gs26-scene-follow i{display:grid;place-items:center;width:22px;height:22px;font-style:normal;line-height:0}
.gs26-scene-ctrl-group button.gs26-scene-follow[data-mode="follow"]{background:${LOCATE_ACTIVE_BACKGROUND};color:${LOCATE_ACTIVE_TEXT};box-shadow:inset 0 0 0 2px ${LOCATE_ACTIVE_RING}}
.gs26-scene-north i{position:relative;display:block;width:18px;height:18px;transform-origin:50% 50%}
.gs26-scene-north i::before{content:"";position:absolute;left:50%;top:1px;transform:translateX(-50%);border-left:6px solid transparent;border-right:6px solid transparent;border-bottom:10px solid #dc2626}
.gs26-scene-north i::after{content:"N";position:absolute;left:50%;bottom:-1px;transform:translateX(-50%);font:800 8px/1 system-ui,sans-serif;color:currentColor}
`;
/** What the follow button says: following the rocket, or a free view. */
export function followLabel(following) {
  return following ? 'Following the rocket. Tap for a free view' : 'Free view: the camera stays where you put it. Tap to follow the rocket';
}
/**
 * The replay views' on-scene buttons, the 3D map's (zoom, the follow button with the locate
 * button's icons and colours, the compass when turned): {element, update(following, bearing)}.
 * onZoom(f) multiplies the camera distance; onFollow() toggles following; onNorth() turns north up.
 */
export function sceneControls(container, {onZoom, onFollow, onNorth}) {
  const doc = container.ownerDocument || globalThis.document;
  if (!doc.getElementById('gs26-scene-ctrl-styles')) {const style = doc.createElement('style');style.id = 'gs26-scene-ctrl-styles';style.textContent = SCENE_CONTROL_CSS;(doc.head || doc.documentElement).append(style);}
  const bar = doc.createElement('div');bar.className = 'gs26-scene-controls';
  const group = (...buttons) => {const g = doc.createElement('div');g.className = 'gs26-scene-ctrl-group';g.append(...buttons);bar.append(g);return g;};
  const button = (cls, label, html, onClick) => {
    const b = doc.createElement('button');b.type = 'button';b.className = cls;b.title = label;b.setAttribute('aria-label', label);b.innerHTML = html;
    b.addEventListener('pointerdown', e => e.stopPropagation());
    b.addEventListener('click', e => {e.preventDefault();e.stopPropagation();onClick();});return b;
  };
  group(button('gs26-scene-zoom-in', 'Zoom in', '+', () => onZoom(0.6)), button('gs26-scene-zoom-out', 'Zoom out', '−', () => onZoom(1 / 0.6)));
  const follow = button('gs26-scene-follow', followLabel(true), `<i aria-hidden="true">${LOCATE_ICON_FOLLOW}</i>`, () => onFollow());group(follow);
  const north = button('gs26-scene-north', 'Reset North Up', '<i aria-hidden="true"></i>', () => onNorth()), northGroup = group(north);
  container.append(bar);
  let key = null, northKey = null;
  return {element: bar, follow, north, update(following, bearing) {
    // Written only on change, so a playing replay makes no DOM changes.
    if (key !== following) {
      key = following;const mode = following ? 'follow' : 'idle', label = followLabel(following);
      follow.firstChild.innerHTML = LOCATE_ICONS[mode];follow.dataset.mode = mode;follow.title = label;follow.setAttribute('aria-label', label);follow.setAttribute('aria-pressed', String(following));
    }
    const rotated = Math.abs(((bearing + 540) % 360) - 180) >= 1, nk = rotated ? Math.round(bearing) : 0;
    if (nk !== northKey) {northKey = nk;northGroup.hidden = !rotated;north.firstChild.style.transform = `rotate(${-nk}deg)`;}
  }};
}

// ---------------------------------------------------------------------------
// Lifecycle, shared by the 3D map (map-3d.js), the flight scene above and
// <gs-vehicle-viewer> (docs/hidden-page.md, "Leaving the map"): a view draws only on
// change, at most at its frame rate, never while the page is hidden (tab or
// app in the background), and stops for good when it is disposed; its tile
// loads wait while the page is hidden and end when it is disposed. Kept here
// (not a module of its own) so every station serving replay-scene.js has it.

/** Whether the page is hidden (document.visibilityState). */
export const pageHidden = () => globalThis.document?.visibilityState === 'hidden';

/** Resolves once the page is visible, or `signal` aborts; no timers while it waits. */
export function whenVisible(signal) {
  const doc = globalThis.document;
  if (!pageHidden() || signal?.aborted || !doc) return Promise.resolve();
  return new Promise(resolve => {
    const done = () => {
      if (pageHidden() && !signal?.aborted) return;
      doc.removeEventListener('visibilitychange', done);signal?.removeEventListener?.('abort', done);resolve();
    };
    doc.addEventListener('visibilitychange', done);signal?.addEventListener?.('abort', done);
  });
}

/** Phones draw the 3D views at most this often while something moves (30 fps). */
export const PHONE_FRAME_MS = 1000 / 30;

/**
 * Frames on demand, paced: request() asks for one draw(). At most one draw per `minMs` (0: one a
 * display frame; a display frame that comes too early is skipped, so 30 fps is every other frame
 * at 60 Hz), none while the page is hidden (a frame asked for meanwhile, and one more, are drawn
 * when it shows: the browser may have dropped the canvas), none after dispose(). No timers; no
 * frame callback at all while nothing is asked for. onHidden and onVisible run on those changes
 * (the views pause and resume their tile loads there). Returns {request(), dispose(), draws, pending}.
 */
export function framePacer(draw, {minMs = 0, onHidden, onVisible} = {}) {
  const doc = globalThis.document, raf = globalThis.requestAnimationFrame, caf = globalThis.cancelAnimationFrame;
  const now = () => globalThis.performance?.now?.() ?? Date.now();
  let frame = 0, wanted = false, disposed = false, last = -Infinity;
  const pacer = {draws: 0, request: () => request(), get pending() {return wanted;},
    dispose() {disposed = true;wanted = false;stop();doc?.removeEventListener?.('visibilitychange', changed);}};
  const stop = () => {if (frame) caf?.(frame);frame = 0;};
  const run = () => {
    frame = 0;
    if (disposed || pageHidden() || !wanted) return;
    // A little early (vsync jitter) still counts as on time.
    if (now() - last < minMs - 4) {frame = raf(run);return;}
    wanted = false;last = now();pacer.draws++;draw();
  };
  const request = () => {
    if (disposed) return;
    wanted = true;
    if (!frame && !pageHidden() && typeof raf === 'function') frame = raf(run);
  };
  const changed = () => {
    if (disposed) return;
    if (pageHidden()) {stop();onHidden?.();return;}
    onVisible?.();request();
  };
  doc?.addEventListener?.('visibilitychange', changed);
  return pacer;
}

/** An inactive map keeps its textures and starts no new texture reads until shown. */
export async function whenMapShown(view) {
  if (view.suspended && !view.disposed) {
    view.mapTileWait ||= new Promise(resolve => {
      view.resumeMapTiles = () => {view.mapTileWait = null;view.resumeMapTiles = null;resolve();};
    });
    await view.mapTileWait;
  }
  return whenVisible(view.life.signal);
}

// Coordinate the existing MapLibre surface and Three overlay. A mode change may be
// reversed before its image arrives. Only the current handoff may reveal a surface.
export function switchMapSurface(container, mode, opts, mount, cameraState) {
  const flat = opts.map2d;
  const previous = container.__gs26Handoff;
  if (previous && previous.mode === mode) return mode === '3d' ? container.__gs26Map3d : null;
  const visibleOpacity = container.style.display === 'none' ? 0 : Number(getComputedStyle(container).opacity);
  previous?.cancel();
  let view = container.__gs26Map3d;
  let frame = 0, cameraFrame = 0, fade = null, stopped = false;
  const flatPitch = Number(window.getGroundMapViewState?.()?.pitch) || 0;
  const events = new AbortController();
  const cancel = () => {
    stopped = true; events.abort(); cancelAnimationFrame(frame); cancelAnimationFrame(cameraFrame); fade?.cancel(); view?.stopGestureAnim?.();
    if (view) view.afterMapFrame = null;
  };
  // The 2D map stands in only for a change from the 2D view the reader was looking at. A map tab
  // that opens in 3D shows the 3D view at once and covers the 2D map, which then draws nothing.
  const fromFlat = !!flat && container.dataset.mapView === '2d';
  container.__gs26Handoff = {mode, cancel};
  container.dataset.mapView = mode;
  const finish = () => {
    if (stopped || !container.isConnected) return;
    events.abort();
    if (mode === '2d') {
      container.style.display = 'none';
      if (view) {view.suspended = true; view.host.inert = true;}
    } else if (flat) {
      flat.style.visibility = 'hidden';
      window.setGroundMapCovered?.(true);
    }
    container.style.opacity = ''; container.style.pointerEvents = '';
    if (view) view.afterMapFrame = null;
  };
  const reveal = () => {
    if (stopped || fade || !container.isConnected) return;
    if (mode === '3d') container.style.opacity = '1';
    if ((mode === '2d' && visibleOpacity <= 0.01) || !flat || typeof container.animate !== 'function' || window.matchMedia('(prefers-reduced-motion: reduce)').matches) return finish();
    const from = mode === '3d' ? 0 : visibleOpacity;
    const flatAngle = clampPhi(flatPitch * Math.PI / 180);
    const chosenAngle = view.phi;
    const startAngle = mode === '3d' ? flatAngle : chosenAngle;
    const endAngle = mode === '3d' ? chosenAngle : flatAngle;
    const start = performance.now();
    const pitch = now => {
      if (stopped || !container.isConnected || view.suspended) return;
      const t=Math.min(1,(now-start)/180), ease=t*t*(3-2*t);
      view.phi=startAngle+(endAngle-startAngle)*ease;view.invalidate();
      if(t<1)cameraFrame=requestAnimationFrame(pitch);
    };
    cameraFrame=requestAnimationFrame(pitch);
    fade = container.animate([{opacity:from},{opacity:mode === '3d' ? 1 : 0}], {duration:180,easing:'ease-in-out'});
    fade.onfinish = finish;
  };
  if (mode === '2d') {
    if (flat) flat.style.visibility = '';
    window.setGroundMapCovered?.(false);
    if (!view?.renderer) {finish();return null;}
    const state = view.viewState();
    if (state) window.applyGroundMapViewState?.(state);
    container.style.pointerEvents = 'none';view.host.inert = true;
    const waitForFlatFrame = () => {
      if (stopped || !container.isConnected || document.hidden) return;
      if (window.gs26GroundMapFrameReady?.() !== false) reveal();
      else frame = requestAnimationFrame(waitForFlatFrame);
    };
    document.addEventListener('visibilitychange', () => {
      if (!document.hidden && !stopped) {cancelAnimationFrame(frame);frame=requestAnimationFrame(waitForFlatFrame);}
    }, {signal: events.signal});
    frame = requestAnimationFrame(waitForFlatFrame);
    return null;
  }
  container.style.display = 'block';
  if (fromFlat) {container.style.pointerEvents = 'none';flat.style.visibility = '';container.style.opacity = '0';}
  if (!view) view = mount(container, {...opts, viewState:cameraState(opts.viewState)});
  else {
    view.suspended = false;view.resumeMapTiles?.();view.clipmap?.pump();
    const state = cameraState(opts.viewState);
    if (state) view.setViewState(state);
  }
  if (!view?.renderer) {
    container.style.opacity = '';container.style.pointerEvents = '';container.dataset.mapView = '3d-unavailable';
    return view;
  }
  view.host.inert = false;
  if (!fromFlat) {finish();view.invalidate();return view;}
  view.afterMapFrame = () => {
    const ground = view.terrain;
    if (!ground || ground.placeholder) return;
    // Far-ring imagery can arrive first while the ground under the camera is still empty.
    // Wait for the base texture to finish and any already decoded clipmap uploads to land.
    const [w,h] = view.hostSize || [view.host.clientWidth, view.host.clientHeight];
    const samples = [[.33,.5],[.67,.5],[.33,.72],[.67,.72]].map(([x,y]) => view.imageryZoomAt(w*x,h*y)).filter(Boolean);
    const painted = samples.length && samples.every(sample => sample.painted);
    if (painted || view.settledImagery === ground) reveal();
  };
  view.invalidate();
  return view;
}
