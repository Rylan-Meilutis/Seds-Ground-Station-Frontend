// Exercise the shipped audience page with an isolated station fixture.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

const playwright = process.env.PLAYWRIGHT_MODULE
  ? await import(pathToFileURL(process.env.PLAYWRIGHT_MODULE).href)
  : await import('playwright');
const browser = await playwright.chromium.launch({
  ...(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {}),
  args: ['--no-sandbox', '--disable-dev-shm-usage'],
});
const origin = 'http://fixture.invalid';
const root = path.resolve('station_ui');
const html = await fs.readFile(path.join(root, 'pages/program.html'));
let live = false;
let deny = false;
const writes = [];
const mediaReads = [];
const page = await browser.newPage();
const output = process.env.MAIN_STREAM_SHOTS;
async function capture(state) {
  if (!output) return;
  await fs.mkdir(output,{recursive:true});
  for (const width of [320,375,430,1280]) {
    await page.setViewportSize({width,height:width===1280?800:932});
    for (const theme of ['light','dark']) {
      await page.emulateMedia({colorScheme:theme});
      for (const scale of [1,2]) {
        await page.evaluate(factor => {document.documentElement.style.fontSize=(factor*100)+'%';},scale);
        await page.screenshot({path:path.join(output,state+'-'+width+'-'+theme+'-'+scale+'x.png')});
      }
    }
  }
}
try {
  await page.route('**/*', async route => {
    const request = route.request();
    const url = new URL(request.url());
    if (url.origin !== origin) return route.abort();
    if (request.method() !== 'GET') writes.push(url.pathname);
    if (url.pathname === '/api/media-assets/program') return route.fulfill({contentType:'text/html', body:html});
    if (url.pathname === '/api/media-assets/program/state') {
      if (deny) return route.fulfill({status:403,body:'Programme unavailable'});
      return route.fulfill({json:{
        main_stream:{live,logo_url:null}, broadcast:{layout:live?'hero':'splash',label:'Desk camera',tiles:[],delay_seconds:3},
        server_now_ms:1700000000000, streams:[], telemetry:null, studio:null,
      }});
    }
    if (url.pathname.startsWith('/assets/')) {
      const name = path.basename(url.pathname);
      try {return await route.fulfill({contentType:'text/javascript',body:await fs.readFile(path.join(root,'scripts',name))});}
      catch {return route.fulfill({status:404,body:''});}
    }
    if (url.pathname.includes('/hls/') || url.pathname.includes('/recordings/')) mediaReads.push(url.pathname);
    return route.fulfill({status:404,body:''});
  });
  await page.goto(origin+'/api/media-assets/program?clean=1');
  if (process.env.MAIN_STREAM_BASELINE) await capture('before');
  const splash = page.getByRole('status').filter({hasText:'Stream coming soon'});
  await splash.waitFor({timeout:5000});
  assert.equal(await page.locator('#programme-splash img:visible').count(), 0);
  await capture('stopped');
  live = true;
  await splash.waitFor({state:'hidden',timeout:5000});
  await capture('programme');
  live = false;
  await splash.waitFor({timeout:5000});
  deny = true;
  await page.locator('#programme-splash').getByText('Programme unavailable').waitFor({timeout:5000});
  await capture('unavailable');
  assert.deepEqual(mediaReads, []);
  assert.deepEqual(writes, []);
  console.log('4 audience states passed, zero publication requests and zero media reads.');
} finally {await browser.close();}
