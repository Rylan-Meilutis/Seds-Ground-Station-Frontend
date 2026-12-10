// Real Wasm UI with synthetic APIs/WS; sends no hardware commands.
import fs from 'node:fs';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
const source=fs.readFileSync('tests/dashboard-live-graphs.mjs','utf8'),boundary=source.indexOf('try {\n const context=');
if(boundary<0)throw Error('Live fixture boundary changed');
let fixture=source.slice(0,boundary).replace("process.env.PLAYWRIGHT_MODULE||'playwright'",JSON.stringify(process.env.PLAYWRIGHT_MODULE?pathToFileURL(path.resolve(process.env.PLAYWRIGHT_MODULE)).href:import.meta.resolve('playwright')));
fixture=fixture.replace('http.createServer((req,res)=>','http.createServer(async(req,res)=>');
fixture=fixture.replace('const server=http.createServer',`let ack={warning_ack_timestamp_ms:0,error_ack_timestamp_ms:0},ackPosts=0;
const server=http.createServer`);
fixture=fixture.replace("  if(pathname==='/test-camera')",`  if(pathname==='/api/alerts/ack') {let body='';for await(const data of req)body+=data;const next=JSON.parse(body);ackPosts++;ack.warning_ack_timestamp_ms=Math.max(ack.warning_ack_timestamp_ms,next.warning_timestamp_ms);ack.error_ack_timestamp_ms=Math.max(ack.error_ack_timestamp_ms,next.error_timestamp_ms);res.setHeader('Content-Type','application/json');res.end(JSON.stringify(ack));broadcast({ty:'AlertAckState',data:ack});return;}
  if(pathname==='/test-camera')`);
