// Exercise the production desktop key listener in a browser document with a local shell fixture.
// The native menu and macOS Accessibility have their own platform test.
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';

const {chromium} = await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const listener = await readFile(new URL('../src/desktop_shortcuts/keys.js', import.meta.url), 'utf8');
const browser = await chromium.launch({
    executablePath: process.env.CHROME_BINARY || undefined,
});
try {
    for (const platform of ['mac', 'windows', 'gnome', 'kde', 'linux']) {
        const context = await browser.newContext({offline: true, serviceWorkers: 'block'});
        const page = await context.newPage();
        await page.setContent(`<button data-desktop-settings>Settings</button>
            <nav id="gs26-sidebar-navigation"><a href="#" data-desktop-page>First page</a></nav>
            <input type="search" aria-label="Filter this page"><textarea aria-label="Text"></textarea>
            <button id="open">Form dialog</button><dialog><button>Done</button></dialog>`);
        await page.evaluate(({platform, listener}) => {
            window.received = [];
            const dioxus = {send(action) { window.received.push(action); }};
            document.querySelector('[data-desktop-settings]').onclick = () => window.received.push('Settings');
            document.querySelector('a').onclick = e => { e.preventDefault(); window.received.push('First page'); };
            document.querySelector('#open').onclick = () => document.querySelector('dialog').showModal();
            new Function('dioxus', 'PLATFORM', listener)(dioxus, platform);
        }, {platform, listener});
        const cmd = platform === 'mac' ? 'Meta' : 'Control';
        const calls = () => page.evaluate(() => window.received);
        await page.keyboard.press('Shift+?');
        assert.deepEqual(await calls(), ['help']);
        await page.keyboard.press(cmd + '+1');
        assert.deepEqual(await calls(), ['help', 'First page']);
        await page.keyboard.press(cmd + '+f');
        assert(await page.locator('input[type=search]').evaluate(node => node === document.activeElement));
        await page.keyboard.type('abc?');
        await page.keyboard.press(cmd + '+1');
        assert.equal(await page.locator('input').inputValue(), 'abc?');
        assert.deepEqual(await calls(), ['help', 'First page']);
        await page.locator('input').evaluate(node => node.blur());
        const prefs = platform === 'kde' ? 'Control+Shift+Comma' : cmd + '+Comma';
        await page.keyboard.press(prefs);
        const expectsSettings = ['kde', 'gnome', 'mac'].includes(platform);
        assert.equal((await calls()).includes('Settings'), expectsSettings);
        await page.locator('#open').click();
        const before = await calls();
        await page.keyboard.press('Shift+?');
        await page.keyboard.press(cmd + '+1');
        assert.deepEqual(await calls(), before);
        await page.keyboard.press('Escape');
        assert.equal(await page.locator('dialog').isVisible(), false);
        await page.locator('input').evaluate(node => node.remove());
        assert.equal(await page.evaluate(() => window.gs26DesktopMenu('find')), false);
        await context.close();
        console.log('PASS desktop document ' + platform);
    }
} finally {
    await browser.close();
}
