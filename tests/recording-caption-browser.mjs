// Exercise the production picker, including a recording with no display name.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import {openReports, responses} from './fixtures/report-layout/desk.mjs';
import {large} from './lib/phone-width.mjs';
import {auditText} from './lib/text-audit.mjs';

const {chromium} = await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const bundle = path.resolve(process.env.GS_UI_BUNDLE || 'target/dx/groundstation_frontend/debug/web/public');
const output = process.env.GS_UI_ARTIFACTS;
const sizes = [[320,800],[375,812],[430,932],[768,1024],[1280,800]];
const title = 'Book cart archive';
const source = structuredClone(responses['/api/recordings']);
const items = [
    ['event.manual.book-a.db', title],
    ['event.manual.book-b.db', title],
    ['event.manual.long_reference_0011223344556677889900_1234567890.db',' '],
];
source.body = items.map(([id,label],i)=>({
    ...source.body[0],id,label,start_ms:1600000001000+i*1000,end_ms:1600000002000+i*1000,
}));
const browser = await chromium.launch({headless:true, executablePath:process.env.CHROME_BINARY});
const observations=[],issues=[];
try {
    if (output) await fs.mkdir(output,{recursive:true});
    for (const theme of ['light','dark']) {
        const desk=await openReports(browser,bundle,theme,{responses:{'/api/recordings':source}});
        const {page}=desk;
        try {
            const pane=await desk.tab('data-export');
            const selector=pane+' .gs26-recording-preview > p:first-of-type';
            const caption=page.locator(selector);
            const opener=page.locator('#recording-picker-export');
            for (const [id,label] of [items[1],items[2]]) {
                const text=label.trim() || id;
                const scene=label.trim()?'duplicate':'fallback';
                await opener.click();
                const dialog=page.getByRole('dialog',{name:'Choose a recording'});
                await dialog.getByRole('searchbox').fill(text);
                if (scene==='duplicate') await dialog.locator('[data-recording-id="'+items[0][0]+'"]').waitFor();
                await dialog.locator('[data-recording-id="'+id+'"]').click();
                await dialog.waitFor({state:'hidden'});
                assert.equal(await opener.getAttribute('data-recording-picked'),id);
                await caption.waitFor();
                const actual=await caption.innerText();
                if (actual!=='Recording: '+text) issues.push([theme,scene,'Wrong display name',actual]);
                for (const [width,height] of sizes) {
                    await page.setViewportSize({width,height});
                    const font=await caption.evaluate(el=>parseFloat(getComputedStyle(el).fontSize));
                    for (const scale of [1,2]) {
                        if (scale===2) await large(page,selector,true,2);
                        try {
                            await caption.evaluate(async el=>{
                                await document.fonts.ready;
                                el.scrollIntoView({block:'center',inline:'nearest',behavior:'instant'});
                                await new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)));
                            });
                            const file=[scene,theme,width,scale*100].join('-')+'.png';
                            const measurement=await caption.evaluate(el=>{
                                const range=document.createRange();
                                range.selectNodeContents(el);
                                const box=el.getBoundingClientRect();
                                const lines=[...range.getClientRects()].filter(r=>r.width && r.height);
                                return {
                                    lines:lines.length,font:parseFloat(getComputedStyle(el).fontSize),
                                    fits:lines.length>0 && lines.every(r=>r.left>=box.left-1 && r.right<=box.right+1 &&
                                        r.left>=-1 && r.right<=innerWidth+1 && r.top>=0 && r.bottom<=innerHeight),
                                };
                            });
                            const audit=await page.evaluate(auditText,{root:selector,maxLines:10});
                            observations.push({file,actual,id,scene,theme,width,height,scale,baseFont:font,...measurement,audit});
                            if (!measurement.fits || Math.abs(measurement.font/font-scale)>0.01 ||
                                audit.walls.length || audit.overlaps.length) issues.push([file,measurement,audit]);
                            if (output) await page.screenshot({path:path.join(output,file),animations:'disabled'});
                        } finally {
                            if (scale===2) await large(page,selector,false);
                        }
                    }
                }
            }
            for (const key of ['writes','socketWrites','foreign','errors']) assert.deepEqual(desk.log[key],[],key);
        } finally {
            await desk.close();
        }
    }
} finally {
    await browser.close();
    if (output) await fs.writeFile(path.join(output,'caption.json'),JSON.stringify({observations,issues},null,2)+'\n');
}
assert.equal(observations.length,40);
assert.deepEqual(issues,[]);
console.log('PASS 40 saved caption checks');