fixture+=`try {
 const context=await browser.newContext({viewport:{width:1440,height:1000}});
 await context.addInitScript(({session,origin})=>{localStorage.setItem('navigation-style','tabs');localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));},{session,origin});
 const page=await context.newPage(),errors=[];page.on('pageerror',e=>errors.push(e.message));
 await page.goto(origin);await page.locator('.gs26-dashboard-card').first().waitFor();while(!sockets.size)await page.waitForTimeout(20);
 const status=page.locator('.gs26-status-value'),at=Date.now(),known=[{key:'gateway_low_voltage:GB',source:'GB'},{key:'board_offline:DAQ',source:'DAQ'}];
 const record=(id,state,severity='warning')=>({key:severity==='warning'?'gateway_low_voltage:GB':'board_offline:DAQ',source:severity==='warning'?'GB':'DAQ',authority:'fixture',occurrence_id:'fixture:'+id,severity,message:severity==='warning'?'Fill system battery voltage low':'DAQ communications offline',state,raised_at_ms:at,updated_at_ms:at+100,resolved_at_ms:state==='resolved'?at+100:null});
 const snap=(revision,records,complete=true)=>({version:1,authority:'fixture',revision,complete,evaluated:known,awaiting_evidence:[],persistence_error:complete?null:'Synthetic journal pending',records});
 const push=data=>broadcast({ty:'AlertConditions',data});
 const link=id=>({condition_occurrence_id:'fixture:'+id,condition_authority:'fixture',condition_key:'gateway_low_voltage:GB',condition_source:'GB',condition_snapshot_authority:'fixture',condition_revision:id===1?2:5});
 const tab=async name=>{await page.getByRole('button',{name:/Choose tab/}).click();await page.locator('#dashboard-tab-picker').getByRole('button',{name:new RegExp(name)}).click();};
 await tab('Errors');await page.getByText('No errors.',{exact:true}).waitFor();
 push(snap(0,[],false));await page.waitForTimeout(150);assert.equal(await page.getByText('No errors.',{exact:true}).count(),0,'known pending history cannot claim no errors');await page.locator('.gs26-condition-history-unconfirmed').waitFor();
 await tab('Warnings');assert.equal(await page.getByText('No warnings.',{exact:true}).count(),0,'known pending history cannot claim no warnings');
 push(snap(1,[]));await status.getByText('Nominal',{exact:true}).waitFor();await page.getByText('No warnings.',{exact:true}).waitFor();
 broadcast({ty:'Warning',data:{timestamp_ms:at,message:'Correlated low-voltage event',...link(1)}});await page.waitForTimeout(300);assert.match(await status.innerText(),/Attention/,'new linked event arriving before its snapshot is unknown, not historical clear');push(snap(2,[record(1,'active')]));await status.getByText('Attention',{exact:true}).waitFor();
 await tab('Warnings');const row=page.locator('[data-occurrence-id="fixture:1"]');await row.waitFor();const activeStyle=await row.getAttribute('style');assert.equal(await row.getAttribute('data-condition-state'),'Active');assert.equal(await page.getByText('Correlated low-voltage event',{exact:true}).count(),0,'linked event renders once');
 await page.locator('.gs26-message-history').getByRole('button',{name:'Clear warnings',exact:true}).click();await page.waitForTimeout(150);assert.equal(ackPosts,1);assert.equal(await row.getAttribute('style'),activeStyle,'ack leaves active color');assert.equal(await row.getAttribute('role'),'alert');
 push(snap(3,[record(1,'resolved')],false));await page.locator('[data-occurrence-id="fixture:1"][data-condition-state="Resolved"]').waitFor();assert.notEqual(await row.getAttribute('style'),activeStyle);assert.equal(await row.getAttribute('role'),'status');await status.getByText('Attention',{exact:true}).waitFor();
 push(snap(4,[record(1,'resolved')]));await status.getByText('Nominal',{exact:true}).waitFor();
 broadcast({ty:'Warning',data:{timestamp_ms:at+1000,message:'Opaque unreviewed event'}});await status.getByText('Attention',{exact:true}).waitFor();await page.locator('.gs26-message-history').getByRole('button',{name:'Clear warnings',exact:true}).click();await status.getByText('Nominal',{exact:true}).waitFor();await page.getByText('Event · Acknowledged',{exact:true}).waitFor();
 push(snap(5,[record(1,'resolved'),record(2,'active')]));broadcast({ty:'Warning',data:{timestamp_ms:at-100,message:'Recurrence older than ack',...link(2)}});await page.locator('[data-occurrence-id="fixture:2"][data-condition-state="Active"]').waitFor();await status.getByText('Attention',{exact:true}).waitFor();
 push(snap(4,[record(1,'resolved')]));await page.waitForTimeout(100);assert.equal(await page.locator('[data-occurrence-id="fixture:2"]').count(),1,'old revision cannot hide recurrence');
 push(snap(6,[record(1,'resolved'),record(3,'active','error')]));await tab('Errors');const erow=page.locator('[data-occurrence-id="fixture:3"]');await erow.waitFor();assert.equal(await erow.getAttribute('role'),'alert');assert.equal(await page.getByText('No errors.',{exact:true}).count(),0,'typed current error must suppress empty Errors placeholder');assert.equal(await page.locator('[data-occurrence-id="fixture:1"]').count(),0,'warnings remain in Warnings');
 broadcast({ty:'AlertAckState',data:{warning_ack_timestamp_ms:at+999999,error_ack_timestamp_ms:at+999999}});await page.waitForTimeout(100);assert.equal(await erow.getAttribute('role'),'alert');
 push(snap(7,[record(1,'resolved'),record(3,'resolved','error')]));await page.locator('[data-occurrence-id="fixture:3"][data-condition-state="Resolved"]').waitFor();await status.getByText('Nominal',{exact:true}).waitFor();
 const boardFault={...record(4,'active','error'),key:'board_abort:DAQ',message:'DAQ reports Abort'};
 push({...snap(8,[record(1,'resolved'),record(3,'resolved','error'),boardFault]),evaluated:[...known,{key:'board_abort:DAQ',source:'DAQ'}]});broadcast({ty:'Error',data:{timestamp_ms:at+2000000,message:'Correlated DAQ Abort event',condition_occurrence_id:'fixture:4',condition_authority:'fixture',condition_key:'board_abort:DAQ',condition_source:'DAQ',condition_snapshot_authority:'fixture',condition_revision:8}});
 broadcast({ty:'BoardAbort',data:{version:1,active_errors:[{source:'board_abort:DAQ',board:'DAQ',board_label:'DAQ Board',timestamp_ms:at,message:'DAQ reports Abort'}],required_boards:[],missing_required_state:[],retraction:null}});await page.getByText('Active: DAQ Board',{exact:true}).waitFor();await status.getByText('Attention',{exact:true}).waitFor();assert.equal(await page.locator('.gs26-condition-row[data-condition-key="board_abort:DAQ"]').count(),0,'authoritative active Abort renders once');
 broadcast({ty:'BoardAbort',data:{version:2,active_errors:[],required_boards:[],missing_required_state:[],retraction:null}});push({...snap(9,[record(1,'resolved'),record(3,'resolved','error'),{...boardFault,state:'resolved',resolved_at_ms:at+300}]),evaluated:[...known,{key:'board_abort:DAQ',source:'DAQ'}]});await page.locator('[data-occurrence-id="fixture:4"][data-condition-state="Resolved"]').waitFor();await status.getByText('Nominal',{exact:true}).waitFor();assert.equal(await page.getByText('Correlated DAQ Abort event',{exact:true}).count(),0,'resolved Abort correlation does not leave an unacked legacy error');
 // Every board's Abort as a station sends it, then rows that share their names: each row is shown, none stays behind, and the app goes on.
 const abortRows=${JSON.stringify(JSON.parse(fs.readFileSync('tests/fixtures/backend-contract/board-abort/status-hitl.json')).active_errors)};let version=2;
 const abort=active_errors=>broadcast({ty:'BoardAbort',data:{version:++version,active_errors,required_boards:[],missing_required_state:[],retraction:null}});
 const same=(board,text)=>({...abortRows[0],board,board_label:board,source:'board',message:text}),notes=page.locator('[role=alert] p').filter({hasText:/reports Abort|same name/});
 const shown=async(want,why)=>{let got;for(let i=0;i<50;i++){got=await notes.allInnerTexts();if(JSON.stringify(got)===JSON.stringify(want)&&!errors.length)return;await page.waitForTimeout(100);}assert.deepEqual({got,errors},{got:want,errors:[]},why);};
 // A row above goes while a button is held: the focus and the press stay with their own row, or nothing happens.
 await tab('Errors');const card=row=>page.locator('.gs26-alert-card').filter({hasText:row.message}),rest=abortRows.slice(1),held=abortRows[4];
 abort(abortRows);await shown(abortRows.map(row=>row.message),'every board before the held press');
 await card(held).getByRole('button').focus();await page.keyboard.down('Space');abort(rest);await shown(rest.map(row=>row.message),'a row above goes, key held');
 assert(await card(held).getByRole('button').evaluate(e=>e===document.activeElement),'the focus stays with its row');
 await page.keyboard.up('Space');await shown(rest.filter(row=>row!==held).map(row=>row.message),'only the held row is dismissed');
 const left=rest.filter(row=>row!==held),next=left[3],box=await card(next).getByRole('button').boundingBox();
 await page.mouse.move(box.x+box.width/2,box.y+box.height/2);await page.mouse.down();abort(rest.slice(1));await shown(left.slice(1).map(row=>row.message),'a row above goes, mouse held');
 await page.mouse.up();await page.waitForTimeout(500);const after=await notes.allInnerTexts();for(const row of left.slice(1))if(row!==next)assert(after.includes(row.message),'the mouse never dismisses another row: '+row.board);
 for(const name of ['Errors','Connection']){
  const fresh=abortRows.map(row=>({...row,timestamp_ms:row.timestamp_ms+60000}));await tab(name);abort(fresh);await shown(fresh.map(row=>row.message),name+': every board of the contract example');
  const one=same('AB','same name 1'),two=same('AB','same name 2'),three=same('VB','same name 3');
  for(const rows of [[one,two,three],[three,two,one],[two,fresh[0],one],[one],[]]){abort(rows);await shown(rows.map(row=>row.message),name+': '+rows.length+' rows with shared names');}
 }
 // The same notice twice while the browser keeps nothing: one popup.
 const notice={id:900,timestamp_ms:Date.now(),message:'Notice sent twice',persistent:false,action_label:null,action_cmd:null},popup=page.locator('.gs26-notification-stack').getByText(notice.message);
 broadcast({ty:'Notification',data:notice});await popup.first().waitFor();
 assert(await page.evaluate(()=>{const keys=Object.keys(localStorage).filter(key=>key.includes('gs_notification_seen_v1'));for(const key of keys)localStorage.removeItem(key);return keys.length;}),'the stored list is gone');
 broadcast({ty:'Notification',data:notice});await page.waitForTimeout(400);assert.equal(await popup.count(),1,'one popup for one notice');
 assert.deepEqual(errors,[]);await context.close();console.log('PASS real Wasm active ack, gray resolved history/Nominal, pending journal, recurrence/stale revision, severity tabs, legacy event review, board Abort and Abort rows that share their names');
} finally {await browser.close();for(const socket of sockets)socket.destroy();await new Promise(resolve=>server.close(resolve));}`;
try {await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64'));}catch(error){console.error(error.name+': '+error.message);process.exit(1);}
