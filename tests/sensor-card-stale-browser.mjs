// Stale and "No sensor" readouts (the shared sensor rule, sensor_freshness.rs):
// actual Wasm with the station layout, rows from /api/recent. No hardware.
import fs from 'node:fs';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
const source=fs.readFileSync('tests/operation-workflow.mjs','utf8');
const boundary=source.indexOf('\ntry {\n const context=');
if(boundary<0)throw Error('Operation fixture boundary changed');
const module=process.env.PLAYWRIGHT_MODULE?pathToFileURL(path.resolve(process.env.PLAYWRIGHT_MODULE)).href:import.meta.resolve('playwright');
let fixture=source.slice(0,boundary).replace("process.env.PLAYWRIGHT_MODULE || 'playwright'",JSON.stringify(module));
fixture=fixture.replace("const dashboardLayout=example('layout.full');",`const dashboardLayout=JSON.parse(fs.readFileSync(process.env.GS_CHAMBER_LAYOUT,'utf8'));let chamberRows=[];`);
const extras=fixture.indexOf("for(const id of ['LOADCELL','DAQ'])");
const serverStart=fixture.indexOf('\n\nconst server=',extras);
if(extras>=0&&serverStart>extras)fixture=fixture.slice(0,extras)+fixture.slice(serverStart);
fixture=fixture.replace("  if(pathname.startsWith('/api/')){",`  if(pathname==='/api/recent'){res.setHeader('Content-Type','application/json');res.end(JSON.stringify(chamberRows));return;}\n  if(pathname.startsWith('/api/')){`);
fixture+=`
try {
 const context=await browser.newContext({viewport:{width:1440,height:1000}});
 await context.addInitScript(({session,origin})=>{
  if(!URL.parse)URL.parse=(input,base)=>{try{return new URL(input,base)}catch{return null}};
  localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));
 },{session,origin});
 await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});
 await context.routeWebSocket(url=>url.pathname==='/ws',()=>{});
 const page=await context.newPage();const errors=[];page.on('pageerror',e=>errors.push(e.message));
 const rows=(stamp,psig,status)=>[{timestamp_ms:stamp,data_type:'COMBUSTION_CHAMBER_PRESSURE',sender_id:'DAQ',values:[psig]},{timestamp_ms:stamp,data_type:'COMBUSTION_CHAMBER_VOLTAGE',sender_id:'DAQ',values:[psig/200]}].concat(status===undefined?[]:[{timestamp_ms:stamp,data_type:'COMBUSTION_CHAMBER_SENSOR_STATUS',sender_id:'DAQ',values:[status]}]);
 const card=()=>page.locator('.gs26-dashboard-card').filter({has:page.getByText('Chamber pressure',{exact:true})});
 async function dashboard(){await page.goto(origin+'/dashboard');await page.getByRole('navigation',{name:'Mission navigation'}).waitFor({timeout:15000}).catch(async e=>{console.error((await page.locator('body').innerText()).slice(0,3000));console.error(errors);throw e});await page.getByRole('link',{name:'Dashboard',exact:true}).click();await card().waitFor();}
 // 1. The last chamber reading is 90 s old: "No data", the value only as a note.
 chamberRows=rows(Date.now()-90000,898.94);
 await dashboard();
 await card().locator('.gs26-card-value').getByText('No data',{exact:true}).waitFor();
 const note=await card().locator('.gs26-card-freshness').innerText();
 assert(/^last 898\.94 psig, 1 min ago · DAQ$/.test(note),'stale note: '+note);
 assert.equal(await card().locator('.gs26-card-freshness').getAttribute('data-stale'),'true');
 assert.equal(await card().getByRole('img').count(),0,'a stale gauge draws nothing');
 // The Data readout follows the same rule.
 await page.getByRole('link',{name:'Data',exact:true}).click();await page.getByRole('button',{name:'Combustion chamber pressure',exact:true}).click();
 await page.getByText('No data',{exact:true}).first().waitFor();
 await page.locator('.gs26-summary-stale-note').filter({hasText:'last 898.94 psig, 1 min ago'}).first().waitFor();
 // 2. Fresh: the number.
 chamberRows=rows(Date.now(),412.5,0);
 await dashboard();
 await card().locator('.gs26-card-value').getByText('412.50 psig',{exact:true}).waitFor();
 // 3. Fresh, the station says no sensor: the label, never the pressure.
 chamberRows=rows(Date.now(),898.94,1);
 await dashboard();
 await card().locator('.gs26-card-value').getByText('No sensor',{exact:true}).waitFor();
 assert(!/898\.94/.test(await card().locator('.gs26-card-value').innerText()));
 await page.screenshot({path:process.env.GS_SENSOR_CARD_SCREENSHOT||'/tmp/sensor-card-stale-browser.png',fullPage:true});
 assert.deepEqual(errors,[]);await context.close();console.log('PASS actual Wasm: a stale chamber card and Data readout show No data with the last value as a note; a station no-sensor status shows No sensor');
}finally{await browser.close();await new Promise(r=>server.close(r));}`;
try { await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64')); } catch(e) { console.error(e.name+': '+e.message);process.exitCode=1; }
