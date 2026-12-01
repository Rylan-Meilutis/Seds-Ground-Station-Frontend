// The System overview follows the station's diagrams: the actual web bundle
// against a synthetic station (loopback only, no commands).
//  1. The station serves layout A; the overview draws A.
//  2. The station switches to B without a new version: the open overview keeps
//     A (nothing re-reads it on its own), and the Tools menu's Reload starts
//     the app over like a page reload: the overview draws B.
//  3. The station switches to C and reports a new diagrams version
//     (GET /api/definitions/version): the open overview rebuilds with C
//     without a reload. A new version with the same content rebuilds nothing:
//     the SVG built once stays and only values update.
//
//   GS_UI_BUNDLE=target/dx/groundstation_frontend/release/web/public node tests/overview-reload-browser.mjs
import assert from 'node:assert/strict';
import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';
const {chromium}=await import(process.env.PLAYWRIGHT_MODULE||'playwright');
const root=path.resolve(process.env.GS_UI_BUNDLE||'target/dx/groundstation_frontend/release/web/public');
if(!fs.existsSync(path.join(root,'index.html'))){console.log('SKIP: no web bundle at '+root);process.exit(77);}
const example=name=>JSON.parse(fs.readFileSync(`docs/api-examples/${name}.json`,'utf8'));
const session={...example('auth-session.anonymous'),authenticated:true,anonymous:false,username:'ui-test',roles:['admin'],permissions:{view_data:true,send_commands:true}};
const layout=example('layout.full');
const bundled=JSON.parse(fs.readFileSync('src/telemetry_dashboard/live_diagrams/topologies/flight.json','utf8'));
const topology=title=>({...bundled,title});
let served=topology('Layout A'),version='0000000000000001';
const hits={diagrams:0,version:0};
const server=http.createServer((req,res)=>{
 const pathname=new URL(req.url,'http://localhost').pathname;
 if(req.method!=='GET'){res.statusCode=405;res.end();return;}
 if(pathname==='/api/diagrams'){hits.diagrams++;res.setHeader('Content-Type','application/json');res.end(JSON.stringify({diagrams:[served],errors:[]}));return;}
 if(pathname==='/api/definitions/version'){hits.version++;res.setHeader('Content-Type','application/json');res.setHeader('Cache-Control','no-store');res.end(JSON.stringify({layout:'00000000000000aa',diagrams:version}));return;}
 if(pathname.startsWith('/api/')){
  res.setHeader('Content-Type','application/json');
  const data=pathname==='/api/auth/session'?session:pathname==='/api/layout'?layout:pathname==='/api/action_policy'?example('action-policy'):pathname==='/api/vehicle'?{}:[];
  res.end(JSON.stringify(data));return;
 }
 const relative=pathname==='/'||pathname==='/dashboard'?'index.html':pathname.slice(1),file=path.resolve(root,relative);
 if(!file.startsWith(root+path.sep)||!fs.existsSync(file)||!fs.statSync(file).isFile()){res.statusCode=404;res.end();return;}
 const mime={'.html':'text/html','.js':'text/javascript','.wasm':'application/wasm','.css':'text/css','.svg':'image/svg+xml','.png':'image/png'};
 res.setHeader('Content-Type',mime[path.extname(file)]||'application/octet-stream');res.end(fs.readFileSync(file));
});
await new Promise(resolve=>server.listen(0,'127.0.0.1',resolve));
const origin=`http://127.0.0.1:${server.address().port}`;
const browser=await chromium.launch({headless:true,...(process.env.CHROME_BINARY?{executablePath:process.env.CHROME_BINARY}:{})});
try{
 const context=await browser.newContext({viewport:{width:1440,height:900}});
 await context.addInitScript(({session,origin})=>{
  if(!URL.parse)URL.parse=(input,base)=>{try{return new URL(input,base)}catch{return null}};
  localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));
 },{session,origin});
 await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});
 await context.routeWebSocket(url=>url.pathname==='/ws',s=>{s.onMessage(()=>{});s.send(JSON.stringify({ty:'NetworkTime',data:{timestamp_ms:Date.now()}}));});
 const page=await context.newPage();page.setDefaultTimeout(30000);const errors=[];page.on('pageerror',e=>errors.push(e.message));
 const panel=page.locator('#gs26-pid-panel');
 const title=()=>panel.locator('.gs26-pid-title strong').first().innerText();
 async function openOverview(){
  const nav=page.locator('nav[aria-label="Mission navigation"]'),link=nav.locator('a[aria-label="System overview"]').first();
  await link.or(panel).first().waitFor({state:'attached'});
  if(!(await panel.count())){
   if(!(await link.isVisible()))await nav.getByRole('button',{name:/^More/}).first().click();
   await link.click();
  }
  await panel.waitFor();
 }
 // 1. Layout A.
 await page.goto(origin+'/dashboard');
 await openOverview();
 await page.waitForFunction(()=>document.querySelector('#gs26-pid-panel .gs26-pid-title strong')?.textContent==='Layout A');
 // Let the version poll report, so the overview knows the version it shows.
 while(hits.version<1)await page.waitForTimeout(100);
 // 2. B without a new version: the open overview keeps A until Reload.
 served=topology('Layout B');
 await page.waitForTimeout(2500);
 assert.equal(await title(),'Layout A','an unchanged version re-reads nothing');
 await page.evaluate(()=>{window.__beforeReload=1;});
 const navigated=page.waitForEvent('framenavigated',{predicate:frame=>frame===page.mainFrame()});
 const tools=page.locator('details.gs26-utility-menu');
 await tools.locator('summary').click();
 await tools.getByRole('button',{name:'Reload',exact:true}).click();
 await navigated;
 await openOverview();
 await page.waitForFunction(()=>document.querySelector('#gs26-pid-panel .gs26-pid-title strong')?.textContent==='Layout B');
 assert.equal(await page.evaluate(()=>window.__beforeReload),undefined,'Reload started the page over');
 // 3. Without a reload: the same content under a new version keeps the SVG
 // built once; new content under a new version rebuilds it.
 const fetchesBefore=hits.diagrams;
 await panel.evaluate(el=>{window.__kept=el.querySelector('svg.gs26-pid');window.__sameDocument=1;});
 version='0000000000000002';
 while(hits.diagrams===fetchesBefore)await page.waitForTimeout(200);
 await page.waitForTimeout(1500);
 assert(await panel.evaluate(el=>el.querySelector('svg.gs26-pid')===window.__kept),'the same layout under a new version is not rebuilt');
 served=topology('Layout C');version='0000000000000003';
 await page.waitForFunction(()=>document.querySelector('#gs26-pid-panel .gs26-pid-title strong')?.textContent==='Layout C',null,{timeout:30000});
 assert(await panel.evaluate(el=>el.querySelector('svg.gs26-pid')!==window.__kept),'the changed layout is built anew');
 assert.equal(await page.evaluate(()=>window.__sameDocument),1,'the station change needed no reload');
 assert.deepEqual(errors,[]);
 console.log('overview reload: A, B after Reload, C from the station version without a reload');
}finally{await browser.close();await new Promise(resolve=>server.close(resolve));}
