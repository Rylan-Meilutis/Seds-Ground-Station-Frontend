// The station's zero warning on Start fill (action policy StartFill `confirm`, id
// fill_zero_continue): a press shows exactly that dialog, Cancel (or Escape) sends
// nothing, "Continue with this zero" sends StartFill with the id. Mouse and keyboard
// presses on the Actions tab take the same path. Actual Wasm against the synthetic
// station of valve-toggle-browser.mjs. Build with `dx build --platform web`.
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
  dashboardLayout.actions_tab.actions=['StartFill','Abort'].map(cmd=>({label:cmd,cmd,group:'Fill',border:'#53657c',bg:'#142033',fg:'#ffffff'}));
  const zero={id:'fill_zero_continue',title:'Zero not confirmed',message:'The fill loadcell was not zeroed for this fill.',button:'Continue with this zero'};
  const controls=[{cmd:'StartFill',enabled:true,blink:'none',actuated:null,confirm:zero},{cmd:'Abort',enabled:true,blink:'none',actuated:false}];
  const policy={key_enabled:true,software_buttons_enabled:true,controls};setPolicy(policy);
  const context=await browser.newContext({viewport:{width:1280,height:900}});
  await context.addInitScript(({session,origin})=>{localStorage.setItem('navigation-style','tabs');localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));if(!URL.parse)URL.parse=(i,b)=>{try{return new URL(i,b);}catch{return null;}};},{session,origin});
  const frames=[],sockets=new Set();
  await context.routeWebSocket(u=>u.pathname==='/_dioxus',()=>{});
  await context.routeWebSocket(u=>u.pathname==='/ws',s=>{sockets.add(s);s.onMessage(m=>{const frame=JSON.parse(String(m));if(frame.cmd)frames.push(frame);});const t=setInterval(()=>s.send(JSON.stringify({ty:'ActionPolicy',data:policy})),100);s.onClose(()=>{clearInterval(t);sockets.delete(s);});});
  const page=await context.newPage(),errors=[];page.on('pageerror',e=>errors.push(e.message));
  await page.goto(origin+'/dashboard');
  await page.getByRole('button',{name:/Choose tab/}).click();await page.getByRole('button',{name:'Actions',exact:true}).click();
  const button=page.locator('button[data-dispatch-command="StartFill"]');
  await button.waitFor();for(let i=0;i<300&&!sockets.size;i++)await page.waitForTimeout(50);assert(sockets.size,'connected');
  await page.waitForTimeout(800);
  const dialogs=page.locator('[role=alertdialog]:visible');
  const sent=async(count,message)=>{for(let i=0;i<200&&frames.length<count;i++)await page.waitForTimeout(10);await page.waitForTimeout(300);assert.equal(frames.length,count,message);};
  const press=async()=>{await page.mouse.move(2,2);await page.waitForTimeout(600);await button.click();await page.waitForTimeout(300);};
  const key=async name=>{await page.mouse.move(2,2);await page.waitForTimeout(600);await button.focus();await page.keyboard.press(name);await page.waitForTimeout(300);};

  await press();
  assert.equal(await dialogs.count(),1,'the zero warning shows once');
  assert.equal(await dialogs.first().locator('h2').innerText(),'Zero not confirmed');
  assert.equal(await dialogs.first().locator('p').innerText(),zero.message);
  assert.equal(await dialogs.first().getByRole('button',{name:'Continue with this zero'}).count(),1);
  await dialogs.first().getByRole('button',{name:'Cancel'}).click();
  await dialogs.first().waitFor({state:'detached',timeout:5000});
  await sent(0,'Cancel sends nothing');
  await key('Enter');
  assert.equal(await dialogs.count(),1,'Enter on the focused button shows it too');
  await page.keyboard.press('Escape');
  await dialogs.first().waitFor({state:'detached',timeout:5000});
  await sent(0,'Escape sends nothing');
  await press();
  await dialogs.first().getByRole('button',{name:'Continue with this zero'}).click();
  await sent(1,'Continue sends once');
  assert.equal(frames[0].cmd,'StartFill');assert.equal(frames[0].confirm,'fill_zero_continue');
  await key('Space');
  await dialogs.first().getByRole('button',{name:'Continue with this zero'}).click();
  await sent(2,'a key press confirmed sends once');
  assert.equal(frames[1].confirm,'fill_zero_continue');
  assert.deepEqual(errors,[],'page errors');
  await context.close();
  console.log('PASS fill-zero-confirm: Start fill shows the zero warning, Cancel and Escape send nothing, Continue sends the id');
 }finally{await browser.close();server.closeAllConnections?.();await new Promise(r=>server.close(r));}
};
await new AsyncFunction('__import','assert','fs','http','path','process','test',body.replaceAll('import(','__import(')+'\nawait test({server,origin,browser,session,dashboardLayout,setPolicy:p=>{actionPolicy=p;}});')(name=>import(name),assert,fs,http,path,process,test);
