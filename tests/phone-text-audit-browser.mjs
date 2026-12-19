// Phone text audit (docs/ui-text.md) at the iPhone Pro Max size, 430x932:
// on every page the audit covered, no block of running text is taller than
// three lines and no text meets other text or a control it is not part of
// (tests/lib/text-audit.mjs). Explanations sit behind the heading's (i). Also:
// the Dashboard is one grid (every normal card the same width), Detailed Info
// shows durations, and the station's Voice chat and Cameras pages (embedded
// in the app) have no empty bar, no stray separator, equal same-row buttons
// and same-size audio output radios.
//
// Demo mode at /preview of the web bundle (GS_PREVIEW_URL, default
// http://127.0.0.1:19096) and station_ui served on loopback; no station.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
import {firstTime, portableFile, replaceFile} from './r1-portable-fixtures.mjs';
const {chromium} = await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const {auditText} = await import(pathToFileURL(path.resolve('tests/lib/text-audit.mjs')).href);
const base = (process.env.GS_PREVIEW_URL || 'http://127.0.0.1:19096').replace(/\/$/, '');
const shots = process.env.GS_UI_ARTIFACTS;
const pages = ['Dashboard', 'Replay', 'Actions', 'Checklists', 'Data', 'Data Export', 'Connection Status',
  'Detailed Info', 'Network Topology', 'Raw streams', 'Firmware Update', 'Calibration', 'Errors'];

// The station pages, as the station serves them, with an empty station behind.
const station = path.resolve('station_ui');
const files = {'/media': 'pages/media.html', '/radio': 'pages/voice.html', '/assets/voice.js': 'scripts/voice.js',
  '/assets/media-login.js': 'scripts/media-login.js', '/assets/voice-worklet.js': 'scripts/voice-worklet.js',
  '/assets/stay-awake.js': 'scripts/stay-awake.js'};
const server = http.createServer((req, res) => {
  const url = new URL(req.url, 'http://localhost');
  const json = (value) => { res.setHeader('Content-Type', 'application/json'); res.end(JSON.stringify(value)); };
  if (url.pathname === '/') {
    res.setHeader('Content-Type', 'text/html');
    res.end(`<meta name="viewport" content="width=device-width,initial-scale=1"><style>body{margin:0}iframe{display:block;width:100%;height:1400px;border:0}</style><iframe id="frame" src="${url.searchParams.get('page')}?embedded=1"></iframe><script>frame.onload=()=>frame.contentWindow.postMessage({type:'gs26-session',token:'test',visible:true,app:{platform:'ios',audio_output:{control:'native',options:['phone','speaker'],choice:'phone',route:'the earpiece',available:true,note:null}}},location.origin)</script>`);
    return;
  }
  if (files[url.pathname]) {
    res.setHeader('Content-Type', url.pathname.endsWith('.js') ? 'text/javascript' : 'text/html');
    res.end(fs.readFileSync(path.join(station, files[url.pathname])));
    return;
  }
  if (url.pathname === '/api/live_streams') return json({can_manage_stream: false, can_publish_camera: true});
  if (url.pathname === '/api/video/streams' || url.pathname === '/api/stage-models') return json([]);
  if (url.pathname === '/api/video/recordings') return json({recordings: [], total: 0, offset: 0});
  if (url.pathname === '/api/voice/status') return json({can_transmit: true, radio: {configured: false, available: false}});
  res.statusCode = 404; res.end('Not found');
});
await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
const origin = `http://127.0.0.1:${server.address().port}`;

