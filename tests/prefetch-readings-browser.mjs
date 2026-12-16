// Test the mounted value targets separately from the static reading layout.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import {openReports,responses} from './fixtures/report-layout/desk.mjs';
import {large} from './lib/phone-width.mjs';

const {chromium} = await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const bundle = path.resolve(process.env.GS_UI_BUNDLE || 'target/dx/groundstation_frontend/debug/web/public');
const out = process.env.GS_UI_ARTIFACTS;
const scope = '[data-workspace-pane="primary"][data-workspace-tab="detailed"] .gs26-detailed-page';
const layout = responses['/api/layout'];
const options = {responses:{'/api/layout':{...layout,body:{...layout.body,main_tabs:['state','detailed']}}}};
const browser = await chromium.launch({headless:true,executablePath:process.env.CHROME_BINARY});
try {
    if (out) await fs.mkdir(out,{recursive:true});
    for (const theme of ['light','dark']) {
        const {page,log,close} = await openReports(browser,bundle,theme,options);
        try {
            await page.getByRole('navigation',{name:'Mission navigation'}).getByRole('link',{name:'Detailed Info',exact:true}).click();
            const categories = page.locator(scope).getByRole('navigation',{name:'Information categories'});
            const category = name => categories.getByRole('button',{name,exact:true}).click();
            const panel = page.locator(scope + ' [data-panel-id="map-prefetch"]');
            const value = id => panel.locator('#gs26-prefetch-' + id);
            const setCache = (completed, message) => page.evaluate(({completed,message}) => {
                window.__gs26_ground_map_cache_state = {state:'idle', completed, failed:0, pending:0};
                window.__gs26_ground_map_prefetch_context = {summaryMessage:message};
            }, {completed, message});
            await category('Overview');
            await page.locator(scope+' [data-panel-id="position"] [data-review-details] dt').first().waitFor();
            await category('Network');
            await page.locator(scope+' [data-panel-id="topology"] [data-review-details] dt').first().waitFor();
            await setCache(0,'');
            await category('Storage');
            await value('tiles-grabbed').filter({hasText:/^0$/}).waitFor({timeout:6000});
            assert.equal(await panel.locator('dl dd[id^="gs26-prefetch-"]').count(),9);
            await value('context-summary').waitFor({state:'hidden'});
            const pending = await value('context-summary').elementHandle();
            assert(pending);
            const message = 'A recorded cache location with a long label for a small screen';
            await setCache(8,message);
            await value('context-summary').filter({hasText:message}).waitFor({timeout:6000});
            assert(await pending.evaluate(el=>el.isConnected));
            assert.equal(await value('tiles-grabbed').textContent(),'8');
            for (const width of [320,375,430,768,1280]) {
                await page.setViewportSize({width,height:900});
                for (const scale of [1,2]) {
                    if (scale===2) await large(page,scope,true,2);
                    try {
                        await panel.scrollIntoViewIfNeeded();
                        const overflow = await panel.evaluate(section =>
                            [...section.querySelectorAll('dl,dd,dt')].filter(el =>
                                el.getClientRects().length && el.scrollWidth>el.clientWidth+1).map(el=>el.id || el.tagName));
                        assert.deepEqual(overflow,[]);
                        if (out) await panel.screenshot({path:path.join(out,'prefetch-'+theme+'-'+width+'-'+scale+'.png'),animations:'disabled'});
                    } finally {
                        if (scale===2) await large(page,scope,false);
                    }
                }
            }
            await setCache(9,'');
            await value('context-summary').waitFor({state:'hidden',timeout:6000});
            assert.equal(await value('tiles-grabbed').textContent(),'9');
            await category('Overview');
            await panel.waitFor({state:'detached'});
            await page.waitForFunction(()=>!window.__gs26_prefetch_detail_timer,null,{timeout:6000});
            await setCache(12,'After reopening Storage');
            await category('Storage');
            await value('context-summary').filter({hasText:'After reopening Storage'}).waitFor({timeout:6000});
            assert.equal(await value('tiles-grabbed').textContent(),'12');
            console.log('PASS',theme,'pending, first reading, removal, reopen and 10 layouts');
        } finally {
            await close();
            assert.deepEqual([log.writes,log.foreign,log.socketWrites,log.errors],[[],[],[],[]]);
        }
    }
} finally {
    await browser.close();
}
