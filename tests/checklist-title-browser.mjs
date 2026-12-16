// Check the production page title without using any dashboard controls.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import {openFixture} from './permission-station.mjs';
import {large} from './lib/phone-width.mjs';
import {measureChecklistTitle,assertChecklistTitle} from './lib/checklist-title-probe.mjs';

const {chromium} = await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const bundle = process.env.GS_UI_BUNDLE, out = process.env.GS_UI_ARTIFACTS;
const reference = process.env.GS_UI_TITLE_REFERENCE;
const before = reference ? JSON.parse(await fs.readFile(reference,'utf8')).records : [];
const browser = await chromium.launch({headless:true, executablePath:process.env.CHROME_BINARY || undefined});
const widths = [[320,568],[375,667],[430,932],[431,932],[480,900],[500,900]];
const records = [], contexts = [], failures = [];
try {
    for (const theme of ['light','dark']) for (const [width,height] of widths) {
        const {page,state,close} = await openFixture(browser,bundle,{role:'admin',theme,viewport:{width,height},tab:'checklists'});
        try {
            await page.locator('[data-workspace-tab="checklists"]').getByText('Verify the sample label',{exact:true}).first().waitFor();
            await page.evaluate(() => document.fonts.ready);
            const normal = await measureChecklistTitle(page);
            records.push({theme,width,height,scale:1,...normal});
            await page.screenshot({path:path.join(out,`checklists-${theme}-${width}-1.png`),animations:'disabled'});
            await large(page,'body',true,2);
            const doubled = await measureChecklistTitle(page);
            assert.equal(doubled.fontPx,normal.fontPx*2,'Title must actually double');
            records.push({theme,width,height,scale:2,...doubled});
            await page.screenshot({path:path.join(out,`checklists-${theme}-${width}-2.png`),animations:'disabled'});
        } finally {
            await close();
            contexts.push({theme,width,writes:state.writes.length,external:state.external.length,
                socketWrites:state.socketWrites.length,errors:state.errors.length,blockedTranslations:state.translations});
            assert.deepEqual([state.writes,state.external,state.socketWrites,state.errors],[[],[],[],[]]);
        }
    }
    assert.equal(records.length,widths.length*4);
    for (const row of records) {
        const previous = reference
            ? before.find(r=>r.theme===row.theme && r.width===row.width && r.scale===row.scale)
            : row;
        assert(previous,'Missing matching baseline geometry');
        try {assertChecklistTitle(previous,row);}
        catch (error) {failures.push({theme:row.theme,width:row.width,scale:row.scale,reason:error.message.split('\n')[0]});}
    }
} finally {
    await browser.close();
    await fs.writeFile(path.join(out,'checklist-title.json'),JSON.stringify({records,contexts,failures},null,2)+'\n');
}
console.log(`${records.length} title comparisons, ${failures.length} failed.`);
assert.deepEqual(failures,[],'All matched title and control checks must pass');
