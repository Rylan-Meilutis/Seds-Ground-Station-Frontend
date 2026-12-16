// The header's status card at phone widths: two tidy rows, nothing floating.
// Real Wasm against the live-graphs fixture (loopback only, no commands):
//   row 1: "Status: Attention" and its "Errors: 1" / "Warnings: 1" / "Clear warnings"
//          buttons, left aligned, wrapping as one group;
//   row 2: "State: Idle" left, the launch clock "T- 00:10" right, on one line;
//   the time of day small, on row 1's right where it fits (hidden below 380 px, as before).
// Checked at 320, 375 and 430 px wide, a 430 px phone at 200 % text (browser zoom:
// a 215 px wide layout drawn at twice the scale), and at 1280 px (desktop: the clocks keep their right-hand column).
// Every status button keeps a 44 px target; no two parts overlap; nothing
// scrolls sideways; the text audit passes on the card.
//
//   GS_UI_BUNDLE=target/dx/groundstation_frontend/debug/web/public node tests/status-card-layout-browser.mjs
//   GS_STATUS_CARD_SHOTS=<dir> also saves one screenshot per case (before its checks);
//   GS_STATUS_CARD_SHOTS_ONLY=1 only takes them (a before/after comparison).
import fs from 'node:fs';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
const source=fs.readFileSync('tests/dashboard-live-graphs.mjs','utf8'),boundary=source.indexOf('try {\n const context=');
if(boundary<0)throw Error('Live fixture boundary changed');
let fixture=source.slice(0,boundary).replace("process.env.PLAYWRIGHT_MODULE||'playwright'",JSON.stringify(process.env.PLAYWRIGHT_MODULE?pathToFileURL(path.resolve(process.env.PLAYWRIGHT_MODULE)).href:import.meta.resolve('playwright')));
// An idle station's clock, as GroundStation26 sends it (the contract fixture).
const idleClock=fs.readFileSync('tests/fixtures/backend-contract/launch-clock/get-idle.json','utf8');
const route="  if(pathname==='/test-camera')";
if(!fixture.includes(route))throw Error('Live fixture route changed');
fixture=fixture.replace(route,"  if(pathname==='/api/launch_clock'){res.setHeader('Content-Type','application/json');res.end("+JSON.stringify(idleClock)+");return;}\n"+route);
const auditPath=pathToFileURL(path.resolve('tests/lib/text-audit.mjs')).href;
fixture+=String.raw`const {auditText}=await import(${JSON.stringify(auditPath)});
try {
 const shots=process.env.GS_STATUS_CARD_SHOTS;if(shots)fs.mkdirSync(shots,{recursive:true});
 const cases=[{name:'320',width:320,height:700},{name:'375',width:375,height:812},{name:'430',width:430,height:932},{name:'430-text200',width:215,height:466,scale:2,large:true},{name:'1280',width:1280,height:800}];
 for(const c of cases){
  const phone=c.width<=860;
  const context=await browser.newContext({viewport:{width:c.width,height:c.height},...(phone?{isMobile:true,hasTouch:true}:{}),...(c.scale?{deviceScaleFactor:c.scale}:{})});
  await context.addInitScript(({session,origin})=>{localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));},{session,origin});
  const page=await context.newPage(),errors=[];page.on('pageerror',e=>errors.push(e.message));
  await page.goto(origin+'/dashboard');
  await page.locator('.gs26-status-shell .gs26-status-phase-label').waitFor({timeout:60000});
  while(!sockets.size)await page.waitForTimeout(20);
  // One active warning and one active error: "Attention", both counts and Clear warnings.
  const at=Date.now(),known=[{key:'gateway_low_voltage:GB',source:'GB'},{key:'board_offline:DAQ',source:'DAQ'}];
  const record=(id,severity)=>({key:severity==='warning'?'gateway_low_voltage:GB':'board_offline:DAQ',source:severity==='warning'?'GB':'DAQ',authority:'fixture',occurrence_id:'fixture:'+id,severity,message:severity==='warning'?'Fill system battery voltage low':'DAQ communications offline',state:'active',raised_at_ms:at,updated_at_ms:at+100,resolved_at_ms:null});
  broadcast({ty:'AlertConditions',data:{version:1,authority:'fixture',revision:1,complete:true,evaluated:known,awaiting_evidence:[],persistence_error:null,records:[record(1,'warning'),record(2,'error')]}});
  broadcast({ty:'Warning',data:{timestamp_ms:at,message:'Fill system battery voltage low'}});
  const shell=page.locator('.gs26-status-shell');
  await shell.getByText('Attention',{exact:true}).waitFor();
  await shell.getByRole('button',{name:/^Errors:/}).waitFor();
  await shell.getByRole('button',{name:/^Warnings:/}).waitFor();
  await shell.getByRole('button',{name:'Clear warnings',exact:true}).waitFor();
  await page.locator('.gs26-launch-clock-value').getByText('00:10',{exact:true}).waitFor({timeout:15000});
  // The station's warning history read can replace the first event; Clear warnings
  // is offered only for a visible warning newer than the last clear, so send it again.
  broadcast({ty:'Warning',data:{timestamp_ms:Date.now(),message:'Fill system battery voltage low'}});
  await shell.getByRole('button',{name:'Clear warnings',exact:true}).waitFor();
  await page.waitForTimeout(400);
  const m=await page.evaluate(()=>{
   const shell=document.querySelector('.gs26-status-shell');
   const box=e=>{if(!e||!e.getClientRects().length)return null;const r=e.getBoundingClientRect();return {left:r.left,right:r.right,top:r.top,bottom:r.bottom,height:r.height,mid:(r.top+r.bottom)/2};};
   const q=s=>shell.querySelector(s);
   const buttons=[...shell.querySelectorAll('button')].filter(b=>b.getClientRects().length).map(b=>({text:b.innerText.trim(),...box(b)}));
   const time=q('.gs26-network-time');
   return {shell:box(shell),scroll:[shell.scrollWidth,shell.clientWidth],page:[document.documentElement.scrollWidth,document.documentElement.clientWidth],viewport:innerWidth,
    statusLabel:box(q('.gs26-status-row .gs26-status-label')),statusValue:box(q('.gs26-status-row .gs26-status-value')),
    errors:box([...shell.querySelectorAll('.gs26-status-count')].find(b=>/Errors/.test(b.innerText))),
    clear:box([...shell.querySelectorAll('button')].find(b=>b.innerText.trim()==='Clear warnings')),
    state:box(q('.gs26-status-flight .gs26-status-label')),stateValue:box(q('.gs26-status-phase-label')),
    clock:box(q('.gs26-launch-clock')),row:box(q('.gs26-status-row')),flight:box(q('.gs26-status-flight')),
    network:box(q('.gs26-status-network')),launch:box(q('.gs26-status-launch')),
    timeShown:!!(time&&time.getClientRects().length&&time.getBoundingClientRect().width>1),
    timeSize:time?parseFloat(getComputedStyle(time).fontSize):0,valueSize:parseFloat(getComputedStyle(q('.gs26-status-row .gs26-status-value')).fontSize),
    buttons};
  });
  if(shots){const b=m.shell;await page.screenshot({path:path.join(shots,'status-card-'+c.name+'.png'),clip:{x:0,y:0,width:c.width,height:Math.min(c.height,Math.ceil(b.bottom+12))}});}
  const tag=c.name+' '+JSON.stringify(m);
  if(process.env.GS_STATUS_CARD_SHOTS_ONLY==='1'){await context.close();continue;}
  const overlap=(a,b)=>a&&b&&a.left<b.right-0.5&&b.left<a.right-0.5&&a.top<b.bottom-0.5&&b.top<a.bottom-0.5;
  const sameLine=(a,b)=>Math.abs(a.mid-b.mid)<=Math.max(4,Math.min(a.height,b.height)/2);
  assert(m.scroll[0]<=m.scroll[1]+1,'the card does not scroll sideways '+tag);
  assert(m.shell.right<=m.viewport+0.5&&m.launch.right<=m.viewport+0.5,'the card and its clock stay on screen '+tag);
  assert(m.page[0]<=m.page[1]+1,'the page does not scroll sideways '+tag);
  for(const b of m.buttons)assert(b.height>=44-0.5,'status button "'+b.text+'" is a 44 px target '+tag);
  for(const b of m.buttons)assert(b.left>=m.shell.left-0.5&&b.right<=m.shell.right+0.5,'status button "'+b.text+'" inside the card '+tag);
  for(let i=0;i<m.buttons.length;i++)for(let j=i+1;j<m.buttons.length;j++)assert(!overlap(m.buttons[i],m.buttons[j]),'status buttons apart '+tag);
  const parts={row:m.row,flight:m.flight,launch:m.launch,...(m.timeShown?{network:m.network}:{})};
  for(const [a,ba] of Object.entries(parts))for(const [b,bb] of Object.entries(parts))if(a<b)assert(!overlap(ba,bb),a+' and '+b+' do not overlap '+tag);
  assert(sameLine(m.statusLabel,m.statusValue),'Status label and value on one line '+tag);
  assert(m.flight.top>=m.row.bottom-0.5,'the State row is below the Status row '+tag);
  assert(sameLine(m.state,m.clock),'row 2: State and the T- clock on one line '+tag);
  assert(m.clock.left>m.stateValue.right,'the T- clock is right of the state '+tag);
  if(phone){
   // Large text may wrap the group; it then starts again at the row's left edge.
   if(c.large)assert(sameLine(m.statusValue,m.errors)||Math.abs(m.errors.left-m.statusLabel.left)<=2,'row 1: Errors follows Status or wraps to its left edge '+tag);
   else assert(sameLine(m.statusValue,m.errors),'row 1: Status and Errors on one line '+tag);
   assert(m.clear.top>=m.row.top-0.5&&m.clear.bottom<=m.row.bottom+0.5,'Clear warnings stays in the Status group '+tag);
   assert(Math.abs(m.statusLabel.left-m.state.left)<=2,'both rows start at the same left edge '+tag);
   assert(m.launch.right<=m.shell.right+0.5&&m.shell.right-m.launch.right<=16,'the T- clock sits at the right edge '+tag);
   if(m.timeShown){assert(m.timeSize<m.valueSize,'the time of day is small '+tag);assert(m.network.top<m.flight.top,'the time of day is on row 1 '+tag);}
   if(c.width<380)assert(!m.timeShown,'below 380 px the time of day stays hidden, as before '+tag);
  }else{
   assert(m.network.left>=m.row.right-0.5&&m.launch.left>=m.flight.right-0.5,'desktop: the clocks keep their right-hand column '+tag);
   assert(m.timeShown,'desktop shows the time of day '+tag);
  }
  const audit=await page.evaluate(auditText,{root:'.gs26-status-shell'});
  assert.deepEqual([audit.walls,audit.overlaps],[[],[]],'text audit on the card '+c.name+' '+JSON.stringify(audit));
  if(c.name==='320'){
   // Text magnification preserves the viewport width and increases the space used by the clock.
   await page.evaluate(()=>{
    const text=[...document.body.querySelectorAll('*')].filter(el=>[...el.childNodes].some(n=>n.nodeType===3&&n.textContent.trim()));
    const sizes=text.map(el=>parseFloat(getComputedStyle(el).fontSize));
    text.forEach((el,i)=>el.style.setProperty('font-size',2*sizes[i]+'px','important'));
   });
   const bounds=await shell.evaluate(card=>{
    const state=card.querySelector('.gs26-status-flight');
    const cell=state.getBoundingClientRect(),clock=card.querySelector('.gs26-launch-clock').getBoundingClientRect();
    const text=[...state.querySelectorAll('.gs26-status-label,.gs26-status-phase-label')].flatMap(label=>{
     const range=document.createRange();range.selectNodeContents(label);
     return [...range.getClientRects()].map(r=>({left:r.left,right:r.right}));
    });
    return {left:cell.left,right:cell.right,clock:clock.left,text};
   });
   assert(bounds.text.length>=2&&bounds.text.every(r=>r.left>=bounds.left-1&&r.right<=bounds.right+1&&r.right<bounds.clock),
    'state label and value remain inside their cell before the clock at 320 px and 200% text '+JSON.stringify(bounds));
   if(shots)await page.screenshot({path:path.join(shots,'status-card-320-full-text200.png')});
  }
  assert.deepEqual(errors,[]);
  await context.close();
  console.log('PASS status card '+c.name+': rows apart, buttons 44 px, nothing overlaps or scrolls sideways');
 }
}finally{await browser.close();for(const s of sockets)s.destroy();await new Promise(resolve=>server.close(resolve));}`;
try{await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64'));}catch(error){console.error(error.stack);process.exitCode=1;}
