// A double tap on a supply valve's Close never opens it again, in the real web bundle:
// Open counts only if its button was shown for 1 s before the press began.
// GS_SUPPLY_REPORT=1 prints every case instead of stopping at the first failure.
// GS_SUPPLY_POLICY_MS=100 repeats the action policy at that interval; without it the
// policy comes on connect and on change. A station does both.
// The cases marked "any build" pass on older builds too.
import fs from 'node:fs';
const source=fs.readFileSync(new URL('./valve-toggle-browser.mjs',import.meta.url),'utf8');
const end=source.indexOf('try {\n const commands=');
if(end<0)throw new Error('fixture not found in valve-toggle-browser.mjs');
const body=source.slice(0,end).replaceAll(/^import .*$/gm,'');
const AsyncFunction=(async()=>{}).constructor;
const {default:assert}=await import('node:assert/strict');
const http=(await import('node:http')).default,path=(await import('node:path')).default;
const test=async({server,origin,browser,session,dashboardLayout,setPolicy})=>{
 const repeat=Number(process.env.GS_SUPPLY_POLICY_MS||0),report=Boolean(process.env.GS_SUPPLY_REPORT),shots=process.env.GS_UI_ARTIFACTS;let failed=0;
 if(shots)fs.mkdirSync(shots,{recursive:true});
 const names=['Nitrogen','NitrogenClose','Nitrous','NitrousClose'];
 dashboardLayout.actions_tab.actions=['Nitrogen','Nitrous'].map(cmd=>({label:cmd,cmd,group:'Manual GSE valves',border:'#53657c',bg:'#142033',fg:'#ffffff'}));
 const controls=names.map(cmd=>({cmd,enabled:true,blink:'none',actuated:true}));
 const policy={key_enabled:true,software_buttons_enabled:true,controls};setPolicy(policy);
 try {
  for(const input of ['mouse','touch','keyboard']) {
   const touch=input==='touch',check=async(label,run)=>{
    try{await run();console.log(`ok   ${input}: ${label}`);}
    catch(error){console.log(`FAIL ${input}: ${label}: ${error.message.split('\n')[0]}`);if(!report)throw error;failed++;}
   };
   const context=await browser.newContext(touch?{viewport:{width:390,height:844},hasTouch:true,isMobile:true}:{viewport:{width:1280,height:900}});
   await context.addInitScript(({session,origin})=>{
    localStorage.setItem('navigation-style','tabs');localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));
    if(!URL.parse)URL.parse=(input,base)=>{try{return new URL(input,base);}catch{return null;}};
    // When the button last changed its command, and how long it had shown it at each press.
    window.presses=[];let changed=performance.now();
    new MutationObserver(list=>{for(const m of list)if(/^Nitro/.test(m.target.getAttribute('data-dispatch-command')||''))changed=performance.now();}).observe(document,{subtree:true,attributes:true,attributeFilter:['data-dispatch-command']});
    const note=event=>{const b=event.target.closest?.('button[data-dispatch-command]');if(b&&!event.repeat)presses.push({cmd:b.dataset.dispatchCommand,shown:performance.now()-changed});};
    addEventListener('pointerdown',note,true);addEventListener('keydown',note,true);
   },{session,origin});
   let sent=[];const sockets=new Set();
   await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});
   await context.routeWebSocket(url=>url.pathname==='/ws',socket=>{
    sockets.add(socket);socket.onMessage(message=>sent.push(JSON.parse(String(message)).cmd));
    socket.send(JSON.stringify({ty:'ActionPolicy',data:policy}));
    const timer=setInterval(()=>socket.send(repeat?JSON.stringify({ty:'ActionPolicy',data:policy}):'{"ty":"TestBeat"}'),repeat||1000);
    socket.onClose(()=>{clearInterval(timer);sockets.delete(socket);});
   });
   const page=await context.newPage(),errors=[];page.on('pageerror',e=>errors.push(e.message));
   await page.goto(origin+'/dashboard');
   await page.getByRole('button',{name:/Choose tab/}).click();await page.getByRole('button',{name:'Actions',exact:true}).click();
   const valve=page.locator('button[data-dispatch-command]').filter({has:page.locator('span[title="Nitrogen"]')});
   await valve.waitFor();await valve.scrollIntoViewIfNeeded();
   for(let i=0;i<300&&!sockets.size;i++)await page.waitForTimeout(50);
   const cdp=await context.newCDPSession(page);
   const observed=value=>{for(const control of controls)if(/^Nitrogen/.test(control.cmd))control.actuated=value;for(const socket of sockets)socket.send(JSON.stringify({ty:'ActionPolicy',data:policy}));};
   const shows=cmd=>page.waitForFunction(cmd=>document.querySelector(`button[data-dispatch-command="${cmd}"] span[title="Nitrogen"]`),cmd,{timeout:5000});
   const down=async()=>{
    if(input==='keyboard'){await valve.focus();await page.keyboard.down('Enter');return;}
    const b=await valve.boundingBox(),x=b.x+b.width/2,y=b.y+b.height/2;
    if(touch)await cdp.send('Input.dispatchTouchEvent',{type:'touchStart',touchPoints:[{x,y,id:1}]});else{await page.mouse.move(x,y);await page.mouse.down();}
   };
   const up=()=>input==='keyboard'?page.keyboard.up('Enter'):touch?cdp.send('Input.dispatchTouchEvent',{type:'touchEnd',touchPoints:[]}):page.mouse.up();
   const tap=async()=>{await down();await page.waitForTimeout(40);await up();};
   // An open valve, its button settled on Close.
   const start=async()=>{observed(true);await shows('NitrogenClose');await page.waitForTimeout(1100);sent=[];await page.evaluate(()=>{presses.length=0;});};
   const text=async()=>(await valve.innerText()).replace(/\s+/g,' ');
   for(const delay of [50,200,400,900]) for(const second of [100,200,300,500,700,1000,1200])
    await check(`closed report after ${delay} ms, second tap at ${second} ms`,async()=>{
     await start();const began=Date.now();await down();await page.waitForTimeout(30);await up();
     const reported=(async()=>{await page.waitForTimeout(Math.max(0,delay-(Date.now()-began)));observed(false);})();
     await page.waitForTimeout(Math.max(0,second-(Date.now()-began)));await tap();await reported;await page.waitForTimeout(250);
     const last=(await page.evaluate(()=>presses)).at(-1),says=await text();
     assert.equal(sent[0],'NitrogenClose','the first tap closes');
     const early=last.cmd==='NitrogenClose'||last.shown<990;
     if(early)assert(!sent.includes('Nitrogen'),`opened again: sent [${sent}], Open shown for ${Math.round(last.shown)} ms at the second tap`);
     else if(last.shown>1060)assert.deepEqual(sent.slice(1),['Nitrogen'],`Open shown for ${Math.round(last.shown)} ms: sent [${sent}]`);
     if(last.cmd==='Nitrogen'&&early)assert.match(says,/Closed\. Press again to open\./,`the button says: ${says}`);
    });
   await check('closed report during the press',async()=>{
    // Enter acts on the key down, so there the first press is the Close itself.
    await start();await down();observed(false);await shows('Nitrogen');await page.waitForTimeout(60);await up();await page.waitForTimeout(250);
    assert(!sent.includes('Nitrogen'),`opened: sent [${sent}]`);
    if(input!=='keyboard')assert.match(await text(),/Closed\. Press again to open\./);
    if(shots)await page.screenshot({path:path.join(shots,`supply-closed-${input}.png`)});
   });
   await check('a press after an early one opens once the second is over',async()=>{
    await start();await tap();observed(false);await shows('Nitrogen');await page.waitForTimeout(300);await tap();await page.waitForTimeout(1000);await tap();await page.waitForTimeout(250);
    assert.deepEqual(sent,['NitrogenClose','Nitrogen']);
   });
   await check('Open after a long look, then Close at once (any build)',async()=>{
    observed(false);await shows('Nitrogen');await page.waitForTimeout(1300);sent=[];await tap();observed(true);await shows('NitrogenClose');await tap();await page.waitForTimeout(250);
    assert.deepEqual(sent,['Nitrogen','NitrogenClose']);
   });
   assert.deepEqual(errors,[]);await context.close();
  }
  if(failed){console.log(`${failed} cases failed`);process.exitCode=1;}else console.log('PASS supply valves: a double tap on Close never opens');
 } finally {await browser.close();server.closeAllConnections?.();await new Promise(resolve=>server.close(resolve));}
};
await new AsyncFunction('__import','assert','fs','http','path','process','test',body.replaceAll('import(','__import(')+'\nawait test({server,origin,browser,session,dashboardLayout,setPolicy:p=>{actionPolicy=p;}});')(name=>import(name),assert,fs,http,path,process,test);
