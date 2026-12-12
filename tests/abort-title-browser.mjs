// The Abort progress card in the real web bundle: its title names the boards of the
// station's list, and an empty list never reads as confirmed. Desktop and small phones.
import fs from 'node:fs';
import {auditText} from './lib/text-audit.mjs';
const source=fs.readFileSync(new URL('./valve-toggle-browser.mjs',import.meta.url),'utf8');
const end=source.indexOf('try {\n const commands=');
if(end<0)throw new Error('fixture not found in valve-toggle-browser.mjs');
const body=source.slice(0,end).replaceAll(/^import .*$/gm,'');
const AsyncFunction=(async()=>{}).constructor;
const {default:assert}=await import('node:assert/strict');
const http=(await import('node:http')).default,path=(await import('node:path')).default;
const test=async({server,origin,browser,session})=>{
 const auditFailures=[];
 const shots=process.env.GS_UI_ARTIFACTS;if(shots)fs.mkdirSync(shots,{recursive:true});
 const row=(board,board_label,done)=>({board,board_label,...(done?{stage:'confirmed',acknowledged_ms:400,confirmed_ms:900,confirmed_by:'board_report'}:{stage:'sent'})});
 const cases=[
  ['empty',[],'Abort: no board has confirmed it'],
  ['one row',[row('B1','First Board',true)],'Abort confirmed by: First Board'],
  ['all confirmed',[row('B1','First Board',true),row('B2','Second Board',true),row('B3','',true)],'Abort confirmed by: First Board, Second Board, B3'],
  ['one missing',[row('B1','First Board',true),row('B2','Second Board',false)],'Abort confirmed by: First Board. Waiting for: Second Board'],
  ['none yet',[row('B1','First Board',false),row('B2','Second Board',false)],'Abort: no board has confirmed it. Waiting for: First Board, Second Board'],
  ['not sent',[row('B1','First Board',true),{board:'B2',board_label:'Second Board',stage:'not_sent'}],'Abort confirmed by: First Board. Not sent to: Second Board'],
  ['unknown stage',[{board:'B2',board_label:'Second Board',stage:'something_new'}],'Abort: no board has confirmed it. Unknown: Second Board'],
  ['confirmation sources',[
   {board:'R1',board_label:'Sample',stage:'confirmed',confirmed_ms:1100,confirmed_by:'board_report'},
   {board:'R2',board_label:'Sample',stage:'confirmed',confirmed_ms:1200,confirmed_by:'readback'},
   {board:'R3',board_label:'Third sample',stage:'confirmed',confirmed_ms:1300},
   {board:'R4',board_label:'Fourth sample',stage:'confirmed',confirmed_ms:1400,confirmed_by:'future_source'},
  ],'Abort confirmed by: Sample, Sample, Third sample, Fourth sample'],
  ['long names',[1,2,3,4,5,6,7].map(n=>row('B'+n,n===4?'Averyveryveryverylongboardnamewithoutanyspaceinit':`Board with a longer name ${n}`,n!==7)),/^Abort confirmed by: .*\. Waiting for: Board with a longer name 7$/],
 ];
 try{for(const [name,width,height] of [['desktop',1280,900],['phone',390,844],['small',320,568],['sideways',568,320],['wide',1280,800],['tall',430,932]]){
  const phone=width<768,context=await browser.newContext({viewport:{width,height},hasTouch:phone,isMobile:phone});
  const writes=[];
  await context.route(url=>url.origin===origin && url.pathname.startsWith('/api/'),route=>{
   if(['GET','HEAD','OPTIONS'].includes(route.request().method()))return route.continue();
   writes.push(route.request().method()+' '+new URL(route.request().url()).pathname);
   return route.fulfill({status:405,body:'Read-only fixture'});
  });
  await context.addInitScript(({session,origin})=>{if(!URL.parse)URL.parse=(a,b)=>{try{return new URL(a,b)}catch{return null}};localStorage.setItem('navigation-style','tabs');localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));},{session,origin});
  await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});
  const sockets=new Set();await context.routeWebSocket(url=>url.pathname==='/ws',s=>{sockets.add(s);s.onMessage(message=>{if(JSON.parse(String(message)).cmd!==undefined)writes.push('WebSocket command');});const t=setInterval(()=>s.send('{"ty":"TestBeat"}'),1000);s.onClose(()=>{clearInterval(t);sockets.delete(s);});});
  const page=await context.newPage(),errors=[];page.on('pageerror',e=>errors.push(e.message));
  await page.goto(origin+'/dashboard');await page.getByRole('button',{name:/Choose tab/}).click();await page.locator('#dashboard-tab-picker').getByRole('button',{name:/Errors/}).click();
  for(let i=0;i<300&&!sockets.size;i++)await page.waitForTimeout(50);assert(sockets.size,'connected');
  let version=0;const title=page.locator('[data-abort-title]');
  for(const [label,boards,want] of cases){
   for(const s of sockets)s.send(JSON.stringify({ty:'BoardAbort',data:{version:++version,active_errors:[],required_boards:[],missing_required_state:[],retraction:null,abort_progress:{epoch:version,sent_ms:1700000000000,boards}}}));
   let got;for(let i=0;i<50;i++){got=await title.count()?await title.innerText():null;if(got!==null&&(typeof want==='string'?got===want:want.test(got)))break;await page.waitForTimeout(100);}
   if(typeof want==='string')assert.equal(got,want,`${name}, ${label}`);else assert.match(got,want,`${name}, ${label}`);
   assert.equal(await page.locator('.gs26-abort-progress li').count(),boards.length);
   if(label==='confirmation sources'){
    const lines=await page.locator('.gs26-abort-progress li').allTextContents();
    assert.deepEqual(lines.map(line=>line.trim()),[
     'R1 Confirmed 1.1 s (board report)', 'R2 Confirmed 1.2 s (readback)',
     'R3 Confirmed 1.3 s', 'R4 Confirmed 1.4 s',
    ],`${name}: only the reported source is named`);
   }
   if(/not sent|unknown/.test(label))assert.doesNotMatch(await page.locator('.gs26-abort-progress li').last().innerText(),/Sent,/,`${name}, ${label}: never "Sent"`);
   assert.match(await page.locator('.gs26-abort-progress small').first().innerText(),/^Pressed /,`${name}, ${label}: the time is the press, never "Sent"`);
   assert.equal(await page.getByText('No errors.',{exact:true}).count(),0,`${name}, ${label}: an Abort is not "No errors."`);
   await title.scrollIntoViewIfNeeded();
   const audit=await page.evaluate(auditText,{root:'.gs26-abort-progress'});
   if(audit.error || audit.walls.length || audit.overlaps.length){
    auditFailures.push({viewport:name,state:label,...audit});
   }
   assert(await page.evaluate(()=>{const card=document.querySelector('.gs26-abort-progress'),r=card.getBoundingClientRect();return r.left>=0&&r.right<=innerWidth+.5&&card.scrollWidth<=card.clientWidth&&document.documentElement.scrollWidth<=innerWidth;}),`${name}, ${label}: the whole card fits the width`);
   if(shots)await page.screenshot({path:`${shots}/${name}-${label.replaceAll(' ','-')}.png`});
   console.log(`ok   ${name}: ${label}`);
  }
  for(const s of sockets)s.send(JSON.stringify({ty:'BoardAbort',data:{version:++version,active_errors:[],required_boards:[],missing_required_state:[],retraction:null}}));
  await title.waitFor({state:'detached'});assert.deepEqual(errors,[]);assert.deepEqual(writes,[],`${name}: passive observation wrote to the station`);await context.close();
 }
 console.log('All receipt states and read-only checks passed.');
 for(const finding of auditFailures)console.error('Text audit:',JSON.stringify(finding));
 assert.deepEqual(auditFailures,[],'All receipt states must pass the text audit.');
 console.log('PASS abort-title');}finally{await browser.close();server.closeAllConnections?.();await new Promise(r=>server.close(r));}
};
await new AsyncFunction('__import','assert','fs','http','path','process','test',body.replaceAll('import(','__import(')+'\nawait test({server,origin,browser,session});')(name=>import(name),assert,fs,http,path,process,test);
