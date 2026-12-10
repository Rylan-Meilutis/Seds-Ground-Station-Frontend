// What a press on the Actions page sends, case by case, against the results of the
// app before the cards got fixed keys (tests/fixtures/actions-press-before.json,
// recorded from 47829556). Every command but ABORT must still do exactly that: a
// press with mouse, pen or Space counts only if its card is at the same place in the
// list on release, a touch if the finger is still on the card. An ABORT press always
// counts. Synthetic station; mouse, pen, touch, Space and Enter;
// action policy on change only and repeated every 100 ms.
// No change to the Actions page, the press script or the confirmation is pushed
// without this test. It measures presses of up to 0.6 s: run it on a quiet machine.
// GS_PRESS_REPORT=1 prints every case. GS_PRESS_RECORD=<file> writes the results
// of the build under test instead of comparing them (and skips ABORT).
import fs from 'node:fs';
import assert from 'node:assert/strict';
import http from 'node:http';
import path from 'node:path';
import {spawn} from 'node:child_process';
import {fileURLToPath} from 'node:url';

const expectedFile=new URL('./fixtures/actions-press-before.json',import.meta.url);
const record=process.env.GS_PRESS_RECORD,report=Boolean(process.env.GS_PRESS_REPORT),part=process.env.GS_PRESS_PART;

if(!part){
 // One browser per device and policy rate, side by side.
 const parts=['desktop-0','phone-0','desktop-100','phone-100'],results={};
 const codes=await Promise.all(parts.map(name=>new Promise(resolve=>{
  const child=spawn(process.execPath,[fileURLToPath(import.meta.url)],{env:{...process.env,GS_PRESS_PART:name},stdio:['ignore','pipe','inherit']});
  let text='';child.stdout.on('data',data=>{text+=data;if(report)process.stdout.write(String(data).replace(/^RESULT .*$/gm,''));});
  child.on('close',code=>{const line=text.split('\n').find(line=>line.startsWith('RESULT '));if(line)results[name]=JSON.parse(line.slice(7));if(!report)process.stdout.write(text.split('\n').filter(line=>!line.startsWith('RESULT ')).join('\n'));resolve(line?code:1);});
 })));
 assert(codes.every(code=>code===0),`failed parts: ${parts.filter((_,i)=>codes[i]!==0)}`);
 if(record){const ordered=Object.fromEntries(parts.map(name=>[name,results[name]]));fs.writeFileSync(record,JSON.stringify(ordered,null,1)+'\n');console.log(`recorded ${record}`);}
 else console.log('PASS actions-press-comparison');
 process.exit(0);
}

