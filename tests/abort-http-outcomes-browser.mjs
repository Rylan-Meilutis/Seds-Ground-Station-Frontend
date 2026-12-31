// ABORT without the socket goes once over POST /api/command (Rylan, 2026-12-30). In the
// browser, each way that request can end shows on the button, and none is tried again:
// refused (403), the station busy (503), a fetch that cannot connect, and no answer
// within 15 s. Build with `dx build --platform web`, then run with Node and Playwright.
import fs from 'node:fs';
const source=fs.readFileSync(new URL('./valve-toggle-browser.mjs',import.meta.url),'utf8');
const end=source.indexOf('try {\n const commands=');
if(end<0)throw new Error('fixture not found in valve-toggle-browser.mjs');
const body=source.slice(0,end).replaceAll(/^import .*$/gm,'');
const AsyncFunction=(async()=>{}).constructor;
const {default:assert}=await import('node:assert/strict');
const http=(await import('node:http')).default,path=(await import('node:path')).default;
const test=async({server,origin,browser,session})=>{
 const cases=[
  ['refused',route=>route.fulfill({status:403,contentType:'text/plain',body:'permission denied'}),/ABORT refused over HTTP \(HTTP 403\): permission denied/,5000],
  ['station busy',route=>route.fulfill({status:503,contentType:'text/plain',body:'busy'}),/ABORT not confirmed: HTTP 503 from the station/,5000],
  // The browser does not say whether a failed fetch left: never "sent", never "not sent".
  ['cannot connect',route=>route.abort('connectionrefused'),/ABORT not confirmed: no answer over HTTP \(/,5000],
  ['no answer',()=>new Promise(()=>{}),/ABORT not confirmed: no answer over HTTP within 15 s/,20000],
 ];
 let failed=0;
 try {
  for(const [label,answer,expected,within] of cases){
   const context=await browser.newContext({viewport:{width:1280,height:900}});
   try{
    await context.addInitScript(({session,origin})=>{localStorage.setItem('navigation-style','tabs');localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));if(!URL.parse)URL.parse=(i,b)=>{try{return new URL(i,b);}catch{return null;}};},{session,origin});
    const posts=[];
    await context.route(url=>new URL(url).pathname==='/api/command',route=>{const request=route.request();posts.push({body:request.postData(),auth:request.headers().authorization});return answer(route);});
    await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});
    await context.routeWebSocket(url=>url.pathname==='/ws',socket=>socket.close()); // No live socket.
    const page=await context.newPage(),errors=[];page.on('pageerror',e=>errors.push(e.message));await page.goto(origin+'/dashboard');
    const button=page.locator('.gs26-header-abort-menu');await button.waitFor();
    await page.waitForFunction(()=>[...document.querySelectorAll('.gs26-abort-why')].some(e=>/No live link/.test(e.textContent)),null,{timeout:15000});
    await button.click({force:true});
    await page.waitForFunction(re=>new RegExp(re).test(document.querySelector('.gs26-header-abort-menu')?.innerText||''),expected.source,{timeout:within});
    await page.waitForTimeout(2000);
    assert.deepEqual(posts,[{body:'"Abort"',auth:'Bearer ui-token'}],`${label}: one POST, never again`);
    assert.match(await button.innerText(),expected,`${label}: the text stays`);
    assert.deepEqual(errors,[]);
    console.log(`ok   ${label}: "${(await button.innerText()).replace(/\s+/g,' ')}", one POST`);
   }catch(error){failed++;console.log(`FAIL ${label}: ${error.message.split('\n')[0]}`);}
   finally{await context.close();}
  }
  if(failed){console.log(`${failed} cases failed`);process.exitCode=1;}else console.log(`PASS ABORT over HTTP: every end shown, none repeated (${cases.length} cases)`);
 } finally {await browser.close();server.closeAllConnections?.();await new Promise(resolve=>server.close(resolve));}
};
await new AsyncFunction('__import','assert','fs','http','path','process','test',body.replaceAll('import(','__import(')+'\nawait test({server,origin,browser,session});')(name=>import(name),assert,fs,http,path,process,test);
