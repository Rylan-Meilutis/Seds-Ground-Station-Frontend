// The look of focus and hover in the header and the sidebar, in the real web
// bundle against the synthetic map station (loopback only):
// - after a tap or a click nothing keeps an outline or a hover background: not
//   the sidebar button the focus returns to, not the sidebar's links, not the
//   other header buttons. The app still moves the focus (screen readers);
// - after a key the focused control is outlined, and the outline is whole: no
//   ancestor cuts it off;
// - a mouse still gets the hover background.
//
//   GS_UI_BUNDLE=target/dx/groundstation_frontend/release/web/public node tests/sidebar-focus-look-browser.mjs
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import {startMapStation, session} from './lib/map-station.mjs';
const {chromium} = await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const root = path.resolve(process.env.GS_UI_BUNDLE || 'target/dx/groundstation_frontend/release/web/public');
if (!fs.existsSync(path.join(root, 'index.html'))) { console.log('SKIP: no web bundle at ' + root); process.exit(77); }
const station = await startMapStation(root), {origin} = station;
const browser = await chromium.launch({headless: true, ...(process.env.CHROME_BINARY ? {executablePath: process.env.CHROME_BINARY} : {})});
const failures = [];
const step = async (name, body) => {
  try { await body(); console.log('ok   ' + name); } catch (e) { failures.push(name); console.log(`FAIL ${name}: ${e.message.split('\n').slice(0, 3).join(' ')}`); }
};
const open = async (viewport, touch) => {
  const context = await browser.newContext({viewport, isMobile: touch, hasTouch: touch});
  await context.addInitScript(({session, origin}) => {
    localStorage.setItem('auth_session_v1', JSON.stringify({entries: [{host_scope: origin, updated_at_ms: Date.now(), session: {token: 'ui-token', session, remember_me: true}}]}));
    // As on iOS: a tap on a button does not focus it, so the focus the app sets
    // next starts from the page itself.
    addEventListener('mousedown', e => { if (e.target.closest?.('button,a')) e.preventDefault(); }, true);
  }, {session, origin});
  await context.routeWebSocket(url => url.pathname === '/_dioxus', () => {});
  await context.routeWebSocket(url => url.pathname === '/ws', s => { s.onMessage(() => {}); });
  const page = await context.newPage();
  page.setDefaultTimeout(20000);
  await page.goto(origin + '/dashboard');
  const rail = page.locator('#gs26-sidebar-navigation'), toggle = page.locator('.gs26-mobile-sidebar-toggle');
  await rail.waitFor({state: 'attached'});
  return {context, page, rail, toggle};
};
// Outlined or hover-coloured controls in the header and the sidebar.
const marked = page => page.evaluate(() => [...document.querySelectorAll('.gs26-header-row :is(a,button,summary),.gs26-navigation-rail :is(a,button)')]
  .filter(e => e.getClientRects().length).flatMap(e => {
    const s = getComputedStyle(e), name = e.getAttribute('aria-label') || e.textContent.trim(), out = [];
    if (s.outlineStyle !== 'none' && parseFloat(s.outlineWidth) > 0) out.push(name + ': outline');
    if (e.matches('.gs26-navigation-rail a:not([aria-current=page])') && s.backgroundColor !== 'rgba(0, 0, 0, 0)') out.push(name + ': background');
    return out;
  }));
