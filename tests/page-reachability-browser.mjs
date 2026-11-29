// Every enabled page is listed directly in the sidebar and in the tab menu (no
// More section). The pages the More menu had switched off by default (System
// overview, 3D replay, Motor & flight, Data Export, Sequence history, Raw
// streams, Detailed Info, Network Topology) are on again, open from the
// sidebar and the phone tab menu, and are in Settings → Layout's page list.
// Data Export runs from the tab menu up to the CSV download (replay bundle). A layout saved
// by a build with the More menu (top-bar list, off-by-default pages,
// version) shows every page it did not hide. Demo mode at /preview of the
// web bundle; no station.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import {fileURLToPath,pathToFileURL} from 'node:url';
const {chromium}=await import(process.env.PLAYWRIGHT_MODULE||'playwright');
const {openLayoutEditor,layoutEditor,closeLayoutEditor,closeSettings}=await import(pathToFileURL(path.resolve('tests/layout-editor-helpers.mjs')).href);
const fixture=name=>fileURLToPath(new URL(`./fixtures/backend-contract/${name}`,import.meta.url));
const base=(process.env.GS_PREVIEW_URL||'http://127.0.0.1:19096').replace(/\/$/,'');
const pages={'System overview':'live-diagrams','3D replay':'vehicle','Motor & flight':'flight-review','Data Export':'data-export','Sequence history':'sequence-history','Raw streams':'raw-streams','Detailed Info':'detailed','Network Topology':'network-topology'};
const shown=(page,id)=>page.locator(`[data-workspace-pane="primary"][data-workspace-tab="${id}"]`).waitFor({timeout:30000});
const pagesKey='gs26_dashboard_customization_v1_local_station___this_device';
const browser=await chromium.launch({headless:true,executablePath:process.env.CHROME_BINARY});
const errors=[];
try {
 // Sidebar on a desktop, with a layout saved while More existed.
 const context=await browser.newContext({viewport:{width:1280,height:860}});
 await context.addInitScript(key=>{if(!localStorage.getItem(key))localStorage.setItem(key,JSON.stringify({order:['state','map'],hidden:['errors'],primary:['state','map'],shown:[],version:1}));localStorage.setItem('navigation-more-open','false');},pagesKey);
 const page=await context.newPage();page.on('pageerror',e=>errors.push(e.message));
 await page.goto(base+'/preview');
 await page.getByText('Demo mode — no station connected',{exact:true}).waitFor();
 const nav=page.locator('nav[aria-label="Mission navigation"]');
 await nav.locator('a[aria-label="Dashboard"]').waitFor();
 assert.equal(await nav.getByRole('button').count(),0,'no More toggle in the sidebar');
 assert.equal(await page.locator('#gs26-navigation-more-list').count(),0);
 for(const label of [...Object.keys(pages),'Checklists','Warnings'])
  assert(await nav.locator(`a[aria-label="${label}"]`).isVisible(),label+' is listed directly');
 assert.equal(await nav.locator('a[aria-label="Errors"]').count(),0,'a page the saved layout hid stays hidden');
 for(const [label,id] of Object.entries(pages)){
  await nav.locator(`a[aria-label="${label}"]`).click();await shown(page,id);
  assert.equal(await nav.locator(`a[aria-label="${label}"]`).getAttribute('aria-current'),'page',label+' is the current page');
 }
 await nav.locator('a[aria-label="System overview"]').click();
 await page.locator('#gs26-pid-panel').waitFor({timeout:30000});
 // Settings → Layout → Arrange pages lists them as placed.
 await openLayoutEditor(page,'pages');
 for(const label of Object.keys(pages))await layoutEditor(page).getByRole('button',{name:`Remove ${label}`,exact:true}).waitFor();
 assert.equal(await layoutEditor(page).getByText(/^More$/).count(),0,'no More slot in the page editor');
 await closeLayoutEditor(page);await closeSettings(page);
 await context.close();

 // Tab menu on a phone: a flat list of every page, System overview included.
 const phone=await browser.newContext({viewport:{width:390,height:844},isMobile:true,hasTouch:true,acceptDownloads:true});
 await phone.addInitScript(()=>localStorage.setItem('navigation-style','tabs'));
 const p=await phone.newPage();p.on('pageerror',e=>errors.push(e.message));
 await p.goto(base+'/preview');
 await p.getByText('Demo mode — no station connected',{exact:true}).waitFor();
 await p.getByRole('button',{name:/Choose tab/}).click();
 const picker=p.locator('#dashboard-tab-picker');await picker.waitFor();
 assert.equal(await p.locator('#dashboard-tab-picker-panel h3').count(),0,'no More heading in the tab menu');
 const labels=(await picker.getByRole('button').allInnerTexts()).map(t=>t.trim());
 assert(labels.length>8,'every page is in the tab menu: '+labels.join(', '));
 for(const label of Object.keys(pages))assert(labels.includes(label),label+' is in the tab menu');
 const box=await p.locator('#dashboard-tab-picker-panel').boundingBox();
 assert(box.x>=0&&box.x+box.width<=391,'tab menu fits the phone');
 await picker.getByRole('button',{name:'System overview',exact:true}).click();
 await p.locator('#gs26-pid-panel').waitFor({timeout:30000});
 for(const [label,id] of Object.entries(pages)){
  await p.getByRole('button',{name:/Choose tab/}).click();
  await p.locator('#dashboard-tab-picker').getByRole('button',{name:label,exact:true}).click();await shown(p,id);
 }
 // Data Export from the tab menu with a replay bundle open (the station
 // answered from the file): pick its recording and download the CSV.
 await p.getByLabel('Open replay file').setInputFiles(fixture('replay-bundle/flight.gsreplay'));
 await p.getByText('Replay: flight.gsreplay',{exact:true}).waitFor();
 const recording=JSON.parse(fs.readFileSync(fixture('replay-bundle/flight.manifest.json'),'utf8')).source.recording;
 await p.getByRole('button',{name:/Choose tab/}).click();
 await p.locator('#dashboard-tab-picker').getByRole('button',{name:'Data Export',exact:true}).click();await shown(p,'data-export');
 const select=p.locator(`select:has(option[value="${recording}"])`).first();
 await select.waitFor({state:'attached',timeout:20000});await select.selectOption(recording);
 const [download]=await Promise.all([p.waitForEvent('download',{timeout:30000}),p.getByRole('button',{name:'Download full recording CSV'}).click()]);
 assert(fs.readFileSync(await download.path()).equals(fs.readFileSync(fixture('replay-bundle/flight.csv'))),'the recording CSV downloads');
 await phone.close();
 assert.deepEqual(errors,[]);
 console.log('PASS pages listed directly in the sidebar and tab menu; System overview, 3D replay, Motor & flight, Data Export, Sequence history, Raw streams, Detailed Info and Network Topology open from both and are in Settings → Layout; Data Export downloads a replay bundle CSV from the tab menu');
} finally {await browser.close();}
