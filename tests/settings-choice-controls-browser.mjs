// Actual Wasm against the isolated navigation fixture; no station, radio or command.
// Settings rule: a choice with more than three options is a drop-down (<select>), not a
// button group. Walks every settings page (Client: each section; Ground Station: each
// section the administrator sees), opens every disclosure and fails on any button group
// or radio group with more than three options.
//
// A choice button is a button[aria-pressed], [role=radio] or [role=switch], or an
// input[type=radio] (alone or in its label); siblings of one parent are one group, as are
// radios sharing a name. Navigation (nav, [role=navigation|tablist|menu]) is not a choice.
// Choice buttons must say they are pressed (aria-pressed) — the Client source test
// (tests/test_settings_choice_controls.py) checks that for chip-styled toggles.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
const source=fs.readFileSync('tests/navigation-checklists.mjs','utf8'),boundary=source.indexOf('try {\n const context=');
if(boundary<0)throw Error('Navigation fixture boundary changed');
let fixture=source.slice(0,boundary).replace("process.env.PLAYWRIGHT_MODULE || 'playwright'",JSON.stringify(process.env.PLAYWRIGHT_MODULE?pathToFileURL(path.resolve(process.env.PLAYWRIGHT_MODULE)).href:import.meta.resolve('playwright')));
fixture+=`try {
 const MAX=3;
 const context=await browser.newContext({viewport:{width:1280,height:1000}});
 // A phone capability so the lock-screen status card is walked too.
 await context.addInitScript(({session,origin})=>{window.__gs26LiveStatusCapability={platform:'ios',os_version:'26.4',in_build:true,availability:2};localStorage.setItem('navigation-style','sidebar');localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));},{session,origin});
 await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});await context.routeWebSocket(url=>url.pathname==='/ws',s=>s.onMessage(()=>{}));
 const page=await context.newPage(),errors=[];page.on('pageerror',e=>errors.push(e.message));
 page.on('dialog',d=>d.dismiss());
 await page.goto(origin+'/dashboard');
 await page.getByRole('link',{name:'Settings',exact:true}).click();
 const settings=page.locator('.gs26-settings');await settings.waitFor();
 const violations=[],visited=[];
 async function check(where){
  await page.waitForTimeout(400);
  // Open every disclosure so collapsed choices are counted.
  await page.evaluate(()=>{for(const d of document.querySelectorAll('.gs26-settings details'))d.open=true;});
  await page.waitForTimeout(150);
  const found=await page.evaluate(max=>{
   const root=document.querySelector('.gs26-settings');if(!root)return [];
   const skip=e=>e.closest('nav,[role=navigation],[role=tablist],[role=menu],[role=menubar]');
   const isChoice=e=>e.matches('button[aria-pressed],[role=radio],[role=switch],input[type=radio]')||(e.matches('label')&&e.querySelector(':scope > input[type=radio]'));
   const text=e=>(e.getAttribute('aria-label')||e.textContent||e.value||'').trim().replace(/\\s+/g,' ').slice(0,40);
   const out=[];
   for(const parent of [root,...root.querySelectorAll('*')]){
    if(skip(parent))continue;
    // Named visual pickers (each choice is a picture: App icon artwork, Theme colour
    // previews) are the exception to the rule; each has its own accessibility and layout audit.
    if(parent.matches('[data-visual-picker="app-icon"],[data-visual-picker="theme"]'))continue;
    const kids=[...parent.children].filter(c=>isChoice(c)&&!skip(c));
    if(kids.length>max)out.push({kind:'buttons',options:kids.map(text),near:text(parent.closest('[data-settings-card],[aria-label],section,fieldset')||parent)});
   }
   const byName={};
   for(const r of root.querySelectorAll('input[type=radio][name]')){if(skip(r))continue;(byName[r.name]??=[]).push(r.closest('label')?text(r.closest('label')):r.value);}
   for(const [name,options] of Object.entries(byName))if(options.length>max)out.push({kind:'radios',name,options});
   return out;
  },MAX);
  visited.push(where);
  for(const v of found)violations.push({where,...v});
 }
 // Client.
 const scope=page.getByRole('navigation',{name:'Settings scope'});
 await scope.or(page.locator('[data-settings-tab]').first()).first().waitFor();
 if(await scope.count())await scope.getByRole('button',{name:'Client',exact:true}).click();
 const back=page.getByRole('button',{name:'Back to all settings',exact:true});
 if(await back.count())await back.click();
 // Account opens the account page (a dialog over Settings), not a Settings page.
 const sections=(await page.locator('[data-settings-tab]').evaluateAll(els=>els.map(e=>e.dataset.settingsTab))).filter(key=>key!=='account');
 assert(sections.length>=5,'client sections: '+sections);
 for(const key of sections){
  await page.locator('[data-settings-scope=client],'+'[data-settings-tab="'+key+'"]').first().waitFor();if(await page.locator('[data-settings-scope=client]').count())await page.locator('[data-settings-scope=client]').click();await page.locator('[data-settings-tab="'+key+'"]').click();
  await page.locator('[data-settings-header] [aria-current=page]').waitFor();
  await check('Client > '+key);
  if(await back.count()&&await back.isVisible())await back.click();
  await page.locator('[data-settings-tab]').first().waitFor();
 }
 // Ground Station: back to the first page (the Client / Ground Station choice).
 // "Settings" in the path.
 await page.locator('[data-settings-header] nav button').first().click();
 await scope.waitFor();
 assert(await scope.count(),'connected: Ground Station settings shown');
 await scope.getByRole('button',{name:'Ground Station',exact:true}).click();
 await page.waitForTimeout(800);
 // A list of category rows (named by aria-label); each opens its own page with a way back.
 const stationNav=page.getByRole('navigation',{name:'Ground Station settings sections'});
 await stationNav.waitFor();
 const stationSections=await stationNav.locator('[data-station-section]').evaluateAll(els=>els.map(e=>e.getAttribute('aria-label')));
 assert(stationSections.length>=7,'station sections: '+stationSections);
 const stationBack=page.getByRole('button',{name:'Back to all Ground Station settings',exact:true});
 for(const label of stationSections){
  await stationNav.getByRole('button',{name:label,exact:true}).click();
  await page.locator('[data-settings-header] [aria-current=page]').filter({hasText:label}).waitFor();
  await check('Ground Station > '+label);
  if(await stationBack.count()&&await stationBack.isVisible())await stationBack.click();
  await stationNav.waitFor();
 }
 console.log('VISITED '+JSON.stringify(visited));
 assert.deepEqual(violations,[],'settings choices with more than '+MAX+' options must be a select:\\n'+JSON.stringify(violations,null,1));
 assert.deepEqual(errors,[]);await context.close();
 console.log('PASS settings choice controls: no button or radio group over '+MAX+' options on '+visited.length+' settings pages');
}finally{await browser.close();server.close();}`;
try{await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64'));}catch(error){console.error(error.name+': '+error.message);process.exitCode=1;}
