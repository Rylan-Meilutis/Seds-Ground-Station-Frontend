// Exercise the four ordinary reading panels on the real Detailed page.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import {openReports,responses} from './fixtures/report-layout/desk.mjs';
import {large} from './lib/phone-width.mjs';
import {auditText} from './lib/text-audit.mjs';

const {chromium} = await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const bundle = path.resolve(process.env.GS_UI_BUNDLE || 'target/dx/groundstation_frontend/debug/web/public');
const out = process.env.GS_UI_ARTIFACTS;
const scope = '[data-workspace-pane="primary"][data-workspace-tab="detailed"] .gs26-detailed-page';
const groups = [
    ['Overview',[['connection','App ↔ Ground Station'],['session','Session']]],
    ['Network',[['browser','Browser WebSocket traffic']]],
    ['Storage',[['cache','Cache Storage']]]
];
const widths = [[320,568],[375,667],[430,932],[768,900],[1280,800]];
const sizes = new Map();
const records = [], failures = [];
const mounted = id => scope+' .gs26-info-panel[data-panel-id="'+id+'"]';

// Measure the contents of the panel, which can be narrow in a desktop column too.
function panelGeometry(panel) {
    const section = panel.querySelector('[data-review-details]');
    if (!section) return {issues:['Missing shared details section'],rows:[],fontPx:0};
    const canvas = document.createElement('canvas').getContext('2d');
    const rows = [], issues = [];
    const box = section.getBoundingClientRect();
    for (const row of section.querySelectorAll(':scope > dl > div')) {
        const term = row.querySelector(':scope > dt'), value = row.querySelector(':scope > dd');
        if (!term || !value) {issues.push('Missing term or value'); continue;}
        const label = term.innerText.trim(), reading = value.innerText.trim();
        const pair = row.getBoundingClientRect(), t = term.getBoundingClientRect(), v = value.getBoundingClientRect();
        rows.push([label,reading]);
        if (!label || !reading || /^[-–—]+$/.test(reading)) issues.push('Missing reading for '+label);
        if (pair.left < box.left-1 || pair.right > box.right+1) issues.push('Row outside panel: '+label);
        const stacked = v.top >= t.bottom-1;
        const style = getComputedStyle(value);
        canvas.font = style.font;
        const minColumn = 32*canvas.measureText('0').width;
        if (stacked && (Math.abs(v.left-pair.left)>2 || Math.abs(v.right-pair.right)>2)) issues.push('Stacked value loses width: '+label);
        if (!stacked && (v.width+2 < minColumn || v.left < t.right-1)) issues.push('Crowded value column: '+label);
        for (const cell of [term,value]) {
            // Read range boxes for words, so a long label wrapped at spaces still passes.
            const walker = document.createTreeWalker(cell,NodeFilter.SHOW_TEXT);
            for (let node=walker.nextNode();node;node=walker.nextNode()) {
                for (const hit of node.textContent.matchAll(/[\p{L}\p{M}]+/gu)) {
                    const range = document.createRange();
                    range.setStart(node,hit.index);range.setEnd(node,hit.index+hit[0].length);
                    const rects = [...range.getClientRects()].filter(r=>r.width>0 && r.height>0);
                    if (rects.some(r=>Math.abs(r.top-rects[0].top)>1)) issues.push('Split word: '+hit[0]);
                }
            }
        }
    }
    const first = section.querySelector('dd');
    return {issues,rows,fontPx:first ? parseFloat(getComputedStyle(first).fontSize) : 0};
}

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
            for (const [category,panels] of groups) {
                await page.setViewportSize({width:1280,height:800});
                await categories.getByRole('button',{name:category,exact:true}).click();
                for (const [id,title] of panels) {
                    const selector = mounted(id), panel = page.locator(selector);
                    await panel.getByRole('heading',{name:title,exact:true}).waitFor();
                    if (category==='Storage') {
                        const prefetch = page.locator(mounted('map-prefetch'));
                        for (const suffix of ['state','context-summary','user-context','rocket-context','last-started','last-completed','tiles-grabbed','tiles-pending','tiles-failed']) {
                            assert.equal(await prefetch.locator('#gs26-prefetch-'+suffix).count(),1,'Prefetch update target '+suffix);
                        }
                    }
                    for (const [width,height] of widths) {
                        await page.setViewportSize({width,height});
                        await page.evaluate(()=>document.fonts.ready);
                        for (const scale of [1,2]) {
                            if (scale===2) await large(page,scope,true,2);
                            try {
                                await panel.scrollIntoViewIfNeeded();
                                const sample = await panel.evaluate(panelGeometry);
                                const audit = await page.evaluate(auditText,{root:selector});
                                const key = [theme,id,width].join('-');
                                const name = key+'-'+scale;
                                const issues = [...sample.issues,...audit.walls,...audit.overlaps];
                                if (sample.rows.length) {
                                    const values = new Map(sample.rows);
                                    if (id==='connection' && values.get('Status')!=='Connected') issues.push('Missing connected status');
                                    if (id==='browser' && (values.get('Telemetry batches')!=='0' || values.has('Avg rows/batch'))) issues.push('Missing batch total or absent average was shown');
                                    if (id==='session' && values.get('WS disconnects')!=='0') issues.push('Missing zero disconnect count');
                                    if (id==='cache' && !/^\d+(?:\.\d+)? (B|KiB|MiB|GiB)$/.test(values.get('Map tile cache') || '')) issues.push('Missing tile cache byte count with its unit');
                                } else if (!sample.issues.length) issues.push('Missing readings');
                                if (scale===1) sizes.set(key,sample.fontPx);
                                else if (!(sample.fontPx>0 && sample.fontPx===2*sizes.get(key))) issues.push('Value text did not double');
                                records.push({name,rows:sample.rows.length,fontPx:sample.fontPx,issues});
                                if (issues.length) failures.push({name,issues});
                                if (out) await panel.screenshot({path:path.join(out,name+'.png'),animations:'disabled'});
                            } finally {
                                if (scale===2) await large(page,scope,false);
                            }
                        }
                    }
                }
            }
        } finally {
            await close();
            assert.deepEqual([log.writes,log.foreign,log.socketWrites,log.errors],[[],[],[],[]]);
        }
    }
    assert.equal(records.length,80);
    assert.deepEqual(failures,[],'Detailed reading labels and values must fit');
} finally {
    await browser.close();
    if (out) await fs.writeFile(path.join(out,'detailed-readings.json'),JSON.stringify({records,failures},null,2)+'\n');
}
