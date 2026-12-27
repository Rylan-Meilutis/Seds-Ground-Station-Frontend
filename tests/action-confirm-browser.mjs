// The station's own confirmation on an action control (action policy
// `controls[].confirm`): a press shows exactly that dialog, Cancel sends nothing,
// the confirm button sends the command with the station's id on /ws, and the
// policy's dialog replaces the layout's for the same command (one dialog, never
// two). Enter and Space on a focused button take the same path, Cancel has the
// default focus, and no key outside a focused button sends. Actual Wasm against the synthetic station of valve-toggle-browser.mjs.
// Build with `dx build --platform web`, then run with Node and Playwright.
import fs from 'node:fs';
import assert from 'node:assert/strict';
import http from 'node:http';
import path from 'node:path';

const source=fs.readFileSync(new URL('./valve-toggle-browser.mjs',import.meta.url),'utf8');
const end=source.indexOf('try {\n const commands=');
if(end<0)throw new Error('fixture not found in valve-toggle-browser.mjs');
const body=source.slice(0,end).replaceAll(/^import .*$/gm,'');
const AsyncFunction=(async()=>{}).constructor;
const test=async({server,origin,browser,session,dashboardLayout,setPolicy})=>{
 try{
  const commands=['Nitrogen','Nitrous','NitrogenClose','NitrousClose','Abort'];
  const style={group:'Manual GSE valves',border:'#53657c',bg:'#142033',fg:'#ffffff'};
  // The layout asks for Nitrogen too: the policy's dialog must replace it.
  const layoutConfirm={title:'Layout title',message:'Layout message',button:'Layout send'};
  dashboardLayout.actions_tab.actions=commands.map(cmd=>({label:cmd,cmd,...style,...(cmd==='Nitrogen'?{confirm:layoutConfirm}:{})}));
  const stationConfirm={id:'station_confirm_id',title:'Station title',message:'Station message',button:'Station send'};
  const controls=commands.map(cmd=>({cmd,enabled:true,blink:'none',actuated:cmd.endsWith('Close')?true:false}));
  controls.find(c=>c.cmd==='Nitrogen').confirm=stationConfirm;
  const policy={key_enabled:true,software_buttons_enabled:true,controls};setPolicy(policy);
  const context=await browser.newContext({viewport:{width:1280,height:900}});
  await context.addInitScript(({session,origin})=>{localStorage.setItem('navigation-style','tabs');localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));if(!URL.parse)URL.parse=(i,b)=>{try{return new URL(i,b);}catch{return null;}};},{session,origin});
  const frames=[],sockets=new Set();
  await context.routeWebSocket(u=>u.pathname==='/_dioxus',()=>{});
  await context.routeWebSocket(u=>u.pathname==='/ws',s=>{sockets.add(s);s.onMessage(m=>{const frame=JSON.parse(String(m));if(frame.cmd)frames.push(frame);});const t=setInterval(()=>s.send(JSON.stringify({ty:'ActionPolicy',data:policy})),100);s.onClose(()=>{clearInterval(t);sockets.delete(s);});});
  const page=await context.newPage(),errors=[];page.on('pageerror',e=>errors.push(e.message));
  await page.goto(origin+'/dashboard');
  await page.getByRole('button',{name:/Choose tab/}).click();await page.getByRole('button',{name:'Actions',exact:true}).click();
  const button=cmd=>page.locator(`button[data-dispatch-command="${cmd}"]`);
  await button('Nitrogen').waitFor();for(let i=0;i<300&&!sockets.size;i++)await page.waitForTimeout(50);assert(sockets.size,'connected');
  await page.waitForTimeout(1200); // An open counts once it was shown for 1 s.
  const dialogs=page.locator('[role=alertdialog]:visible');
  const sent=async(count,message)=>{for(let i=0;i<200&&frames.length<count;i++)await page.waitForTimeout(10);await page.waitForTimeout(300);assert.equal(frames.length,count,message);};
  const press=async cmd=>{await page.mouse.move(2,2);await page.waitForTimeout(600);await button(cmd).click();await page.waitForTimeout(300);};

  // The station's dialog, once, with its own text; the layout's never shows.
  await press('Nitrogen');
  assert.equal(await dialogs.count(),1,'exactly one dialog');
  const dialog=dialogs.first();
  assert.equal(await dialog.locator('h2').innerText(),'Station title');
  assert.equal(await dialog.locator('p').innerText(),'Station message');
  assert.equal(await dialog.getByRole('button',{name:'Station send'}).count(),1,'the station button text');
  assert.equal(await page.getByText('Layout title').count(),0,'the layout dialog is not shown as well');
  const focused=()=>page.evaluate(()=>document.activeElement?.innerText?.trim());
  assert.equal(await focused(),'Cancel','Cancel has the default focus');
  // Cancel sends nothing.
  await dialog.getByRole('button',{name:'Cancel'}).click();
  await dialogs.first().waitFor({state:'detached',timeout:5000});
  await sent(0,'Cancel sends nothing');

  // Confirm sends the command with the station's id.
  await press('Nitrogen');
  assert.equal(await dialogs.count(),1);
  await dialogs.first().getByRole('button',{name:'Station send'}).click();
  await sent(1,'the confirmed press is sent once');
  assert.equal(frames[0].cmd,'Nitrogen');assert.equal(frames[0].confirm,'station_confirm_id');

  // A control without a confirmation sends at once, without an id.
  await press('Nitrous');
  assert.equal(await dialogs.count(),0,'no dialog without a confirmation');
  await sent(2,'the plain press is sent');
  assert.equal(frames[1].cmd,'Nitrous');assert.equal('confirm' in frames[1],false,'no id on a plain press');

  // The station drops its confirmation: the layout's dialog is back, and sends no id.
  delete controls.find(c=>c.cmd==='Nitrogen').confirm;
  for(const s of sockets)s.send(JSON.stringify({ty:'ActionPolicy',data:policy}));
  await page.waitForTimeout(400);
  await press('Nitrogen');
  assert.equal(await dialogs.count(),1);
  assert.equal(await dialogs.first().locator('h2').innerText(),'Layout title');
  await dialogs.first().getByRole('button',{name:'Layout send'}).click();
  await sent(3,'the layout-confirmed press is sent');
  assert.equal(frames[2].cmd,'Nitrogen');assert.equal('confirm' in frames[2],false,'the layout dialog sends no station id');

  // Keyboard (Rylan, msg491): Enter or Space on the FOCUSED button takes the click's
  // path, the station's dialog included; Cancel has the default focus, so a second
  // Enter cancels. No key anywhere else sends a command.
  controls.find(c=>c.cmd==='Nitrogen').confirm=stationConfirm;
  for(const s of sockets)s.send(JSON.stringify({ty:'ActionPolicy',data:policy}));
  await page.waitForTimeout(400);
  const key=async(cmd,name)=>{await page.mouse.move(2,2);await page.waitForTimeout(600);await button(cmd).focus();await page.keyboard.press(name);await page.waitForTimeout(300);};
  await key('Nitrogen','Enter');
  assert.equal(await dialogs.count(),1,'Enter on the focused button opens the one dialog');
  assert.equal(await dialogs.first().locator('h2').innerText(),'Station title');
  assert.equal(await focused(),'Cancel','Cancel has the default focus after Enter');
  await page.keyboard.press('Enter');
  await dialogs.first().waitFor({state:'detached',timeout:5000});
  await sent(3,'Enter on the focused Cancel sends nothing');
  await key('Nitrogen','Space');
  assert.equal(await dialogs.count(),1,'Space on the focused button opens the one dialog');
  assert.equal(await focused(),'Cancel','Cancel has the default focus after Space');
  await page.keyboard.press('Escape');
  await dialogs.first().waitFor({state:'detached',timeout:5000});
  await sent(3,'Escape sends nothing');
  await key('Nitrogen','Space');
  await dialogs.first().getByRole('button',{name:'Station send'}).click();
  await sent(4,'the confirmed key press is sent once');
  assert.equal(frames[3].cmd,'Nitrogen');assert.equal(frames[3].confirm,'station_confirm_id');
  await key('Nitrous','Enter');
  assert.equal(await dialogs.count(),0);
  await sent(5,'Enter on a focused plain button sends like a click');
  assert.equal(frames[4].cmd,'Nitrous');assert.equal('confirm' in frames[4],false);
  // Nothing focused: no key sends a command or opens a dialog.
  await page.mouse.move(2,2);await page.waitForTimeout(600);
  await page.evaluate(()=>document.activeElement?.blur());
  for(const name of ['Enter','Space','Escape','Tab','a','A','c','t','n','l','1','5','9','ArrowUp','ArrowDown']){
   await page.evaluate(()=>document.activeElement?.blur());await page.keyboard.press(name);
  }
  await page.waitForTimeout(400);
  assert.equal(await dialogs.count(),0,'no dialog from an unfocused key');
  await sent(5,'no key outside a focused button sends a command');

  assert.deepEqual(errors,[],'page errors');
  await context.close();
  console.log('PASS action-confirm: the station dialog once, Cancel sends nothing, the confirmed press carries the station id, the layout dialog yields to it');
 }finally{await browser.close();server.closeAllConnections?.();await new Promise(r=>server.close(r));}
};
await new AsyncFunction('__import','assert','fs','http','path','process','test',body.replaceAll('import(','__import(')+'\nawait test({server,origin,browser,session,dashboardLayout,setPolicy:p=>{actionPolicy=p;}});')(name=>import(name),assert,fs,http,path,process,test);
