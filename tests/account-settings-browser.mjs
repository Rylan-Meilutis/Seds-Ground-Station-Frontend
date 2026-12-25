// Actual Wasm against a synthetic station: the account page (opened from the
// sidebar's Account or the Account row in Settings, the same dialog) names
// the signed-in account and offers Sign out; the place the watch points to
// for its direct link. No command execution.
// Build with `dx build --platform web`, then run with Node and Playwright.
import fs from 'node:fs';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
const source=fs.readFileSync('tests/navigation-checklists.mjs','utf8');
const boundary=source.indexOf('try {\n const context=');
if(boundary<0)throw Error('Navigation fixture boundary changed');
let fixture=source.slice(0,boundary).replace("process.env.PLAYWRIGHT_MODULE || 'playwright'",JSON.stringify(process.env.PLAYWRIGHT_MODULE?pathToFileURL(path.resolve(process.env.PLAYWRIGHT_MODULE)).href:import.meta.resolve('playwright')));
fixture+=`try {
 const context=await browser.newContext({viewport:{width:1440,height:1000}});
 await context.addInitScript(({session,origin})=>{if(!URL.parse)URL.parse=(a,b)=>{try{return new URL(a,b)}catch{return null}};localStorage.setItem('navigation-style','sidebar');localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));},{session,origin});
 const commands=[],errors=[];await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});await context.routeWebSocket(url=>url.pathname==='/ws',s=>s.onMessage(data=>commands.push(data)));
 const page=await context.newPage();page.setDefaultTimeout(60000);page.on('pageerror',e=>errors.push(e.message));await page.goto(origin+'/dashboard');
 await page.getByRole('link',{name:'Settings',exact:true}).click();
 // On a station's dashboard the first page is the Client / Ground Station choice.
 await page.getByRole('navigation',{name:'Settings scope'}).getByRole('button',{name:'Client',exact:true}).click();
 const sections=page.getByRole('navigation',{name:'Settings sections'});await sections.waitFor();
 const account=sections.locator('button[data-settings-tab="account"]');
 assert.equal(await account.count(),1,'Account is a Client settings section');
 assert.equal(await sections.locator('button').first().getAttribute('data-settings-tab'),'account','Account comes first');
 assert.match(await account.getAttribute('title'),/^Signed in as ui-test/);
 assert.equal(await sections.locator('button[data-settings-tab="watch"]').count(),0,'no Watch section without a watch bridge');
 assert.equal(await account.locator('xpath=..').locator('.gs26-settings-row-caret').count(),0,'Account opens its page: no parts listed in Settings');
 await account.click();
 // The Settings row opens the one account page (a dialog above Settings), not a Settings section.
 const dialog=page.getByRole('dialog',{name:'Account',exact:true});await dialog.waitFor();
 assert.equal(await page.locator('[data-account-dialog]').count(),1);
 const card=dialog.getByTestId('account-settings');await card.waitFor();
 assert.equal(await page.locator('.gs26-settings [data-testid="account-settings"]').count(),0,'no account copy inside Settings');
 assert.match(await card.innerText(),/Signed in as ui-test on /);
 assert.match(await card.innerText(),/This account can send commands/);
 assert.equal(await card.getByRole('button',{name:'Sign out',exact:true}).count(),1);
 // Escape (and the system Back) close the account page; Settings stays on its list.
 await page.keyboard.press('Escape');await dialog.waitFor({state:'detached'});await sections.waitFor();
 await account.click();await dialog.waitFor();
 await page.goBack();await dialog.waitFor({state:'detached'});await sections.waitFor();
 // The sidebar's Account opens the same page, never a panel inside the current page.
 await page.locator('[data-settings-close]').click();await page.locator('.gs26-settings').waitFor({state:'detached'});
 await page.locator('#gs26-sidebar-navigation').getByRole('link',{name:'Account',exact:true}).click();
 await dialog.waitFor();assert.equal(await page.locator('.gs26-rail-account').count(),0,'no account panel in the page');
 assert.equal(await dialog.getByTestId('account-settings').count(),1);
 await dialog.getByRole('button',{name:'Close',exact:true}).click();await dialog.waitFor({state:'detached'});
 assert.deepEqual(commands,[],'opening Account sends nothing');
 assert.deepEqual(errors,[]);await context.close();console.log('PASS actual Wasm: Account (sidebar or Settings row) opens the one account page: the signed-in account, its command permission and Sign out');
}finally{await browser.close();await new Promise(r=>server.close(r));}`;
try{await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64'));}catch(error){console.error(error.name+': '+error.message);process.exitCode=1;}
