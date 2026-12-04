// The iPhone audit's shell items at 430x932 (iPhone Pro Max), in the real web
// bundle against the Mission Live fixture (tests/mission-live-overview-browser.mjs,
// reused unchanged; loopback only, no commands):
// - the navigation drawer uses the screen height: every page in it can be
//   reached, and a list taller than the drawer shows it scrolls;
// - the header's Status / State rows and the clocks never overlap, every
//   label is apart from its value, and an idle station's launch clock shows
//   the countdown length it sends (`T- 00:10`, no parentheses), in the
//   clock's own colour and weight, never dimmed;
// - Mission Live is a page, not a mode: its Back button names where it goes
//   and returns to the navigation.
//
//   GS_UI_BUNDLE=target/dx/groundstation_frontend/release/web/public node tests/phone-shell-browser.mjs
import fs from 'node:fs';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
const source=fs.readFileSync('tests/mission-live-overview-browser.mjs','utf8');
const boundary=source.indexOf(' // 1. No camera');
if(boundary<0)throw new Error('Mission Live fixture boundary changed');
let fixture=source.slice(0,boundary);
fixture=fixture.replace("process.env.PLAYWRIGHT_MODULE||'playwright'",JSON.stringify(process.env.PLAYWRIGHT_MODULE?pathToFileURL(path.resolve(process.env.PLAYWRIGHT_MODULE)).href:import.meta.resolve('playwright')));
fixture=fixture.replace("newContext({viewport:{width:1280,height:900}})","newContext({viewport:{width:430,height:932},isMobile:true,hasTouch:true})");
// An idle station's clock, as GroundStation26 sends it (the contract fixture).
const idleClock=fs.readFileSync('tests/fixtures/backend-contract/launch-clock/get-idle.json','utf8');
const route=" if(pathname==='/api/diagrams')";
if(!fixture.includes(route))throw new Error('Mission Live fixture route changed');
fixture=fixture.replace(route," if(pathname==='/api/launch_clock'){res.setHeader('Content-Type','application/json');res.end("+JSON.stringify(idleClock)+");return;}\n"+route);
fixture+=String.raw`
 const overlap=(a,b)=>a&&b&&a.left<b.right-0.5&&b.left<a.right-0.5&&a.top<b.bottom-0.5&&b.top<a.bottom-0.5;
 await page.goto(origin+'/dashboard');
 await page.locator('.gs26-status-shell .gs26-status-phase-label').waitFor();
 // The clock seeds from GET /api/launch_clock after the header first draws.
 await page.locator('.gs26-launch-clock-value').getByText('00:10',{exact:true}).waitFor({timeout:15000});

 // 1. Header: no overlaps, labels apart from values, the idle clock's countdown length.
 const header=await page.evaluate(()=>{
  const box=sel=>{const e=document.querySelector(sel);if(!e||!e.getClientRects().length)return null;const r=e.getBoundingClientRect();return {left:r.left,right:r.right,top:r.top,bottom:r.bottom};};
  const gap=(a,b)=>{const x=document.querySelector(a),y=document.querySelector(b);return y.getBoundingClientRect().left-x.getBoundingClientRect().right;};
  return {row:box('.gs26-status-row'),flight:box('.gs26-status-flight'),network:box('.gs26-status-network'),launch:box('.gs26-status-launch'),
   statusGap:gap('.gs26-status-row .gs26-status-label','.gs26-status-row .gs26-status-value'),
   stateGap:gap('.gs26-status-flight .gs26-status-label','.gs26-status-phase-label'),
   clockGap:gap('.gs26-launch-clock-label','.gs26-launch-clock-value'),
   state:[document.querySelector('.gs26-status-flight .gs26-status-label').textContent,document.querySelector('.gs26-status-phase-label').textContent],
   clockText:document.querySelector('.gs26-launch-clock').innerText.replace(/\s+/g,' ').trim(),
   clock:[document.querySelector('.gs26-launch-clock-label').textContent,document.querySelector('.gs26-launch-clock-value').textContent],
   clockStyle:['.gs26-launch-clock','.gs26-launch-clock-label','.gs26-launch-clock-value'].map(s=>{const c=getComputedStyle(document.querySelector(s));return {color:c.color,weight:c.fontWeight,opacity:c.opacity};})};});
 const parts={row:header.row,flight:header.flight,network:header.network,launch:header.launch};
 for(const [a,ba] of Object.entries(parts))for(const [b,bb] of Object.entries(parts))if(a<b)assert(!overlap(ba,bb),'header '+a+' and '+b+' do not overlap '+JSON.stringify(header));
 assert(header.row.bottom<=header.flight.top+0.5,'the State row is below the Status row '+JSON.stringify(header));
 for(const k of ['statusGap','stateGap','clockGap'])assert(header[k]>=4,k+': label and value are apart ('+header[k]+' px)');
 assert(header.state[0]==='State:'&&header.state[1].trim().length>0,'State label then its value '+JSON.stringify(header.state));
 assert.deepEqual(header.clock,['T-','00:10'],'an idle station shows the countdown length it sends');
 const [shell,label,value]=header.clockStyle;
 assert.deepEqual([label.color,label.weight],[shell.color,shell.weight],'the T- label is not dimmed '+JSON.stringify(header.clockStyle));
 assert(value.color!=='rgb(148, 163, 184)'&&value.opacity==='1'&&label.opacity==='1','the digits are not greyed '+JSON.stringify(header.clockStyle));
 assert(!/[()]/.test(header.clockText),'no parentheses around the clock: '+header.clockText);
 if(shots)await page.screenshot({path:path.join(shots,'phone-header.png')});

 // 2. The drawer: the screen's height, every page reachable, a scroll hint.
 const toggle=page.locator('.gs26-mobile-sidebar-toggle'),rail=page.locator('#gs26-sidebar-navigation');
 await toggle.click();await rail.waitFor();
 const drawer=await rail.evaluate(r=>{const b=r.getBoundingClientRect(),nav=r.querySelector('nav');
  return {top:b.top,bottom:b.bottom,height:b.height,links:r.querySelectorAll('a').length,scrolls:nav.scrollHeight>nav.clientHeight+1,
   hint:getComputedStyle(nav).backgroundImage,navOverflow:getComputedStyle(nav).overflowY};});
 assert(drawer.bottom<=932+0.5&&drawer.bottom>=932-40,'the drawer reaches the bottom of the screen '+JSON.stringify(drawer));
 assert(drawer.links>=12,'the fixture lists many pages ('+drawer.links+')');
 if(drawer.scrolls)assert(/gradient/.test(drawer.hint)&&/auto|scroll/.test(drawer.navOverflow),'a list taller than the drawer scrolls and shows it '+JSON.stringify(drawer));
 const labels=await rail.locator('a').evaluateAll(as=>as.map(a=>a.textContent.trim()));
 for(const [i,label] of labels.entries()){
  const link=rail.locator('a').nth(i);await link.scrollIntoViewIfNeeded();
  const seen=await link.evaluate(a=>{const r=a.getBoundingClientRect(),hit=document.elementFromPoint(r.left+r.width/2,r.top+r.height/2);return r.height>=44&&r.bottom<=innerHeight&&r.top>=0&&a.contains(hit);});
  assert(seen,'page "'+label+'" can be reached in the drawer');
 }
 if(shots)await page.screenshot({path:path.join(shots,'phone-drawer.png')});

 // 3. Mission Live: a page with a Back button to where it was opened from.
 await rail.locator('a').filter({hasText:/^\s*Mission Live\s*$/}).first().click();
 await page.locator('#gs26-program-frame').waitFor();
 const back=page.getByTestId('stream-surface-leave');
 assert.equal((await back.innerText()).trim(),'‹ Back to Dashboard','Back names the page it returns to');
 assert.equal(await page.getByText('Exit stream mode').count(),0,'visiting Mission Live is not a mode');
 const backBox=await back.boundingBox();assert(backBox.x<40&&backBox.height>=44,'Back sits top left, touch sized');
 await back.click();
 await page.locator('#gs26-program-frame').waitFor({state:'detached'});
 await toggle.waitFor();assert(await toggle.isVisible(),'back on a page with the navigation');
 assert.equal(await page.locator('.gs26-desktop-tab-title').first().innerText(),'Dashboard');
 assert.deepEqual(errors,[]);
 await context.close();
 console.log('PASS phone shell at 430x932: drawer reaches every page and shows it scrolls, header rows apart with spaced labels and an idle T- 00:10, Mission Live Back returns to the navigation');
}finally{clearInterval(pump);await browser.close();await new Promise(r=>server.close(r));}`;
try{await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64'));}catch(error){console.error(error.stack);process.exitCode=1;}
