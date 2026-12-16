// The offline demo dashboard and the detached, file-backed Replay workspace.
import assert from 'node:assert/strict';
import {expectFile, firstTime, lastTime, notebookBundle, portableFile, replaceFile} from './r1-portable-fixtures.mjs';
const {chromium}=await import(process.env.PLAYWRIGHT_MODULE||'playwright');
const base=(process.env.GS_PREVIEW_URL||'http://127.0.0.1:19096').replace(/\/$/,'');
const browser=await chromium.launch({headless:true,executablePath:process.env.CHROME_BINARY});
const shots=process.env.GS_UI_ARTIFACTS;
try {
 const context=await browser.newContext({acceptDownloads:true,viewport:{width:1280,height:860}});
 const page=await context.newPage();const errors=[],requests=[],ws=[];
 page.on('pageerror',e=>errors.push(e.message));
 // Everything but the page's own bundle (document, scripts, styles, wasm, fonts, images, models).
 page.on('request',r=>{const u=new URL(r.url());if(u.protocol==='blob:'||u.protocol==='data:')return;
  if(['document','script','stylesheet','font','image'].includes(r.resourceType())&&u.origin===new URL(base).origin&&!u.pathname.startsWith('/api'))return;
  if(r.method()==='GET'&&u.origin===new URL(base).origin&&
     (u.pathname==='/wasm/groundstation_frontend_bg.wasm'||(/\.(wasm|js|glb|json)$/.test(u.pathname)&&u.pathname.startsWith('/assets/'))))return;
  requests.push(r.method()+' '+r.url());});
 page.on('websocket',s=>ws.push(s.url()));
 await page.goto(base+'/preview');
 await page.getByText('Demo mode — no station connected',{exact:true}).waitFor();
 const storedPreferences = () => page.evaluate(() => JSON.stringify({...localStorage}));
 const stored = await storedPreferences();
 const nav=page.locator('nav[aria-label="Mission navigation"]');
 const open=async(label,needles=[])=>{await nav.locator(`a[aria-label="${label}"]`).click();
  for(const n of needles)await page.getByText(n).first().waitFor({state:'attached',timeout:20000});
  const text=await page.locator('.gs26-local-dashboard').innerText();
  assert(!/\bNaN\b|undefined/.test(text),label+' renders no NaN/undefined');
  const exit=page.getByTestId('stream-surface-leave');if(await exit.count()&&await exit.first().isVisible())await exit.first().click();};
 // The real dashboard's tabs, populated by the demo station.
 await open('Dashboard',['Fill box battery']);
 await open('Data',['Tank pressure','Fill loadcell']);
 await open('System overview',['Flight: fill system and vehicle on the pad']);
 await open('Connection Status',['Healthy']);
 await open('Checklists',['Pad checks (demo)']);
 await open('Data Export');
 await page.getByRole('button', {name: 'Recording to download', exact: true}).click();
 const recordingPicker = page.getByRole('dialog', {name: 'Choose a recording', exact: true});
 await recordingPicker.getByRole('searchbox', {name: 'Search recordings'}).fill('demo-flight.db');
 const demoRecording = recordingPicker.locator('[data-recording-id="demo-flight.db"]');
 await demoRecording.getByText('Demo flight (this scenario)', {exact: true}).waitFor({state: 'visible'});
 await recordingPicker.getByRole('button', {name: 'Close', exact: true}).click();
 await recordingPicker.waitFor({state: 'hidden'});
 await open('Replay');
 await open('Map');
 // Firmware: read-only, the recorded builds and health; flashing needs a station.
 await open('Firmware Update',['Flashing needs a station','Build demo-1.0','76 health reports']);
 // Live-only panels say so in one sentence instead of an HTTP error.
 await open('Mission Live',['Live cameras need a Ground Station.']);
 assert(!/Export request failed|HTTP 404/.test(await page.locator('.gs26-local-dashboard').innerText()),'no HTTP errors on live-only panels');
 // The clock runs: playback moves the station on by itself.
 const before=await page.getByTestId('preview-state').innerText();
 await page.getByLabel('Speed').selectOption('50');
 await page.waitForFunction(b=>document.querySelector('[data-testid=preview-state]').innerText!==b,before,{timeout:30000});
 // Commands go to the local station, which acknowledges them; nothing is sent.
 await open('Actions');await page.getByRole('button',{name:/^Vent/}).first().click();
 await page.getByText(/acknowledged\. Nothing was sent; no station is connected\./).first().waitFor();
 for(const width of [390,1280]){await page.setViewportSize({width,height:844});await page.waitForTimeout(400);
  assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),'no page overflow '+width);
  if(shots)await page.screenshot({path:`${shots}/local-station-demo-${width}.png`});}
 await page.setViewportSize({width:1280,height:860});
 // A fresh popup, so its 5 s auto-dismiss is pending when the replay below
 // replaces this dashboard.
 await page.waitForTimeout(5500);
 await page.getByRole('button',{name:/^Vent/}).first().click();
 await page.getByText(/acknowledged\. Nothing was sent; no station is connected\./).first().waitFor();
 const popupShownAt=Date.now();
 // Opening a saved file releases the demo and its outstanding popup.
 await page.getByLabel('Open replay file').setInputFiles(notebookBundle('Notebook archive'));
 const cursor = await expectFile(page, 'Notebook archive');
 assert(Date.now()-popupShownAt<5000,'the demo popup was pending when replaced');
 await page.waitForTimeout(6000);
 assert.deepEqual(errors, [], 'unmounting the demo retires delayed UI updates');
 assert.equal(await storedPreferences(), stored, 'demo teardown leaves browser storage intact during file playback');
 assert.equal(await cursor.inputValue(), String(firstTime), 'the file opens paused');
 await cursor.press('End');
 await page.waitForFunction(end => document.querySelector('[data-r1-scrubber]')?.value === String(end), lastTime);
 for (const width of [390,1280]) {
  await page.setViewportSize({width,height:844});
  assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),'file fits '+width);
  if(shots)await page.screenshot({path:`${shots}/local-station-replay-${width}.png`});
 }
 await replaceFile(page, portableFile('Second notebook'));
 await expectFile(page, 'Second notebook');
 assert.equal(await page.getByText('Notebook archive',{exact:true}).count(),0);
 if(shots)await page.screenshot({path:`${shots}/local-station-replay-file.png`});
 await page.locator('[data-replay-close]').click();
 await page.getByText('Demo mode — no station connected',{exact:true}).waitFor();
 await open('Dashboard');
 assert.equal(await storedPreferences(),stored,'demo and replays do not change stored preferences');
 assert.deepEqual(requests,[],'no network requests');assert.deepEqual(ws.filter(u=>new URL(u).pathname!=='/_dioxus'),[],'no WebSocket');
 assert.deepEqual(errors,[]);
 console.log('PASS: demo dashboard, file handoff, paused cursor, file replacement and return to demo at two widths with zero network and unchanged storage');
} catch(e) {if(shots)await (await browser.contexts()[0].pages())[0].screenshot({path:`${shots}/failure.png`}).catch(()=>{});throw e;} finally {await browser.close();}
