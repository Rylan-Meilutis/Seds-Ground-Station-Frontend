// The same isolated, read-only dashboard fixture is used for the before and after captures.
import fs from 'node:fs';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
import assert from 'node:assert/strict';
const source = fs.readFileSync('tests/navigation-checklists.mjs', 'utf8');
const boundary = source.indexOf('try {\n const context=');
assert(boundary > 0, 'Navigation fixture is available');
const browserModule = process.env.PLAYWRIGHT_MODULE
  ? pathToFileURL(path.resolve(process.env.PLAYWRIGHT_MODULE)).href : import.meta.resolve('playwright');
const harness = source.slice(0, boundary).replace("process.env.PLAYWRIGHT_MODULE || 'playwright'", JSON.stringify(browserModule));

async function verify(browser, origin, session) {
  const assert = (await import('node:assert/strict')).default;
  const fs = await import('node:fs/promises');
  const before = process.env.GS_SETTINGS_BEFORE === '1';
  const priorMenu = process.env.GS_TOOLS_TRIM_BEFORE === '1';
  const dir = process.env.GS_UI_ARTIFACTS;
  if (dir) await fs.mkdir(dir, {recursive:true});
  const {auditText} = await import(process.env.GS_SETTINGS_TEXT_AUDIT);
  const signedIn = {authenticated:true, anonymous:false, username:'sample-viewer', roles:[],
    permissions:{view_data:true, voice_transmit:true, send_commands:false}};
  const widths = [[430,932],[375,812],[320,568],[1280,800]];
  const {settingsTextBounds} = await import(process.env.GS_SETTINGS_BOUNDS);
  const issues = [];
  const sizes = [];
  let captures=0, checks=0;
  for (const [width,height] of widths) for (const theme of ['default','light']) for (const scale of [1,2]) {
    Object.assign(session,signedIn);
    const context = await browser.newContext({viewport:{width,height},hasTouch:width < 600});
    const errors=[], writes=[];
    try {
      await context.route('**/*', route => {
        const req=route.request(), url=new URL(req.url());
        if (url.origin !== origin) return route.abort();
        if (req.method() !== 'GET' && req.method() !== 'HEAD') {
          if (url.pathname !== '/api/i18n/translate') writes.push(url.pathname);
          return route.abort();
        }
        return route.continue();
      });
      await context.routeWebSocket(()=>true, s => {
        if (new URL(s.url()).pathname !== '/ws') return;
        const timer=setInterval(()=>s.send(JSON.stringify({ty:'NetworkTime',data:{timestamp_ms:Date.now()}})),500);
        s.onClose(()=>clearInterval(timer));
      });
      // A device with a working compass: Antenna aim is offered only there.
      await context.addInitScript(()=>setInterval(()=>dispatchEvent(new DeviceOrientationEvent('deviceorientationabsolute',{alpha:10,beta:80,gamma:0,absolute:true})),200));
      await context.addInitScript(({origin,session,theme})=>{
        if (location.origin !== origin || parent !== window) return;
        if (!URL.parse) URL.parse=(a,b)=>{try{return new URL(a,b)}catch{return null}};
        localStorage.setItem('navigation-style','sidebar');
        localStorage.setItem('gs_theme_preset',theme);
        localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),
          session:{token:'ui-token',session,remember_me:true}}]}));
      },{origin,session,theme});
      const page=await context.newPage();
      page.setDefaultTimeout(10000);
      page.on('pageerror',e=>errors.push(e.message));
      await page.goto(origin+'/dashboard');
      const menu=page.locator('details.gs26-utility-menu'), toggle=page.locator('.gs26-header-menu-toggle');
      const button=(name)=>menu.getByRole('button',{name,exact:true,includeHidden:true});
      await button('Reload').waitFor({state:'attached'});
      if (await toggle.isVisible()) await toggle.click();
      if (!await menu.evaluate(el=>el.open)) await menu.locator(':scope > summary').click();
      await button('Reload').waitFor();
      const save=async(state, scope)=>{
        // Return to the original sizes before entering another Settings view.
        if (scale===2) await scope.evaluate(el=>{
          for (const [node,value,priority] of window.settingsTestFonts || []) {
            if (value) node.style.setProperty('font-size',value,priority);
            else node.style.removeProperty('font-size');
          }
          const nodes=[el,...el.querySelectorAll('*')];
          const sizes=nodes.map(node=>parseFloat(getComputedStyle(node).fontSize));
          window.settingsTestFonts=nodes.map(node=>[node,node.style.getPropertyValue('font-size'),node.style.getPropertyPriority('font-size')]);
          nodes.forEach((node,i)=>node.style.setProperty('font-size',sizes[i]*2+'px','important'));
        });
        if (state==='client' || state==='layout') {
          // The header row's buttons (Back, the path, Close).
          const scopeButtons=page.locator('[data-settings-header]').getByRole('button');
          const targets=state==='client'
            ? scope.locator('[data-settings-tab]')
            : scope.getByRole('button',{name:/^(Arrange (pages|dashboard|data|watch)|Show launch aggregate)$/i});
          for (const rows of [scopeButtons,targets]) {
            assert((await rows.count())>0,state+' text targets mounted');
            for (const issue of await rows.evaluateAll(settingsTextBounds)) {
              issues.push([state,width,theme,scale,issue].join(' '));
            }
          }
        }
        if (state==='client') {
          const aligned=await scope.locator('[data-settings-tab] > span').evaluateAll(labels=>{
            const starts=labels.map(label=>label.getBoundingClientRect().left);
            return Math.max(...starts)-Math.min(...starts)<=1;
          });
          if (!aligned) issues.push([state,width,theme,scale,'category labels are not aligned'].join(' '));
        }
        if (state==='layout') {
          const fits=await scope.getByText('Dashboard',{exact:true}).first().evaluate(heading=>{
            const row=heading.parentElement, card=row.parentElement.getBoundingClientRect();
            return [...row.children].every(el=>{
              const rect=el.getBoundingClientRect();
              return rect.left>=card.left-1 && rect.right<=card.right+1;
            });
          });
          if (!fits) issues.push([state,width,theme,scale,'Dashboard heading extends outside its card'].join(' '));
        }
        if (['client','account','appearance'].includes(state)) {
          const clipped=await scope.evaluate(node=>{
            for (let parent=node;parent;parent=parent.parentElement) {
              const style=getComputedStyle(parent);
              if (['auto','scroll','hidden'].includes(style.overflowX) && parent.scrollWidth>parent.clientWidth+1) {
                return {width:parent.clientWidth,content:parent.scrollWidth};
              }
            }
            return null;
          });
          if (clipped) issues.push([state,width,theme,scale,'horizontal scroll',JSON.stringify(clipped)].join(' '));
        }
        if (state==='account') {
          const identity=scope.locator('p').first();
          await identity.scrollIntoViewIfNeeded();
          for (const issue of await identity.evaluateAll(settingsTextBounds)) {
            issues.push([state,width,theme,scale,issue].join(' '));
          }
        }
        if (state==='appearance') {
          // Theme cards: every name is shown in full inside its card.
          const cards=scope.locator('[data-theme-choice]');
          await cards.first().scrollIntoViewIfNeeded();
          for (const issue of await scope.locator('[data-theme-choice] > span:not([aria-hidden])').evaluateAll(settingsTextBounds)) issues.push([state,width,theme,scale,issue].join(' '));
          const clipped=await cards.evaluateAll(list=>list.filter(card=>card.scrollWidth>card.clientWidth+1).map(card=>card.textContent));
          for (const name of clipped) issues.push([state,width,theme,scale,'clipped theme card',name].join(' '));
        }
        if (dir) {
          const picture=async name=>{
            await page.screenshot({path:dir+'/'+[name,width,theme,scale].join('-')+'.png',animations:'disabled'});
            captures++;
          };
          if (state==='client') await scope.locator('[data-settings-tab=account]').scrollIntoViewIfNeeded();
          await picture(state);
          if (state==='client') {
            await scope.locator('[data-settings-tab=maintenance]').scrollIntoViewIfNeeded();
            await picture('client-maintenance');
          }
          if (state==='layout') {
            await scope.getByRole('button',{name:'Arrange dashboard',exact:true}).scrollIntoViewIfNeeded();
            await picture('layout-buttons');
          }
        }
      };
      // Antenna aim joins once the compass probe has seen a reading.
      if (!before) await button('Antenna aim').waitFor({state:'attached'});
      for (const name of ['Clear all graphs','Reload']) assert.equal(await button(name).count(),1,name);
      assert.equal(await button('Version').count(),before||priorMenu?1:0,'Version belongs in Settings About');
      assert.equal(await button('Mic controls').count(),before?0:1,'Mic controls is in Tools with the existing voice grant');
      assert.equal(await button('Antenna aim').count(),before?0:1,'Antenna aim is in Tools');
      assert.equal(await menu.getByRole('button',{name:/^Sign (in|out)/i,includeHidden:true}).count(),before?1:0);
      assert.equal(await button('Change station').count(),0,'hosted web stays at its origin');
      await save('tools',menu);
      if (!before) {
        const pane=menu.locator(':scope > div');
        const overflow=await pane.evaluate(e=>e.scrollWidth-e.clientWidth);
        assert(overflow<=1,'Tools content fits at '+width+'/'+scale+': '+overflow);
        for (const name of ['Mic controls','Antenna aim']) {
          const row=button(name);
          const size=await row.boundingBox();
          assert(size && size.height>=43.5 && size.x>=-1 && size.x+size.width<=width+1,name+' target at '+width+' '+JSON.stringify(size));
        }
        for (const row of await pane.locator('button:visible').all()) {
          const overlaps=await row.evaluate(el=>{
            const walker=document.createTreeWalker(el,NodeFilter.SHOW_TEXT);
            for(let node=walker.nextNode();node;node=walker.nextNode()) {
              const range=document.createRange();
              range.selectNodeContents(node);
              const rects=[...range.getClientRects()].filter(r=>r.width>0&&r.height>0);
              for(let i=1;i<rects.length;i++) {
                if(rects[i].top>rects[i-1].top && rects[i-1].bottom-rects[i].top>0.25*rects[i].height) return true;
              }
            }
            return false;
          });
          assert(!overlaps,'wrapped tool label overlaps at '+width+'/'+scale+': '+await row.innerText());
        }
        assert.deepEqual(await page.evaluate(auditText,{root:'details.gs26-utility-menu > div'}),{walls:[],overlaps:[]},'Tools text');
      }
      if (priorMenu) {
        await button('Version').click();
        const version=page.getByRole('heading',{name:'Version',exact:true});
        await version.waitFor();
        await save('about',version.locator('..'));
        await page.getByRole('button',{name:'Close',exact:true}).last().click();
      } else if (await toggle.isVisible()) await toggle.click(); else await menu.locator(':scope > summary').click();
      const settings=page.locator('a[aria-label="Settings"]').first();
      for (const name of ['Expand sidebar','Show navigation sidebar']) {
        if (await settings.isVisible()) break;
        const sidebar=page.getByRole('button',{name,exact:true});
        if (await sidebar.isVisible()) await sidebar.click();
      }
      await settings.click();
      const shell=page.locator('.gs26-settings');
      const account=shell.locator('[data-settings-tab=account]');
      // On a station's dashboard the first page is the Client / Ground Station choice.
      await shell.locator('[data-settings-scope=client]').or(account).first().waitFor();
      if(await shell.locator('[data-settings-scope=client]').count())await shell.locator('[data-settings-scope=client]').click();
      await account.waitFor();
      const categories=shell.getByRole('navigation',{name:'Settings sections'});
      await save('client',shell);
      assert.equal(await categories.locator('[data-settings-tab=station]').count(),0,'web has no connection chooser');
      if (!before && !priorMenu) {
        await shell.locator('[data-settings-scope=client],'+'[data-settings-tab=about]').first().waitFor();if(await shell.locator('[data-settings-scope=client]').count())await shell.locator('[data-settings-scope=client]').click();await categories.locator('[data-settings-tab=about]').click();
        const version=shell.getByRole('heading',{name:'Version',exact:true});
        await version.waitFor();
        const aboutBody=version.locator('..');
        await save('about',aboutBody);
        const fits=await aboutBody.evaluate(body=>{
          const bounds=body.getBoundingClientRect();
          return body.scrollWidth<=body.clientWidth+1 && [...body.querySelectorAll('div')].every(card=>{
            const rect=card.getBoundingClientRect();
            return rect.left>=Math.max(0,bounds.left)-1 && rect.right<=Math.min(innerWidth,bounds.right)+1;
          });
        });
        assert(fits,'Version cards fit within Settings at '+width+'px and '+scale+'x text');
        const splitWords=await aboutBody.evaluate(body=>{
          const walker=document.createTreeWalker(body,NodeFilter.SHOW_TEXT);
          const words=[];
          for(let node=walker.nextNode();node;node=walker.nextNode()) {
            for(const token of node.textContent.matchAll(/[\p{L}\p{N}]+/gu)) {
              const range=document.createRange();range.setStart(node,token.index);range.setEnd(node,token.index+token[0].length);
              const tops=[...range.getClientRects()].filter(rect=>rect.width&&rect.height).map(rect=>Math.round(rect.top));
              if(new Set(tops).size>1) words.push(token[0]);
            }
          }
          return [...new Set(words)];
        });
        assert.deepEqual(splitWords,[],'About words stay intact at '+width+'px and '+scale+'x text');
        await (async b=>{if(await b.count()&&await b.isVisible())await b.click();})(shell.getByRole('button',{name:'Back to all settings'}));
      } else {
        assert.equal(await categories.locator('[data-settings-tab=about]').count(),0);
      }
      assert.equal(await shell.getByRole('button',{name:'Change station',exact:true}).count(),0);
      if (!before && !priorMenu) {
        await shell.locator('[data-settings-scope=client],'+'[data-settings-tab=layout]').first().waitFor();if(await shell.locator('[data-settings-scope=client]').count())await shell.locator('[data-settings-scope=client]').click();await categories.locator('[data-settings-tab=layout]').click();
        await shell.getByRole('heading',{name:'Layout',exact:true}).waitFor();
        await shell.getByRole('combobox',{name:'Navigation',exact:true}).waitFor();
        assert.equal(await shell.locator('[data-tools-settings]').count(),0,'Layout has no tool ordering controls');
        // The page itself; on a wide window the list beside it has its own Tools row.
        assert.equal(await shell.locator('.gs26-settings-page').getByText('Tools',{exact:true}).count(),0,'Layout has no Tools section');
        await save('layout',shell);
        await (async b=>{if(await b.count()&&await b.isVisible())await b.click();})(shell.getByRole('button',{name:'Back to all settings'}));
      }
      // The Account row opens the account page (a dialog above Settings), not a Settings section.
      await account.click();
      const card=page.locator('[data-account-dialog] [data-testid=account-settings]');
      await card.getByRole('button',{name:'Sign out',exact:true}).waitFor();
      await save('account',card);
      if (!before) {
        assert(await card.evaluate(el=>el.scrollWidth<=el.clientWidth+1),'Account text fits the card at '+width+'/'+scale);
      }
      await page.locator('[data-account-close]').click();await page.locator('[data-account-dialog]').waitFor({state:'detached'});
      await shell.locator('[data-settings-scope=client],'+'[data-settings-tab=general]').first().waitFor();if(await shell.locator('[data-settings-scope=client]').count())await shell.locator('[data-settings-scope=client]').click();await shell.locator('[data-settings-tab=general]').click();
      const appearance=shell.locator('.gs26-settings-appearance');
      await appearance.waitFor();
      await appearance.scrollIntoViewIfNeeded();
      await save('appearance',appearance);
      assert.equal(await shell.getByRole('button',{name:'Aim antenna',exact:true}).count(),before?1:0);
      assert.equal(await shell.locator('[data-app-icon-picker], [data-icon-choice]').count(),0);
      assert.deepEqual(writes,[],'no station writes');
      assert.deepEqual(errors,[]);
      checks++;
      console.log('PASS',width,height,theme,scale);
    } finally {await context.close();}
  }
  console.log(JSON.stringify({checks,captures,before}));
  if (dir) await fs.writeFile(dir+'/../text-measurements.json',JSON.stringify({issues,sizes},null,2));
  assert.deepEqual(issues, [], 'Settings text stays readable: ' + issues.join(' | '));
}
process.env.GS_SETTINGS_TEXT_AUDIT=pathToFileURL(path.resolve('tests/lib/text-audit.mjs')).href;
process.env.GS_SETTINGS_BOUNDS=pathToFileURL(path.resolve('tests/lib/settings-text-bounds.mjs')).href;
const end='try {await ('+verify.toString()+')(browser,origin,session);} finally {await browser.close(); await new Promise(r=>server.close(r));}';
try { await import('data:text/javascript;base64,'+Buffer.from(harness+end).toString('base64')); }
catch(error) {console.error(error.message);process.exitCode=1;}
