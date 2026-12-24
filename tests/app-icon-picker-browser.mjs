// Browser layout audit of the actual native Rust picker rendered by
// native_picker_states_render_for_the_browser_audit. The web app has no picker.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
import {auditText} from './lib/text-audit.mjs';
import {settingsTextBounds} from './lib/settings-text-bounds.mjs';

const fixtures = process.env.GS_NATIVE_ICON_FIXTURES;
assert(fixtures, 'Set GS_NATIVE_ICON_FIXTURES to the directory written by the native Rust test');
const artifact = process.env.GS_UI_ARTIFACTS;
if (artifact) await fs.mkdir(artifact, {recursive: true});
const module = process.env.PLAYWRIGHT_MODULE;
const {chromium} = await import(module ? pathToFileURL(path.resolve(module)).href : 'playwright');
const browser = await chromium.launch({headless: true, executablePath: process.env.CHROME_BINARY});
const list = JSON.parse(await fs.readFile('icons/app-icons.json', 'utf8')).icons;
const themes = JSON.parse(await fs.readFile('assets/themes/presets.json', 'utf8')).presets;
const states = {current:'station', selected:'ubseds', applying:'dish', refused:'light', loading:null, unavailable:null};
let cases = 0;
try {
  for (const [width, height] of [[320,568], [375,812], [430,932], [1280,800]]) {
    for (const [state, selected] of Object.entries(states)) {
      for (const theme of ['default', 'light']) for (const scale of [1,2]) {
        const page = await browser.newPage({viewport:{width,height}});
        await page.goto(pathToFileURL(path.resolve(fixtures, state+'.html')).href);
        await page.evaluate(({theme,scale}) => {
          const style = document.documentElement.style;
          for (const [key,value] of Object.entries(theme)) {
            if (typeof value === 'string') style.setProperty('--gs26-'+key.replaceAll('_','-'), value);
          }
          style.setProperty('--gs26-app-text', theme.text_primary);
          style.setProperty('--gs-control-bg',theme.button_background);
          style.setProperty('--gs-control-text',theme.button_text);
          style.setProperty('--gs-control-border',theme.button_border);
          style.setProperty('--gs-field-bg',theme.panel_background_alt);
          style.setProperty('--gs-field-text',theme.text_primary);
          document.body.style.background = theme.app_background;
          if (scale===2) {
            const sizes = [...document.querySelectorAll('main,main *')].map(el=>[el, parseFloat(getComputedStyle(el).fontSize)]);
            for (const [el,size] of sizes) el.style.setProperty('font-size',2*size+'px','important');
          }
          return Promise.all([...document.images].map(img=>img.decode()));
        }, {theme:themes.find(row=>row.id===theme).theme, scale});
        // The label row matches Theme above it: muted text with its (i).
        assert.equal(await page.getByRole('button',{name:'About App icon',exact:true}).count(),1);
        if (state==='unavailable') {
          // No dead tiles: only the reason and Try again.
          assert.equal(await page.locator('[data-icon-choice]').count(),0);
          await page.getByRole('button',{name:'Try again',exact:true}).waitFor();
          assert.equal(await page.evaluate(()=>document.documentElement.scrollWidth>innerWidth),false);
          if(artifact) await page.screenshot({path:path.join(artifact,[state,width,theme,scale].join('-')+'.png'), fullPage:true});
          await page.close();
          cases++;
          continue;
        }
        const group = page.getByRole('group',{name:'App icon',exact:true});
        const tiles = group.getByRole('button');
        assert.equal(await page.locator('select,[data-current-icon]').count(),0);
        assert.equal(await tiles.count(),6);
        assert.deepEqual(await tiles.evaluateAll(items=>items.map(el=>el.dataset.iconChoice)),list.map(icon=>icon.id));
        assert.deepEqual(await tiles.evaluateAll(items=>items.filter(el=>el.getAttribute('aria-pressed')==='true').map(el=>el.dataset.iconChoice)),selected?[selected]:[]);
        for(const icon of list){
          const tile = group.getByRole('button',{name:icon.name.en,exact:true});
          assert.equal(await tile.count(),1);
          assert.equal(await tile.isDisabled(),['loading','applying'].includes(state));
          assert.equal(await tile.locator('img').evaluate(img=>img.naturalWidth),256);
        }
        if (state==='current'){
          // The label's (i) comes first, then the tiles.
          await page.keyboard.press('Tab');
          assert.equal(await page.locator(':focus').getAttribute('aria-label'),'About App icon');
          await page.keyboard.press('Tab');
          assert.equal(await page.locator(':focus').getAttribute('data-icon-choice'),'station');
          await page.keyboard.press('Tab');
          assert.equal(await page.locator(':focus').getAttribute('data-icon-choice'),'light');
          await page.keyboard.press('Shift+Tab');
          assert.equal(await page.locator(':focus').getAttribute('data-icon-choice'),'station');
        }
        const boxes = await tiles.evaluateAll(items=>items.map(el=>{
          const rect=el.getBoundingClientRect();
          const style=getComputedStyle(el);
          function luminance(color) {
            const [r,g,b]=color.match(/\d+(?:\.\d+)?/g).slice(0,3).map(n=>{const c=n/255;return c<=0.04045?c/12.92:((c+0.055)/1.055)**2.4});
            return r*.2126+g*.7152+b*.0722;
          }
          const [low,high]=[style.color,style.backgroundColor].map(luminance).sort((a,b)=>a-b);
          return {width:rect.width,height:rect.height,ratio:(high+.05)/(low+.05),overflow:el.scrollWidth>el.clientWidth+1};
        }));
        for(const box of boxes)assert(box.width>=44 && box.height>=44 && !box.overflow && box.ratio>=4.5,JSON.stringify({state,width,theme,scale,box}));
        const labelIssues = await group.locator('button span:not([aria-hidden])').evaluateAll(settingsTextBounds);
        assert.deepEqual(labelIssues, [], JSON.stringify({width,scale,state,labelIssues}));
        assert.equal(await page.evaluate(()=>document.documentElement.scrollWidth>innerWidth),false);
        const audit = await page.evaluate(auditText,{root:'main'});
        assert.deepEqual(audit.walls,[],JSON.stringify({width,scale,state,walls:audit.walls}));
        assert.deepEqual(audit.overlaps,[],JSON.stringify({width,scale,state,overlaps:audit.overlaps}));
        if(artifact) await page.screenshot({path:path.join(artifact,[state,width,theme,scale].join('-')+'.png'), fullPage:true});
        await page.close();
        cases++;
      }
    }
  }
} finally {
  await browser.close();
}
console.log('PASS native app icon tile grid: '+cases+' text, preview and layout checks');
