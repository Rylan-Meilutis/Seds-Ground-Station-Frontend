// Actual app, synthetic station: every simulator and FlightForge key-value
// grid is the one key-value tiles design (key_value_tiles.rs). At 390 and
// 1280 px, 100 % and 200 % text: each value's box sits directly under its own
// label (same left edge, below it, inside its tile), never beside another
// tile's label, and every tile keeps its minimum width (10.75rem, or the
// grid's width when that is narrower), at most six on a row. The Simulator
// page's targets, inputs, live FlightForge card, recovery, in-flight and
// landing-area cards, a run's figures, the FlightForge flight card and
// result, Flight setup and Targets. Nothing sends a command. The station
// fixture is ff-live-recovery-browser.mjs's (invented values only).
// GS_UI_ARTIFACTS saves screenshots.
import fs from 'node:fs';
const base=fs.readFileSync('tests/ff-live-recovery-browser.mjs','utf8');
const cut=base.indexOf('fixture+=String.raw`try {');
if(cut<0)throw Error('ff-live-recovery-browser.mjs fixture boundary changed');
const body=String.raw`try {
 const errors=[];
 const out=process.env.GS_UI_ARTIFACTS;
 if(out)fs.mkdirSync(out,{recursive:true});
 async function contextFor(viewport,scale){
   const context=await browser.newContext({viewport});
   await context.addInitScript(()=>Object.defineProperty(navigator,'onLine',{get:()=>true}));
   await context.addInitScript(({session,origin})=>{if(!URL.parse)URL.parse=(a,b)=>{try{return new URL(a,b)}catch{return null}};localStorage.setItem('navigation-style','sidebar');localStorage.setItem('gs_map_distance_units','metric');localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{...session,token:'ui-token'}}]}));},{session,origin});
   const commands=[];
   await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});
   await context.routeWebSocket(url=>url.pathname==='/ws',socket=>{
     socket.onMessage(m=>commands.push(m));
     const timer=setInterval(()=>socket.send(JSON.stringify({ty:'NetworkTime',data:{timestamp_ms:Date.now()}})),500);
     timer.unref();socket.onClose(()=>clearInterval(timer));
   });
   const page=await context.newPage();page.on('pageerror',error=>errors.push(error.message));page.setDefaultTimeout(20000);
   await page.goto(origin+'/dashboard');await page.locator('.gs26-dashboard-shell').waitFor();
   if(scale===2){await page.addStyleTag({content:'html{font-size:200% !important}'});await page.waitForTimeout(300);}
   return {context,page,commands};
 }
 async function openPage(page,key){
   const link=page.getByRole('navigation',{name:'Mission navigation',includeHidden:true}).getByRole('link',{name:'Simulator',exact:true});
   if(!await link.isVisible())await page.getByRole('button',{name:'Show navigation sidebar',exact:true}).click();
   await link.click();await page.locator('[data-simulator-page]').waitFor();
   await page.locator('[data-sim-page="'+key+'"]').click();
   await page.locator('[data-sim-panel="'+key+'"]').waitFor();
 }
 async function shot(locator,name){if(!out)return;const page=locator.page(),size=page.viewportSize();await page.setViewportSize({width:size.width,height:4000});await page.waitForTimeout(400);await locator.scrollIntoViewIfNeeded();await locator.screenshot({path:path.join(out,name)});await page.setViewportSize(size);await page.waitForTimeout(200);}
 // Every shown key-value grid under the selector: the label over its own value.
 async function tiles(page,scope,what){
   const grids=scope+'.gs-kv-tiles,'+scope+' .gs-kv-tiles';
   await page.locator(grids).first().waitFor();
   const r=await page.evaluate(scope=>{
     const rem=parseFloat(getComputedStyle(document.documentElement).fontSize),bad=[];let grids=0,count=0;
     for(const dl of document.querySelectorAll(scope)){
       const grid=dl.getBoundingClientRect();if(!grid.width||!dl.getClientRects().length)continue;
       grids++;if(dl.tagName!=='DL')bad.push('not a dl');
       const shown=[...dl.children].filter(t=>t.getClientRects().length&&t.getBoundingClientRect().width);
       const labels=shown.map(t=>t.querySelector(':scope>dt'));
       if(labels.some(l=>!l)){bad.push('a tile without its dt');continue;}
       const boxes=labels.map(l=>l.getBoundingClientRect());
       const rows=new Set(shown.map(t=>Math.round(t.getBoundingClientRect().top)));
       const perRow=Math.max(...[...rows].map(y=>shown.filter(t=>Math.round(t.getBoundingClientRect().top)===y).length));
       if(perRow>6)bad.push(perRow+' tiles on a row');
       const least=Math.min(10.75*rem,grid.width)-1;
       shown.forEach((t,i)=>{
         count++;const tile=t.getBoundingClientRect(),own=boxes[i],name=labels[i].textContent.trim();
         if(tile.width<least)bad.push(name+': tile '+tile.width.toFixed(0)+' px, under '+least.toFixed(0));
         for(const dd of t.querySelectorAll(':scope>dd')){
           const v=dd.getBoundingClientRect();if(!v.width||!v.height)continue;
           if(v.top+0.5<own.bottom)bad.push(name+': value not under its label');
           if(Math.abs(v.left-own.left)>1)bad.push(name+': value '+v.left.toFixed(0)+' not at its label '+own.left.toFixed(0));
           if(v.right>tile.right+1||v.left<tile.left-1)bad.push(name+': value outside its tile');
           boxes.forEach((o,j)=>{if(j===i)return;
             const across=Math.min(v.bottom,o.bottom)-Math.max(v.top,o.top)>0.5,gap=Math.max(o.left-v.right,v.left-o.right);
             if(across&&gap<rem)bad.push(name+': value beside the label '+labels[j].textContent.trim());
             const over=Math.min(v.right,o.right)-Math.max(v.left,o.left)>0.5;
             if(over&&o.top>=own.bottom-0.5&&o.bottom<=v.top+0.5)bad.push(name+': the label '+labels[j].textContent.trim()+' between it and its value');
           });
         }
       });
     }
     return {grids,count,bad};
   },grids);
   assert(r.grids>0&&r.count>0,what+': no shown key-value tiles');
   assert.deepEqual(r.bad,[],what);
   return r;
 }
 const noScroll=async(page,w)=>assert(await page.evaluate(()=>document.documentElement.scrollWidth<=document.documentElement.clientWidth+1),'no horizontal scroll at '+w);
 let checked=0;
 for(const width of [390,1280])for(const scale of [1,2]){
   const tag=width+'-'+(scale*100);
   ff.inFlight=false;
   const {context,page,commands}=await contextFor({width,height:900},scale);
   await openPage(page,'runs');
   const cards={'targets':'section.gs-card:has([data-sim-figure="fill-target"])','inputs':'[data-sim-predictor] ~ * [data-sim-inputs]',
     'live FlightForge':'[data-ff-live]','recovery':'[data-recovery="simulator"]','landing area':'[data-sim-landing-area]'};
   for(const [what,scope] of Object.entries(cards)){checked+=(await tiles(page,scope,what+' '+tag)).count;if(scale===1)await shot(page.locator(scope).first(),'kv-'+what.replace(/ /g,'-')+'-'+tag+'.png');}
   // The inputs' source line and (i) stay inside their tile.
   const vehicle=page.locator('[data-sim-input="Vehicle"]').first();
   await vehicle.locator('[data-sim-input-note] button').waitFor();
   assert.equal(await vehicle.locator('dt [data-sim-input-note]').count(),1,'the (i) beside its label '+tag);
   // A run's figures.
   await page.locator('[data-sim-open="'+flightRun.id+'"]').click();
   await page.locator('[data-sim-result][data-sim-status="done"]').waitFor();
   checked+=(await tiles(page,'[data-sim-stats]','run figures '+tag)).count;
   await noScroll(page,tag);
   // In flight: the In flight card beside the live FlightForge card.
   ff.inFlight=true;
   await page.waitForFunction(()=>document.querySelector('[data-ff-live-mode]')?.textContent.includes('In flight'),null,{timeout:30000});
   checked+=(await tiles(page,'[data-sim-in-flight]','in flight '+tag)).count;
   checked+=(await tiles(page,'[data-ff-live]','live FlightForge in flight '+tag)).count;
   if(scale===1)await shot(page.locator('[data-sim-in-flight]'),'kv-in-flight-'+tag+'.png');
   ff.inFlight=false;
   // FlightForge: the flight card and its result.
   await openPage(page,'flight');
   const part=page.locator('[data-ff-flight-part="'+flightRun.id+'"]');
   checked+=(await tiles(page,'[data-ff-flight-part="'+flightRun.id+'"]','FlightForge flight card '+tag)).count;
   if(scale===1)await shot(part,'kv-ff-flight-card-'+tag+'.png');
   await part.locator('[data-ff-flight-open]').click();
   const detail=page.locator('[data-ff-flight-detail]');await detail.waitFor();
   checked+=(await tiles(page,'[data-ff-flight-detail]','FlightForge result '+tag)).count;
   if(scale===1)await shot(detail,'kv-ff-result-'+tag+'.png');
   await noScroll(page,tag);
   // Flight setup and Targets.
   await openPage(page,'flight-setup');
   checked+=(await tiles(page,'[data-sim-flight-setup-result]','Flight setup '+tag)).count;
   await openPage(page,'targets');
   checked+=(await tiles(page,'[data-sim-panel="targets"]','Targets '+tag)).count;
   await noScroll(page,tag);
   assert.deepEqual(commands,[],'no command '+tag);
   await context.close();
 }
 assert(checked>100,'tiles checked: '+checked);
 assert.deepEqual(errors,[]);
 console.log('PASS key-value tiles: '+checked+' tiles on the Simulator and FlightForge pages, each value under its own label, none beside another label, at least the minimum width; 390 and 1280 px, 100 and 200 % text; no command sent');
}finally{await browser.close();await new Promise(resolve=>server.close(resolve));}`;
const source=base.slice(0,cut)+'fixture+=String.raw`'+body.replace(/`/g,'\\`')+'`;\n'+
  "try{await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64'));}catch(error){console.error(error.name+': '+error.message);process.exitCode=1;}\n";
await import('data:text/javascript;base64,'+Buffer.from(source).toString('base64'));
