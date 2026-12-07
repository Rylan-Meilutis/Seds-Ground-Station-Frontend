// Actual Wasm against the isolated navigation fixture; no station, radio or command.
// The Actions tab is one system: a single status area, one section header, one grid, one
// card with its badge in the same place, no per-card reason sentences (the status area says
// "Actions disabled" once), no empty sections, nothing overlapping, at desktop and phone
// widths in both themes; ABORT keeps its place and size. A proximity-locked command says
// nothing until someone tries it, then one short line from the station at that card; an
// allowed command and the manual valves never show it.
//
// GS_ACTIONS_SHOTS_ONLY=1 only takes the screenshots (for a before/after comparison with an
// older bundle). GS_ACTIONS_ABORT_BASELINE (JSON {"1280x1000":[x,y,w,h],...}) checks ABORT.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
if(!process.env.GS_CHAMBER_LAYOUT){console.log('SKIP actions layout: GS_CHAMBER_LAYOUT (the station layout) not set');process.exit(77);}
const source=fs.readFileSync('tests/navigation-checklists.mjs','utf8'),boundary=source.indexOf('try {\n const context=');
if(boundary<0)throw Error('Navigation fixture boundary changed');
let fixture=source.slice(0,boundary).replace("process.env.PLAYWRIGHT_MODULE || 'playwright'",JSON.stringify(process.env.PLAYWRIGHT_MODULE?pathToFileURL(path.resolve(process.env.PLAYWRIGHT_MODULE)).href:import.meta.resolve('playwright')));
// The station's own layout (its actions) and a policy for every action: one disabled for
// another reason, one locked by the proximity lock alone (the station's attempt line).
// The station's actions as GroundStation serves them (backend layout normalize +
// sequences::control_section): the GSE sequence group first (valve test last), the
// launch/igniter/recovery commands the station adds, each with its section.
fixture=fixture.replace("const dashboardLayout=example('layout.full');",`const dashboardLayout=example('layout.full');{const station=JSON.parse(fs.readFileSync(process.env.GS_CHAMBER_LAYOUT,'utf8'));
 const spec=(cmd,label,group)=>({cmd,label,group,border:'#38bdf8',bg:'#082f49',fg:'#e0f2fe'});
 const actions=[['StartFill','Start fill'],['PauseFill','Pause fill'],['CancelFill','Cancel fill'],['NitrogenTest','Nitrogen test'],['Turbocharge','Turbocharge'],['ValveSelfTest','Valve self-test']].map(([c,l])=>spec(c,l,'GSE sequence actions'));
 for(const a of station.actions_tab.actions){actions.push(a);if(a.cmd==='Launch')actions.push(spec('GroundStationLaunch','GS Launch',a.group));if(a.cmd==='Igniter')actions.push(spec('IgniterSequence','Igniter Seq',a.group));}
 actions.push(spec('ResetTClock','Reset T-clock','Operator recovery'));
 const section=cmd=>cmd==='Abort'?'safety':['Dump','NormallyOpen','Pilot','Nitrogen','Nitrous','RetractPlumbing'].includes(cmd)?'fill_system':['Postinit'].includes(cmd)?'flight_computer':'sequences';
 const roles={Abort:'danger',Dump:'valve_dump',NormallyOpen:'valve_vent',Pilot:'valve_pilot',Nitrogen:'valve_nitrogen',Nitrous:'valve_nitrous',RetractPlumbing:'fill_lines',Launch:'ignition',GroundStationLaunch:'ignition',Igniter:'ignition',IgniterSequence:'ignition',StartFill:'fill_sequence',PauseFill:'fill_sequence',CancelFill:'fill_sequence',Turbocharge:'fill_sequence',NitrogenTest:'testing',ValveSelfTest:'testing'};
 dashboardLayout.actions_tab.actions=actions.map(a=>({...a,section:section(a.cmd),...(roles[a.cmd]?{role:roles[a.cmd]}:{})}));}`);
