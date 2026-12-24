// Shared searched area, in the real web bundle at 430x932 (phone) against the
// isolated navigation fixture with a MOCK station recovery search (loopback
// only; no station, radio or command). Playwright's geolocation (granted
// permission, moved by the test) stands in for the phone's GPS.
// - Setting off (the default): a running recovery search gets nothing.
// - Settings > Map "Share my searched area during recovery" On (with the
//   sweep width select): the device opts in with its width and sends track
//   points; the app shows the sharing indicator on every page.
// - Offline: points wait on the device and go up, in order, when back.
// - The map's `searched_area` overlay and the panel's legend show the merged
//   areas of two users, a colour each.
// - Clearing (confirmed): a user clears only their own area; an administrator
//   also gets a per-user "Clear" in the legend and "Clear all". A clear right
//   after a reconnect goes through; while disconnected it says "Reconnect to
//   clear" and sends nothing, and works again once reconnected.
// - Recovery ends: recording stops.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
const source=fs.readFileSync('tests/navigation-checklists.mjs','utf8'),boundary=source.indexOf('try {\n const context=');
if(boundary<0)throw Error('Navigation fixture boundary changed');
let fixture=source.slice(0,boundary).replace("process.env.PLAYWRIGHT_MODULE || 'playwright'",JSON.stringify(process.env.PLAYWRIGHT_MODULE?pathToFileURL(path.resolve(process.env.PLAYWRIGHT_MODULE)).href:import.meta.resolve('playwright')));
// The mock station's recovery search: opt-ins, de-duplicated track points per
// (user, device, seq), and a searched area per user (the box around their
// points, widened by their sweep width; the real geometry is the station's).
fixture=fixture.replace("let lists={",`globalThis.rs={active:false,session:null,searchers:new Map(),optIns:[],batches:[],cleared:0,clears:[],admin:true,colors:['#0ea5e9','#eab308']};
globalThis.rsStatus=(deviceId)=>{const rs=globalThis.rs,me=rs.searchers.get('ui-test:'+deviceId);
 return {format:'gs26.recovery_search',version:1,active:rs.active,session_id:rs.session,accepting_uploads:!!rs.session&&rs.active,settings:{swath_width_m:30},limits:{},target:null,
  stats:{percent_covered:null,swath_m2:0,searchers:rs.searchers.size,sharing:[...rs.searchers.values()].filter(s=>s.sharing).length,points:0,distance_m:0},
  searchers:[],overlay:{id:'search_coverage:'+(rs.session||'none'),kind:'search_coverage',label:'Search coverage',predicted:false,tracks:[],markers:[],areas:[]},
  you:deviceId?{device_id:deviceId,id:'me',sharing:!!(me&&me.sharing&&rs.active),opt_in_id:me&&me.sharing?me.optIn:null,points:me?me.points.size:0,max_seq:me&&me.points.size?Math.max(...me.points.keys()):null}:null,
  own_user_id:'ui-test',can_clear_own:[...rs.searchers.values()].some(s=>s.username==='ui-test'),can_clear_all:rs.admin};};
globalThis.rsArea=()=>{const rs=globalThis.rs,users=new Map();
 for(const s of rs.searchers.values()){if(!s.points.size)continue;const u=users.get(s.username)||{s,pts:[]};u.pts.push(...s.points.values());users.set(s.username,u);}
 const areas=[],list=[];
 for(const [name,{s,pts}] of users){const k=(s.width||30)/2/111000,lat=pts.map(p=>p.lat),lon=pts.map(p=>p.lon),last=Math.max(...pts.map(p=>p.t_ms));
  const [a,b,c,d]=[Math.min(...lat)-k,Math.max(...lat)+k,Math.min(...lon)-k*1.2,Math.max(...lon)+k*1.2];
  areas.push({id:'searched_area:'+name+':0',kind:'searched_area',label:'Searched by '+name,color:s.color,user:name,last_ms:last,polygon:[[a,c],[b,c],[b,d],[a,d]]});
  list.push({id:name,username:name,label:'Searched by '+name,color:s.color,devices:1,sharing:s.sharing,points:pts.length,area_m2:1234,swath_width_m:[s.width||30],first_ms:last,last_ms:last});}
 return {format:'gs26.searched_area',version:1,session_id:rs.session,active:rs.active,cleared_ms:null,cleared_by:null,users:list,overlay:{id:'searched_area',kind:'searched_area',label:'Searched area',predicted:false,tracks:[],markers:[],areas}};};
let lists={`);
fixture=fixture.replace("  if(pathname==='/api/checklists'||",`  if(pathname.startsWith('/api/recovery_search')){res.setHeader('Content-Type','application/json');const rs=globalThis.rs,q=new URL(req.url,'http://x').searchParams;
    let raw='';for await(const c of req)raw+=c;const body=raw?JSON.parse(raw):null;
    if(pathname==='/api/recovery_search/opt_in'){rs.optIns.push(body);if(body.sharing&&!rs.active){res.statusCode=409;res.end(JSON.stringify({error:'Recovery search is off',code:'search_off'}));return;}
      const key='ui-test:'+body.device_id;let s=rs.searchers.get(key);if(!s){s={username:'ui-test',color:rs.colors[0],points:new Map(),optIn:null,sharing:false};rs.searchers.set(key,s);}
      s.sharing=body.sharing;s.width=body.swath_width_m;if(body.sharing&&!s.optIn)s.optIn='opt-'+rs.session;if(!body.sharing)s.optIn=null;
      res.end(JSON.stringify({session_id:rs.session,device_id:body.device_id,sharing:s.sharing,opt_in_id:s.optIn,opted_in_ms:Date.now(),points:s.points.size,max_seq:s.points.size?Math.max(...s.points.keys()):null}));return;}
    if(pathname==='/api/recovery_search/track'){const s=rs.searchers.get('ui-test:'+body.device_id);
      if(!rs.active){res.statusCode=409;res.end(JSON.stringify({error:'off',code:'search_off'}));return;}
      if(!s||!s.sharing||s.optIn!==body.opt_in_id){res.statusCode=403;res.end(JSON.stringify({error:'not opted in',code:'not_opted_in'}));return;}
      rs.batches.push(body.points.map(p=>p.seq));let accepted=0,duplicates=0;for(const p of body.points){if(s.points.has(p.seq))duplicates++;else{s.points.set(p.seq,p);accepted++;}}
      res.end(JSON.stringify({accepted,duplicates,rejected:0,full:false,stored_points:s.points.size,max_seq:Math.max(...s.points.keys())}));return;}
    if(pathname==='/api/recovery_search/tracks'&&req.method==='DELETE'){const user=q.get('user');
      if((user!==null&&user!=='ui-test'||user===null)&&!rs.admin){res.statusCode=403;res.end(JSON.stringify({error:'You may clear only your own searched area',code:'forbidden'}));return;}
      rs.cleared++;rs.clears.push(user||'all');for(const s of rs.searchers.values())if(!user||s.username===user)s.points.clear();for(const [k,s] of rs.searchers)if(!s.sharing&&!s.points.size)rs.searchers.delete(k);res.end(JSON.stringify(globalThis.rsStatus(null)));return;}
    if(pathname==='/api/recovery_search/searched_area'){res.end(JSON.stringify(globalThis.rsArea()));return;}
    res.end(JSON.stringify(globalThis.rsStatus(q.get('device_id'))));return;}
  if(pathname==='/test-control/recovery'){let raw='';for await(const c of req)raw+=c;const cmd=JSON.parse(raw),rs=globalThis.rs;
    if(cmd.start){rs.active=true;rs.session='rs-'+Date.now();}
    if(cmd.stop)rs.active=false;
    if(cmd.admin!==undefined)rs.admin=cmd.admin;
    if(cmd.bob){const s={username:'bob',color:rs.colors[1],points:new Map(),optIn:'bob',sharing:true,width:30};cmd.bob.forEach((p,i)=>s.points.set(i+1,{seq:i+1,t_ms:Date.now()-120000,lat:p[0],lon:p[1]}));rs.searchers.set('bob:tablet',s);}
    const mine=[...rs.searchers.entries()].filter(([k])=>k.startsWith('ui-test:')).map(([,s])=>({sharing:s.sharing,width:s.width,seqs:[...s.points.keys()].sort((a,b)=>a-b)}));
    res.setHeader('Content-Type','application/json');res.end(JSON.stringify({optIns:rs.optIns,batches:rs.batches,mine,cleared:rs.cleared,clears:rs.clears,active:rs.active}));return;}
  if(pathname==='/api/checklists'||`);
