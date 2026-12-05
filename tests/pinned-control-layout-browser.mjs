// Build with `dx build --platform web`, then run with Node and Playwright.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import http from 'node:http';
import {createHash} from 'node:crypto';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
// Other tests embed this file as a data: module, so load the helpers by path.
const {pinCards}=await import(pathToFileURL(path.resolve('tests/layout-editor-helpers.mjs')).href);
if(!URL.parse)URL.parse=(input,base)=>{try{return new URL(input,base)}catch{return null}};
const {chromium}=await import(process.env.PLAYWRIGHT_MODULE||'playwright');
const root=path.resolve(process.env.GS_UI_BUNDLE || 'target/dx/groundstation_frontend/debug/web/public');
const example=name=>JSON.parse(fs.readFileSync(`docs/api-examples/${name}.json`,'utf8'));
const session={...example('auth-session.anonymous'),authenticated:true,anonymous:false,username:'ui-test',roles:['stream_master'],permissions:{view_data:true,send_commands:true}};
let recentRows=[]; let recentHits=0; let holdRecent=false; let heldResponse; const sockets=new Set(); let cameraOnline=true;
let fillSource='kg50';
const dashboardLayout=example('layout.full');
// The 50 kg loadcell card is a station default only where the layout carries its data type.
dashboardLayout.data_tab.tabs.push({id:'LOADCELL_50_WEIGHT_KG',label:'50 kg loadcell',channels:['Weight'],chart:{enabled:true},chart_groups:[],summary_items:[]});
const actionPolicy=example('action-policy');
actionPolicy.controls=['ToggleAvBayUnderglow','ToggleFlightBuzzer','DeployChutes','ExpandParachutes'].map(cmd=>({cmd,enabled:true,blink:'none',actuated:false}));
dashboardLayout.actions_tab.actions=[['Underglow','ToggleAvBayUnderglow'],['FC Buzzer','ToggleFlightBuzzer'],['Deploy parachute','DeployChutes'],['Expand parachute','ExpandParachutes']].map(([label,cmd])=>({label,cmd,border:'#38bdf8',bg:'#172638',fg:'#fff',group:'Avionics',new_row_before:cmd==='DeployChutes'}));
const commandRequests=[];
for(const id of ['LOADCELL','DAQ']) dashboardLayout.data_tab.tabs.push({id,label:id,channels:[],subtabs:[
  {id:'large',label:'1000 kg',data_type:'KG1000',channels:['Raw'],chart:{enabled:true},chart_groups:[{title:'Fill %',data_type:'LOADCELL_FILL_PERCENT',channels:[0]}],summary_items:[{label:'Fill %',data_type:'LOADCELL_FILL_PERCENT',index:0}]},
  {id:'small',label:'50 kg',data_type:'KG50',channels:['Raw'],chart:{enabled:true},chart_groups:[],summary_items:[]}
]});

