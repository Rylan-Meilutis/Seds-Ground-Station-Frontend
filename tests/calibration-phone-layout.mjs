// Actual production Wasm against a synthetic station: the Calibration tab at
// phone widths keeps every label inside its button and never scrolls the page
// sideways. Set CAL_SHOTS=<dir> to also save screenshots of every section at
// phone, landscape and desktop sizes. No hardware or command execution.
import fs from 'node:fs';
const original=fs.readFileSync('tests/calibration-page-lifetime.mjs','utf8');
const boundary=original.indexOf('fixture+=`try {');
if(boundary<0)throw Error('Lifetime fixture boundary changed');
let script=original.slice(0,boundary);
script+=String.raw`
const points=(scale,offset,masses)=>masses.map(kg=>({expected:kg,raw:+(offset+kg/scale).toFixed(6)}));
const linear=(m,b)=>({linear:{m,b},fit:{type:'linear',a:m,b,c:null,d:null,e:null,x0:null}});
fixture=fixture.replace("calibration.kg50_input='amp2';",'calibration.kg50_input="amp2";calibration.version=2;calibration.revision=4;calibration.extra_channels='+JSON.stringify({
 ch0:{...linear(4200.5,-2.1),zero_raw:0.000512,points:points(4200.5,0.000512,[0,2,5,10,20,35,50])},
 ch1:{...linear(81234.25,-12.5),zero_raw:0.000154,points:points(81234.25,0.000154,[0,25,100,250,500,750,1000])},
 kg50:{...linear(4200.5,-2.1),zero_raw:0.000512,points:points(4200.5,0.000512,[0,2,5,10,20,35,50])},
 iadc:{...linear(1.25,-15),zero_raw:12,points:points(0.8,12,[0,100,250,500,750])},
})+';calibration.thermal={KG1000:{reference_c:24.5,raw_per_c:-0.0000012,points:[]},KG50:{reference_c:24.5,raw_per_c:0,points:[]}};');
`;
script+=String.raw`fixture+=\`try {
 const errors=[],commands=[];
 const shots=process.env.CAL_SHOTS||'';
 const context=await browser.newContext({viewport:{width:1280,height:900}});
 await context.addInitScript(({session,origin})=>{if(!URL.parse)URL.parse=(a,b)=>{try{return new URL(a,b)}catch{return null}};localStorage.setItem('navigation-style','sidebar');localStorage.setItem('navigation-more-open','true');localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));},{session,origin});
 await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});await context.routeWebSocket(url=>url.pathname==='/ws',socket=>socket.onMessage(data=>commands.push(data)));
 const page=await context.newPage();page.on('pageerror',e=>errors.push(e.message));page.on('dialog',d=>{errors.push('Unexpected platform dialog');d.dismiss();});
 await page.goto(origin+'/dashboard');await page.getByRole('link',{name:'Calibration',exact:true}).click();
 const cal=page.locator('.gs26-calibration-page');await cal.getByRole('button',{name:'New sequence…',exact:true}).waitFor();
 // Every collapsible section open, so every control is laid out and measured.
 async function openAll(){await page.evaluate(()=>{for(const d of document.querySelectorAll('.gs26-calibration-page details'))d.open=true;});await page.evaluate(()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r))));}
 // Buttons whose text spills out, controls below the touch size, anything
 // wider than the page, and page-level horizontal scroll.
 async function layoutProblems(scope){return page.evaluate(scope=>{
  const problems=[];const root=document.querySelector(scope);if(!root)return['missing '+scope];
  const page=document.querySelector('.gs26-calibration-page').getBoundingClientRect();
  const visible=e=>{const r=e.getBoundingClientRect();if(!r.width||!r.height)return false;for(let n=e;n;n=n.parentElement){const s=getComputedStyle(n);if(s.display==='none'||s.visibility==='hidden')return false;}return true;};
  const name=e=>(e.getAttribute('aria-label')||e.textContent||e.tagName).trim().replace(/[ ]+/g,' ').slice(0,60);
  for(const b of root.querySelectorAll('button')){if(!visible(b))continue;
   if(b.scrollWidth>b.clientWidth+1)problems.push('text overflows width of button "'+name(b)+'" ('+b.scrollWidth+'>'+b.clientWidth+')');
   if(b.scrollHeight>b.clientHeight+1)problems.push('text overflows height of button "'+name(b)+'" ('+b.scrollHeight+'>'+b.clientHeight+')');
   const r=b.getBoundingClientRect();if(r.height<43.5||r.width<43.5)problems.push('button below touch size "'+name(b)+'" ('+r.width+'x'+r.height+'px)');}
  for(const e of root.querySelectorAll('button,input,select,label,summary,p,span,h2,h3,pre,svg')){if(!visible(e)||e.closest('svg')&&e.tagName!=='svg')continue;const r=e.getBoundingClientRect();
   if(r.right>Math.min(page.right,innerWidth)+1||r.left<Math.max(page.left,0)-1)problems.push(e.tagName.toLowerCase()+' "'+name(e)+'" outside the page ('+Math.round(r.left)+'..'+Math.round(r.right)+' of '+Math.round(innerWidth)+')');}
  const doc=document.scrollingElement;if(doc.scrollWidth>doc.clientWidth+1)problems.push('page scrolls sideways ('+doc.scrollWidth+'>'+doc.clientWidth+')');
  const workspace=document.querySelector('.gs26-calibration-page');if(workspace.scrollWidth>workspace.clientWidth+1)problems.push('calibration page wider than its view ('+workspace.scrollWidth+'>'+workspace.clientWidth+')');
  return problems;},scope);}
 async function shot(name){if(!shots)return;const size=page.viewportSize();const height=await page.evaluate(()=>{const p=document.querySelector('.gs26-calibration-page');return p.scrollHeight+p.getBoundingClientRect().top+16;});await page.setViewportSize({width:size.width,height:Math.max(size.height,Math.ceil(height))});await page.evaluate(()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r))));await page.screenshot({path:shots+'/'+name+'-'+size.width+'x'+size.height+'.png'});await page.setViewportSize(size);}
 async function viewShot(name){if(!shots)return;const size=page.viewportSize();await page.screenshot({path:shots+'/'+name+'-'+size.width+'x'+size.height+'.png'});}
 const sizes=shots?[[360,780],[390,844],[430,932],[844,390],[1280,900]]:[[360,780],[844,390]];
 const failures=[];
 for(const [width,height] of sizes){
  await page.setViewportSize({width,height});await openAll();
  // A point picked from the list shows its details below the plot.
  await cal.locator('button',{hasText:'10.0000 kg'}).first().click();
  await shot('workspace');
  for(const p of await layoutProblems('.gs26-calibration-page'))failures.push(width+'x'+height+' tab: '+p);
  await cal.getByRole('button',{name:'New sequence…',exact:true}).click();
  const dialog=page.locator('.gs26-modal').filter({hasText:'Replace Existing Sequence'});await dialog.waitFor();
  await viewShot('sequence-dialog');
  for(const p of await layoutProblems('.gs26-modal'))failures.push(width+'x'+height+' sequence dialog: '+p);
  await dialog.getByRole('button',{name:'Cancel',exact:true}).click();await dialog.waitFor({state:'detached'});
  const info=cal.locator('.gs26-info-button').first();
  if(await info.count()){await info.click();await page.locator('.gs26-info-dialog').waitFor();await viewShot('info-dialog');await page.locator('.gs26-info-dialog').getByRole('button',{name:'Close',exact:true}).click();}
 }
 if(failures.length)throw Error('Calibration layout problems: '+failures.join(' | '));
 assert.deepEqual(writes,[],'Layout checks never write calibration');assert.deepEqual(commands,[]);assert.deepEqual(errors,[]);
 await context.close();console.log('PASS actual Wasm: Calibration tab at phone widths keeps text inside buttons, 44 px controls, no sideways scroll');
}finally{for(const release of postReleases.splice(0))release();await browser.close();for(const socket of serverSockets)socket.destroy();await new Promise(resolve=>server.close(resolve));}\`;
try{await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64'));}catch(error){console.error(error.name+': '+error.message);process.exitCode=1;}
`;
script=script.replaceAll('\\`','`');
try{await import('data:text/javascript;base64,'+Buffer.from(script).toString('base64'));}catch(error){console.error(error.name+': '+error.message);process.exitCode=1;}
