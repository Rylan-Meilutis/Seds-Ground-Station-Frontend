// Mic controls (media/mic_controls.rs), in the real Wasm against the navigation fixture,
// with the station's own voice page (station_ui/pages/voice.html and its scripts) served
// at /radio. Loopback only; the fixture has no voice server, so voice is never joined.
// - Tools > Mic controls opens a panel on any page; the voice page's frame fills the
//   panel's slot (the same document as the Voice Chat page: microphone, transmit mode,
//   mute, gain with the input level, speaker volume, noise suppression, status line).
// - The panel opens under the header: ABORT stays visible and is what a tap on it hits.
// - Close (44 px) and Escape close it; the frame then hides again.
// - 320 and 430 px phones, a 430 px phone at 200 % text, 1280 px desktop; no sideways
//   scrolling; the text audit passes on the panel. Without voice permission there is no
//   Tools entry.
// GS_MIC_SHOTS=<dir> saves each state.
//
//   GS_UI_BUNDLE=target/dx/groundstation_frontend/debug/web/public node tests/mic-controls-browser.mjs
import fs from 'node:fs';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
const source=fs.readFileSync('tests/navigation-checklists.mjs','utf8'),boundary=source.indexOf('try {\n const context=');
if(boundary<0)throw Error('Navigation fixture boundary changed');
let fixture=source.slice(0,boundary).replace("process.env.PLAYWRIGHT_MODULE || 'playwright'",JSON.stringify(process.env.PLAYWRIGHT_MODULE?pathToFileURL(path.resolve(process.env.PLAYWRIGHT_MODULE)).href:import.meta.resolve('playwright')));
const route="  if(pathname==='/radio'||pathname==='/media')";
if(!fixture.includes(route))throw Error('Navigation fixture route changed');
// The station's voice page and its scripts, as GroundStation serves them.
fixture=fixture.replace(route,String.raw`  if(pathname==='/radio'){res.setHeader('Content-Type','text/html');res.end(fs.readFileSync('station_ui/pages/voice.html'));return;}
  if(['/assets/voice.js','/assets/voice-worklet.js','/assets/stay-awake.js','/assets/media-login.js'].includes(pathname)){res.setHeader('Content-Type','text/javascript');res.end(fs.readFileSync('station_ui/scripts/'+pathname.slice(8)));return;}
`+route);
const auditPath=pathToFileURL(path.resolve('tests/lib/text-audit.mjs')).href;
fixture+=String.raw`const {auditText}=await import(${JSON.stringify(auditPath)});
try {
 const shots=process.env.GS_MIC_SHOTS;if(shots)fs.mkdirSync(shots,{recursive:true});
 const shot=async(page,name)=>{if(shots)await page.screenshot({path:path.join(shots,name+'.png')});};
 async function open(c,account=session){
  const phone=c.width<=860;
  const context=await browser.newContext({viewport:{width:c.width,height:c.height},...(phone?{isMobile:true,hasTouch:true}:{}),...(c.scale?{deviceScaleFactor:c.scale}:{})});
  await context.addInitScript(({account,origin,theme})=>{
   if(!URL.parse)URL.parse=(input,base)=>{try{return new URL(input,base)}catch{return null}};
   if(theme)localStorage.setItem('gs_theme_preset',theme);
   localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session:account,remember_me:true}}]}));
  },{account,origin,theme:c.theme||null});
  await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});
  await context.routeWebSocket(url=>url.pathname==='/ws',s=>{const beat=setInterval(()=>s.send(JSON.stringify({ty:'NetworkTime',data:{timestamp_ms:Date.now()}})),500);s.onClose(()=>clearInterval(beat));s.onMessage(()=>{});});
  const page=await context.newPage(),errors=[];page.on('pageerror',e=>errors.push(e.message));
  await page.goto(origin+'/dashboard');
  await page.locator('.gs26-status-shell').waitFor({timeout:60000});
  return {context,page,errors};
 }
 // Tools: a native menu on desktop, the header's Tools button on phones.
 async function openTools(page){
  const summary=page.locator('summary').filter({hasText:/^Tools$/}).filter({visible:true});
  if(await summary.count())await summary.first().click();
  else await page.getByRole('button',{name:/^Tools/}).filter({visible:true}).first().click();
 }
 const cases=[{name:'320',width:320,height:700},{name:'430',width:430,height:932},{name:'430-text200',width:215,height:466,scale:2},{name:'1280',width:1280,height:800},{name:'430-light',width:430,height:932,theme:'light'}];
 for(const c of cases){
  const {context,page,errors}=await open(c);
  await openTools(page);
  const entry=page.getByRole('button',{name:'Mic controls',exact:true});
  await entry.click();
  const panel=page.getByRole('dialog',{name:'Mic controls'});await panel.waitFor();
  const frame=page.frameLocator('#gs26-crew-voice');
  await frame.locator('#join').waitFor({timeout:30000});
  // The page has the dashboard's session: its status line leaves "Waiting for the dashboard session".
  await frame.locator('#status').filter({hasNotText:/Waiting for the dashboard session/}).waitFor({timeout:30000});
  const voiceStatus=(await frame.locator('#status').innerText()).trim();
  assert(voiceStatus.length>0,'the voice page reports its status '+c.name);
  await page.waitForTimeout(600);
  const m=await page.evaluate(()=>{
   const box=e=>{if(!e)return null;const r=e.getBoundingClientRect();return {left:r.left,right:r.right,top:r.top,bottom:r.bottom,width:r.width,height:r.height};};
   const abort=[...document.querySelectorAll('button[class*=gs26-header-abort]')].find(b=>b.getBoundingClientRect().width>0);
   const a=box(abort),hit=abort&&document.elementFromPoint(a.left+a.width/2,a.top+a.height/2);
   const close=[...document.querySelectorAll('#gs26-mic-panel button')].find(b=>b.textContent.trim()==='Close');
   return {panel:box(document.getElementById('gs26-mic-panel')),slot:box(document.getElementById('gs26-voice-modal-slot')),host:box(document.getElementById('gs26-voice-host')),
    hostShown:getComputedStyle(document.getElementById('gs26-voice-host')).display!=='none',abort:a,abortHit:!!(abort&&hit&&abort.contains(hit)),close:box(close),
    page:[document.documentElement.scrollWidth,document.documentElement.clientWidth],viewport:[innerWidth,innerHeight]};
  });
  const tag=c.name+' '+JSON.stringify(m);
  assert(m.abort,'ABORT is shown '+tag);
  assert(m.panel.top>=m.abort.bottom-0.5,'the panel opens under ABORT '+tag);
  assert(m.abortHit,'a tap on ABORT reaches ABORT while the panel is open '+tag);
  assert(m.hostShown&&Math.abs(m.host.left-m.slot.left)<=1&&Math.abs(m.host.top-m.slot.top)<=1&&Math.abs(m.host.width-m.slot.width)<=1,'the voice page fills the panel slot '+tag);
  assert(m.slot.height>=120,'the voice controls have room '+tag);
  assert(m.panel.left>=0&&m.panel.right<=m.viewport[0]+0.5&&m.panel.bottom<=m.viewport[1]+0.5,'the panel stays on screen '+tag);
  assert(m.page[0]<=m.page[1]+1,'no sideways scrolling '+tag);
  assert(m.close.height>=44-0.5,'Close is a 44 px target '+tag);
  if(c.width>860)assert(m.panel.width<=470,'desktop: a column at the right '+tag);
  const audit=await page.evaluate(auditText,{root:'#gs26-mic-panel'});
  assert.deepEqual([audit.walls,audit.overlaps],[[],[]],'text audit '+c.name+' '+JSON.stringify(audit));
  // The voice page's own controls are the panel's contents.
  for(const id of ['device','mode','mute','gain','volume','noise-suppression','level','ptt','status'])assert.equal(await frame.locator('#'+id).count(),1,'voice control #'+id+' '+c.name);
  await shot(page,'mic-'+c.name+'-open');
  if(c.name==='430'){
   // The rest of the voice page's controls: gain, volume, input level, push to talk.
   await frame.locator('#ptt').scrollIntoViewIfNeeded();await page.waitForTimeout(300);
   await shot(page,'mic-430-open-lower-controls');
  }
  if(c.name==='1280'){
   await panel.getByRole('button',{name:'Close',exact:true}).focus();await page.keyboard.press('Escape');
  }else await panel.getByRole('button',{name:'Close',exact:true}).click();
  await panel.waitFor({state:'detached'});
  await page.waitForTimeout(400);
  assert.equal(await page.evaluate(()=>getComputedStyle(document.getElementById('gs26-voice-host')).display),'none','closing hides the voice frame '+c.name);
  if(c.name==='430')await shot(page,'mic-430-closed');
  assert.deepEqual(errors,[]);await context.close();
  console.log('PASS mic controls '+c.name+': under ABORT, voice page in the panel ("'+voiceStatus+'"), closes');
 }
 // No voice permission: no Tools entry.
 // The station's own session answer changes too (it wins over the stored one).
 {Object.assign(session,{roles:[],permissions:{view_data:true,send_commands:false,voice_transmit:false}});
  const {context,page}=await open({width:1280,height:800});
  await openTools(page);await page.waitForTimeout(300);
  assert.equal(await page.getByRole('button',{name:'Mic controls',exact:true}).count(),0,'no voice permission: no Mic controls');
  await shot(page,'mic-no-permission-tools');
  await context.close();console.log('PASS mic controls: hidden without voice permission');}
}finally{await browser.close();await new Promise(r=>server.close(r));}`;
try{await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64'));}catch(error){console.error(error.stack);process.exitCode=1;}