const server=http.createServer((req,res)=>{
  const pathname=new URL(req.url,'http://localhost').pathname;
  if(pathname==='/test-camera') {res.setHeader('Content-Type','text/html');res.end('<p>Live camera fixture</p>');return;}
  if(pathname==='/radio'||pathname==='/media') {res.setHeader('Content-Type','text/html');res.end(`<p>Media tool fixture</p><script>window.received=[];setTimeout(()=>addEventListener('message',e=>{if(e.source===parent)received.push(e.data)}),900)</script>`);return;}
  if(pathname==='/api/action_policy'){res.setHeader('Content-Type','application/json');res.end(JSON.stringify(actionPolicy));return;}
  if(pathname==='/api/recent'){recentHits++;res.setHeader('Content-Type','application/json');if(holdRecent){heldResponse=res;return;}res.end(JSON.stringify(recentRows));return;}
  if(pathname==='/api/system/time'){res.setHeader('Content-Type','application/json');res.end(JSON.stringify({utc_ms:Date.now()}));return;}
  if(pathname.startsWith('/api/')){
    res.setHeader('Content-Type','application/json');
    const data=pathname==='/api/auth/session'?session:pathname==='/api/layout'?dashboardLayout:pathname==='/api/fill_targets'?{version:1,fill_source:fillSource,nitrogen:{target_mass_kg:10,target_pressure_psi:100},nitrous:{target_mass_kg:20,target_pressure_psi:200}}:pathname==='/api/live_streams'?{...example('live-streams'),can_manage_stream:session.roles.includes('stream_master'),program_url:'',can_preview_live:session.roles.includes('stream_master'),streams:[{id:'pad-wide',label:'Pad wide',url:'/test-camera?ticket=fixture',online:cameraOnline,kind:'webrtc'}]}:pathname==='/api/vehicle'?{}:[];
    res.end(JSON.stringify(data));return;
  }
  const relative=pathname==='/'||pathname==='/dashboard'?'index.html':pathname.slice(1);
  const file=path.resolve(root,relative);
  if(!file.startsWith(root+path.sep)||!fs.existsSync(file)||!fs.statSync(file).isFile()){res.statusCode=404;res.end();return;}
  const mime={'.html':'text/html','.js':'text/javascript','.wasm':'application/wasm','.css':'text/css','.svg':'image/svg+xml','.png':'image/png'};
  res.setHeader('Content-Type',mime[path.extname(file)]||'application/octet-stream');res.end(fs.readFileSync(file));
});
function send(socket, msg) {
  const body=Buffer.from(JSON.stringify(msg));
  const header=body.length<126?Buffer.from([0x81,body.length]):Buffer.from([0x81,126,body.length>>8,body.length&255]);
  socket.write(Buffer.concat([header,body]));
}
server.on('upgrade',(req,socket)=>{
  if(!req.url.startsWith('/ws?')){socket.destroy();return;}
  const accept=createHash('sha1').update(req.headers['sec-websocket-key']+'258EAFA5-E914-47DA-95CA-C5AB0DC85B11').digest('base64');
  socket.write(`HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: ${accept}\r\n\r\n`);
  sockets.add(socket);socket.on('close',()=>sockets.delete(socket));socket.on('error',()=>sockets.delete(socket));
  socket.on('data',buffer=>{try{let offset=2,length=buffer[1]&127;if(length===126){length=buffer.readUInt16BE(2);offset=4;}if(length===127)return;const mask=buffer.subarray(offset,offset+4);offset+=4;const body=Buffer.from(buffer.subarray(offset,offset+length));for(let i=0;i<body.length;i++)body[i]^=mask[i%4];const msg=JSON.parse(body.toString());if(msg.cmd)commandRequests.push(msg.cmd);}catch{}});
  send(socket,{ty:'ActionPolicy',data:actionPolicy});
  send(socket,{ty:'NetworkTime',data:{timestamp_ms:Date.now()}});
});
const broadcast=msg=>{for(const socket of sockets)send(socket,msg);};
await new Promise(resolve=>server.listen(0,'127.0.0.1',resolve));
const origin=`http://127.0.0.1:${server.address().port}`;

