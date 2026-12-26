// The phone apps' left-edge back swipe in the actual Wasm against a synthetic station
// (assets/browser/edge_swipe.js; the web build does not install it, so the test injects
// the same file first, as the iOS and Android shells run it). On a phone-sized page with
// touch: a swipe from the edge goes up one Settings level and closes the account page;
// a vertical scroll from the edge and a swipe from the middle do nothing. No commands.
import fs from 'node:fs';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
const source=fs.readFileSync('tests/navigation-checklists.mjs','utf8');
const boundary=source.indexOf('try {\n const context=');
if(boundary<0)throw Error('Navigation fixture boundary changed');
let fixture=source.slice(0,boundary).replace("process.env.PLAYWRIGHT_MODULE || 'playwright'",JSON.stringify(process.env.PLAYWRIGHT_MODULE?pathToFileURL(path.resolve(process.env.PLAYWRIGHT_MODULE)).href:import.meta.resolve('playwright')));
fixture+=`try {
 const context=await browser.newContext({viewport:{width:390,height:844},isMobile:true,hasTouch:true});
 await context.addInitScript(({session,origin})=>{if(!URL.parse)URL.parse=(a,b)=>{try{return new URL(a,b)}catch{return null}};localStorage.setItem('navigation-style','sidebar');localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));},{session,origin});
 await context.addInitScript({path:path.resolve('assets/browser/edge_swipe.js')});
 const commands=[],errors=[];await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});await context.routeWebSocket(url=>url.pathname==='/ws',s=>s.onMessage(data=>commands.push(String(data))));
 const page=await context.newPage();page.setDefaultTimeout(60000);page.on('pageerror',e=>errors.push(e.message));await page.goto(origin+'/dashboard');
 const cdp=await context.newCDPSession(page);
 const swipe=async(x0,y0,x1,y1)=>{const steps=8;await cdp.send('Input.dispatchTouchEvent',{type:'touchStart',touchPoints:[{x:x0,y:y0}]});for(let i=1;i<=steps;i++){await cdp.send('Input.dispatchTouchEvent',{type:'touchMove',touchPoints:[{x:x0+(x1-x0)*i/steps,y:y0+(y1-y0)*i/steps}]});await page.waitForTimeout(12);}await cdp.send('Input.dispatchTouchEvent',{type:'touchEnd',touchPoints:[]});await page.waitForTimeout(500);};
 const rail=page.locator('#gs26-sidebar-navigation');
 const toggle=page.getByRole('button',{name:'Show navigation sidebar',exact:true});await toggle.waitFor();await toggle.click();
 await rail.getByRole('link',{name:'Settings',exact:true}).click();
 const header=page.locator('[data-settings-header]');await header.waitFor();
 await page.locator('[data-settings-scope=client]').click();
 const sections=page.getByRole('navigation',{name:'Settings sections'});await sections.waitFor();
 await sections.locator('button[data-settings-tab="general"]').click();
 await header.getByRole('heading',{name:/General/}).waitFor();
 // A vertical move from the edge scrolls, it does not go back.
 await swipe(8,600,14,300);
 assert.equal(await header.getByRole('heading',{name:/General/}).count(),1,'a vertical scroll from the edge stays on the page');
 // From the middle of the screen: not a back swipe.
 await swipe(150,400,330,405);
 assert.equal(await header.getByRole('heading',{name:/General/}).count(),1,'a swipe from the middle stays on the page');
 // From the edge, sideways: one level up, then out of Settings.
 await swipe(6,400,170,410);await sections.waitFor();
 assert.equal(await page.locator('.gs26-settings').count(),1,'one level up: the Client list');
 await swipe(6,400,170,410);await swipe(6,400,170,410);
 await page.locator('.gs26-settings').waitFor({state:'detached'});
 // The account page closes too.
 if(!await rail.getByRole('link',{name:'Account',exact:true}).isVisible())await toggle.click();
 await rail.getByRole('link',{name:'Account',exact:true}).click();
 const dialog=page.getByRole('dialog',{name:'Account',exact:true});await dialog.waitFor();
 await swipe(6,400,170,410);await dialog.waitFor({state:'detached'});
 // The layout editor's drag lists opt out of the swipe in the real page (whether
 // edge_swipe.js honours that is tests/edge-swipe.test.cjs; DevTools touch input cannot
 // drive a held drag faithfully here).
 const {openLayoutEditor}=await import(${JSON.stringify(pathToFileURL(path.resolve('tests/layout-editor-helpers.mjs')).href)});
 if(!await rail.getByRole('link',{name:'Settings',exact:true}).isVisible())await toggle.click();
 await rail.getByRole('link',{name:'Settings',exact:true}).click();await page.locator('.gs26-settings').first().waitFor();
 await openLayoutEditor(page,'pages');
 const editor=page.locator('#gs26-layout-editor');
 const lists=editor.locator('.gs26-le-list');await lists.first().waitFor();
 assert.deepEqual([...new Set(await lists.evaluateAll(ls=>ls.map(l=>l.getAttribute('data-edge-swipe'))))],['off'],'every drag list opts out');
 await editor.locator('header button').first().click();
 if(await page.locator('.gs26-settings').count())await page.locator('[data-settings-close]').click();
 await page.locator('.gs26-settings').waitFor({state:'detached'});
 assert(!commands.some(raw=>{try{return Boolean(JSON.parse(raw).cmd)}catch{return false}}),'swiping sends no command');
 assert.deepEqual(errors,[]);await context.close();console.log('PASS actual Wasm: the left-edge swipe goes back through Settings and closes the account page; vertical and mid-screen swipes do not');
}finally{await browser.close();await new Promise(r=>server.close(r));}`;
try{await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64'));}catch(error){console.error(error.name+': '+error.message);process.exitCode=1;}
