// Real Wasm: status routes a station pushes over /ws are not polled, a pushed
// change reaches the UI at once, and an older station (no ResourceSnapshot)
// is still polled. Synthetic station only.
import fs from 'node:fs';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
const source=fs.readFileSync('tests/operation-workflow.mjs','utf8');
const boundary=source.indexOf('\ntry {\n const context=');
if(boundary<0)throw Error('Operation fixture boundary changed');
const module=process.env.PLAYWRIGHT_MODULE?pathToFileURL(path.resolve(process.env.PLAYWRIGHT_MODULE)).href:import.meta.resolve('playwright');
let fixture=source.slice(0,boundary).replace("process.env.PLAYWRIGHT_MODULE || 'playwright'",JSON.stringify(module));
// Count every HTTP GET by path.
fixture=fixture.replace("const server=http.createServer(async(req,res)=>{\n  const pathname=new URL(req.url,'http://localhost').pathname;",
 "const httpGets=new Map();\nconst server=http.createServer(async(req,res)=>{\n  const pathname=new URL(req.url,'http://localhost').pathname;\n  if(req.method==='GET')httpGets.set(pathname,(httpGets.get(pathname)||0)+1);");
if(!fixture.includes('httpGets.set('))throw Error('Operation fixture server changed');
fixture+=`
const PUSHED=['/api/gse/status','/api/station_mode'];
const gse=()=>({...gseStatus,sequence_progress:{version:1,backend_instance:'1'.repeat(32),reset_epoch:'2'.repeat(16),cancel_api_version:1,active:[],terminal:[],reporting_error:null}});
const item=(path,body)=>({path,status:200,body});
const counts=()=>Object.fromEntries(PUSHED.map(p=>[p,httpGets.get(p)||0]));
async function open(capable){
 const context=await browser.newContext({viewport:{width:1440,height:1100}});
 await context.addInitScript(({session,origin})=>{
  if(!URL.parse)URL.parse=(input,base)=>{try{return new URL(input,base)}catch{return null}};
  localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));
 },{session,origin});
 const sockets=new Set();
 await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});
 await context.routeWebSocket(url=>url.pathname==='/ws',socket=>{
  sockets.add(socket);socket.onClose(()=>sockets.delete(socket));
  if(capable)socket.send(JSON.stringify({ty:'ResourceSnapshot',data:{version:1,paths:PUSHED,resources:[item('/api/gse/status',gse()),item('/api/station_mode',(b=>b&&typeof b.effective_mode==='string'?{...b,mode_profile:JSON.parse(process.getBuiltinModule('node:fs').readFileSync('tests/fixtures/backend-contract/station-modes/snapshot.json','utf8')).modes.find(m=>m.id===b.effective_mode)?.profile??null}:{...b,mode_profile:null})(session.operating_mode||{effective_mode:'normal',synchronized:true}))]}}));
 });
 const page=await context.newPage(),errors=[];page.on('pageerror',error=>errors.push(error.message));
 await page.goto(origin+'/dashboard');await page.getByRole('navigation',{name:'Mission navigation'}).waitFor();
 // Keep the socket alive (the UI reconnects after 15 s of silence).
 const keepAlive=setInterval(()=>{for(const socket of sockets)socket.send(JSON.stringify({ty:'NetworkTime',data:{timestamp_ms:Date.now()}}));},1000);
 return {context,page,sockets,errors,keepAlive};
}
try {
 // A capable station: after the socket's snapshot, nothing pushed is polled.
 {
  const {context,page,sockets,errors,keepAlive}=await open(true);
  try{
   await page.waitForTimeout(2500);
   const before=counts();
   await page.waitForTimeout(6000);
   const after=counts();
   for(const p of PUSHED)assert.equal(after[p]-before[p],0,p+' was polled over HTTP against a station that pushes it: '+JSON.stringify({before,after}));
   // A pushed change reaches the UI without any request.
   const clock=page.locator('.gs26-launch-clock').first();await clock.waitFor();
   assert.equal(await page.locator('.gs26-launch-queued').count(),0);
   const started=Date.now();
   gseStatus.launch_queued=true;
   for(const socket of sockets)socket.send(JSON.stringify({ty:'Resource',data:item('/api/gse/status',gse())}));
   await page.locator('.gs26-launch-queued').first().waitFor({timeout:2000});
   const latency=Date.now()-started;
   gseStatus.launch_queued=false;
   for(const socket of sockets)socket.send(JSON.stringify({ty:'Resource',data:item('/api/gse/status',gse())}));
   await page.locator('.gs26-launch-queued').first().waitFor({state:'detached',timeout:2000});
   assert.deepEqual(counts(),after,'the pushed change caused no HTTP read');
   assert.deepEqual(errors,[]);
   console.log('PASS pushed routes: 0 HTTP GETs in 6 s; pushed GSE status shown in '+latency+' ms');
  }finally{clearInterval(keepAlive);await context.close();}
 }
 // An older station (no snapshot): the same panels still poll.
 {
  const {context,page,errors,keepAlive}=await open(false);
  try{
   await page.waitForTimeout(2500);
   const before=counts();
   await page.waitForTimeout(4000);
   const after=counts();
   assert(after['/api/gse/status']-before['/api/gse/status']>=4,'older station: GSE status is polled: '+JSON.stringify({before,after}));
   assert(after['/api/station_mode']-before['/api/station_mode']>=1,'older station: station mode is polled: '+JSON.stringify({before,after}));
   assert.deepEqual(errors,[]);
   console.log('PASS older station: GSE status and station mode still polled ('+JSON.stringify({before,after})+')');
  }finally{clearInterval(keepAlive);await context.close();}
 }
}finally{await browser.close();await new Promise(r=>server.close(r));}`;
try{await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64'));}catch(error){console.error(error.name+': '+error.message);process.exitCode=1;}
