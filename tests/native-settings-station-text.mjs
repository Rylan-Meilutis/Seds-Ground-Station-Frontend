// Read the actual disconnected Station section emitted by the opt-in native Settings test.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

const docs = process.env.GS_TOOLS_FORMS_DIR;
assert(docs, 'Set GS_TOOLS_FORMS_DIR to the directory containing the native Settings documents');
const module = process.env.PLAYWRIGHT_MODULE
  ? pathToFileURL(path.resolve(process.env.PLAYWRIGHT_MODULE)).href
  : 'playwright';
const { chromium } = await import(module);
const browser = await chromium.launch({headless: true, executablePath: process.env.CHROME_BINARY || undefined});
try {
  for (const theme of ['default', 'light']) {
    const page = await browser.newPage({viewport: {width: 320, height: 568}});
    await page.route('**/*', route => route.abort());
    await page.setContent(await readFile(path.join(docs, 'after-' + theme + '-station.html'), 'utf8'));
    await page.evaluate(() => {
      document.body.style.margin = '0';
      const nodes = [...document.body.querySelectorAll('*')];
      const fontSizes = nodes.map(node => parseFloat(getComputedStyle(node).fontSize));
      nodes.forEach((node, i) => node.style.setProperty('font-size', fontSizes[i] * 2 + 'px', 'important'));
    });
    const choose = page.getByRole('button', {name: 'Change station', exact: true});
    await choose.scrollIntoViewIfNeeded();
    const fits = await choose.evaluate(button => {
      const bounds = button.getBoundingClientRect();
      const range = document.createRange();
      range.selectNodeContents(button);
      const lines = [...range.getClientRects()].filter(line => line.width && line.height);
      return bounds.height >= 44 && lines.length > 0 && lines.every((line, index) =>
        line.left >= bounds.left - 1 && line.right <= bounds.right + 1 &&
        line.top >= bounds.top - 1 && line.bottom <= bounds.bottom + 1 &&
        (index === 0 || lines[index - 1].bottom - line.top <= line.height / 3));
    });
    assert(fits, 'Change station must contain its full enlarged label in ' + theme);
    await page.close();
    console.log('PASS native Station label at 320px and 200% text in ' + theme);
  }
} finally {
  await browser.close();
}
