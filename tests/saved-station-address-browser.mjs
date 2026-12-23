// The real web bundle with a saved station address (gs_base_url): the dashboard
// checks the session once and stays mounted, also in a second tab of the same
// browser opened after the first one saved it. Before the fix the dashboard's
// re-save of the address on mount (same value) restarted the session check,
// which unmounted the dashboard: "Checking session..." forever and hundreds
// of session requests a second. Every native launch has a saved address.
// Build with `dx build --platform web`, then run with Node and Playwright.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';
const {chromium}=await import(process.env.PLAYWRIGHT_MODULE||'playwright');
const root=path.resolve(process.env.GS_UI_BUNDLE||'target/dx/groundstation_frontend/debug/web/public');
const example=name=>JSON.parse(fs.readFileSync(`docs/api-examples/${name}.json`,'utf8'));
const session={...example('auth-session.anonymous'),authenticated:true,anonymous:false,username:'ui-test',roles:['stream_master'],permissions:{view_data:true,send_commands:true}};
const server=http.createServer((req,res)=>{
 const pathname=new URL(req.url,'http://localhost').pathname;
 if(pathname.startsWith('/api/')){
  res.setHeader('Content-Type','application/json');
  res.end(JSON.stringify(pathname==='/api/auth/session'?session:pathname==='/api/layout'?example('layout.full'):pathname==='/api/vehicle'?{}:[]));
  return;
 }
 const file=path.resolve(root,pathname==='/'||pathname==='/dashboard'?'index.html':pathname.slice(1));
 if(!file.startsWith(root+path.sep)||!fs.existsSync(file)||!fs.statSync(file).isFile()){res.statusCode=404;res.end();return;}
 res.setHeader('Content-Type',{'.html':'text/html','.js':'text/javascript','.wasm':'application/wasm','.css':'text/css','.svg':'image/svg+xml','.png':'image/png'}[path.extname(file)]||'application/octet-stream');
 res.end(fs.readFileSync(file));
});
await new Promise(resolve=>server.listen(0,'127.0.0.1',resolve));
const origin=`http://127.0.0.1:${server.address().port}`;
const browser=await chromium.launch({headless:true,executablePath:process.env.CHROME_BINARY});
const results=[];
try{
 const context=async({saved})=>{
  const ctx=await browser.newContext({viewport:{width:1280,height:900}});
  await ctx.addInitScript(({session,origin,saved})=>{
   if(!URL.parse)URL.parse=(input,base)=>{try{return new URL(input,base);}catch{return null;}};
   localStorage.setItem('navigation-style','tabs');
   localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));
   if(saved)localStorage.setItem('gs_base_url',origin);
  },{session,origin,saved});
  await ctx.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});
  await ctx.routeWebSocket(url=>url.pathname==='/ws',()=>{});
  return ctx;
 };
 // Opens the dashboard; it must mount, stay mounted and read the session once.
 const open=async(ctx,label)=>{
  const page=await ctx.newPage(),errors=[];let reads=0;
  page.on('pageerror',error=>errors.push(error.message));
  page.on('request',request=>{if(new URL(request.url()).pathname==='/api/auth/session')reads++;});
  await page.goto(origin+'/dashboard');
  await page.locator('.gs26-status-value').waitFor({timeout:20000}).catch(async error=>{
   throw new Error(`${label}: the dashboard never mounted (${reads} session reads): ${(await page.locator('body').innerText()).slice(0,80)}`,{cause:error});
  });
  await page.waitForTimeout(3000);
  assert.equal(await page.getByText('Checking session...',{exact:true}).count(),0,`${label}: stays mounted`);
  assert.equal(await page.locator('.gs26-status-value').count()>0,true,`${label}: dashboard still shown`);
  assert.equal(reads,1,`${label}: one session read, not a restart on every mount`);
  assert.deepEqual(errors,[],label);
  results.push(`${label}: mounted, ${reads} session read`);
  return page;
 };
 {
  // The original failure: a first tab saves the address, a second tab opens.
  const ctx=await context({saved:false});
  const first=await open(ctx,'first tab, no saved address');
  await first.evaluate(()=>localStorage.setItem('gs_base_url',location.origin));
  await open(ctx,'second tab after the first saved the address');
  await ctx.close();
 }
 {
  // A launch with the address already saved, then another tab.
  const ctx=await context({saved:true});
  await open(ctx,'first tab, address saved');
  await open(ctx,'second tab, address saved');
  await ctx.close();
 }
 console.log('PASS: saved station address: '+results.join('; '));
}finally{await browser.close();await new Promise(resolve=>server.close(resolve));}