fixture=fixture.replace("dashboardLayout.actions_tab.actions=actions.map(a=>({...a,section:section(a.cmd),...(roles[a.cmd]?{role:roles[a.cmd]}:{})}));}",`dashboardLayout.actions_tab.actions=actions.map(a=>({...a,section:section(a.cmd),...(roles[a.cmd]?{role:roles[a.cmd]}:{})}));}{
 const names=new Set(dashboardLayout.actions_tab.actions.map(a=>a.cmd).concat(['StartFill','ContinueFillSequence','PauseFill','CancelFill','ValveSelfTest','NitrogenTest','Turbocharge','NitrogenClose','NitrousClose']));
 actionPolicy.controls=[...names].map(cmd=>({cmd,enabled:true,blink:'none',actuated:null}));
 const set=(cmd,extra)=>Object.assign(actionPolicy.controls.find(c=>c.cmd===cmd),extra);
 set('Launch',{enabled:false,disabled_reason:'Not Armed.'});
 set('StartFill',{enabled:false,disabled_reason:"Proximity lock: 1 person within 150 m of the pad (rylan's browser).",attempt_message:"Refused: proximity lock (rylan's browser within 150 m)"});
}`);
fixture+=`try {
 const artifacts=process.env.GS_UI_ARTIFACTS,shotsOnly=process.env.GS_ACTIONS_SHOTS_ONLY==='1',tag=process.env.GS_ACTIONS_SHOT_TAG||'after';
 // ABORT's box measured on the bundle before the Actions cleanup (same fixture, same viewports).
 const baseline=process.env.GS_ACTIONS_ABORT_BASELINE?JSON.parse(process.env.GS_ACTIONS_ABORT_BASELINE):{'1280x1000':[1194,13,73,44],'390x844':[230,9,73,44]};
 const measured={};
 async function open(width,height,theme){
  const context=await browser.newContext({viewport:{width:1280,height:1000}});
  await context.addInitScript(({session,origin,theme})=>{localStorage.setItem('navigation-style','sidebar');localStorage.setItem('gs_theme_preset',theme);localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));},{session,origin,theme});
  await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});await context.routeWebSocket(url=>url.pathname==='/ws',s=>s.onMessage(()=>{}));
  const page=await context.newPage(),errors=[];page.on('pageerror',e=>errors.push(e.message));
  await page.goto(origin+'/dashboard');
  try{await page.getByRole('link',{name:'Actions',exact:true}).click({timeout:60000});}catch(e){console.error('PAGE',(await page.locator('body').innerText()).slice(0,800),errors);throw e;}
  await page.getByRole('heading',{name:'Actions',exact:true}).first().waitFor();
  await page.setViewportSize({width,height});
  await page.waitForTimeout(1500);
  return {context,page,errors};
 }
 const abortBox=async page=>{const b=page.getByRole('button',{name:/^(ABORT|Abort)$/}).first();const box=await b.boundingBox();return box&&[Math.round(box.x),Math.round(box.y),Math.round(box.width),Math.round(box.height)];};
 for(const [width,height] of [[1280,1000],[390,844]]){
  for(const theme of ['default','light']){
   const label=width+'x'+height+'-'+theme;
   const {context,page,errors}=await open(width,height,theme);
   // Every section open, so the whole page is checked and photographed.
   for(const toggle of await page.locator('.gs26-action-section-toggle[aria-expanded="false"]').all())await toggle.click();
   await page.waitForTimeout(400);
   if(artifacts)await page.screenshot({path:artifacts+'/actions-'+tag+'-'+label+'.png',fullPage:true});
   measured[width+'x'+height]=await abortBox(page);
   if(shotsOnly){await context.close();continue;}
   const body=page.locator('.gs26-actions-body');
   assert(await page.evaluate(()=>document.scrollingElement.scrollWidth<=innerWidth+1),label+': no horizontal page scroll');
   assert.equal(await page.locator('[data-actions-status]').count(),1,label+': one status area');
   // One card, its badge at the same place in every card, nothing overlapping.
   const cards=await body.locator('.gs26-action-card').evaluateAll(list=>list.filter(c=>c.offsetParent).map(c=>{const r=c.getBoundingClientRect(),b=c.querySelector('.gs26-action-badge');const br=b&&b.getBoundingClientRect();return {name:c.querySelector('.gs26-action-name')?.textContent,r:[r.left,r.top,r.right,r.bottom],badge:br&&[br.left,br.top,br.right,br.bottom],children:[...c.children].map(e=>e.className)};}));
   assert(cards.length>=8,label+': the station\\'s actions are cards ('+cards.length+')');
   for(const c of cards){
    assert.deepEqual(c.children,['gs26-action-name','gs26-action-badge'],label+' '+c.name+': name and badge only');
    assert(c.badge,label+' '+c.name+': badge');
    assert(Math.abs((c.r[2]-c.badge[2])-(cards[0].r[2]-cards[0].badge[2]))<=1,label+' '+c.name+': badge right edge in the same place');
    assert(Math.abs((c.r[3]-c.badge[3])-(cards[0].r[3]-cards[0].badge[3]))<=1,label+' '+c.name+': badge bottom in the same place');
   }
   for(let i=0;i<cards.length;i++)for(let j=i+1;j<cards.length;j++){
    const a=cards[i].r,b=cards[j].r;const overlap=a[0]<b[2]-1&&b[0]<a[2]-1&&a[1]<b[3]-1&&b[1]<a[3]-1;
    assert(!overlap,label+': '+cards[i].name+' overlaps '+cards[j].name);
   }
   // Text never spills out of its card.
   assert.deepEqual(await body.locator('.gs26-action-card').evaluateAll(list=>list.filter(c=>c.offsetParent&&c.scrollWidth>c.clientWidth+1).map(c=>c.textContent)),[],label+': no text overflow');
   // Colour roles (actions/tile_style.rs, watch/action-roles.json): each card is tinted by
   // the station's role; the six valves all differ; a disabled card keeps its hue, dimmed
   // (disabled Launch vs enabled Igniter, one role); only a danger card (an Abort the
   // station lists as an action; the header ABORT is its own button) has the wider border.
   const tint=await body.locator('.gs26-action-card[data-role]').evaluateAll(l=>l.filter(c=>c.offsetParent).map(c=>{const s=getComputedStyle(c);return {cmd:(c.dataset.dispatchCommand||c.dataset.sequenceCommand||'').replace(/Close$/,''),role:c.dataset.role,bg:s.backgroundColor,bw:parseFloat(s.borderTopWidth),disabled:c.disabled};}));
   const tinted=cmd=>tint.find(t=>t.cmd===cmd);
   const valves=['Dump','NormallyOpen','Pilot','Nitrogen','Nitrous','RetractPlumbing'].map(tinted);
   assert(valves.every(Boolean),label+': every valve card has a role');
   assert.equal(new Set(valves.map(v=>v.bg)).size,6,label+': each valve its own tint');
   if(tinted('Abort'))assert.equal(tinted('Abort').role,'danger',label+': Abort is the danger role');
   assert(tint.length>=8&&tint.every(t=>t.role==='danger'?t.bw>=2:t.bw<2),label+': only danger has the wider border');
   if(tinted('Launch')?.disabled&&tinted('Igniter')&&!tinted('Igniter').disabled)assert.notEqual(tinted('Launch').bg,tinted('Igniter').bg,label+': a disabled card is dimmed');
   // No empty sections.
   assert.deepEqual(await page.locator('.gs26-action-section-count').evaluateAll(l=>l.map(e=>e.textContent).filter(t=>/^0 of 0/.test(t))),[],label+': no empty section');
   if(baseline&&baseline[width+'x'+height])assert.deepEqual(measured[width+'x'+height],baseline[width+'x'+height],label+': ABORT keeps its place and size');
   assert.deepEqual(errors,[]);await context.close();
  }
 }
 // Packing: each section is ONE continuous grid in the station's order (no group, row hint
 // or Cold Flow starts a new row). Every row starts at the section's left edge and ends at
 // its right edge with one gap between cards, so no cell is ever empty; full rows hold the
 // same number of cards and the last row's cards share the full width (a lone last card
 // spans it) at every column count. Section headers stay as they were.
 const order={sequences:['StartFill','PauseFill','CancelFill','NitrogenTest','Turbocharge','ValveSelfTest','AutoColdFlow','Launch','GroundStationLaunch','ResetTClock','Igniter','IgniterSequence'],fill_system:['RetractPlumbing','Dump','Pilot','NormallyOpen','Nitrogen','Nitrous']};
 const headers=[['safety','Safety / Abort'],['sequences','Launch'],['flight_computer','FC'],['fill_system','Fill system']];
 for(const [width,height] of [[430,932],[820,1180],[1180,820],[1440,900]]){
  const label=width+'x'+height;
  const {context,page,errors}=await open(width,height,'default');
  for(const toggle of await page.locator('.gs26-action-section-toggle[aria-expanded="false"]').all())await toggle.click();
  await page.waitForTimeout(400);
  // The page scrolls inside its own container: photograph the whole tab at a taller
  // viewport of the same width (same columns), then go back.
  if(artifacts){const tall=await page.evaluate(()=>{const b=document.querySelector('.gs26-actions-body');return Math.ceil(b.getBoundingClientRect().top+b.scrollHeight+24);});await page.setViewportSize({width,height:Math.max(height,tall)});await page.waitForTimeout(400);await page.screenshot({path:artifacts+'/actions-pack-'+tag+'-'+label+'.png'});await page.setViewportSize({width,height});await page.waitForTimeout(400);}
  const shown=await page.locator('section.gs26-action-section').evaluateAll(l=>l.map(s=>[s.dataset.section,s.querySelector(':scope>h3 span[style*="flex:1 1 auto"]')?.textContent]));
  if(shotsOnly){console.log('HEADERS '+label+' '+JSON.stringify(shown));await context.close();continue;}
  assert.deepEqual(shown,headers,label+': section headers unchanged');
  const packs=await page.locator('[data-action-pack]').evaluateAll(list=>list.filter(p=>p.offsetParent).map(p=>{const r=p.getBoundingClientRect();return {id:p.dataset.actionPack,left:r.left,right:r.right,gap:parseFloat(getComputedStyle(p).columnGap),items:[...p.children].filter(c=>c.getClientRects().length).map(c=>{const b=c.getBoundingClientRect(),d=c.querySelector('[data-sequence-command],[data-dispatch-command]');return {cmd:d&&(d.dataset.sequenceCommand||d.dataset.dispatchCommand).replace(/Close$/,''),r:[b.left,b.top,b.right,b.bottom]};})};}));
  assert.equal(new Set(packs.map(p=>p.id)).size,packs.length,label+': one grid per section');
  for(const id of ['sequences','fill_system','flight_computer'])assert(packs.some(p=>p.id===id),label+': '+id+' grid');
  assert.equal(await page.locator('.gs26-action-section-body .gs26-action-grid .gs26-action-card[data-dispatch-command]').count(),0,label+': no action card outside its section grid');
  for(const pack of packs){
   const where=label+' '+pack.id;
   assert(pack.items.length>0,where+': cards');
   const rows=[];for(const item of pack.items){const row=rows.find(r=>Math.abs(r[0].r[1]-item.r[1])<=1);if(row)row.push(item);else rows.push([item]);}
   assert.deepEqual(rows.flat().map(i=>i.cmd),pack.items.map(i=>i.cmd),where+': reading order is the station order');
   const columns=rows[0].length;
   rows.forEach((row,index)=>{
    assert(Math.abs(row[0].r[0]-pack.left)<=1,where+' row '+index+': starts at the left edge');
    assert(Math.abs(row.at(-1).r[2]-pack.right)<=1,where+' row '+index+': reaches the right edge (no empty cell)');
    for(let i=1;i<row.length;i++)assert(Math.abs(row[i].r[0]-row[i-1].r[2]-pack.gap)<=1,where+' row '+index+': one gap between cards');
    if(index<rows.length-1)assert.equal(row.length,columns,where+' row '+index+': full rows hold the same number of cards');
    else assert(row.length<=columns,where+': last row no fuller than the others');
   });
   const last=rows.at(-1);
   if(last.length===1&&columns>1)assert(Math.abs(last[0].r[2]-last[0].r[0]-(pack.right-pack.left))<=1,where+': a lone last card spans the full width');
   if(order[pack.id])assert.deepEqual(pack.items.map(i=>i.cmd),order[pack.id],where+': order preserved');
   if(width===430)assert.equal(columns,Math.min(2,pack.items.length),where+': two columns on a phone');
  }
  // Fill Lines shares its row; Auto Cold Flow and Reset T-clock never sit alone.
  const fill=packs.find(p=>p.id==='fill_system'),seq=packs.find(p=>p.id==='sequences');
  for(const [pack,cmd] of [[fill,'RetractPlumbing'],[seq,'AutoColdFlow'],[seq,'ResetTClock']]){
   const item=pack.items.find(i=>i.cmd===cmd);
   assert(pack.items.some(o=>o!==item&&Math.abs(o.r[1]-item.r[1])<=1),label+': '+cmd+' shares its row');
  }
  assert.deepEqual(errors,[]);await context.close();
 }
 if(shotsOnly){console.log('ABORT '+JSON.stringify(measured));console.log('PASS screenshots only');process.exit(0);}

 // Actions Disabled: one line in the status area, no reason sentence on any card.
 {
  const {context,page,errors}=await open(1280,1000,'default');
  await page.getByRole('button',{name:'Actions Enabled',exact:true}).click();
  const status=page.locator('[data-actions-status]');
  await status.getByText('Actions disabled (header toggle)',{exact:true}).waitFor();
  assert.equal(await page.getByText(/Actions Disabled is on|Disable Actions is enabled/).count(),0,'no per-card or banner repeat');
  for(const text of await page.locator('.gs26-action-card').allInnerTexts())assert.doesNotMatch(text,/header toggle|Unavailable|Requested:|no report yet/,text);
  // A try on a disabled card says why, once, at that card.
  const launch=page.locator('.gs26-action-card[data-dispatch-command="Launch"]');
  await launch.click({force:true});
  await page.locator('[data-action-attempt="Launch"]').getByText(/^Unavailable: /).waitFor();
  if(artifacts)await page.screenshot({path:artifacts+'/actions-after-disabled.png'});
  assert.deepEqual(errors,[]);await context.close();
 }

 // Proximity: silent until tried; then the station's line at that card, detail behind (i).
 {
  const {context,page,errors}=await open(1280,1000,'default');
  for(const toggle of await page.locator('.gs26-action-section-toggle[aria-expanded="false"]').all())await toggle.click();
  await page.waitForTimeout(300);
  assert.equal(await page.getByText(/proximity|within 150 m|location is stale/i).count(),0,'nothing about the lock without an attempt');
  const fill=page.locator('.gs26-action-card[data-dispatch-command="StartFill"]');
  assert.equal(await fill.getAttribute('data-locked'),'true');
  assert.match(await fill.locator('.gs26-action-badge').innerText(),/locked/i);
  // Manual valves are never locked or badged.
  for(const cmd of ['Nitrogen','Nitrous','Pilot']){
   const card=page.locator('.gs26-action-card[data-dispatch-command="'+cmd+'"]');
   if(await card.count())assert.equal(await card.first().getAttribute('data-locked'),'false',cmd);
  }
  // An allowed command shows no proximity message.
  const allowed=page.locator('.gs26-action-card[data-dispatch-command="PauseFill"]');
  if(await allowed.count()){await allowed.click();await page.waitForTimeout(300);await page.keyboard.press('Escape');}
  assert.equal(await page.locator('[data-action-attempt]').count(),0,'an allowed command: no attempt line');
  await fill.click({force:true});
  const line=page.locator('[data-action-attempt="StartFill"]');
  await line.getByText("Refused: proximity lock (rylan's browser within 150 m)",{exact:true}).waitFor();
  await line.getByRole('button',{name:/^About /}).click();
  await page.getByRole('dialog').getByText(/1 person within 150 m of the pad/).waitFor();
  if(artifacts)await page.screenshot({path:artifacts+'/actions-after-proximity-attempt.png'});
  await page.keyboard.press('Escape');
  assert.equal(await page.locator('.gs26-toast-dock').getByText(/proximity/i).count(),0,'no toast');
  assert.deepEqual(errors,[]);await context.close();
 }
 console.log('PASS Actions: each section one packed grid (no empty cell, last row stretched, order and headers kept) at 430, 820, 1180 and 1440 px; one status area, one card/badge layout without overlap or overflow at 1280 and 390 px in both themes, no empty sections, Actions Disabled said once, attempts answered at the card, proximity silent until tried, manual valves never locked');
}finally{await browser.close();await new Promise(resolve=>server.close(resolve));}`;
try{await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64'));}catch(error){console.error(error.name+': '+error.message);process.exitCode=1;}
