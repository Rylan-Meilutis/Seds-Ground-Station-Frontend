// Actual Wasm against the isolated navigation fixture; no station, radio or command.
// Settings > Client > Data > Data Display Filters changes what is displayed, live:
// * the station's filter (layout) applies with no choice saved on this device;
// * a group's filter chosen here wins over it, on the Data tab readout and the
//   dashboard card, at once and from the data already received (no new rows,
//   no reload), and a changed parameter applies the same way;
// * back to "Groundstation default" restores the station's filter.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
const source=fs.readFileSync('tests/navigation-checklists.mjs','utf8'),boundary=source.indexOf('try {\n const context=');
if(boundary<0)throw Error('Navigation fixture boundary changed');
let fixture=source.slice(0,boundary).replace("process.env.PLAYWRIGHT_MODULE || 'playwright'",JSON.stringify(process.env.PLAYWRIGHT_MODULE?pathToFileURL(path.resolve(process.env.PLAYWRIGHT_MODULE)).href:import.meta.resolve('playwright')));
fixture+=`try {
 // Chamber pressure: the station low-passes it at 8 Hz (a sparse stream reads its values).
 dashboardLayout.data_tab.tabs=[
  {id:'COMBUSTION_CHAMBER_PRESSURE',label:'Chamber',channels:['Chamber pressure'],chart:{enabled:true},display_filter:{enabled:true,kind:'low_pass',cutoff_hz:8}},
  {id:'OX_TANK_PRESSURE',label:'Ox tank',channels:['Tank pressure'],chart:{enabled:true}}
 ];
 const context=await browser.newContext({viewport:{width:1440,height:1000}});
 await context.addInitScript(({session,origin})=>{if(sessionStorage.getItem('gs-test-seeded'))return;sessionStorage.setItem('gs-test-seeded','1');localStorage.setItem('navigation-style','sidebar');localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));},{session,origin});
 let socket;const commands=[],errors=[];
 await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});
 await context.routeWebSocket(url=>url.pathname==='/ws',s=>{socket=s;s.onMessage(data=>commands.push(data));});
 const page=await context.newPage();page.on('pageerror',e=>errors.push(e.message));await page.goto(origin+'/dashboard');
 while(!socket)await page.waitForTimeout(20);
 const send=value=>{const now=Date.now();socket.send(JSON.stringify({ty:'TelemetryBatch',data:[{data_type:'COMBUSTION_CHAMBER_PRESSURE',sender_id:'DAQ',values:[value],timestamp_ms:now,received_timestamp_ms:now}]}));};
 // The link stays live (another source, every 200 ms): a silent link reconnects and reloads past data.
 const keepAlive=globalThis.keepAlive=setInterval(()=>{const now=Date.now();socket.send(JSON.stringify({ty:'TelemetryBatch',data:[{data_type:'OX_TANK_PRESSURE',sender_id:'VB',values:[1],timestamp_ms:now,received_timestamp_ms:now}]}));},200);keepAlive.unref?.();
 const card=page.locator('.gs26-dashboard-card').filter({has:page.getByText('Chamber pressure',{exact:true})}).first();
 const cardShows=async value=>{await page.waitForFunction(([v])=>[...document.querySelectorAll('.gs26-dashboard-card')].some(c=>c.textContent.includes('Chamber pressure')&&Math.abs(parseFloat(c.querySelector('.gs26-card-value')?.textContent)-v)<0.06),[value],{timeout:10000});};
 // The Data tab readout (4 decimals), within 0.001 of value: a low-pass over samples
 // a few hundred ms apart reads them to about 1e-4.
 const readoutShows=value=>page.waitForFunction(([v])=>[...document.querySelectorAll('*')].some(e=>e.childElementCount===0&&/^\\d+\\.\\d{4}$/.test(e.textContent.trim())&&Math.abs(parseFloat(e.textContent)-v)<0.001&&!e.closest('.gs26-settings,.gs26-dashboard-card')),[value],{timeout:10000});
 const telemetry=async()=>{await page.getByRole('link',{name:'Telemetry',exact:true}).click();await page.getByRole('button',{name:'Chamber',exact:true}).click();};
 const settings=async()=>{await page.getByRole('link',{name:'Settings',exact:true}).click();await page.locator('[data-settings-scope=client],'+'[data-settings-tab=data]').first().waitFor();if(await page.locator('[data-settings-scope=client]').count())await page.locator('[data-settings-scope=client]').click();await page.locator('[data-settings-tab=data]').click();await page.locator('[data-filter-group="COMBUSTION_CHAMBER_PRESSURE"]').waitFor();};
 const close=()=>page.getByRole('button',{name:'Close',exact:true}).first().click();
 const group=page.locator('[data-filter-group="COMBUSTION_CHAMBER_PRESSURE"]'),select=group.locator('select');

 // Station default: two samples 10 then 20, the readout and the card follow them.
 await telemetry();
 send(10);await readoutShows(10);
 await page.waitForTimeout(300);
 send(20);await readoutShows(20);
 await page.getByRole('link',{name:'Dashboard',exact:true}).click();await card.waitFor();await cardShows(20);

 // This device: Deadband 50. The last sample (20) is within 50 of the first (10),
 // so the display holds 10 -- from the data already received, without new rows.
 await settings();
 assert.equal(await select.inputValue(),'station');
 assert.match(await group.locator('[data-filter-default]').innerText(),/Low-pass/);
 await select.selectOption('deadband');
 const band=group.getByLabel('Deadband',{exact:true});await band.waitFor();
 await band.fill('50');await band.press('Enter');
 assert.equal(await page.evaluate(()=>localStorage.getItem('gs26_data_filter_param::COMBUSTION_CHAMBER_PRESSURE::deadband')),'50');
 await close();
 await cardShows(10);
 await telemetry();await readoutShows(10);
 // New rows go through it too: 30 is within 50 of 10.
 send(30);await page.waitForTimeout(400);await readoutShows(10);
 // A changed parameter applies at once: within 5, 30 shows.
 await settings();await group.getByLabel('Deadband',{exact:true}).fill('5');await group.getByLabel('Deadband',{exact:true}).press('Enter');await close();
 await readoutShows(30);
 // Back to the station's filter: the latest sample, as received.
 await settings();await select.selectOption('station');
 await group.locator('[data-filter-station-params]').waitFor();
 assert.equal(await page.evaluate(()=>localStorage.getItem('gs26_data_filter::COMBUSTION_CHAMBER_PRESSURE')),null);
 await close();await readoutShows(30);
 await page.getByRole('link',{name:'Dashboard',exact:true}).click();await cardShows(30);

 // Raw chosen here: the station's low-pass is off; a quick step shows unsmoothed.
 await settings();await select.selectOption('raw');await close();
 await telemetry();
 send(40);await page.waitForTimeout(5);send(80);await readoutShows(80);
 assert.deepEqual(commands,[]);assert.deepEqual(errors,[]);await context.close();
 console.log('PASS data display filters: station default applies; a client choice and its parameters apply live to the Data readout and dashboard card; back to the station default');
}finally{clearInterval(globalThis.keepAlive);await browser.close();await new Promise(r=>server.close(r));}`;
try{await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64'));}catch(error){console.error(error.name+': '+error.message);process.exitCode=1;}