const browser=await chromium.launch({headless:true,executablePath:process.env.CHROME_BINARY});
const measurements=[];
try {
 const context=await browser.newContext({viewport:{width:1280,height:900}});
 await context.addInitScript(({session,origin})=>{localStorage.setItem('navigation-style','tabs');localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));},{session,origin});
 const page=await context.newPage(),errors=[];page.on('pageerror',error=>errors.push(error.message));page.setDefaultTimeout(8000);
 await page.goto(origin);await page.locator('.gs26-dashboard-card').first().waitFor();
 // Pins are chosen in Settings → Layout.
 await pinCards(page,['50 kg loadcell']);
 const strip=page.locator('[aria-label="Pinned telemetry"]'),point=strip.locator(':scope > div').first();await strip.waitFor();
 async function reading(value){const now=Date.now();recentRows=[{data_type:'LOADCELL_50_WEIGHT_KG',sender_id:'DAQ',values:[value],timestamp_ms:now,received_timestamp_ms:now}];broadcast({ty:'TelemetryBatch',data:recentRows});await page.waitForFunction(expected=>{const point=document.querySelector('[aria-label="Pinned telemetry"]>div');return point?.querySelector('.gs26-pinned-number')?.textContent.trim()===expected&&point?.querySelector('.gs26-pinned-unit')?.textContent.trim()==='kg'},value.toFixed(2)).catch(async error=>{console.error('PIN DOM',await point.evaluate(e=>({html:e.outerHTML,title:e.title})));throw error;});await page.waitForTimeout(70);return point.evaluate(element=>{const value=element.querySelector('.gs26-card-value'),unit=element.querySelector('.gs26-pinned-unit'),number=element.querySelector('.gs26-pinned-number');const rect=e=>{const r=e.getBoundingClientRect();return{x:r.x,y:r.y,width:r.width,height:r.height};};return{point:rect(element),value:rect(value),unit:unit?rect(unit):null,number:number?rect(number):null,text:value.textContent,numberText:number?.textContent,unitText:unit?.textContent,tooltip:element.title,gap:getComputedStyle(value).columnGap,scrollWidth:value.scrollWidth,clientWidth:value.clientWidth};});}
 for(const width of [1280,844,390,320]){
  await page.setViewportSize({width,height:900});const rows=[];
  for(const value of [0,20,0,-20,123456.78,-123456.78,0])rows.push(await reading(value));
  measurements.push({kind:'pinned',width,rows});if(process.env.GS_LAYOUT_RESULTS)fs.writeFileSync(process.env.GS_LAYOUT_RESULTS,JSON.stringify({measurements,phase:'pinned'},null,2)+'\n');
  for(const row of rows){
   assert(Math.abs(row.number.width-rows[0].number.width)<0.1,'numeric slot stays fixed through digit/sign changes at '+width);
   assert(Math.abs(row.point.width-rows[0].point.width)<0.1,'pin stays fixed through digit/sign changes at '+width);
   assert(Math.abs(row.unit.x-rows[0].unit.x)<0.1,'unit stays fixed through digit/sign changes at '+width);
  }
  assert(rows.every(row=>row.number&&row.unit&&row.unit.x-row.number.x-row.number.width>=-0.1&&row.unit.x-row.number.x-row.number.width<=6),'number and unit stay contiguous at '+width);
  assert.equal(await strip.locator('.gs26-card-freshness').count(),0,'compact pins never add verbose freshness rows');
  assert(rows.every(row=>row.number.width>0&&row.text.includes('kg')),'full precision and unit remain present');
  const beforeOverflow=rows[0];const large=2**54;const overflow=await reading(large);
  assert.equal(overflow.numberText.trim(),large.toFixed(2),'full finite overflow number keeps originalprecision');assert.equal(overflow.unitText.trim(),'kg','separate unit remains present');assert.equal(overflow.gap,'4px','visual separation is the CSS gap, not a text-space contract');
  assert(overflow.point.width<=width,'huge full-precision value remains contained');
  assert(Math.abs(overflow.number.width-beforeOverflow.number.width)<0.1&&Math.abs(overflow.point.width-beforeOverflow.point.width)<0.1,'overflow retains the same numeric slot and pin width');assert(overflow.unit.x-overflow.number.x-overflow.number.width<=6,'huge value keeps adjacent unit');
  const scroll=await point.locator('.gs26-pinned-number').evaluate(element=>{const box=element.getBoundingClientRect(),text=element.firstChild;const charBox=index=>{const range=document.createRange();range.setStart(text,index);range.setEnd(text,index+1);const r=range.getBoundingClientRect();return{x:r.x,right:r.right};};element.scrollLeft=0;const first=charBox(0);element.scrollLeft=element.scrollWidth;const last=charBox(text.textContent.length-1);const result={clientWidth:element.clientWidth,scrollWidth:element.scrollWidth,firstVisible:first.x>=box.x-.1&&first.right<=box.right+.1,lastVisible:last.x>=box.x-.1&&last.right<=box.right+.1,scrollLeft:element.scrollLeft};element.scrollLeft=0;return result;});
  measurements.push({kind:'true-overflow',width,overflow,scroll});if(process.env.GS_LAYOUT_RESULTS)fs.writeFileSync(process.env.GS_LAYOUT_RESULTS,JSON.stringify({measurements,phase:'overflow'},null,2)+'\n');
  assert(scroll.scrollWidth>scroll.clientWidth&&scroll.firstVisible&&scroll.lastVisible,'overflow number is fully readable through horizontal scroll');
  await reading(0);assert.match(await point.getAttribute('title'),/0 kg; received [0-9]+ ms ago; source .*DAQ/,'full value/source/age remain available without second line');
  assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),'page contains pinned strip at '+width);
 }
 await page.setViewportSize({width:1280,height:900});
 const labels=['50 kg loadcell','1000 kg loadcell','Chamber pressure','Fill level','Fill box battery','Valve board battery','Pilot','Vent'];
 await pinCards(page,labels.slice(1));
 for(const width of[1280,844,390,320]){
  await page.setViewportSize({width,height:900});await page.waitForTimeout(120);
  const sizes=await strip.locator(':scope > div').evaluateAll(nodes=>nodes.map(e=>{const r=e.getBoundingClientRect(),label=e.querySelector('.gs26-card-label').getBoundingClientRect(),value=e.querySelector('.gs26-card-value').getBoundingClientRect();return{text:e.querySelector('.gs26-card-label').textContent,x:r.x,y:r.y,width:r.width,height:r.height,labelRight:label.right,valueX:value.x,valueY:value.y};}));
  assert.deepEqual(sizes.map(e=>e.text),labels,'saved pinned order retained');assert.equal(sizes.length,8,'no pin disappears at '+width);
  assert(sizes.every(e=>e.x>=0&&e.x+e.width<=width+1),'all eight pins contained at '+width);
  assert(Math.max(...sizes.map(e=>e.width))-Math.min(...sizes.map(e=>e.width))>20,'different labels and state text retain their individual layouts');
  assert(sizes.every(e=>e.valueX-e.labelRight<9||e.valueY>e.y+15),'label/value gap stays small at '+width);
  assert(await strip.evaluate(e=>e.scrollWidth<=e.clientWidth+1),'pins wrap without strip scrolling');
  if(width<=390)assert(new Set(sizes.map(e=>Math.round(e.y))).size>1,'mobile pins wrap to rows');
  const pilot=strip.locator(':scope > div').filter({has:page.locator('.gs26-card-label',{hasText:/^Pilot$/})});
  for(const [value,expected]of [[0,'Closed / Off'],[1,'Open / On']]){
   const now=Date.now(),row={data_type:'VALVE_STATE',sender_id:'VB',values:[value,0,0,0,0,0],timestamp_ms:now,received_timestamp_ms:now};broadcast({ty:'TelemetryBatch',data:[row]});
   await pilot.locator('.gs26-pinned-number').filter({hasText:expected}).waitFor();
   const state=await pilot.locator('.gs26-pinned-number').evaluate(e=>({text:e.textContent.trim(),width:e.clientWidth,scrollWidth:e.scrollWidth}));
   assert.equal(state.text,expected,'state label remains complete at '+width);assert(state.scrollWidth<=state.width+1,'state label fits without clipping at '+width);assert.equal(await pilot.locator('.gs26-pinned-unit').count(),0,'state label never acquires a numeric unit');measurements.push({kind:'state-label',width,state});
  }
  await page.screenshot({path:'/tmp/pinned-compact-'+width+'.png'});
 }
 await page.reload();await strip.waitFor();assert.deepEqual(await strip.locator('.gs26-card-label').allTextContents(),labels,'pin choices survive reload');
 await page.getByRole('button',{name:/Choose tab/}).click();await page.getByRole('button',{name:'Actions',exact:true}).click();
 for(const width of [1280,390,320]){
  await page.setViewportSize({width,height:900});
  for(const state of [{actuated:false,enabled:true},{actuated:true,enabled:true},{actuated:null,enabled:true},{actuated:false,enabled:false}]){
   for(const control of actionPolicy.controls){control.actuated=state.actuated;control.enabled=state.enabled;}
   broadcast({ty:'ActionPolicy',data:actionPolicy});await page.waitForTimeout(180);
   const buttons=[];
   for(const [command,label]of[['ToggleAvBayUnderglow','Underglow'],['ToggleFlightBuzzer','FC Buzzer']]){
    const button=page.locator(`button[data-dispatch-command="${command}"]`);await button.waitFor();
    const geometry=await button.evaluate((element,label)=>{const span=[...element.querySelectorAll('span')].find(e=>e.textContent===label);const r=element.getBoundingClientRect(),s=span.getBoundingClientRect();return{button:{x:r.x,y:r.y,width:r.width,height:r.height},label:{x:s.x,y:s.y,width:s.width,height:s.height},scrollWidth:element.scrollWidth,clientWidth:element.clientWidth,text:element.textContent,whiteSpace:getComputedStyle(span).whiteSpace};},label);
    assert(geometry.label.x>=geometry.button.x&&geometry.label.x+geometry.label.width<=geometry.button.x+geometry.button.width+0.1,'label contained '+label+'/'+width);
    assert(geometry.label.y>=geometry.button.y&&geometry.label.y+geometry.label.height<=geometry.button.y+geometry.button.height+0.1,'label height contained '+label+'/'+width);
    assert.equal(geometry.whiteSpace,'nowrap','cosmetic label remains intact');assert(geometry.scrollWidth<=geometry.clientWidth+1,'button content contained '+label+'/'+width);buttons.push(geometry);
   }
   if(width===320)assert(buttons[1].button.y>=buttons[0].button.y+buttons[0].button.height,'button row wraps into full controls');
   for(const command of ['ToggleAvBayUnderglow','ToggleFlightBuzzer','DeployChutes','ExpandParachutes']){
    const button=page.locator('button[data-dispatch-command="'+command+'"]');
    const contained=await button.evaluate(e=>{const b=e.getBoundingClientRect();return [...e.querySelectorAll('span')].every(n=>{const r=n.getBoundingClientRect();return r.top>=b.top-1&&r.bottom<=b.bottom+1&&r.left>=b.left-1&&r.right<=b.right+1})&&e.scrollHeight<=e.clientHeight+1;});
    assert(contained,'confirmation copy and badge stay inside '+command+'/'+width);
   }
   const cosmetic=await page.locator('button[data-dispatch-command="ToggleFlightBuzzer"]').boundingBox(),following=await page.locator('button[data-dispatch-command="DeployChutes"]').boundingBox();
   // The section is one packed grid (new_row_before no longer breaks it): the next card sits
   // beside the button or on a following row, never over it.
   assert(following.y>=cosmetic.y+cosmetic.height+6||(Math.abs(following.y-cosmetic.y)<=1&&following.x>=cosmetic.x+cosmetic.width+6),'following card clears complete confirmation button');
   measurements.push({kind:'buttons',width,state,buttons});
  }
  assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),'no offscreen button at '+width);
 }
 assert.deepEqual(commandRequests,[],'layout inspection sends no commands');assert.deepEqual(errors,[]);
 if(process.env.GS_LAYOUT_RESULTS)fs.writeFileSync(process.env.GS_LAYOUT_RESULTS,JSON.stringify({measurements,commands:commandRequests,errors},null,2)+'\n');
 await context.close();console.log('PASS fixed-numeric8-pin wrapping/order/reload, requested-state/badge containment and actual pinned geometry 0→20→0/negative/longer full-precision values and mobile-contained full Underglow/FC Buzzer labels, no commands');
}finally{await browser.close();for(const socket of sockets)socket.destroy();await new Promise(resolve=>server.close(resolve));}