const source=fs.readFileSync(new URL('./valve-toggle-browser.mjs',import.meta.url),'utf8');
const end=source.indexOf('try {\n const commands=');
if(end<0)throw new Error('fixture not found in valve-toggle-browser.mjs');
const body=source.slice(0,end).replaceAll(/^import .*$/gm,'');
const AsyncFunction=(async()=>{}).constructor;
const test=async({server,origin,browser,session,dashboardLayout,setPolicy})=>{
 const phone=part.startsWith('phone'),repeat=Number(part.split('-')[1]);
 const expected=record?null:JSON.parse(fs.readFileSync(expectedFile,'utf8'))[part],results={},failed=[];
 const style={section:'sequences',border:'#53657c',bg:'#142033',fg:'#ffffff'},first='GSE sequence actions';
 const layout=[['RecoverStation',first],['StartFill',first],['CancelFill','Main'],['Launch','Main'],['Pilot','Main'],['Dump','Main'],['Nitrous','Main'],['Igniter','Main'],['Abort','Main']];
 dashboardLayout.actions_tab.actions=layout.map(([cmd,group])=>({label:cmd,cmd,group,...style}));
 const control=cmd=>({cmd,enabled:true,blink:'none',actuated:false});
 const policy={key_enabled:true,software_buttons_enabled:true,controls:['Abort','StartFill','CancelFill','Launch','Pilot','Dump','Nitrous','NitrousClose','Igniter'].map(control)};setPolicy(policy);
 const of=cmd=>policy.controls.find(control=>control.cmd===cmd);
 try{
  const context=await browser.newContext(phone?{viewport:{width:390,height:844},hasTouch:true,isMobile:true}:{viewport:{width:1280,height:900}});
  await context.addInitScript(({session,origin})=>{localStorage.setItem('navigation-style','tabs');localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));if(!URL.parse)URL.parse=(i,b)=>{try{return new URL(i,b);}catch{return null;}};},{session,origin});
  let sent=[];const sockets=new Set();
  await context.routeWebSocket(u=>u.pathname==='/_dioxus',()=>{});
  await context.routeWebSocket(u=>u.pathname==='/ws',s=>{sockets.add(s);s.onMessage(m=>{const cmd=JSON.parse(String(m)).cmd;if(cmd)sent.push(cmd);});s.send(JSON.stringify({ty:'ActionPolicy',data:policy}));const t=setInterval(()=>s.send(repeat?JSON.stringify({ty:'ActionPolicy',data:policy}):'{"ty":"TestBeat"}'),repeat||1000);s.onClose(()=>{clearInterval(t);sockets.delete(s);});});
  const page=await context.newPage(),errors=[];page.on('pageerror',error=>errors.push(error.message));
  await page.goto(origin+'/dashboard');
  await page.getByRole('button',{name:/Choose tab/}).click();await page.getByRole('button',{name:'Actions',exact:true}).click();
  const button=cmd=>page.locator(`button[data-dispatch-command="${cmd}"]`);
  await button('Launch').waitFor();for(let i=0;i<300&&!sockets.size;i++)await page.waitForTimeout(50);assert(sockets.size,'connected');await page.waitForTimeout(500);
  // Small moves: one column, and the card that comes or goes is exactly so high.
  await page.addStyleTag({content:`
   /* The browser's own scrolling when a card comes depends on the build's elements, not on the press. */
   html:not([data-anchor]) *{overflow-anchor:none!important}
   html[data-small] .gs26-action-pack{display:flex!important;flex-direction:column!important;gap:0!important}
   html[data-small] .gs26-action-pack>*{flex:none!important;height:90px!important;min-height:0!important;margin:0!important;overflow:hidden!important}
   html[data-small] .gs26-action-pack>* button{min-height:0!important;height:90px!important}
   html:not([data-anchor]) .gs26-action-pack{margin-bottom:1500px!important} /* The end of the page never moves it. */
   html[data-small] [data-recover-station]{height:var(--small)!important}
   html[data-push] .gs26-action-pack{margin-top:var(--small)!important}`});
  const cdp=await context.newCDPSession(page),wait=ms=>page.waitForTimeout(ms);
  const push=()=>{for(const s of sockets)s.send(JSON.stringify({ty:'ActionPolicy',data:policy}));};
  const recover=async on=>{if(on)policy.station_recovery={available:true};else delete policy.station_recovery;push();await button('RecoverStation').waitFor({state:on?'attached':'detached',timeout:5000});};
  const pause=async on=>{policy.controls=policy.controls.filter(c=>c.cmd!=='PauseFill');if(on)policy.controls.push(control('PauseFill'));push();await button('PauseFill').waitFor({state:on?'attached':'detached',timeout:5000});};
  const small=px=>page.evaluate(px=>{const root=document.documentElement;root.toggleAttribute('data-small',Boolean(px));root.style.setProperty('--small',`${px||0}px`);},px);
  const nudge=on=>page.evaluate(on=>document.documentElement.toggleAttribute('data-push',on),on);
  const box=cmd=>button(cmd).evaluate(node=>{const {left,top,width,height}=node.getBoundingClientRect();return {left,top,width,height};});
  let at;const aim=async cmd=>{await button(cmd).evaluate(node=>node.scrollIntoView({block:'center'}));await wait(100);const b=await box(cmd);at={x:b.left+b.width/2,y:b.top+b.height/2};return b;};
  const pen=(type,buttons)=>cdp.send('Input.dispatchMouseEvent',{type,x:at.x,y:at.y,button:type==='mouseMoved'?'none':'left',buttons,clickCount:type==='mouseMoved'?0:1,pointerType:'pen'});
  const ways={
   mouse:{down:async()=>{await page.mouse.move(at.x,at.y);await page.mouse.down();},up:()=>page.mouse.up()},
   pen:{down:async()=>{await pen('mouseMoved',0);await pen('mousePressed',1);},up:()=>pen('mouseReleased',0)},
   touch:{down:()=>cdp.send('Input.dispatchTouchEvent',{type:'touchStart',touchPoints:[{...at,id:1}]}),up:()=>cdp.send('Input.dispatchTouchEvent',{type:'touchEnd',touchPoints:[]})},
   Space:{focus:true,down:()=>page.keyboard.down('Space'),up:()=>page.keyboard.up('Space')},
   Enter:{focus:true,down:()=>page.keyboard.down('Enter'),up:()=>page.keyboard.up('Enter')},
  };
  const finger=phone?'touch':'mouse',each=phone?['touch','Space','Enter']:['mouse','pen','Space','Enter'];
  // A press that a busy machine stretched past `limit` proves nothing: again.
  const line=async(label,run,{limit,want,only,known}={})=>{
   if(want!==undefined&&record)return;
   for(let attempt=1;;attempt++){
    await small(0);await nudge(false);for(const cmd of ['Launch','CancelFill','NitrousClose'])of(cmd).enabled=true;of('Nitrous').actuated=false;await recover(false);await pause(false);
    await page.evaluate(()=>document.documentElement.removeAttribute('data-anchor'));
    await page.mouse.move(2,2);await wait(/Nitrous/.test(label)?1200:500);sent=[];
    let held;try{held=await run()||0;}catch(error){await page.mouse.up();throw new Error(`${part} | ${label}: ${error.message.split('\n')[0]}`,{cause:error});}await wait(700);
    const dialog=await page.locator('[role=alertdialog]:visible').count();
    const got=sent.join(',')+(dialog?' dialog':'');
    if(dialog){await page.locator('[role=alertdialog]:visible').getByRole('button',{name:/^(Cancel|Back)$/}).click();await page.locator('[role=alertdialog]:visible').waitFor({state:'detached',timeout:5000});}
    if(limit&&held>limit){assert(attempt<8,`${label}: the machine is too slow for this test (${Math.round(held)} ms)`);continue;}
    const right=want??(record?undefined:known??expected[label]);if(want===undefined)results[label]=got;
    const ok=(record||right===got)&&(!only||record||sent.every(cmd=>cmd===only));
    if(!ok)failed.push(label);
    if(!ok||report)console.log(`${ok?'ok  ':'FAIL'} ${part} | ${label} | sent [${got}]${ok?'':` instead of [${right}]`}`);
    return;
   }
  };
  const tap=async(way,ms)=>{const start=performance.now();await ways[way].down();await wait(ms);await ways[way].up();return performance.now()-start;};
  // Press, change the page, release.
  const during=async(cmd,way,change,moved)=>{
   const before=await aim(cmd);if(ways[way].focus)await button(cmd).focus();
   const start=performance.now();await ways[way].down();await wait(60);await change();const after=await box(cmd);await ways[way].up();const held=performance.now()-start;
   if(moved!==undefined){const px=Math.abs(after.left-before.left)+Math.abs(after.top-before.top);assert(moved===null?px>60:Math.abs(px-moved)<1.5,`${cmd} moved ${px} px instead of ${moved??'a whole card'}`);}
   return held;
  };
  const limit={limit:600};

  // The plain presses on Launch.
  for(const ms of [50,300,600])await line(`Launch held ${ms} ms`,async()=>{await aim('Launch');return tap(finger,ms);},{limit:640});
  for(const ms of [700,2000])await line(`Launch held ${ms} ms`,async()=>{await aim('Launch');await tap(finger,ms);});
  for(const gap of [100,300,600])await line(`Launch two taps ${gap} ms apart`,async()=>{await aim('Launch');const start=performance.now();await tap(finger,40);await wait(gap-40);const second=performance.now()-start;await tap(finger,40);return gap===600?0:second;},{limit:430});
  await line('Launch 12 px drift',async()=>{await aim('Launch');await ways[finger].down();if(phone)await cdp.send('Input.dispatchTouchEvent',{type:'touchMove',touchPoints:[{x:at.x+12,y:at.y,id:1}]});else await page.mouse.move(at.x+12,at.y);await ways[finger].up();});
  for(const key of ['Enter','Space'])await line(`Launch ${key}`,async()=>{await button('Launch').focus();await page.keyboard.press(key);});
  for(const key of ['Enter','Space'])await line(`Launch ${key} held 900 ms with repeats`,async()=>{await button('Launch').focus();for(let i=0;i<9;i++){await page.keyboard.down(key);await wait(100);}await page.keyboard.up(key);});
  await line('Launch switched off during the press',async()=>{await aim('Launch');await ways[finger].down();await wait(80);of('Launch').enabled=false;push();await wait(100);await ways[finger].up();await wait(200);});
  await line('Launch switched off, tap',async()=>{of('Launch').enabled=false;push();await wait(200);await aim('Launch');await tap(finger,40);await wait(200);});

  // A card comes or goes during the press, and every command moves by a whole card.
  const commands=['Launch','Igniter','Pilot','Dump','StartFill','Nitrous'];
  const shifts=cmd=>[['a card comes',false],['a card goes',true]].flatMap(([what,there])=>each.map(way=>[`${cmd} ${way}: ${what}`,async()=>{if(there){await recover(true);await wait(cmd==='Nitrous'?1200:300);}return during(cmd,way,()=>recover(!there),null);}]));
  // Known difference: the old app opened the Recover station dialog, which came under the finger.
  const other=phone?{'StartFill touch: a card comes':''}:{};
  for(const cmd of commands)for(const [label,run] of shifts(cmd))await line(label,run,label in other?{...limit,known:other[label]}:limit);
  // One card further, everywhere: a neighbour is under the pointer on release. Only
  // the pressed command goes out, or nothing, never the neighbour.
  const order=['StartFill','CancelFill','Launch','Pilot','Dump','Nitrous','Abort','Igniter'];
  for(const [what,there,step] of [['goes',true,1],['comes',false,-1]])for(const [index,cmd] of order.entries()){
   const under=order[index+step];if(!under)continue;
   for(const way of each)await line(`${cmd} ${way}: a card ${what}, ${under} is under the pointer`,async()=>{
    await small(90);if(there)await recover(true);await wait(/Nitrous/.test(cmd+under)?1200:300);
    return during(cmd,way,async()=>{await recover(!there);assert.equal(await page.evaluate(({x,y})=>document.elementFromPoint(x,y)?.closest('button')?.dataset.dispatchCommand,at),under,'the neighbour is under the pointer');},90);
   },cmd==='Abort'?{want:'Abort'}:{...limit,only:cmd});
  }
  // The second known difference. The browser scrolls by itself when a card comes above
  // the screen; the old list did not let it, the fixed keys do, and a scroll cancels a
  // press. The old app sent Igniter here, now nothing is sent and the button shows nothing.
  if(phone)await line('Igniter touch: a card comes above the screen (known difference)',async()=>{
   await page.evaluate(()=>document.documentElement.setAttribute('data-anchor',''));
   const look=()=>button('Igniter').evaluate(node=>[node.className,node.innerText,node.getAttribute('aria-busy'),node.dataset.progress,node.dataset.sequenceState].join('|'));
   const before=await look(),held=await during('Igniter','touch',()=>recover(true));
   await wait(800);if(!record)assert.equal(await look(),before,'the button does not look as if it was sent');return held;
  },{...limit,known:''});
  // It moves only a little and stays under the pointer.
  const little=(cmd,sizes)=>sizes.flatMap(px=>[['a card comes',false],['a card goes',true]].flatMap(([what,there])=>each.filter(way=>way!=='Enter'||cmd==='Launch'||cmd==='Abort').map(way=>[`${cmd} ${way}: ${what}, ${px} px`,async()=>{await small(px);if(there)await recover(true);await wait(cmd==='Nitrous'?1200:300);return during(cmd,way,()=>recover(!there),px);}])));
  for(const cmd of commands)for(const [label,run] of little(cmd,cmd==='Launch'?[5,20,40]:[20]))await line(label,run,limit);
  // The page moves, the list stays.
  for(const px of [5,20,40])for(const way of each)await line(`Launch ${way}: only the page moves, ${px} px`,async()=>{await small(px);await wait(300);return during('Launch',way,()=>nudge(true),px);},limit);
  // A card of the same kind in front of it; behind it; and one that comes and goes again.
  for(const way of each)await line(`Launch ${way}: Pause fill comes before it`,()=>during('Launch',way,()=>pause(true)),limit);
  for(const way of each)await line(`StartFill ${way}: Pause fill comes behind it`,async()=>{await small(20);await wait(1200);return during('StartFill',way,()=>pause(true),0);},limit);
  for(const way of each)await line(`Launch ${way}: a card comes and goes again`,()=>during('Launch',way,async()=>{await recover(true);await recover(false);},0),limit);
  for(const way of each)await line(`Launch ${way}: a card comes and goes again, the neighbour is off`,async()=>{of('CancelFill').enabled=false;push();await wait(1200);return during('Launch',way,async()=>{await recover(true);await wait(60);await recover(false);},0);},limit);
  // A valve that is open: the button means Close. The one exception from the old app:
  // a held Close is kept if its card moves, but the valve must be reported open the
  // whole time. It never goes out as an Open.
  const valve=async state=>{of('Nitrous').actuated=state;push();await button(state===false?'Nitrous':'NitrousClose').waitFor();};
  const changes=[['a card comes',false],['a card goes',true]];
  for(const [what,there] of changes)for(const way of each)await line(`NitrousClose ${way}: ${what}, 20 px`,async()=>{await small(20);if(there)await recover(true);await valve(true);await wait(1200);return during('NitrousClose',way,()=>recover(!there),20);},{...limit,known:'NitrousClose'});
  const says=async text=>{const shown=await page.locator('button[data-dispatch-command^="Nitrous"]').innerText();assert(shown.includes(text),`the button says "${text}", not "${shown}"`);};
  const pressed=async(way,change)=>{await aim('NitrousClose');if(ways[way].focus)await button('NitrousClose').focus();const start=performance.now();await ways[way].down();await wait(40);await change();await ways[way].up();return performance.now()-start;};
  for(const way of each.filter(way=>way!=='Enter'&&way!=='touch')){
   const start=async()=>{await small(20);await valve(true);await wait(1200);};
   await line(`NitrousClose ${way}: a card comes, the valve closed meanwhile`,async()=>{await start();const held=await pressed(way,async()=>{await recover(true);await valve(false);});await wait(150);await says('Closed. Press again to open.');return held;},{...limit,want:''});
   await line(`NitrousClose ${way}: a card comes, the state is unknown on release`,async()=>{await start();const held=await pressed(way,async()=>{await recover(true);of('Nitrous').actuated=null;push();await wait(80);});await wait(150);await says('Close not sent');return held;},{...limit,want:''});
   await line(`NitrousClose ${way}: a card comes, the state was unknown for a moment`,async()=>{await start();const held=await pressed(way,async()=>{await recover(true);of('Nitrous').actuated=null;push();await wait(80);of('Nitrous').actuated=true;push();await wait(80);});await wait(150);await says('Close not sent');return held;},{...limit,want:''});
   await line(`NitrousClose ${way}: a card comes, the state was unknown at the press`,async()=>{await start();of('Nitrous').actuated=null;push();await wait(300);const held=await pressed(way,async()=>{await recover(true);of('Nitrous').actuated=true;push();await wait(80);});await wait(150);await says('Close not sent');return held;},{...limit,want:''});
   await line(`NitrousClose ${way}: a card comes, held for 900 ms`,async()=>{await start();await pressed(way,async()=>{await recover(true);await wait(900);});},{want:''});
   await line(`NitrousClose ${way}: a card comes, Close was locked meanwhile`,async()=>{await start();await pressed(way,async()=>{await recover(true);of('NitrousClose').enabled=false;push();await wait(100);});},{want:''});
  }

  // ABORT survives every one of these.
  const abort={want:'Abort'};
  for(const [label,run] of [...shifts('Abort'),...little('Abort',[5,20,40])])await line(label,run,abort);
  for(const way of each)await line(`Abort ${way}: a card comes and goes again`,()=>during('Abort',way,async()=>{await recover(true);await recover(false);},0),abort);

  assert.deepEqual(errors,[],'page errors');
  if(expected)assert.deepEqual(Object.keys(results).sort(),Object.keys(expected).sort(),'the recorded cases are the tested cases');
  console.log(`${part}: ${Object.keys(results).length} cases${record?' recorded':` against the app before, ${failed.length} failed (ABORT included)`}`);
  console.log('RESULT '+JSON.stringify(results));
  process.exitCode=failed.length?1:0;
 }finally{await browser.close();server.closeAllConnections?.();await new Promise(r=>server.close(r));}
};
await new AsyncFunction('__import','assert','fs','http','path','process','test',body.replaceAll('import(','__import(')+'\nawait test({server,origin,browser,session,dashboardLayout,setPolicy:p=>{actionPolicy=p;}});')(name=>import(name),assert,fs,http,path,process,test);
