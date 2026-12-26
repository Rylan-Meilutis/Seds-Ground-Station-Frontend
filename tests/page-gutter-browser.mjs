// Every workspace page shares one gutter (docs/ui-text.md, "Page gutter"): the offline
// workspace at /preview, each page from the sidebar, at phone and tablet sizes.
// The page root (.gs26-page) is padded by --gs-page-gutter (12 px on phones,
// 16 px wider); nothing between the pane and that root adds padding, margin or
// a border, and nothing in the root reaches back into the gutter. The Map is
// the one full-bleed page. Synthetic data only; nothing is clicked but links.
// Run: GS_PREVIEW_URL=http://127.0.0.1:19096 node tests/page-gutter-browser.mjs
import assert from 'node:assert/strict';
const {chromium} = await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const base = (process.env.GS_PREVIEW_URL || 'http://127.0.0.1:19096').replace(/\/$/, '');
// Pages drawn edge to edge on purpose, and why.
const FULL_BLEED = {Map: 'the map fills the page; its controls float on it'};
const browser = await chromium.launch({headless: true, executablePath: process.env.CHROME_BINARY});
const problems = [];
try {
  for (const [w, h, gutter] of [[390, 844, 12], [360, 800, 12], [820, 1180, 16]]) {
    const context = await browser.newContext({viewport: {width: w, height: h}, isMobile: w < 900, hasTouch: w < 900});
    await context.addInitScript(() => localStorage.setItem('navigation-style', 'sidebar'));
    const page = await context.newPage();
    page.setDefaultTimeout(30000);
    await page.goto(base + '/preview');
    await page.getByText('Demo mode — no station connected', {exact: true}).waitFor();
    const rail = page.locator('#gs26-sidebar-navigation'), toggle = page.locator('.gs26-mobile-sidebar-toggle');
    // The demo raises warning toasts in the bottom-right dock; they are not under test here
    // and can sit over the lowest sidebar links on a phone, so dismiss them first.
    const dismissToasts = async () => {
      for (const button of await page.locator('.gs26-toast-dock button[aria-label^="Dismiss"]').all()) {
        if (await button.isVisible()) await button.click({timeout: 2000}).catch(() => {});
      }
    };
    const reveal = async () => { if (!await rail.locator('nav a').first().isVisible() && await toggle.isVisible()) { await dismissToasts(); await toggle.click(); await page.waitForTimeout(300); } else await dismissToasts(); };
    await reveal();
    const labels = await rail.locator('nav a[aria-label]').evaluateAll(as => as.map(a => a.getAttribute('aria-label')));
    let checked = 0;
    for (const label of labels) {
      await reveal();
      await rail.locator(`nav a[aria-label="${label}"]`).click();
      await page.waitForTimeout(900);
      const r = await page.evaluate(() => {
        const pane = document.querySelector('.gs26-workspace-pane');
        if (!pane || !pane.getBoundingClientRect().height) return null; // a surface (Mission Live), not a workspace page
        const css = getComputedStyle(document.documentElement).getPropertyValue('--gs-page-gutter');
        const probe = document.createElement('div'); probe.style.width = css; document.body.append(probe);
        const gutter = probe.getBoundingClientRect().width; probe.remove();
        const roots = [...pane.querySelectorAll('.gs26-page')].filter(e => e.getBoundingClientRect().height);
        const issues = [];
        if (roots.length !== 1) return {gutter, roots: roots.length, issues};
        const root = roots[0], cs = getComputedStyle(root);
        for (const side of ['Left', 'Right', 'Top']) if (Math.abs(parseFloat(cs['padding' + side]) - gutter) > 0.5) issues.push(`padding-${side.toLowerCase()} ${cs['padding' + side]}`);
        for (let n = root.parentElement; n; n = n.parentElement) {
          const s = getComputedStyle(n);
          for (const k of ['paddingLeft', 'paddingRight', 'marginLeft', 'marginRight', 'borderLeftWidth', 'borderRightWidth']) if (parseFloat(s[k]) > 0) issues.push(`${n.tagName.toLowerCase()}.${n.className} ${k} ${s[k]}`);
          if (n === pane) break;
        }
        const box = root.getBoundingClientRect();
        for (const child of root.children) {
          const b = child.getBoundingClientRect(), s = getComputedStyle(child);
          if (!b.width || !b.height || s.position === 'fixed' || s.position === 'absolute') continue;
          if (b.left < box.left + gutter - 1 || b.right > box.right - gutter + 1 + (root.offsetWidth - root.clientWidth)) issues.push(`child ${child.tagName.toLowerCase()}.${child.className} reaches into the gutter (${Math.round(b.left - box.left)} / ${Math.round(box.right - b.right)})`);
        }
        return {gutter, roots: 1, issues};
      });
      const exit = page.getByTestId('stream-surface-leave');
      if (await exit.count() && await exit.first().isVisible()) await exit.first().click();
      if (!r) continue;
      if (FULL_BLEED[label]) { assert.equal(r.roots, 0, `${label} is full bleed: ${FULL_BLEED[label]}`); continue; }
      checked++;
      assert.equal(r.gutter, gutter, `--gs-page-gutter at ${w} px`);
      if (r.roots !== 1) problems.push(`${w}x${h} ${label}: ${r.roots} .gs26-page roots`);
      for (const issue of r.issues) problems.push(`${w}x${h} ${label}: ${issue}`);
    }
    assert(checked >= 15, `only ${checked} pages checked at ${w} px: ${labels}`);
    await context.close();
  }
  assert.deepEqual(problems, [], 'every page uses the shared gutter:\n' + problems.join('\n'));
  console.log('PASS page gutter: every workspace page is padded by --gs-page-gutter (12 px phones, 16 px wider); Map is full bleed');
} finally { await browser.close(); }
