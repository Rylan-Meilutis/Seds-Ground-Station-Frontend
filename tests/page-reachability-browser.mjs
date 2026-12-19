// Every enabled page is listed directly in the sidebar and in the tab menu (no
// More section). The pages the More menu had switched off by default (System
// overview, Replay, Motor & flight, Data Export, Sequence history, Raw
// streams, Detailed Info, Network Topology) are on again, open from the
// sidebar and the phone tab menu, and are in Settings → Layout's page list.
// A file opens in the read-only player. Data Export downloads the same archived
// CSV from a synthetic recording catalogue through the phone tab menu. A layout saved
// by a build with the More menu (top-bar list, off-by-default pages,
// version) shows every page it did not hide. Demo mode at /preview of the
// web bundle; no station.
import {reachabilityFixture} from './r1-portable-fixtures.mjs';
import {chooseRecording} from './lib/choose-recording.mjs';
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import {fileURLToPath,pathToFileURL} from 'node:url';
const {chromium}=await import(process.env.PLAYWRIGHT_MODULE||'playwright');
const {openLayoutEditor,layoutEditor,closeLayoutEditor,closeSettings}=await import(pathToFileURL(path.resolve('tests/layout-editor-helpers.mjs')).href);
const fixture=name=>fileURLToPath(new URL(`./fixtures/backend-contract/${name}`,import.meta.url));
const base=(process.env.GS_PREVIEW_URL||'http://127.0.0.1:19096').replace(/\/$/,'');
const pages={'System overview':'live-diagrams','Replay':'replay','Motor & flight':'flight-review','Data Export':'data-export','Sequence history':'sequence-history','Raw streams':'raw-streams','Detailed Info':'detailed','Network Topology':'network-topology'};
async function shown(page,id) {
 const pane=page.locator(`[data-workspace-pane="primary"][data-workspace-tab="${id}"]`);
 await pane.waitFor({timeout:30000});
 if(id==='replay'){
  await pane.locator('[data-replay-workspace] [data-replay-picker]').getByRole('heading',{name:'Saved recordings',exact:true}).waitFor();
  assert.equal(await pane.locator('[data-r1-scrubber]').count(),0,'the landing page has no selected recording');
 }
}
const pagesKey='gs26_dashboard_customization_v1_local_station___this_device';
const browser=await chromium.launch({headless:true,executablePath:process.env.CHROME_BINARY});
const errors=[];
// A detached file has no dashboard tab menu. Exercise the actual download UI
// in a fresh viewer session. Only the preview server supplies static assets.
async function downloadRecording(manifest,expected) {
 const origin=new URL(base).origin;
 const context=await browser.newContext({viewport:{width:390,height:844},isMobile:true,hasTouch:true,acceptDownloads:true,serviceWorkers:'block'});
 const recording=manifest.source.recording;
 const entry=manifest.entries.find(row=>row.path==='data/telemetry.csv');
 assert.equal(entry.route,'/api/recordings/'+encodeURIComponent(recording)+'/csv');
 const load=name=>JSON.parse(fs.readFileSync(fixture(name),'utf8'));
 const session={username:'Archive reader',authenticated:true,anonymous:false,roles:[],
  permissions:{view_data:true,send_commands:false},can_view_calibration:false,can_edit_calibration:false,
  operating_mode:load('auth/session-operator.json').operating_mode};
 const replies=new Map([
  ['/api/auth/session',session],['/api/station-modes',load('station-modes/snapshot.json')],
  ['/api/station/settings/access',load('settings-access/viewer.json')],
  // The station advertises data; the app adds Data Export to its page list.
  ['/api/layout',{version:1,main_tabs:['state','data'],connection_tab:{sections:[]},actions_tab:{actions:[]},state_tab:{states:[]},data_tab:{tabs:[]}}],
  ['/api/recordings',[{id:recording,kind:'capture',event_type:'manual',active:false,label:'Archived notebook',bytes:entry.bytes}]],
  ['/api/recordings/store',{groups:[]}],['/api/burn_reports',{reports:[]}],
 ]);
 const violations=[],reads=[];
 let timer;
 try {
  await context.addInitScript(({session,origin})=>{
   if(location.origin!==origin)return;
   // Loopback stays reachable inside the browser's isolated network namespace.
   Object.defineProperty(navigator,'onLine',{configurable:true,get:()=>true});
   localStorage.setItem('navigation-style','tabs');
   localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),
    session:{token:'synthetic-csv-reader',session,remember_me:true}}]}));
  },{origin,session});
  const sockets=new Set();
  await context.routeWebSocket('**/*',s=>{
   const url=new URL(s.url());
   if(url.origin===origin.replace(/^http/,'ws')&&url.pathname==='/_dioxus'){s.close();return;}
   if(url.origin!==origin.replace(/^http/,'ws')||url.pathname!=='/ws'){violations.push('unexpected socket');s.close();return;}
   sockets.add(s);s.onClose(()=>sockets.delete(s));
   s.onMessage(message=>{if(!['ping','pong'].includes(String(message).toLowerCase()))violations.push('unexpected outbound socket message');});
  });
  timer=setInterval(()=>{for(const s of sockets)s.send(JSON.stringify({ty:'NetworkTime',data:{timestamp_ms:manifest.time_range.start_ms}}));},400);
  await context.route('**/*',async route=>{
   const req=route.request(),url=new URL(req.url()),p=url.pathname;
   if(url.origin!==origin){violations.push('foreign origin');return route.abort();}
   if(p==='/api/i18n/translate'&&req.method()==='POST'){
    const {texts,target_lang}=req.postDataJSON();
    return route.fulfill({json:{lang:target_lang,translations:Object.fromEntries(texts.map(t=>[t,t]))}});
   }
   if(!['GET','HEAD'].includes(req.method())){violations.push(req.method()+' '+p);return route.abort();}
   if(p==='/dashboard')return route.fulfill({response:await route.fetch({url:base+'/preview'})});
   if(!p.startsWith('/api/'))return route.continue();
   if(p.endsWith('/csv')){reads.push(p);return p===entry.route?route.fulfill({body:expected,contentType:'text/csv'}):route.fulfill({status:404});}
   return route.fulfill({json:replies.get(p)??[]});
  });
  const p=await context.newPage();p.on('pageerror',e=>errors.push(e.message));
  await p.goto(origin+'/dashboard');
  await p.locator('[data-workspace-pane="primary"]').waitFor();
  await p.getByRole('button',{name:/Choose tab/}).click();
  await p.locator('#dashboard-tab-picker').getByRole('button',{name:'Data Export',exact:true}).click();await shown(p,'data-export');
  await chooseRecording(p,p.getByRole('button',{name:'Recording to download'}),recording);
  const [download]=await Promise.all([p.waitForEvent('download',{timeout:30000}),p.getByRole('button',{name:'Download full recording CSV'}).click()]);
  const downloaded=fs.readFileSync(await download.path());
  assert.deepEqual(reads,[entry.route]);assert.deepEqual(violations,[]);
  assert.equal(download.suggestedFilename(),recording.slice(0,-3)+'.csv');
  assert(downloaded.equals(expected),'the selected recording downloads byte for byte');
  assert.equal(createHash('sha256').update(downloaded).digest('hex'),entry.sha256,'download matches the archive manifest');
 } finally {clearInterval(timer);await context.close();}
}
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
 assert.equal(await nav.locator('a[aria-label="3D replay"]').count(),0,'one Replay sidebar entry');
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
 assert.equal(await layoutEditor(page).getByRole('button',{name:'Remove 3D replay',exact:true}).count(),0,'the former Replay name has no second page');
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
 assert.equal(labels.filter(name=>name==='Replay').length,1);
 assert(!labels.includes('3D replay'),'no retired page in the phone menu');
 const box=await p.locator('#dashboard-tab-picker-panel').boundingBox();
 assert(box.x>=0&&box.x+box.width<=391,'tab menu fits the phone');
 await picker.getByRole('button',{name:'System overview',exact:true}).click();
 await p.locator('#gs26-pid-panel').waitFor({timeout:30000});
 for(const [label,id] of Object.entries(pages)){
  await p.getByRole('button',{name:/Choose tab/}).click();
  await p.locator('#dashboard-tab-picker').getByRole('button',{name:label,exact:true}).click();await shown(p,id);
 }
 // A file selected from the demo opens directly in its own paused workspace.
 const {file: bundle, manifest, csv}=reachabilityFixture();
 await p.getByLabel('Open replay file').setInputFiles(bundle);
 const file=p.locator('[data-replay-workspace][data-replay-source="file"]');
 await file.getByText('Replay · Read only',{exact:true}).waitFor();
 assert.equal(await file.getAttribute('data-recording'),manifest.source.recording);
 assert.equal(await file.getAttribute('data-playing'),'false');
 assert.equal(await file.getByRole('slider',{name:'Recording time'}).inputValue(),String(manifest.time_range.start_ms));
 assert.equal(await p.getByRole('button',{name:/Choose tab/}).count(),0,'the detached player owns the screen');
 await file.getByRole('button',{name:'Close replay'}).click();
 await p.getByText('Demo mode — no station connected',{exact:true}).waitFor();
 await phone.close();
 await downloadRecording(manifest,csv);
 assert.deepEqual(errors,[]);
 console.log('PASS direct page navigation and layout list, read-only file playback, and the archived CSV downloaded from the phone tab menu');
} finally {await browser.close();}