const browser = await chromium.launch({headless: true, executablePath: process.env.CHROME_BINARY});
const errors = [];
const failures = [];
const check = (label, result) => {
  if (result.error) failures.push(label + ': ' + result.error);
  for (const wall of result.walls) failures.push(`${label}: wall of text, ${wall}`);
  for (const overlap of result.overlaps) failures.push(`${label}: ${overlap}`);
};
async function auditPhonePage(page, label, pane) {
  // Grow the viewport at the same phone width so the whole page is checked.
  const height = await page.evaluate((sel) => {
    let max = document.querySelector(sel).scrollHeight;
    for (const el of document.querySelectorAll(sel + ' *')) {
      if (el.scrollHeight > el.clientHeight + 4 && /(auto|scroll)/.test(getComputedStyle(el).overflowY)) max = Math.max(max, el.scrollHeight + 300);
    }
    return max;
  }, pane);
  await page.setViewportSize({width: 430, height: Math.min(Math.max(932, height + 260), 6000)});
  await page.waitForTimeout(400);
  check(label, await page.evaluate(auditText, {root: pane}));
  if (shots) await page.screenshot({path: `${shots}/phone-text-${label.replace(/\W+/g, '-')}.png`});
}
try {
  const context = await browser.newContext({viewport: {width: 430, height: 932}, isMobile: true, hasTouch: true});
  await context.addInitScript(() => localStorage.setItem('navigation-style', 'tabs'));
  const page = await context.newPage();
  page.on('pageerror', (e) => errors.push(e.message));
  await page.goto(base + '/preview');
  await page.getByText('Demo mode — no station connected', {exact: true}).waitFor({timeout: 60000});
  const pane = '[data-workspace-pane="primary"]';
  for (const label of pages) {
    await page.getByRole('button', {name: /Choose tab/}).click();
    await page.locator('#dashboard-tab-picker').getByRole('button', {name: label, exact: true}).click();
    await page.waitForTimeout(1500);
    if (label === 'Replay') {
      await page.locator(pane + '[data-workspace-tab="replay"] [data-replay-picker]').getByRole('heading', {name: 'Saved recordings', exact: true}).waitFor();
    }
    await auditPhonePage(page, label, pane);
    if (label === 'Dashboard') {
      // One grid: every normal card in every section has the same width.
      const widths = await page.locator('.gs26-dashboard-card[data-width=normal]').evaluateAll((cards) => [...new Set(cards.map((c) => Math.round(c.getBoundingClientRect().width)))]);
      assert.equal(widths.length, 1, 'dashboard cards share one width: ' + widths.join(', '));
    }
    if (label === 'Detailed Info') {
      const text = await page.locator(pane).innerText();
      assert.doesNotMatch(text, /Connected for\s+\d{4,} ms/, 'connection time reads as a duration');
    }
    if (label === 'Replay') {
      await page.setViewportSize({width: 430, height: 932});
      await replaceFile(page, portableFile('Index cards'));
      const player = page.locator(pane + '[data-workspace-tab="replay"] [data-replay-workspace][data-replay-source="file"]');
      await player.locator('[data-replay-banner]').getByText('Index cards', {exact: true}).waitFor();
      assert.equal(await player.getByRole('slider', {name: 'Recording time'}).inputValue(), String(firstTime));
      assert.equal(await player.getAttribute('data-playing'), 'false');
      await auditPhonePage(page, 'Replay file', pane);
      await player.getByRole('button', {name: 'Close replay'}).click();
      await page.locator(pane + ' [data-replay-picker]').waitFor();
    }
    await page.setViewportSize({width: 430, height: 932});
  }
  await context.close();

  for (const [label, url] of [['Voice chat', '/radio'], ['Cameras', '/media']]) {
    const ctx = await browser.newContext({viewport: {width: 430, height: 1400}, isMobile: true, hasTouch: true});
    const p = await ctx.newPage();
    p.on('pageerror', (e) => errors.push(`${label}: ${e.message}`));
    await p.goto(`${origin}/?page=${url}`);
    const frame = p.frameLocator('#frame');
    await frame.locator('body[data-embedded=true]').waitFor();
    await p.waitForTimeout(800);
    const f = p.frames().find((x) => new URL(x.url()).pathname === url);
    check(label, await f.evaluate(auditText, {root: 'body'}));
    assert(await f.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1), label + ': no horizontal scroll');
    // No empty bar: every shown section has visible content.
    const empty = await f.evaluate(() => [...document.querySelectorAll('section')].filter((s) => s.checkVisibility() && !s.innerText.trim()).length);
    assert.equal(empty, 0, label + ': no empty section');
    // No stray separator left from the hidden navigation links.
    const stray = await f.evaluate(() => [...document.body.childNodes].some((n) => n.nodeType === 3 && /[·.]/.test(n.textContent)));
    assert.equal(stray, false, label + ': no stray separator');
    // Same-row buttons share one height and width.
    const rows = await f.evaluate(() => [...document.querySelectorAll('.btn-row')].map((row) => [...row.children].map((b) => {
      const r = b.getBoundingClientRect(); return [Math.round(r.width), Math.round(r.height), Math.round(r.top)];
    })));
    for (const row of rows) {
      const byLine = new Map();
      for (const [w, h, top] of row) { if (!byLine.has(top)) byLine.set(top, []); byLine.get(top).push([w, h]); }
      for (const line of byLine.values()) {
        assert(line.every(([w, h]) => Math.abs(w - line[0][0]) <= 1 && h === line[0][1]), `${label}: buttons in a row match ${JSON.stringify(line)}`);
      }
    }
    if (label === 'Voice chat') {
      await f.evaluate(() => { document.getElementById('output-controls').hidden = false; document.getElementById('output-native').hidden = false; });
      const radios = await f.locator('input[name=output]').evaluateAll((inputs) => inputs.map((i) => { const r = i.getBoundingClientRect(); return [Math.round(r.width), Math.round(r.height)]; }));
      assert.equal(radios.length, 2);
      assert.deepEqual(radios[0], radios[1], 'audio output radios are the same size');
      assert(radios[0][0] <= 24, 'audio output radios are radio sized: ' + radios[0]);
      const option = await f.locator('.output-option').first().evaluate((l) => Math.round(l.getBoundingClientRect().height));
      assert(option <= 48, 'the phone output label stays on one line: ' + option);
      // The push-to-talk help opens from its (i).
      await f.getByRole('button', {name: 'About push to talk'}).click();
      await f.getByRole('dialog', {name: 'Push to talk'}).waitFor();
    }
    if (shots) await p.screenshot({path: `${shots}/phone-text-${label.replace(/\W+/g, '-')}.png`, fullPage: true});
    await ctx.close();
  }
  assert.deepEqual(failures, [], failures.join('\n'));
  assert.deepEqual(errors, []);
  console.log(`PASS phone text audit at 430x932: ${pages.length} app pages plus Voice chat and Cameras have no wall of text and no overlapping text; one dashboard grid; durations; equal same-row buttons and radios`);
} finally {
  await browser.close();
  await new Promise((resolve) => server.close(resolve));
}
