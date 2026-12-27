// One explicitly chosen microphone destination at a time. Programme commentary
// uses a separate authenticated endpoint that is not a VC/radio participant.
import {signIn} from '/assets/media-login.js';
const $=id=>document.getElementById(id);
let token='',caps={},context,node,source,microphone,micPending=null,micGeneration=0;
let commentating=false,held=false,monitor=false,stopped=false,refreshing=false;
const links={crew:null,program:null};let captureEpoch=0,captureRoute='off',nextLinkId=0;
// Commentary the operator started and has not stopped: a dropped connection
// (Wi-Fi out and back, a station restart, the app's link) restarts it by
// itself. Memory only: a reloaded or relaunched page starts nothing.
let commentaryIntent=false,rejoinTimer=0,rejoinAttempts=0,link=null,account='';
function forgetCommentary(){commentaryIntent=false;clearTimeout(rejoinTimer);rejoinTimer=0;rejoinAttempts=0;}
function scheduleCommentary(now=false){
 if(!commentaryIntent||commentating||!token||stopped)return;
 if(link===false&&!now)return; // the dashboard says the station is away; it tells us when it is back
 clearTimeout(rejoinTimer);
 const delay=now?0:Math.min(30000,1000*2**Math.min(rejoinAttempts,5));
 rejoinTimer=setTimeout(()=>{rejoinTimer=0;if(commentaryIntent&&!commentating&&token){rejoinAttempts++;startCommentary(true);}},delay);
}
function stationMayBeBack(){if(commentaryIntent&&!commentating)scheduleCommentary(true);}
const notice=text=>{$('status').textContent=text;};
async function bounded(promise,ms,message){let timer;try{return await Promise.race([promise,new Promise((_,reject)=>{timer=setTimeout(()=>reject(Error(message)),ms);})]);}finally{clearTimeout(timer);}}
function route(){return held?'crew':commentating?'program':'off';}
function settings(){
 const target=route(),ready=target!=='off'&&links[target]?.ready&&links[target].ws.readyState===WebSocket.OPEN;
 microphone?.getAudioTracks().forEach(t=>t.enabled=!!ready);
 const capture=ready?target+':'+links[target].instance:'off';
 if(capture!==captureRoute){captureRoute=capture;captureEpoch++;node?.port.postMessage({type:'settings',transmit:false,capture_id:captureEpoch,gain:1,volume:0});}
 node?.port.postMessage({type:'settings',transmit:!!ready,capture_id:captureEpoch,gain:1,volume:monitor?Number($('volume').value)/100:0});
 for(const kind of ['crew','program']){
  const link=links[kind],enabled=!!ready&&target===kind;
  if(link?.ready&&link.ws.readyState===WebSocket.OPEN&&link.transmitting!==enabled){link.transmitting=enabled;link.ws.send(JSON.stringify({type:'transmitting',enabled}));}
 }
 const on=commentating||commentaryIntent;$('commentate').setAttribute('aria-pressed',String(on));$('commentate').textContent=on?'Stop commentary microphone':'Start commentary microphone';
 $('speak').setAttribute('aria-pressed',String(held&&!!ready));
 const program=links.program;
 $('mic-state').textContent=target==='crew'?(ready?'Speaking to VC · commentary paused':'Preparing voice chat microphone…'):target==='program'?(program?.waiting?`Commentary held · ${program.waiting}`:ready?(program.muted?'Muted by an admin · the audience does not hear you':'Commentary to audience only'):'Preparing commentary microphone…'):commentaryIntent?'Microphone off · commentary restarts automatically':'Microphone off';
 $('commentate').disabled=!token||!caps.can_commentate||!caps.commentary_enabled;
 $('monitor').disabled=!token||!caps.can_listen;$('speak').disabled=!token||!caps.can_transmit;
 $('noise').disabled=!!microphone||!!micPending;
}
function closeLink(kind){const old=links[kind];links[kind]=null;if(old){clearInterval(old.ping);clearTimeout(old.timer);old.ws?.close();old.reject?.(Error('Audio connection closed'));}}
function stopMicrophone(){micGeneration++;microphone?.getTracks().forEach(t=>{t.onended=null;t.stop();});microphone=null;source?.disconnect();source=null;micPending=null;}
function stopAll(message='Audio stopped. Microphone released.'){
 forgetCommentary();commentating=false;held=false;monitor=false;$('monitor').checked=false;stopMicrophone();closeLink('program');closeLink('crew');node?.disconnect();node=null;context?.close().catch(()=>{});context=null;settings();notice(message);
}
async function audio(){
 if(node)return;
 const next=new AudioContext();context=next;
 try{
  await bounded(next.resume(),8000,'Allow audio playback, then try again.');
  if(!next.audioWorklet)throw Error('Use trusted HTTPS for audio.');
  await bounded(next.audioWorklet.addModule('/assets/voice-worklet.js?program-routing=1'),8000,'Audio processor did not load.');
  if(context!==next){await next.close();throw Error('Audio was stopped.');}
  node=new AudioWorkletNode(next,'crew-audio',{numberOfInputs:1,numberOfOutputs:1,outputChannelCount:[1]});node.connect(next.destination);
  node.port.onmessage=({data:m})=>{
   if(m.type!=='pcm'||!microphone||m.capture_id!==captureEpoch)return;
   const target=route(),link=links[target];
   if(link?.ready&&link.transmitting&&link.ws.readyState===WebSocket.OPEN&&link.ws.bufferedAmount<2560)link.ws.send(m.buffer);
  };
  settings();
 }catch(e){if(context===next){context=null;next.close().catch(()=>{});}throw e;}
}
async function connect(kind){
 if(links[kind]?.ready)return;
 if(links[kind])return links[kind].promise;
 const link={ready:false,transmitting:false,instance:++nextLinkId};links[kind]=link;
 link.promise=new Promise((resolve,reject)=>{
  link.reject=reject;
  const url=new URL(kind==='crew'?'/api/voice/ws':'/api/program/commentary/ws',location.href);url.protocol=location.protocol==='https:'?'wss:':'ws:';
  const ws=link.ws=new WebSocket(url);ws.binaryType='arraybuffer';
  ws.onopen=()=>{if(links[kind]===link)ws.send(JSON.stringify({type:'auth',token}));};
  ws.onmessage=event=>{
   if(links[kind]!==link)return;
   if(event.data instanceof ArrayBuffer){if(kind==='crew'&&monitor&&event.data.byteLength===644&&node){const id=new DataView(event.data).getUint32(0,true),buffer=event.data.slice(4);node.port.postMessage({type:'audio',id,buffer},[buffer]);}return;}
   let m;try{m=JSON.parse(event.data);}catch{return;}
   if(m.type==='error'){reject(Object.assign(Error(m.message||'Audio access denied'),{final:true}));if(kind==='program'){commentating=false;forgetCommentary();}else{held=false;monitor=false;$('monitor').checked=false;}closeLink(kind);settings();notice(m.message);return;}
   if(m.type==='joined'){clearTimeout(link.timer);const held=link.waiting;link.waiting='';link.ready=true;link.reject=null;resolve();settings();if(held)notice('Disable ended. Commentary reaches the audience again.');}
   // Voice moderation (docs/backend/crew-voice.md "Beyond the call"): the
   // station enforces it; the page says so. A disabled account waits
   // connected, without a commentary place, and is admitted when it ends.
   if(kind==='program'&&m.type==='waiting'){clearTimeout(link.timer);link.ready=false;link.transmitting=false;link.waiting=String(m.message||'Waiting');link.reject=null;resolve();settings();notice(link.waiting);}
   if(m.type==='moderation'){const was=!!link.muted;link.muted=m.muted===true;settings();if(link.muted!==was)notice(link.muted?'Muted by an admin':'Unmuted by an admin.');}
   if(kind==='program'&&m.type==='program_state'&&!m.enabled&&commentating){forgetCommentary();commentating=false;closeLink('program');if(!held)stopMicrophone();settings();notice('Programme commentary was disabled. Microphone stopped.');}
  };
  ws.onclose=()=>{if(links[kind]===link){links[kind]=null;clearInterval(link.ping);clearTimeout(link.timer);if(kind==='program')commentating=false;else{held=false;monitor=false;$('monitor').checked=false;}if(route()==='off')stopMicrophone();settings();
   if(kind==='program'&&commentaryIntent){notice('Commentary connection lost. Restarting automatically when the station is back; Stop commentary microphone cancels.');scheduleCommentary();}
   else notice('Audio disconnected. Microphone routing stopped; reconnect explicitly.');}reject(Error('Audio disconnected'));};
  ws.onerror=()=>reject(Error('Audio connection failed'));
  link.timer=setTimeout(()=>{reject(Error('Audio connection timed out'));closeLink(kind);},10000);
  link.ping=setInterval(()=>{if(ws.readyState===WebSocket.OPEN)ws.send(JSON.stringify({type:'ping'}));},10000);
 });
 return link.promise;
}
async function mic(){
 if(microphone)return;if(micPending)return micPending;
 if(!isSecureContext||!navigator.mediaDevices?.getUserMedia)throw Error('Microphone access requires HTTPS.');
 const generation=++micGeneration;
 const request=navigator.mediaDevices.getUserMedia({audio:{channelCount:1,echoCancellation:true,noiseSuppression:$('noise').checked,autoGainControl:false},video:false});
 request.then(stream=>{if(generation!==micGeneration||route()==='off')stream.getTracks().forEach(t=>t.stop());},()=>{});
 const pending=(async()=>{
  const stream=await bounded(request,30000,'Microphone permission is still pending. Check browser permissions and try again.');
  if(generation!==micGeneration||route()==='off'){stream.getTracks().forEach(t=>t.stop());throw Error('Microphone request cancelled');}
  microphone=stream;stream.getAudioTracks().forEach(t=>{t.enabled=false;t.onended=()=>stopAll('Microphone disconnected.');});
  source=context.createMediaStreamSource(stream);source.connect(node);settings();
 })();micPending=pending;
 try{await pending;}finally{if(micPending===pending)micPending=null;settings();}
}
async function refresh(){
 if(!token||refreshing||stopped)return;refreshing=true;
 try{const response=await fetch('/api/voice/status',{headers:{Authorization:`Bearer ${token}`},cache:'no-store',signal:AbortSignal.timeout(8000)});if(!response.ok)throw Object.assign(Error('Audio session unavailable. Sign in again.'),{refused:response.status===401||response.status===403});caps=await response.json();if(!caps.can_commentate||!caps.commentary_enabled){forgetCommentary();if(commentating){commentating=false;closeLink('program');if(!held)stopMicrophone();}}if(!caps.can_transmit&&held)release();if(!caps.can_listen&&monitor){monitor=false;$('monitor').checked=false;closeLink('crew');}settings();}
 catch(e){
  // Station away while commentary should run: keep it and its restart; any
  // other failure (or a refused session) stops everything as before.
  if(commentaryIntent&&!e.refused)return;
  caps={};stopAll(e.message);
 }finally{refreshing=false;}
}
async function startCommentary(auto){
 commentating=true;settings();notice(auto?'Restarting commentary…':'Preparing programme-only microphone…');
 try{
  await audio();await connect('program');
  if(commentating){await mic();commentaryIntent=true;rejoinAttempts=0;const program=links.program;notice(program?.waiting?program.waiting:program?.muted?'Muted by an admin':auto?'Commentary restarted. It reaches only the audience programme, with its delay.':'Commentary reaches only the audience programme, with its delay.');}
 }catch(e){
  commentating=false;closeLink('program');if(!held)stopMicrophone();settings();
  if(auto&&commentaryIntent&&!e.final){notice('Commentary connection lost. Restarting automatically when the station is back; Stop commentary microphone cancels.');scheduleCommentary();}
  else{forgetCommentary();notice(e.message);}
 }
}
$('commentate').onclick=async()=>{
 // Stopping is remembered: nothing restarts. Pressing it while a restart is
 // pending also cancels.
 if(commentating||commentaryIntent){forgetCommentary();commentating=false;closeLink('program');if(!held)stopMicrophone();settings();notice('Commentary stopped. Microphone released.');return;}
 await startCommentary(false);
};
$('monitor').onchange=async()=>{
 monitor=$('monitor').checked;settings();
 if(!monitor){node?.port.postMessage({type:'reset'});if(!held)closeLink('crew');return;}
 try{await audio();await connect('crew');notice('Monitoring voice chat. Microphone routing is unchanged.');}
 catch(e){monitor=false;$('monitor').checked=false;if(!held)closeLink('crew');settings();notice(e.message);}
};
async function speak(){
 if($('speak').disabled||held)return;held=true;settings();
 try{await audio();await connect('crew');if(held)await mic();settings();}
 catch(e){held=false;if(!monitor)closeLink('crew');if(!commentating)stopMicrophone();settings();notice(e.message);}
}
function release(){held=false;if(!monitor)closeLink('crew');if(!commentating)stopMicrophone();settings();}
$('speak').onpointerdown=e=>{if($('speak').disabled)return;e.preventDefault();$('speak').setPointerCapture(e.pointerId);speak();};
for(const event of ['pointerup','pointercancel','lostpointercapture'])$('speak').addEventListener(event,release);
$('speak').onkeydown=e=>{if(['Space','Enter'].includes(e.code)&&!e.repeat){e.preventDefault();speak();}};
$('speak').onkeyup=e=>{if(['Space','Enter'].includes(e.code)){e.preventDefault();release();}};
window.addEventListener('blur',release);
window.addEventListener('online',stationMayBeBack);window.addEventListener('pageshow',stationMayBeBack);
document.addEventListener('visibilitychange',()=>{if(!document.hidden)stationMayBeBack();});document.addEventListener('visibilitychange',()=>{if(document.hidden)release();});
$('volume').oninput=settings;$('stop').onclick=()=>stopAll();
$('login').onsubmit=async e=>{e.preventDefault();const password=$('password').value;$('password').value='';try{const result=await signIn($('username').value,password);stopAll();token=result.token;await refresh();notice('Choose commentary, VC monitoring or hold-to-speak.');}catch(e){notice(e.message);}};
if(new URLSearchParams(location.search).get('embedded')==='1'&&parent!==window){
 $('login').hidden=true;
 window.addEventListener('message',e=>{
  if(e.source!==parent||e.data?.type!=='gs26-session'||typeof e.data.token!=='string')return;
  if(e.data.theme)for(const [name,value]of Object.entries(e.data.theme)){if(name.startsWith('--gs26-')&&typeof value==='string'&&value.length<160&&!/[;{}]/.test(value))document.documentElement.style.setProperty(name,value);}
  const wasLink=link;if(typeof e.data.link==='boolean')link=e.data.link;
  const nextAccount=typeof e.data.account==='string'?e.data.account:'';
  // Signing out or another account forgets the commentary intent; a renewed
  // session of the same account keeps it and reconnects with the new token.
  if(token!==e.data.token||account!==nextAccount){const keep=commentaryIntent&&!!e.data.token&&!!nextAccount&&nextAccount===account;stopAll(keep?'Session renewed. Restarting commentary…':undefined);account=nextAccount;token=e.data.token;caps={};if(keep)commentaryIntent=true;settings();refresh().then(()=>{if(keep)scheduleCommentary(true);});}
  else if(wasLink===false&&link===true)stationMayBeBack();
  if(!e.data.visible)release();
 });
}
const timer=setInterval(refresh,2000);window.addEventListener('pagehide',()=>{stopped=true;clearInterval(timer);stopAll();});settings();

for(const kind of ['contextmenu','selectstart','dragstart'])$('speak').addEventListener(kind,event=>event.preventDefault());
$('speak').addEventListener('touchstart',event=>event.preventDefault(),{passive:false});
