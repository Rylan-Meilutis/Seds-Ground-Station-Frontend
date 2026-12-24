// Real Wasm app. Open a Settings explanation and verify the corresponding control stays on its page.
import fs from 'node:fs';
import path from 'node:path';
import {pathToFileURL} from 'node:url';

const source = fs.readFileSync('tests/navigation-checklists.mjs','utf8');
const end = source.indexOf('try {\n const context=');
if (end < 0) throw Error('Navigation fixture boundary changed');
const engine = process.env.PLAYWRIGHT_MODULE ? pathToFileURL(path.resolve(process.env.PLAYWRIGHT_MODULE)).href : import.meta.resolve('playwright');
const harness = source.slice(0,end).replace("process.env.PLAYWRIGHT_MODULE || 'playwright'",JSON.stringify(engine));

async function verify(browser, origin, session) {
  const assert = (await import('node:assert/strict')).default;
  const files = await import('node:fs/promises');
  const output = process.env.GS_UI_ARTIFACTS;
  if (output) await files.mkdir(output,{recursive:true});
  for(const [width,height] of [[430,932],[375,812],[320,568],[1280,800]]) {
    for (const theme of ['default','light']) for (const scale of [1,2]) {
      const context = await browser.newContext({viewport:{width,height},hasTouch:width < 600});
      try {
        const writes = [];
        await context.route('**/*', route => {
          const request = route.request();
          if (new URL(request.url()).origin !== origin) return route.abort();
          if (!['GET','HEAD'].includes(request.method())) {
            if (new URL(request.url()).pathname !== '/api/i18n/translate') writes.push(request.method());
            return route.abort();
          }
          return route.continue();
        });
        await context.routeWebSocket(()=>true, socket=>socket.onMessage(()=>{}));
        await context.addInitScript(({origin,session,theme})=>{
          localStorage.setItem('navigation-style','sidebar');
          localStorage.setItem('gs_theme_preset',theme);
          localStorage.setItem('auth_session_v1', JSON.stringify({entries:[{host_scope:origin,
            updated_at_ms:Date.now(),session:{token:'ui-token',remember_me:true,session}}]}));
        },{origin,session,theme});
        const page = await context.newPage();
        page.setDefaultTimeout(12000);
        await page.goto(origin+'/dashboard');
        const settings = page.locator('a[aria-label=Settings]').first();
        await settings.waitFor({state:'attached'});
        for(const caption of ['Expand sidebar','Show navigation sidebar']){
          if(await settings.isVisible())break;
          const toggle=page.getByRole('button',{name:caption,exact:true});
          if(await toggle.isVisible())await toggle.click();
        }
        await settings.click();
        await page.locator('[data-settings-scope=client],'+'[data-settings-tab=general]').first().waitFor();if(await page.locator('[data-settings-scope=client]').count())await page.locator('[data-settings-scope=client]').click();await page.locator('[data-settings-tab=general]').click();
        const field = page.getByRole('radiogroup',{name:'Theme',exact:true});
        await field.waitFor();
        const trigger = page.getByRole('button',{name:/^About Theme$/i});
        await trigger.click();
        const dialog = page.getByRole('dialog',{name:/^Theme$/i});
        await dialog.waitFor();
        const value = await field.locator('[aria-checked=true]').getAttribute('data-theme-choice');
        const markup = await dialog.evaluate(el => ({
          text: [...el.querySelectorAll('p')].map(p=>p.textContent.trim()),
          elements:[...el.querySelectorAll('*')].map(n=>n.localName),
          fieldInside: Boolean(el.querySelector('select,input,textarea,[contenteditable],a[href]'))
        }));
        assert(markup.text.length && markup.text.every(Boolean));
        assert.equal(markup.fieldInside,false);
        assert(markup.elements.every(tag=>['h2','p','footer','button'].includes(tag)));
        assert.equal(await dialog.getByRole('button').count(),1);
        const close = dialog.getByRole('button',{name:'Close',exact:true});
        if(scale === 2) await dialog.evaluate(el=>{
          const nodes=[el,...el.querySelectorAll('*')];
          const sizes=nodes.map(n=>parseFloat(getComputedStyle(n).fontSize));
          nodes.forEach((n,i)=>n.style.setProperty('font-size',sizes[i]*2+'px','important'));
        });
        assert(await dialog.evaluate(el=>el.scrollWidth<=el.clientWidth+1));
        if(output) await page.screenshot({path:output+'/'+[width,theme,scale].join('-')+'.png'});
        await close.click();
        await dialog.waitFor({state:'hidden'});
        await trigger.click();
        await dialog.waitFor();
        await dialog.getByRole('button',{name:'Close'}).press('Escape');
        await dialog.waitFor({state:'hidden'});
        assert.equal(await field.locator('[aria-checked=true]').getAttribute('data-theme-choice'),value);
        assert.deepEqual(writes,[]);
        console.log('PASS',width,theme,scale);
      } finally { await context.close(); }
    }
  }
}
const run = 'try {await ('+verify.toString()+')(browser,origin,session)} finally {await browser.close();await new Promise(resolve=>server.close(resolve))}';
try { await import('data:text/javascript;base64,'+Buffer.from(harness+run).toString('base64')); }
catch (error) {console.error(error.message);process.exitCode=1;}
