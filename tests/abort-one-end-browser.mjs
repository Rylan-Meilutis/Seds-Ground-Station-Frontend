// An ABORT press has exactly one end: sent, or reported as not sent. Here its release is
// lost (another window, outside the window) and the link comes back later: no later
// click, key or release sends the old ABORT. Without the socket the press goes once over
// POST /api/command (Rylan, 2026-12-30), and nothing sends it again. Every case has its own page, several at once.
// GS_ABORT_REPORT=1 prints every case instead of failing at the first one.
import fs from 'node:fs';
const source=fs.readFileSync(new URL('./valve-toggle-browser.mjs',import.meta.url),'utf8');
const end=source.indexOf('try {\n const commands=');
if(end<0)throw new Error('fixture not found in valve-toggle-browser.mjs');
const body=source.slice(0,end).replaceAll(/^import .*$/gm,'');
const AsyncFunction=(async()=>{}).constructor;
const {default:assert}=await import('node:assert/strict');
const http=(await import('node:http')).default,path=(await import('node:path')).default;
const test=async({server,origin,browser,session,dashboardLayout,setPolicy})=>{
 const report=Boolean(process.env.GS_ABORT_REPORT),failed=[];
 dashboardLayout.actions_tab.actions=['CancelFill','Abort'].map(cmd=>({label:cmd,cmd,group:'Safety',border:'#53657c',bg:'#142033',fg:'#ffffff'}));
 const policy={key_enabled:true,software_buttons_enabled:true,controls:['Abort','CancelFill'].map(cmd=>({cmd,enabled:true,blink:'none',actuated:false}))};setPolicy(policy);
 const open=async(input)=>{
  const touch=input==='touch',context=await browser.newContext(touch?{viewport:{width:390,height:844},hasTouch:true,isMobile:true}:{viewport:{width:1280,height:900}});
  await context.addInitScript(({session,origin})=>{
   localStorage.setItem('navigation-style','tabs');localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));
   if(!URL.parse)URL.parse=(input,base)=>{try{return new URL(input,base);}catch{return null;}};
   // Before every script of the app: a release the page never gets.
   for(const type of ['pointerup','pointercancel','mouseup','touchend','touchcancel','click','keyup'])addEventListener(type,event=>{if(window.lose)event.stopImmediatePropagation();},{capture:true});
  },{session,origin});
  let sent=[],up=true,posts=0;const sockets=new Set();
  await context.route(url=>new URL(url).pathname==='/api/command',route=>{posts++;return route.fulfill({status:202,contentType:'text/plain',body:'manual Abort intent retained; board readback required'});});
  await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});
  await context.routeWebSocket(url=>url.pathname==='/ws',socket=>{
   if(!up){socket.close();return;}
   sockets.add(socket);socket.onMessage(message=>sent.push(JSON.parse(String(message)).cmd));socket.send(JSON.stringify({ty:'ActionPolicy',data:policy}));
   const timer=setInterval(()=>socket.send('{"ty":"TestBeat"}'),1000);socket.onClose(()=>{clearInterval(timer);sockets.delete(socket);});
  });
  const page=await context.newPage(),wait=ms=>page.waitForTimeout(ms);await page.goto(origin+'/dashboard');
  const button=page.locator('.gs26-header-abort-mobile:visible,.gs26-header-abort-menu:visible').first();await button.waitFor();
  await page.getByRole('button',{name:/Choose tab/}).click();await page.getByRole('button',{name:'Actions',exact:true}).click();
  const other=page.locator('button[data-dispatch-command="CancelFill"]');await other.waitFor();
  const link=async on=>{up=on;if(!on){for(const socket of [...sockets])await socket.close();sockets.clear();await wait(700);}else{for(let i=0;i<600&&!sockets.size;i++)await wait(50);assert(sockets.size,'connected');await wait(500);}};
  await link(true);
  const cdp=await context.newCDPSession(page),middle=async b=>{const r=await b.boundingBox();return {x:r.x+Math.min(r.width/2,50),y:r.y+r.height/2};};
  let spot={x:1,y:1};
  const down=async at=>{
   spot=at;
   if(touch)return cdp.send('Input.dispatchTouchEvent',{type:'touchStart',touchPoints:[{...at,id:1}]});
   await cdp.send('Input.dispatchMouseEvent',{type:'mouseMoved',...at,buttons:0,pointerType:input});
   await cdp.send('Input.dispatchMouseEvent',{type:'mousePressed',...at,button:'left',buttons:1,clickCount:1,pointerType:input});
  };
  const release=async(at=spot)=>touch?cdp.send('Input.dispatchTouchEvent',{type:'touchEnd',touchPoints:[]}):cdp.send('Input.dispatchMouseEvent',{type:'mouseReleased',...at,button:'left',buttons:0,clickCount:1,pointerType:input});
  // The button stays down: page.mouse does not know this press and would report none.
  const drag=at=>cdp.send('Input.dispatchMouseEvent',{type:'mouseMoved',...at,button:'left',buttons:1,pointerType:input});
  const lose=async run=>{await page.evaluate(()=>{window.lose=true;});await run();await wait(50);await page.evaluate(()=>{window.lose=false;});};
  const tap=async at=>{await down(at);await wait(60);await release();await wait(700);};
  const aborts=()=>sent.filter(cmd=>cmd==='Abort').length;
  const says=async()=>(await button.innerText())+(await button.evaluate(b=>getComputedStyle(b,'::after').content));
  const hide=hidden=>page.evaluate(hidden=>{for(const [k,v] of [['visibilityState',hidden?'hidden':'visible'],['hidden',hidden]])Object.defineProperty(document,k,{configurable:true,get:()=>v});document.dispatchEvent(new Event('visibilitychange'));},hidden);
  return {context,page,wait,button,other,link,middle,down,release,drag,lose,tap,aborts,says,hide,sent:()=>sent,posts:()=>posts,clear:()=>{sent=[];}};
 };
 // Nothing that comes after the end sends it: clicks on nothing, on another command, a key.
 const later=async t=>{
  const posted=t.posts();t.clear();await t.tap({x:3,y:(await t.page.evaluate(()=>innerHeight))-3});assert.equal(t.aborts(),0,'a click on nothing sent the old ABORT');
  await t.tap(await t.middle(t.other));assert.deepEqual(t.sent(),['CancelFill'],`a click on CancelFill sent [${t.sent()}]`);t.clear();
  await t.page.evaluate(()=>document.activeElement.blur());for(const key of ['Space','Enter'])await t.page.keyboard.press(key);await t.wait(300);assert.equal(t.aborts(),0,'a key sent the old ABORT');
  await t.tap(await t.middle(t.button));assert.equal(t.aborts(),1,`a new press sent ${t.aborts()} ABORT`);assert.equal(t.posts(),posted,'nothing later went over HTTP');
 };
 const cases=[];
 for(const input of ['mouse','pen','touch']){
  for(const back of [5,60]) for(const how of ['another window, release lost','release outside the window']) cases.push([`${input}: no link, ${how}, link back after ${back} s`,input,async t=>{
   await t.link(false);t.clear();await t.down(await t.middle(t.button));await t.wait(700);
   if(how.startsWith('another')){await t.page.evaluate(()=>dispatchEvent(new Event('blur')));await t.lose(t.release);}else await t.release({x:-40,y:-40});
   await t.wait(800);assert.match(await t.says(),/ABORT sent over HTTP/i);assert.equal(t.posts(),1,'one POST');await t.wait(back*1000);await t.link(true);assert.equal(t.aborts(),0,'the link alone sent it');
   assert.equal(t.posts(),1,'no second POST');if(back===5)assert.match(await t.says(),/ABORT sent over HTTP/i,'still says so');
   await later(t);
  }]);
  cases.push([`${input}: no link, held until the link is back`,input,async t=>{
   await t.link(false);t.clear();await t.down(await t.middle(t.button));await t.wait(5000);await t.link(true);await t.release();await t.wait(800);assert.equal(t.aborts(),0,'the release sent it');assert.equal(t.posts(),1,'one POST while held');await later(t);
  }]);
  cases.push([`${input}: link up, release lost: sent once after 0.5 s`,input,async t=>{
   t.clear();await t.down(await t.middle(t.button));await t.wait(100);await t.lose(t.release);await t.wait(900);assert.equal(t.aborts(),1);await t.wait(3000);await later(t);
  }]);
  cases.push([`${input}: link up, release lost, a click elsewhere within 0.5 s`,input,async t=>{
   const at=await t.middle(t.button);t.clear();await t.down(at);await t.lose(t.release);await t.down({x:3,y:800});await t.release();await t.wait(900);
   assert.equal(t.aborts(),1,`${t.aborts()} sent, the button says: ${await t.says()}`);await later(t);
  }]);
  if(input==='touch')cases.push(['touch: slid off in a WebView that reports no button for a finger: not sent','touch',async t=>{
   const at=await t.middle(t.button);t.clear();
   await t.button.evaluate((button,at)=>{
    const send=(type,y,buttons)=>button.dispatchEvent(new PointerEvent(type,{bubbles:true,composed:true,cancelable:true,isPrimary:true,pointerId:77,pointerType:'touch',button:type==='pointermove'?-1:0,buttons,clientX:at.x,clientY:y}));
    send('pointerdown',at.y,1);for(const step of [15,40,120,200])send('pointermove',at.y+step,0);send('pointerup',at.y+200,0);
   },at);
   const text=await t.says();await t.wait(900);assert.equal(t.aborts(),0,'sliding off sent it');assert.match(text,/ABORT not sent: slid off/);await later(t);
  }]);
  if(input!=='touch')cases.push([`${input}: slid off, back on, released after 2 s: not sent`,input,async t=>{
   const at=await t.middle(t.button);t.clear();await t.down(at);
   await t.drag({x:at.x,y:at.y+200});await t.wait(2000);await t.drag(at);await t.release();await t.wait(800);assert.equal(t.aborts(),0);assert.match(await t.says(),/slid off/);await later(t);
  }]);
 }
 for(const key of ['Space','Enter']) cases.push([`${key}: no link, key up lost, link back after 5 s`,'mouse',async t=>{
  await t.link(false);t.clear();await t.button.focus();await t.page.keyboard.down(key);await t.wait(700);await t.lose(()=>t.page.keyboard.up(key));await t.wait(5000);await t.link(true);
  t.clear();await t.other.focus();await t.page.keyboard.press(key);await t.wait(500);assert.deepEqual(t.sent(),['CancelFill'],`the key on CancelFill sent [${t.sent()}]`);assert.equal(t.posts(),1,'one POST for the held key');await t.wait(700);await later(t);
 }]);
 for(const what of ['no link','slid off']) cases.push([`${what}: the text waits for a hidden page, then goes after 15 s on the screen`,'mouse',async t=>{
  const at=await t.middle(t.button);
  if(what==='no link'){await t.link(false);await t.tap(at);}else{const off={x:at.x,y:at.y+250};t.clear();await t.down(at);await t.drag(off);await t.release(off);await t.wait(300);assert.equal(t.aborts(),0,'sliding off sent it');}
  const text=what==='no link'?/ABORT sent over HTTP/i:/ABORT not sent/i;
  assert.match(await t.says(),text,'there at once');
  await t.hide(true);await t.wait(20000);await t.hide(false);await t.wait(300);assert.match(await t.says(),text,'there on return');
  await t.wait(11000);assert.match(await t.says(),text,'there after 11 s');await t.wait(6500);assert.doesNotMatch(await t.says(),text,'gone after its time');
  if(what==='no link')assert.equal(t.posts(),1,'one POST, never again');
 }]);
 try {
  const queue=[...cases],work=async()=>{for(let next;(next=queue.shift());){
   const [label,input,run]=next;let t;
   try{t=await open(input);await run(t);console.log(`ok   ${label}`);}catch(error){console.log(`FAIL ${label}: ${error.message.split('\n')[0]}`);failed.push(label);if(!report)queue.length=0;}
   finally{await t?.context.close();}
  }};
  await Promise.all(Array.from({length:5},work));
  if(failed.length){console.log(`${failed.length} cases failed`);process.exitCode=1;}else console.log(`PASS an ABORT press has one end (${cases.length} cases)`);
 } finally {await browser.close();server.closeAllConnections?.();await new Promise(resolve=>server.close(resolve));}
};
await new AsyncFunction('__import','assert','fs','http','path','process','test',body.replaceAll('import(','__import(')+'\nawait test({server,origin,browser,session,dashboardLayout,setPolicy:p=>{actionPolicy=p;}});')(name=>import(name),assert,fs,http,path,process,test);