// The focused control's outline: shown, and inside every ancestor that clips.
const outline = page => page.evaluate(() => {
  const e = document.activeElement, s = getComputedStyle(e), b = e.getBoundingClientRect(), name = e.getAttribute('aria-label') || e.textContent.trim().slice(0, 40);
  if (s.outlineStyle === 'none' || !(parseFloat(s.outlineWidth) > 0)) return name + ': no outline';
  const grow = Math.max(0, parseFloat(s.outlineOffset) + (s.outlineStyle === 'auto' ? 1 : parseFloat(s.outlineWidth)));
  for (let p = e.parentElement; p; p = p.parentElement) {
    const c = getComputedStyle(p); if (c.overflowX === 'visible' && c.overflowY === 'visible') continue;
    const r = p.getBoundingClientRect();
    if (b.left - grow < r.left - .5 || b.right + grow > r.right + .5 || b.top - grow < r.top - .5 || b.bottom + grow > r.bottom + .5) return `${name}: cut off by ${p.className || p.tagName}`;
  }
  return '';
});
const focused = (page, selector) => page.waitForFunction(selector => document.activeElement?.matches(selector), selector);
const TOGGLE = '.gs26-mobile-sidebar-toggle', LINK = '.gs26-navigation-rail a';
try {
  for (const [how, touch] of [['tap', true], ['click', false]]) {
    const {context, page, rail, toggle} = await open({width: 430, height: 932}, touch);
    const away = () => page.mouse.move(425, 925); // a mouse hovers where it clicked; move it off first
    const look = async what => { if (!touch) await away(); await page.waitForTimeout(150); assert.deepEqual(await marked(page), [], what); };
    await step(`${how}: opening and closing the sidebar leaves nothing marked`, async () => {
      for (const pick of ['Checklists', 'Actions']) {
        await toggle[how](); await focused(page, LINK); await look('open, focus on the current page\'s link');
        await rail.locator(`a[aria-label="${pick}"]`).first()[how](); await rail.waitFor({state: 'hidden'}); await focused(page, TOGGLE); await look('closed by a pick, focus on the button');
      }
      await toggle[how](); await focused(page, LINK); await look('open again: no link but the current page\'s stands out');
      if (touch) await page.touchscreen.tap(200, 20); else await page.mouse.click(200, 20);
      await rail.waitFor({state: 'hidden'}); await focused(page, TOGGLE); await look('closed by the veil');
    });
    await step(`${how}: the header's other buttons`, async () => {
      const tools = page.locator('.gs26-header-menu-toggle');
      await tools[how](); await look('Tools open'); await tools[how](); await look('Tools closed');
    });
    await step(`${how}, then keys: the outline is back, whole`, async () => {
      await page.keyboard.press('Escape');
      await toggle.focus(); await page.keyboard.press('Enter'); await focused(page, LINK);
      assert.equal(await outline(page), '');
      const bad = new Set();
      for (let i = 0; i < 40; i++) { await page.keyboard.press('Tab'); const o = await outline(page); if (o) bad.add(o); }
      assert.deepEqual([...bad], [], 'every stop in the open sidebar');
      await page.keyboard.press('Escape'); await rail.waitFor({state: 'hidden'});
      await toggle.focus();
      assert.equal(await outline(page), '', 'the sidebar button');
    });
    await context.close();
  }
  const {context, page, rail} = await open({width: 1280, height: 800}, false);
  await step('mouse on a wide screen: hover background while over a link, none after', async () => {
    const link = rail.locator('nav a:not([aria-current=page])').first();
    await link.hover(); assert.notDeepEqual(await marked(page), [], 'hovered link has a background');
    await link.click(); await page.mouse.move(700, 600); await page.waitForTimeout(150); assert.deepEqual(await marked(page), []);
  });
  await context.close();
  // A touch screen that kept :hover on a tapped link: no rule may colour it there.
  await step('hover styles of header and sidebar controls only where hover exists', async () => {
    const css = ['src/telemetry_dashboard/page_layout/navigation_rail.css', 'src/telemetry_dashboard/header.css', 'src/design_system.css'].map(f => fs.readFileSync(f, 'utf8'));
    const page = await browser.newPage();
    const loose = await page.evaluate(css => css.flatMap(text => {
      const sheet = new CSSStyleSheet(); sheet.replaceSync(text);
      const walk = (rules, hover) => [...rules].flatMap(r => r.cssRules && r.media ? walk(r.cssRules, hover || /hover:\s*hover/.test(r.media.mediaText)) : !hover && r.selectorText?.includes(':hover') ? [r.selectorText] : []);
      return walk(sheet.cssRules, false);
    }), css);
    assert.deepEqual(loose, []);
  });
  assert.deepEqual(failures, [], `${failures.length} steps failed`);
  console.log('PASS header and sidebar: outlined for keys only and never cut off, no hover look left after a tap');
} finally {
  await browser.close();
  await station.close();
}