fixture+=String.raw`try {
 const artifacts=process.env.GS_UI_ARTIFACTS;
 const control=async(cmd={})=>(await fetch(origin+'/test-control/recovery',{method:'POST',body:JSON.stringify(cmd)})).json();
 const base={latitude:31.758,longitude:-102.046};
 const context=await browser.newContext({viewport:{width:430,height:932},isMobile:true,hasTouch:true,geolocation:{...base,accuracy:5},permissions:['geolocation']});
 await context.addInitScript(({session,origin})=>{
  if(!URL.parse)URL.parse=(input,base)=>{try{return new URL(input,base)}catch{return null}};
  localStorage.setItem('navigation-style','sidebar');
  localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));
 },{session,origin});
 await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});
 // The station socket: the test can drop it (the app reconnects) or keep it
 // down (every new socket is closed at once).
 const sockets=new Set();let socketsDown=false;
 await context.routeWebSocket(url=>url.pathname==='/ws',s=>{if(socketsDown){s.close();return;}sockets.add(s);const beat=setInterval(()=>s.send(JSON.stringify({ty:'NetworkTime',data:{timestamp_ms:Date.now()}})),500);s.onClose(()=>{clearInterval(beat);sockets.delete(s);});s.onMessage(()=>{});});
 const dropSockets=()=>{for(const s of [...sockets]){sockets.delete(s);s.close();}};
 const page=await context.newPage(),errors=[];page.on('pageerror',e=>errors.push(e.message));
 await page.goto(origin+'/dashboard');
 const go=async(name)=>{await page.locator('.gs26-mobile-sidebar-toggle').click();const rail=page.locator('#gs26-sidebar-navigation');await rail.waitFor();
  await rail.locator('a').filter({hasText:new RegExp('^\\s*'+name+'\\s*$')}).first().click();};
 let step=0;
 const walk=async(n,{dlat=0.00009}={})=>{for(let i=0;i<n;i++){step++;await context.setGeolocation({latitude:base.latitude+step*dlat,longitude:base.longitude,accuracy:5});await page.waitForTimeout(1300);}};

 // 1. Setting off (the default) while recovery is active: nothing is sent.
 await control({start:true});
 await go('Recovery Map');
 // No card above the map: the search shows on the map's search button (and a small chip).
 await page.locator('[data-map-search-button][data-search-state="on"]').waitFor({timeout:30000});
 await page.locator('[data-map-search-chip="on"]').waitFor({timeout:30000});
 assert.equal(await page.locator('[data-recovery-search]:visible').count(),0,'no recovery search card on the map');
 await walk(4);
 let seen=await control();
 assert.equal(seen.optIns.length,0,'no opt-in with the setting off');
 assert.equal(seen.batches.length,0,'no track points with the setting off');
 assert.equal(await page.locator('[data-search-sharing-indicator]').count(),0,'no sharing indicator');

 // 2. Settings > Map: the setting is off by default; the sweep width is a select.
 await go('Settings');
 await page.locator('[data-settings-scope=client],'+'[data-settings-tab="map"]').first().waitFor();if(await page.locator('[data-settings-scope=client]').count())await page.locator('[data-settings-scope=client]').click();await page.locator('[data-settings-tab="map"]').click();
 const setting=page.locator('[data-share-searched-area]');await setting.waitFor();
 assert.equal(await setting.getAttribute('data-share-searched-area'),'off');
 await page.waitForFunction(()=>document.querySelector('[data-share-searched-area]')?.dataset.locationAccess==='Granted',null,{timeout:20000});
 const sweep=page.locator('select[data-setting-select="recovery-sweep"]');
 assert.equal(await sweep.inputValue(),'20','20 m by default');
 assert.ok((await sweep.locator('option').count())>3,'more than three widths: a select');
 await sweep.selectOption('30');
 await page.locator('[data-share-searched-area-on]').click();
 await page.locator('[data-share-searched-area="on"]').waitFor();
 assert.equal(await page.evaluate(()=>JSON.parse(localStorage.getItem('recovery_search_share_area_v1')||'null')?.on),true,'saved on this device');
 await page.locator('[data-search-sharing-indicator]').waitFor({timeout:30000});
 seen=await control();
 assert.equal(seen.optIns.at(-1).sharing,true);
 assert.equal(seen.optIns.at(-1).swath_width_m,30,'the opt-in carries this device\'s sweep width');
 if(artifacts)await page.screenshot({path:artifacts+'/shared-search-setting.png'});
 await page.getByRole('button',{name:'Close',exact:true}).first().click();

 // 3. On + recovery active: points go to the station.
 await go('Recovery Map');
 await page.locator('[data-map-search-chip][data-map-search-sharing="true"]').waitFor({timeout:20000});
 await page.locator('[data-map-search-button]').click();
 await page.locator('[data-map-search-sheet="open"] [data-search-sharing="true"]').waitFor({timeout:20000});
 await walk(5);
 for(let i=0;i<20&&!(seen=await control()).mine[0]?.seqs.length;i++)await page.waitForTimeout(500);
 const before=seen.mine[0].seqs.length;
 assert.ok(before>=3,'track points uploaded: '+JSON.stringify(seen.mine));

 // 4. The layer: two users merged, a colour each, on the map and in the legend.
 await control({bob:[[31.7585,-102.0455],[31.7595,-102.0455],[31.7605,-102.0456]]});
 await page.locator('[data-searched-area-legend="2"]').waitFor({timeout:30000});
 await page.locator('[data-searched-by="bob"]').getByText(/Searched by bob, 2 min ago/).waitFor();
 await page.locator('[data-searched-by="ui-test"]').waitFor();
 const layer=await page.waitForFunction(()=>{const o=(window.__gs26_map_overlays||[]).find(o=>o.id==='searched_area');return o&&o.areas.length===2?o.areas.map(a=>({color:a.color,label:a.label})):null;},null,{timeout:30000}).then(h=>h.jsonValue());
 assert.deepEqual(layer.map(a=>a.color).sort(),['#0ea5e9','#eab308'],'a colour per user');
 assert.ok(layer.some(a=>/^Searched by bob, \d+ min ago$/.test(a.label)),JSON.stringify(layer));
 if(artifacts)await page.screenshot({path:artifacts+'/shared-search-layer.png'});

 // 5. Clearing, after confirming. A user (not an administrator) clears only
 // their own area: no "Clear all", no per-user clear for others.
 const note=()=>page.locator('[data-recovery-search] [role="status"]').last();
 await control({admin:false});
 await page.locator('[data-search-clear]').waitFor({state:'detached',timeout:30000});
 assert.equal(await page.locator('[data-search-clear-user]').count(),0,'no per-user clear for a non-administrator');
 await page.locator('[data-search-clear-own]').click();
 await page.getByRole('button',{name:'Clear my searched area',exact:true}).click();
 await note().getByText('Your searched area was cleared.').waitFor({timeout:20000}).catch(async e=>{throw Error(e.message+' notes: '+JSON.stringify(await page.locator('[data-recovery-search] [role="status"]').allTextContents())+' clears '+JSON.stringify((await control()).clears));});
 seen=await control();
 assert.deepEqual(seen.clears,['ui-test'],'only their own');
 assert.equal(await page.locator('[data-searched-by="bob"]').count(),1,'bob keeps his area');
 // An administrator: a per-user clear in the legend, then "Clear all".
 await control({admin:true});
 await page.locator('[data-search-clear-user="bob"]').click({timeout:30000});
 await page.getByRole('button',{name:"Clear bob's area",exact:true}).click();
 await page.locator('[data-searched-by="bob"]').waitFor({state:'detached',timeout:30000});
 assert.equal((await control()).clears.at(-1),'bob');
 // Right after a reconnect the clear goes through (it used to be refused
 // with "Export canceled…" by the panel's mount-time owner).
 await control({bob:[[31.7585,-102.0455],[31.7595,-102.0455]]});
 await page.locator('[data-searched-by="bob"]').waitFor({timeout:30000});
 dropSockets();
 await page.locator('.gs26-connection-notice').waitFor({timeout:10000}).catch(()=>{});
 await page.locator('.gs26-connection-notice').waitFor({state:'detached',timeout:30000});
 await page.locator('[data-search-clear]').click();
 await page.getByRole('button',{name:'Clear all',exact:true}).click();
 await page.locator('[data-searched-by="bob"]').waitFor({state:'detached',timeout:30000});
 assert.equal((await control()).clears.at(-1),'all');
 assert.equal(await page.getByText(/Export canceled/).count(),0);
 assert.equal(await page.evaluate(()=>(window.__gs26_map_overlays||[]).some(o=>o.id==='searched_area'&&o.areas.some(a=>a.label.startsWith('Searched by bob')))),false,'the map no longer shows the cleared areas');
 // While disconnected nothing is sent: "Reconnect to clear"; once
 // reconnected the same button works.
 await control({bob:[[31.7585,-102.0455],[31.7595,-102.0455]]});
 await page.locator('[data-searched-by="bob"]').waitFor({timeout:30000});
 const clearsBefore=(await control()).clears.length;
 socketsDown=true;dropSockets();
 await page.locator('.gs26-connection-notice').waitFor({timeout:30000});
 await page.locator('[data-search-clear]').click();
 await page.getByRole('button',{name:'Clear all',exact:true}).click();
 await note().getByText(/^Reconnect to clear/).waitFor({timeout:20000});
 assert.equal((await control()).clears.length,clearsBefore,'nothing sent while disconnected');
 if(artifacts)await page.screenshot({path:artifacts+'/shared-search-reconnect-to-clear.png'});
 socketsDown=false;
 await page.locator('.gs26-connection-notice').waitFor({state:'detached',timeout:60000});
 await page.locator('[data-search-clear]').click();
 await page.getByRole('button',{name:'Clear all',exact:true}).click();
 await page.locator('[data-searched-by="bob"]').waitFor({state:'detached',timeout:30000});
 assert.equal((await control()).clears.length,clearsBefore+1,'cleared once reconnected');

 // 6. Offline: points wait on the device, then go up in order when back.
 const before2=(await control()).mine[0].seqs;
 await context.setOffline(true);
 await walk(4);
 const waiting=await page.locator('[data-search-pending]').getAttribute('data-search-pending',{timeout:10000});
 assert.ok(Number(waiting)>=2,'points wait for signal ('+waiting+')');
 const offline=(await control()).mine[0].seqs.length;
 assert.equal(offline,before2.length,'nothing reached the station while offline');
 await context.setOffline(false);
 for(let i=0;i<80&&(seen=await control()).mine[0].seqs.length<before2.length+Number(waiting);i++)await page.waitForTimeout(500);
 const seqs=seen.mine[0].seqs;
 assert.ok(seqs.length>=before2.length+Number(waiting),'queued points uploaded after reconnecting '+JSON.stringify(seqs));
 const first=seqs[0];assert.deepEqual(seqs,Array.from({length:seqs.length},(_,i)=>first+i),'consecutive sequence numbers, none lost or doubled');
 await page.locator('[data-search-pending]').waitFor({state:'detached',timeout:20000});

 // 7. Recovery ends: recording stops (nothing more recorded or sent).
 await control({stop:true});
 await page.locator('[data-recovery-search="off"]').waitFor({timeout:30000});
 const stopped=(await control()).batches.length;
 await walk(4);
 assert.equal((await control()).batches.length,stopped,'nothing sent after recovery ended');
 await page.locator('[data-search-sharing-indicator]').waitFor({state:'detached',timeout:20000});
 assert.deepEqual(errors,[]);
 console.log('PASS shared searched area at 430x932: off sends nothing; on opts in with its sweep width and sends points; offline queues then uploads in order; two users merged with a colour each; own clear vs administrator per-user clear and clear all; clear after reconnect, "Reconnect to clear" while disconnected; recovery end stops');
 await context.close();
}finally{await browser.close();await new Promise(resolve=>server.close(resolve));}`;
try{await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64'));}catch(error){console.error(error.name+': '+error.message);process.exitCode=1;}
