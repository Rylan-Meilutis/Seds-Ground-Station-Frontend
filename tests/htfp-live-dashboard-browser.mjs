// Actual app, the station's own layout (its HTFP stand-ins on the DAQ load
// cell and chamber cards), 60 s of a ~290 Hz HTFP stream as the station
// broadcasts it (20 ms mean rows, one /ws frame per 150 ms HTTP batch) with
// jittered delivery that bunches frames 50-300 ms. While samples keep
// arriving -- through a calibration change (CalibrationChanged, which the
// station also sends on every connect) and a reconnect -- no Dashboard card
// may show "No data", "—" or "Waiting for telemetry", and no card value may
// stand still for longer than 1 s.
// Reuses the operation fixture (as chamber-pressure-browser.mjs does).
import fs from 'node:fs';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
const source=fs.readFileSync('tests/operation-workflow.mjs','utf8');
const boundary=source.indexOf('\ntry {\n const context=');
if(boundary<0)throw Error('Operation fixture boundary changed');
if(!process.env.GS_CHAMBER_LAYOUT){console.log('SKIP GS_CHAMBER_LAYOUT (the station layout.json) not set');process.exit(77);}
const module=process.env.PLAYWRIGHT_MODULE?pathToFileURL(path.resolve(process.env.PLAYWRIGHT_MODULE)).href:import.meta.resolve('playwright');
let fixture=source.slice(0,boundary).replace("process.env.PLAYWRIGHT_MODULE || 'playwright'",JSON.stringify(module));
fixture=fixture.replace("const dashboardLayout=example('layout.full');",`const dashboardLayout=JSON.parse(fs.readFileSync(process.env.GS_CHAMBER_LAYOUT,'utf8'));`);
const extras=fixture.indexOf("for(const id of ['LOADCELL','DAQ'])");
const serverStart=fixture.indexOf('\n\nconst server=',extras);
if(extras>=0&&serverStart>extras)fixture=fixture.slice(0,extras)+fixture.slice(serverStart);
fixture+=String.raw`
const WATCH_MS=+(process.env.GS_HTFP_LIVE_MS||60000), BATCH_MS=150, BIN_MS=20;
// The station's HTFP display rows for samples in (from, to]: one HTFP_LIVE
// mean row per 20 ms bin, stamped with the bin's last sample, and its raw volt rows.
let sampleMs=Date.now();
function htfpRows(to){const rows=[];let bin=null;
 const flush=()=>{if(!bin)return;const t=bin.last,k=t/1000;
  rows.push({timestamp_ms:t,data_type:'HTFP_LIVE',sender_id:'HTFP',values:[412+Math.sin(k),7.9+2*Math.sin(7*k),412.4+Math.sin(k),null,15+0.5*Math.sin(3*k)]});
  for(const [dt,v] of [['HTFP_KG1000_V',0.012],['HTFP_KG50_V',0.004],['HTFP_PT_V',0.6]])rows.push({timestamp_ms:t,data_type:dt,sender_id:'HTFP',values:[v]});bin=null;};
 while(sampleMs+3<=to){sampleMs+=3+(Math.random()<0.5?1:0);const index=Math.floor(sampleMs/BIN_MS);if(bin&&bin.index!==index)flush();bin??={index};bin.last=sampleMs;}
 // The open bin stays open until the next batch completes it.
 return rows;}
const bad=/^(No data|—|Waiting for telemetry)$/;
try {
 const context=await browser.newContext({viewport:{width:1440,height:1000}});
 await context.addInitScript(({session,origin})=>{
  if(!URL.parse)URL.parse=(input,base)=>{try{return new URL(input,base)}catch{return null}};
  localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));
 },{session,origin});
 await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});
 const frameTimes=[];
 await context.routeWebSocket(url=>url.pathname==='/ws',s=>{
  let held=[],release=0;
  const deliver=frame=>{try{s.send(JSON.stringify(frame));frameTimes.push(Date.now())}catch{}};
  // As the station: NetworkTime every second, and CalibrationChanged with
  // the first one on every connection (and whenever the calibration changes).
  deliver({ty:'NetworkTime',data:{timestamp_ms:Date.now()}});deliver({ty:'CalibrationChanged'});
  const time=setInterval(()=>deliver({ty:'NetworkTime',data:{timestamp_ms:Date.now()}}),1000);
  const data=setInterval(()=>{
   const rows=htfpRows(Date.now());if(!rows.length)return;
   // Wi-Fi: most frames arrive a few ms late; some are held and arrive bunched 50-300 ms later.
   held.push({ty:'TelemetryBatch',data:rows});
   if(!release){const delay=Math.random()<0.3?50+Math.random()*250:2+Math.random()*20;
    release=setTimeout(()=>{release=0;const out=held;held=[];out.forEach(deliver);},delay);}
  },BATCH_MS);
  const events=(process.env.GS_HTFP_EVENTS??'calibration@15000,reconnect@35000').split(',').filter(Boolean).map(e=>{const [kind,at]=e.split('@');return setTimeout(()=>{
   if(kind==='calibration')deliver({ty:'CalibrationChanged'});
   if(kind==='reconnect')s.close();
  },+at);});
  s.onClose(()=>{clearInterval(time);clearInterval(data);clearTimeout(release);events.forEach(clearTimeout);});s.onMessage(()=>{});
 });
 const page=await context.newPage();const errors=[];page.on('pageerror',e=>errors.push(e.message));page.setDefaultTimeout(20000);
 const log=m=>{if(process.env.GS_HTFP_DEBUG)console.error(new Date().toISOString()+' '+m)};log('goto');
 await page.goto(origin+'/dashboard');await page.locator('.gs26-dashboard-shell').waitFor();log('shell');
 const watched=['1000 kg loadcell','50 kg loadcell','Chamber pressure'];
 // Settle: every watched card shows a number (the HTFP stand-in).
 await page.waitForFunction(labels=>labels.every(l=>{const c=[...document.querySelectorAll('.gs26-card-label')].find(e=>e.textContent.trim()===l);
  return c&&/^-?\d/.test(c.parentElement.querySelector('.gs26-card-value')?.innerText.trim()||'');}),watched).catch(async e=>{
  console.error(JSON.stringify(await page.evaluate(()=>[...document.querySelectorAll('.gs26-card-label')].map(e=>[e.textContent,e.parentElement.innerText]))));throw e;});
 // Every animation frame: each watched card's value; a change is a rendered update.
 await page.evaluate(({labels,bad})=>{const rx=new RegExp(bad);window.__htfp={bad:[],updates:Object.fromEntries(labels.map(l=>[l,[]])),last:{}};
  const tick=()=>{const now=performance.now();
   for(const l of labels){const c=[...document.querySelectorAll('.gs26-card-label')].find(e=>e.textContent.trim()===l);
    const v=c?.parentElement.querySelector('.gs26-card-value')?.innerText.trim()??'(card missing)';
    const f=c?.parentElement.querySelector('.gs26-card-freshness')?.innerText.trim()??'';
    if(!c||rx.test(v)||rx.test(f))window.__htfp.bad.push([Math.round(now),l,v,f]);
    if(window.__htfp.last[l]!==v){window.__htfp.last[l]=v;window.__htfp.updates[l].push(now);}}
   requestAnimationFrame(tick);};requestAnimationFrame(tick);},{labels:watched,bad:bad.source});
 log('watching');const t0=Date.now();
 await page.waitForTimeout(WATCH_MS);
 const result=await page.evaluate(()=>window.__htfp);
 const gaps=Object.fromEntries(Object.entries(result.updates).map(([l,t])=>{const g=t.slice(1).map((x,i)=>x-t[i]).sort((a,b)=>a-b);
  return [l,{updates:t.length,p50:Math.round(g[g.length>>1]||0),p95:Math.round(g[Math.floor(g.length*0.95)]||0),max:Math.round(g.at(-1)||0)}];}));
 const frames=frameTimes.filter(t=>t>=t0);const fg=frames.slice(1).map((x,i)=>x-frames[i]).sort((a,b)=>a-b);
 console.log('ws frame gaps ms: p50 '+fg[fg.length>>1]+' p95 '+fg[Math.floor(fg.length*0.95)]+' max '+fg.at(-1));
 console.log('rendered card update gaps ms: '+JSON.stringify(gaps));
 // Episodes: no-data frames less than 100 ms apart, with how long each lasted.
 const episodes=[];for(const [t] of result.bad){const e=episodes.at(-1);if(e&&t-e[1]<100)e[1]=t;else episodes.push([t,t]);}
 if(result.bad.length)throw Error(result.bad.length+' frames with a no-data card while HTFP samples kept arriving, in '+episodes.length+' episode(s) of '+episodes.map(([a,b])=>b-a+16+' ms').join(', ')+'; first '+JSON.stringify(result.bad.slice(0,3)));
 for(const [l,g] of Object.entries(gaps))if(g.max>1000)throw Error(l+': the value stood still for '+g.max+' ms');
 if(errors.length)throw Error(errors.join('\n'));
 await context.close();
 console.log('PASS '+WATCH_MS/1000+' s of ~290 Hz HTFP data with jittered, bunched delivery: the HTFP stand-in cards never showed no data');
}finally{await browser.close();await new Promise(r=>server.close(r));}`;
try { await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64')); } catch(e) { console.error(e.name+': '+e.message);process.exitCode=1; }
