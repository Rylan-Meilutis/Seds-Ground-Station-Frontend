import * as T from './three.module.js';
import {GLTFLoader} from './GLTFLoader.js';
import {SoftwareRenderer} from './software-renderer.js';
import {EARTH_RADIUS_M, validGps, gpsToLocal, recordedPath, visibleSegmentCount, createReplayAssembly, buildVehicle, vehicleGeometry, flightPhaseOf, phaseVisual, buildOverlayGroup, cameraPose, attachMapGestures, replayGestureView, orbitFromPose, sceneControls, replayBearing, pageHidden} from './replay-scene.js';
// The bundled model stands in for the station's vehicle: with station geometry (data-geometry,
// GET /api/vehicle/geometry) it is built from that instead, with the same node names.
const BUNDLED_VEHICLE=/(^|\/)(station-)?assets\/models\/vehicle\.glb([?#]|$)/;
// Explicit named-node transforms; no dependence on model-viewer's private scene graph.
class VehicleViewer extends HTMLElement {
 static observedAttributes=['src','data-state','data-track','data-geometry','data-overlays'];
 connectedCallback(){
  if(this.renderer)return;
  this.tabIndex=0;this.setAttribute('role','group');this.setAttribute('aria-description','The camera follows the rocket; pinch, scroll or double-tap to zoom. Drag to pan, twist two fingers to turn, slide two fingers up or down to tilt, or right-drag to turn and tilt: each leaves a free view that stays where you put it; the follow button returns to following. Arrow keys orbit, W A S D pan, Q E rise or descend, F follows, R resets.');this.style.display='block';this.style.touchAction='none';this.status=document.createElement('div');this.status.className='gs-vehicle-reference-note';this.status.setAttribute('role','note');this.status.style.cssText='position:absolute;top:64px;left:12px;max-width:calc(100% - 24px);width:max-content;box-sizing:border-box;padding:6px 8px;border-radius:7px;background:#142534e8;pointer-events:none;color:#cfdfec;font:12px/1.4 system-ui;z-index:2';this.append(this.status);
  this.positionMarker=document.createElement('div');this.positionMarker.className='gs-recorded-position-marker';this.positionMarker.setAttribute('role','note');this.positionMarker.setAttribute('aria-label','Recorded rocket position marker; physical model scale unchanged');this.positionMarker.style.cssText='display:none;position:absolute;width:0;height:0;z-index:3;pointer-events:none';
  const dot=document.createElement('span');dot.style.cssText='position:absolute;left:-5px;top:-5px;width:10px;height:10px;box-sizing:border-box;border:2px solid #d7f6ff;border-radius:50%;box-shadow:0 0 0 2px #142534cc';this.positionMarker.append(dot);
  this.positionMarkerLabel=document.createElement('span');this.positionMarkerLabel.textContent='Recorded rocket';this.positionMarkerLabel.style.cssText='position:absolute;top:-12px;width:max-content;max-width:150px;padding:4px 6px;border-radius:6px;background:#142534ed;color:#d7f6ff;font:600 12px/1.4 system-ui;white-space:nowrap';this.positionMarker.append(this.positionMarkerLabel);this.append(this.positionMarker);this.markerPoint=new T.Vector3();this.overview=false;

  this.software=false;this.dirty=true;
  try{this.renderer=new T.WebGLRenderer({alpha:true,antialias:false,logarithmicDepthBuffer:true});}catch{
   try{this.renderer=new SoftwareRenderer();this.software=true;}catch{this.status.textContent='3D unavailable: neither WebGL2 nor Canvas2D is available';return;}
  }
  this.renderer.setPixelRatio(Math.min(devicePixelRatio,1.25));this.renderer.toneMapping=T.ACESFilmicToneMapping;
  this.renderer.domElement.addEventListener('webglcontextrestored',()=>{this.dirty=true;});this.append(this.renderer.domElement);this.scene=new T.Scene();this.skyColor=new T.Color(0x779bb6);this.referenceColor=new T.Color(0x111d2b);this.scene.background=this.referenceColor;this.root=new T.Group();this.scene.add(this.root);
  this.scene.add(new T.HemisphereLight(0xffffff,0x34404b,2.8));const light=new T.DirectionalLight(0xffffff,3);light.position.set(6,10,8);this.scene.add(light);
  this.camera=new T.PerspectiveCamera(48,1,.05,20000000);this.theta=.6;this.phi=1.2;this.distance=14;this.center=new T.Vector3();this.target=new T.Vector3();this.follow=true;
  this.resize=new ResizeObserver(()=>{const w=this.clientWidth,h=this.clientHeight;if(!w||!h)return;this.renderer.setSize(w,h);this.status.style.top=w<=440?'100px':'64px';this.dirty=true;this.camera.aspect=w/h;this.camera.updateProjectionMatrix();});this.resize.observe(this);
  // Keep accepting state and advancing animations while out of view; only
  // avoid submitting an unseen scene to the renderer. Older browsers stay live.
  this.inViewport=true;
  if(typeof IntersectionObserver==='function'){
   const observer=new IntersectionObserver(entries=>{
    if(this.visibilityObserver!==observer||!this.isConnected||!this.renderer)return;
    for(const entry of entries){
     if(entry.target!==this)continue;
     const visible=entry.isIntersecting&&entry.intersectionRatio>0;
     if(visible&&!this.inViewport)this.dirty=true;
     this.inViewport=visible;
    }
   });
   this.visibilityObserver=observer;observer.observe(this);
  }
  // The 3D map's gestures (replay-scene.js attachMapGestures): zooming keeps following the
  // rocket; a pan, turn or tilt leaves a free view from where the camera is.
  const canvas=this.renderer.domElement;canvas.style.touchAction='none';
  this.gestures=attachMapGestures(canvas,replayGestureView(T,this,{camera:this.camera,place:()=>this.placeCamera(),following:()=>this.follow,release:()=>this.enterFree(),phi:[.03,Math.PI-.03],distance:[.3,10000000],
   invalidate:()=>{this.dirty=true;},disposed:()=>!this.renderer,focus:()=>this.focus({preventScroll:true})}));
  this.controls=sceneControls(this,{onZoom:f=>{this.distance=T.MathUtils.clamp(this.distance*f,.3,10000000);this.dirty=true;},onFollow:()=>this.cameraAction(this.follow?'orbit':'follow'),onNorth:()=>{this.theta=0;this.dirty=true;}});
  this.controls.element.classList.add('gs26-scene-controls-middle');
  this.onkeydown=e=>{
   const actions={ArrowLeft:'left',ArrowRight:'right',ArrowUp:'up',ArrowDown:'down','+':'zoom-in','=':'zoom-in','-':'zoom-out',f:'follow',r:'reset',w:'pan-up',s:'pan-down',a:'pan-left',d:'pan-right',q:'rise',e:'descend'};
   const action=actions[e.key];if(action&&!e.ctrlKey&&!e.metaKey&&!e.altKey){e.preventDefault();this.cameraAction(action);}
  };
  // The frame loop runs only while the page shows (none in the background); shown again, it draws.
  this.onVisibility=()=>{if(!this.renderer)return;this.dirty=true;this.renderer.setAnimationLoop(pageHidden()?null:()=>this.frame());};document.addEventListener('visibilitychange',this.onVisibility);
  this.clock=new T.Timer();this.load();this.onVisibility();
 }
 attributeChangedCallback(name,old,value){if(old===value)return;if(name==='data-geometry'){this.geometry=vehicleGeometry(value);this.dataset.vehicleSource=this.geometry?.source?.kind||'generic';if(this.renderer){if(this.replayAssembly){this.replaySceneMode=null;this.dirty=true;}else if(BUNDLED_VEHICLE.test(this.getAttribute('src')||''))this.load();}}if(name==='src'&&this.renderer)this.load();if(name==='data-track'){try{this.track=JSON.parse(value);}catch{this.track=null;}this.trackChanged=true;this.dirty=true;}if(name==='data-state'){this.dirty=true;try{this.state=JSON.parse(value);}catch{this.state={};}}if(name==='data-overlays'){let list;try{list=JSON.parse(value);}catch{list=null;}this.overlays=Array.isArray(list)?list.slice(0,16):[];this.overlaysChanged=true;this.dirty=true;}}
 viewDistance(){return this.distance/Math.min(1,Math.max(.1,this.camera.aspect));}
 pan(dx,dy){
  const scale=2*this.viewDistance()*Math.tan(T.MathUtils.degToRad(this.camera.fov/2))/Math.max(this.clientHeight,1);
  const right=new T.Vector3(Math.cos(this.theta),0,-Math.sin(this.theta));
  const up=new T.Vector3(-Math.cos(this.phi)*Math.sin(this.theta),Math.sin(this.phi),-Math.cos(this.phi)*Math.cos(this.theta));
  this.target.addScaledVector(right,-dx*scale).addScaledVector(up,dy*scale);this.follow=false;this.viewMode=null;this.dirty=true;
 }
 cameraAction(action){
  // A button or key takes over from a fling or an eased zoom still running.
  this.gestures?.stop();
  // Camera modes shared with the flight replay: chase, pad view and top-down; follow and free orbit as before.
  if(['chase','pad','top'].includes(action)){this.viewMode=action;this.overview=false;this.follow=true;this.dataset.cameraMode=action;this.dirty=true;return;}
  if(action==='orbit'){this.enterFree();return;}
  if(['follow','reset','overview','rise','descend'].includes(action)||action.startsWith('pan-'))this.viewMode=null;
  if(action==='follow'||action==='reset'){this.overview=false;this.follow=true;this.target.copy(this.root.position);if(action==='reset'){this.theta=.6;this.phi=1.28;this.distance=this.modelDistance||14;}}
  if(action==='overview'&&this.positionAvailable&&this.trackPositions?.length){this.overview=true;const box=new T.Box3();for(let i=0;i<this.trackPositions.length;i+=3)box.expandByPoint(new T.Vector3(...this.trackPositions.slice(i,i+3)));box.getCenter(this.target);this.distance=Math.max(box.getSize(new T.Vector3()).length()*1.6,this.modelDistance||14);this.phi=1.28;this.follow=false;}
  if(action==='zoom-in')this.distance=Math.max(.3,this.distance/1.4);
  if(action==='zoom-out')this.distance=Math.min(10000000,this.distance*1.4);
  if(action==='left')this.theta-=.15;if(action==='right')this.theta+=.15;
  if(action==='up')this.phi=Math.max(.03,this.phi-.15);if(action==='down')this.phi=Math.min(Math.PI-.03,this.phi+.15);
  if(action.startsWith('pan-'))this.pan(action==='pan-left'?40:action==='pan-right'?-40:0,action==='pan-up'?40:action==='pan-down'?-40:0);
  if(action==='rise'||action==='descend'){this.target.y+=(action==='rise'?1:-1)*this.distance*.12;this.follow=false;}
  this.dataset.cameraMode=this.viewMode||(this.follow?'follow':'free');this.dirty=true;
 }
 /** Leaves following for a free view from where the camera is (the picture does not move). */
 enterFree(){
  if(!this.follow)return;
  if(this.viewMode){this.placeCamera();const o=orbitFromPose(this.camera.position.toArray(),this.lookTarget);if(o){this.target.set(...this.lookTarget);this.theta=o.theta;this.phi=T.MathUtils.clamp(o.phi,.03,Math.PI-.03);this.distance=o.distance*Math.min(1,Math.max(.1,this.camera.aspect));}}
  this.viewMode=null;this.follow=false;this.overview=false;this.dataset.cameraMode='free';this.dirty=true;
 }
 /** The camera at its place for the camera mode, follow or the free view (matrices current). */
 placeCamera(){
  const distance=this.viewDistance(),at=this.root.position.toArray();
  if(this.viewMode&&this.origin){const pose=cameraPose(this.viewMode,{rocket:at,direction:this.direction?this.direction.map(v=>v/Math.hypot(...this.direction)):null,pad:[0,0,0],theta:this.theta,phi:this.phi,distance});this.camera.position.set(...pose.position);this.camera.up.set(...pose.up);this.camera.lookAt(...pose.target);this.lookTarget=pose.target;}
  else{this.camera.up.set(0,1,0);this.camera.position.set(this.target.x+distance*Math.sin(this.phi)*Math.sin(this.theta),this.target.y+distance*Math.cos(this.phi),this.target.z+distance*Math.sin(this.phi)*Math.cos(this.theta));this.camera.lookAt(this.target);this.lookTarget=this.target.toArray();}
  this.camera.updateMatrixWorld();
 }
 updatePositionMarker(){
  let visible=false;
  if(this.overview&&!this.follow&&this.positionAvailable&&Number.isFinite(this.state?.replay_time_seconds)){
   const point=this.markerPoint.copy(this.root.position).project(this.camera),x=(point.x+1)*this.clientWidth/2,y=(1-point.y)*this.clientHeight/2;
   visible=Number.isFinite(x)&&Number.isFinite(y)&&point.z>=-1&&point.z<=1&&x>=6&&x<=this.clientWidth-6&&y>=6&&y<=this.clientHeight-30;
   if(visible){this.positionMarker.style.left=x+'px';this.positionMarker.style.top=y+'px';this.positionMarkerLabel.style.top=Math.max(-12,(this.clientWidth<=440?150:110)-y)+'px';this.positionMarkerLabel.style.left=x>this.clientWidth/2?'auto':'12px';this.positionMarkerLabel.style.right=x>this.clientWidth/2?'12px':'auto';}
  }
  this.positionMarker.style.display=visible?'block':'none';this.dataset.positionMarkerVisible=String(visible);
 }
 clearFlightScene(){this.clearOverlays();this.overview=false;if(this.positionMarker)this.positionMarker.style.display='none';this.dataset.positionMarkerVisible='false';for(const object of [this.ground,this.trajectory])if(object){this.scene.remove(object);object.geometry.dispose();object.material.dispose();}this.ground=this.trajectory=null;this.origin=null;this.trackPositions=[];this.trackTimes=[];}
 updateFlightScene(state){
  if(this.trackChanged){
   const first=this.track?.points?.find(p=>validGps([p.latitude,p.longitude,p.altitude_m])),origin=first?[first.latitude,first.longitude,first.altitude_m]:null;
   // Only retain local camera coordinates when the saved flight reference frame is identical.
   const prior=this.renderedTrack;
   const compatible=!!(origin&&this.origin&&prior&&this.track?.recording_id&&this.track.recording_id===prior.recording_id&&this.track.source_sender_id===prior.source_sender_id&&this.track.upper_id>=prior.upper_id&&origin.every((v,i)=>v===this.origin[i]));
   const camera=compatible?{follow:this.follow,overview:this.overview,theta:this.theta,phi:this.phi,distance:this.distance,target:this.target.clone()}:null;
   this.clearFlightScene();this.renderedTrack=this.track;this.trackChanged=false;
   if(camera){Object.assign(this,{follow:camera.follow,overview:camera.overview,theta:camera.theta,phi:camera.phi,distance:camera.distance});this.target.copy(camera.target);}
   else{this.follow=true;this.theta=.6;this.phi=1.28;this.distance=this.modelDistance||14;this.positionAvailable=undefined;}
   if(first){this.origin=origin;const path=recordedPath(this.track.points,this.origin);this.trackPositions=path.positions;this.trackTimes=path.times;const geometry=new T.BufferGeometry();geometry.setAttribute('position',new T.Float32BufferAttribute(this.trackPositions,3));this.trajectory=new T.LineSegments(geometry,new T.LineBasicMaterial({color:0x9de5ff,transparent:true,opacity:.85}));this.scene.add(this.trajectory);this.createGround();}}
  const time=Number.isFinite(state.replay_timestamp_ms)?state.replay_timestamp_ms:(this.track?.points?.[0]?.timestamp_ms||0)+(state.replay_time_seconds||0)*1000;
  if(this.trajectory){const count=visibleSegmentCount(this.trackTimes||[],time)*2;this.trajectory.geometry.setDrawRange(0,count);this.dataset.trailSegments=String(count/2);}
  const position=this.origin?gpsToLocal(state.gps,this.origin):null;
  const available=!!position;
  if(this.positionAvailable!==available){this.follow=true;this.distance=this.modelDistance||14;this.theta=.6;this.phi=1.28;this.positionAvailable=available;}
  this.root.visible=true;
  if(this.ground)this.ground.visible=available;if(this.trajectory)this.trajectory.visible=available;
  this.scene.background=available?this.skyColor:this.referenceColor;
  if(position){this.root.position.set(...position);if(this.follow)this.target.copy(this.root.position);}
  else{this.root.position.set(0,0,0);if(this.follow)this.target.set(0,0,0);}
  this.dataset.positionAvailable=String(!!position);this.dataset.cameraMode=this.viewMode||(this.follow?'follow':'free');
 }
 clearOverlays(){if(this.overlayGroup){this.scene.remove(this.overlayGroup);this.overlayGroup.traverse(n=>{n.geometry?.dispose();n.material?.map?.dispose();n.material?.dispose?.();});this.overlayGroup=null;}}
 // MapOverlays (data-overlays) in the saved flight's frame: predicted tracks dashed and lighter, ellipses on the pad-altitude reference.
 updateOverlays(){if(!this.overlaysChanged&&this.overlayOrigin===this.origin)return;this.overlaysChanged=false;this.overlayOrigin=this.origin;this.clearOverlays();if(!this.origin||!this.overlays?.length)return;const R=EARTH_RADIUS_M;this.overlayGroup=buildOverlayGroup(T,this.overlays,this.origin,(x,z)=>{const r2=x*x+z*z;return r2<R*R?Math.sqrt(R*R-r2)-R:0;});this.scene.add(this.overlayGroup);this.dataset.overlays=String(this.overlayGroup.userData.tracks+this.overlayGroup.userData.areas);}
 createGround(){
  // Curved sea-level reference, centred under the first saved GPS fix. No fabricated terrain.
  const positions=[],rings=30,slices=96,radius=EARTH_RADIUS_M;
  const point=(ring,i)=>{const r=ring===0?0:Math.exp(Math.log(10)+(Math.log(radius*.95)-Math.log(10))*(ring-1)/(rings-1));const a=i/slices*Math.PI*2;return [r*Math.cos(a),Math.sqrt(radius*radius-r*r)-radius-this.origin[2],r*Math.sin(a)];};
  for(let ring=0;ring<rings;ring++)for(let i=0;i<slices;i++){const a=point(ring,i),b=point(ring+1,i),c=point(ring+1,i+1),d=point(ring,i+1);positions.push(...a,...b,...c,...a,...c,...d);}
  const geometry=new T.BufferGeometry();geometry.setAttribute('position',new T.Float32BufferAttribute(positions,3));this.ground=new T.Mesh(geometry,new T.MeshBasicMaterial({color:0x415e55,side:T.DoubleSide}));this.ground.userData.referenceGround=true;this.scene.add(this.ground);
 }
 ensureReplayAssembly(state){
  const mode=Number.isFinite(state.replay_time_seconds)&&['flight','test_fire'].includes(state.replay_scene)?state.replay_scene:null;
  if(mode){
   if(this.replaySceneMode!==mode){
    this.generation=(this.generation||0)+1;this.disposeModel();this.replayAssembly=createReplayAssembly(T,mode,this.geometry);this.replaySceneMode=mode;this.model=this.replayAssembly.group;this.root.add(this.model);this.mixer=new T.AnimationMixer(this.model);this.clips=[];this.activeClip=null;this.base=new Map();this.smooth=new Map();this.driven=[];
    this.model.traverse(n=>this.base.set(n,{position:n.position.clone(),scale:n.scale.clone(),quaternion:n.quaternion.clone(),visible:n.visible}));this.modelDistance=mode==='test_fire'?11:10;this.distance=this.modelDistance;this.theta=.6;this.phi=1.2;this.follow=true;this.dataset.loaded='true';
   }
   // Flight state on the model from the saved phase (FLIGHT_STATE), or as sent.
   const named=typeof state.phase==='string'&&state.phase&&state.phase!=='Unknown'?state.phase:Number.isFinite(state.phase_value)?state.phase_value:null,phase=named!==null?flightPhaseOf(named,this.flightPhase||'pad'):null;if(phase)this.flightPhase=phase;
   const flight=state.flight&&typeof state.flight==='object'?state.flight:phase&&mode==='flight'?phaseVisual(phase,{plume:1}):null;
   this.replayAssembly.update({attitude:null,valves:state.visual_valves||[],components:state.visual_components||[],flight});this.dataset.replayScene=mode;this.dataset.flightPhase=phase||'';return true;
  }
  if(this.replayAssembly){this.generation=(this.generation||0)+1;this.disposeModel();this.load();}
  this.dataset.replayScene='configured';return false;
 }
 disposeModel(){if(this.model){this.root.remove(this.pivot||this.model);this.pivot=null;this.model.traverse(n=>{n.geometry?.dispose();for(const m of Array.isArray(n.material)?n.material:n.material?[n.material]:[]){for(const v of Object.values(m))if(v?.isTexture)v.dispose();m.dispose();}});this.model=null;}this.replayAssembly=null;this.replaySceneMode=null;}
 async load(){if(Number.isFinite(this.state?.replay_time_seconds)&&['flight','test_fire'].includes(this.state?.replay_scene)){this.ensureReplayAssembly(this.state);return;}const src=this.getAttribute('src');if(!src)return;const generation=this.generation=(this.generation||0)+1;this.status.textContent='Loading model…';try{
   const gltf=this.geometry&&BUNDLED_VEHICLE.test(src)?{scene:buildVehicle(T,this.geometry),animations:[]}:await new GLTFLoader().loadAsync(src);if(!this.isConnected||generation!==this.generation){gltf.scene.traverse(n=>{n.geometry?.dispose();});return;}
   this.disposeModel();this.model=gltf.scene;const box=new T.Box3().setFromObject(this.model);const modelCenter=box.getCenter(new T.Vector3());const size=box.getSize(new T.Vector3());this.pivot=new T.Group();this.pivot.position.sub(modelCenter);this.pivot.add(this.model);this.center.set(0,0,0);this.root.add(this.pivot);this.base=new Map();this.smooth=new Map();this.model.traverse(n=>this.base.set(n,{position:n.position.clone(),scale:n.scale.clone(),quaternion:n.quaternion.clone(),visible:n.visible}));
   this.mixer=new T.AnimationMixer(this.model);this.clips=gltf.animations;this.activeClip=null;
   this.modelDistance=Math.max(size.length()*1.6,2);this.distance=this.modelDistance;this.status.textContent='';this.dataset.loaded='true';this.dirty=true;
  }catch(e){this.status.textContent='Model could not load. Check the GLB and its assets.';this.dataset.loaded='false';}
 }
 frame(){
  if(Number.isFinite(this.state?.replay_time_seconds)&&!this.dirty)return;
  const now=performance.now();if(document.hidden||!this.isConnected||!this.clientWidth||!this.clientHeight||now-(this.lastFrame||0)<(this.software?1000/12:1000/30))return;this.lastFrame=now;
  const state=this.state||{},procedural=this.ensureReplayAssembly(state);if(!this.model)return;this.clock.update(now);const dt=Math.min(this.clock.getDelta(),.1);
  if(state.orbit&&state.orbit!==this.orbit){const parts=state.orbit.trim().split(/\s+/);const theta=parseFloat(parts[0]),phi=parseFloat(parts[1]),radius=parseFloat(parts[2]);if(Number.isFinite(theta))this.theta=T.MathUtils.degToRad(theta);if(Number.isFinite(phi))this.phi=T.MathUtils.clamp(T.MathUtils.degToRad(phi),.1,3);if(Number.isFinite(radius)&&radius>0)this.distance=radius;this.orbit=state.orbit;}
  if(state.clip!==this.activeClip){this.mixer.stopAllAction();const clip=this.clips.find(c=>c.name===state.clip);if(clip)this.mixer.clipAction(clip).play();this.activeClip=state.clip;}
  for(const node of this.driven||[]){const b=this.base.get(node);if(b){node.position.copy(b.position);node.quaternion.copy(b.quaternion);node.scale.copy(b.scale);node.visible=b.visible;}}
  const replay=Number.isFinite(state.replay_time_seconds);
  if(replay)this.mixer.setTime(Math.max(0,state.replay_time_seconds));else this.mixer.update(dt);
  const modified=new Set();let missing=0,unknown=0;
  for(const motion of procedural?[]:state.motions||[]){const node=this.model.getObjectByName(motion.node);if(!node){missing++;continue;}const base=this.base.get(node);if(!base)continue;
   if(!modified.has(node)){node.position.copy(base.position);node.quaternion.copy(base.quaternion);node.scale.copy(base.scale);node.visible=base.visible;modified.add(node);}
   if(motion.value==null||!Number.isFinite(motion.value)){unknown++;continue;}
   const target=motion.from+(motion.to-motion.from)*T.MathUtils.clamp(motion.value,0,1),key=motion.node+':'+motion.transform+':'+motion.axis.join(',');
   const prior=this.smooth.get(key)??target,v=replay?target:T.MathUtils.lerp(prior,target,1-Math.exp(-dt*10));this.smooth.set(key,v);
   const axis=new T.Vector3(...motion.axis);
   if(motion.transform==='rotate'&&axis.lengthSq()>0)node.quaternion.multiply(new T.Quaternion().setFromAxisAngle(axis.normalize(),T.MathUtils.degToRad(v)));
   if(motion.transform==='translate')node.position.addScaledVector(axis,v);
   if(motion.transform==='scale')node.scale.multiply(new T.Vector3(1+axis.x*(v-1),1+axis.y*(v-1),1+axis.z*(v-1)));
   if(motion.transform==='visible')node.visible=v>=.5;
  }
  this.driven=modified;
  this.status.textContent=missing?missing+' mapped model node(s) missing':unknown?unknown+' component(s): no telemetry':this.software?'Compatibility preview: reduced-detail model':'';
  const stand=procedural&&state.replay_scene==='test_fire';this.updateFlightScene(stand?{...state,gps:null}:state);
  const a=stand?[0,0,0]:state.attitude||[null,null,null];this.root.rotation.set(...a.map(v=>T.MathUtils.degToRad(Number.isFinite(v)?v:0)));this.dataset.attitudeAvailable=String(a.every(Number.isFinite));if(!a.every(Number.isFinite))this.status.textContent=[this.status.textContent,'Attitude unavailable · reference orientation'].filter(Boolean).join(' · ');
  const note=stand?'Illustrative fixed motor stand · saved component values':!this.origin?'Reference attitude mode · no saved GPS track':!validGps(state.gps)?'Reference attitude mode · no fresh saved GPS':'Reference Earth surface · terrain unavailable'+(this.track?.sampled||this.track?.truncated?' · sampled path':'');this.status.textContent=[this.status.textContent,note].filter(Boolean).join(' · ');
  this.updateOverlays();const distance=this.viewDistance(),far=Math.max(20000000,distance*2);if(this.camera.far!==far){this.camera.far=far;this.camera.updateProjectionMatrix();}
  const at=this.root.position.toArray(),prev=this.lastRootPosition;if(prev&&Math.hypot(at[0]-prev[0],at[1]-prev[1],at[2]-prev[2])>.5)this.direction=[0,1,2].map(i=>at[i]-prev[i]);this.lastRootPosition=at;
  this.placeCamera();this.controls?.update(this.follow,replayBearing(this.theta));if(this.inViewport!==false)this.renderer.render(this.scene,this.camera);this.updatePositionMarker();this.dirty=false;
 }
 disconnectedCallback(){this.generation++;this.visibilityObserver?.unobserve(this);this.visibilityObserver?.disconnect();this.visibilityObserver=null;this.resize?.disconnect();document.removeEventListener('visibilitychange',this.onVisibility);this.renderer?.setAnimationLoop(null);this.gestures?.stop();this.disposeModel();this.clearFlightScene();this.controls?.element.remove();this.controls=null;this.renderer?.dispose();this.renderer?.forceContextLoss?.();this.renderer?.domElement.remove();this.status?.remove();this.positionMarker?.remove();this.renderer=null;}
}
if(!customElements.get('gs-vehicle-viewer'))customElements.define('gs-vehicle-viewer',VehicleViewer);
