// Check visible checklist names, counts and view choices without activating any button.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
import {large} from './lib/phone-width.mjs';
import {openFixture} from './permission-station.mjs';

async function measureCaption(button) {
    await button.scrollIntoViewIfNeeded();
    return button.evaluate(control => {
        const box = control.getBoundingClientRect();
        const left = box.left + control.clientLeft;
        const top = box.top + control.clientTop;
        const visible = {left, top, right:left + control.clientWidth, bottom:top + control.clientHeight};
        for (let parent = control.parentElement; parent; parent = parent.parentElement) {
            const style = getComputedStyle(parent), bounds = parent.getBoundingClientRect();
            if (style.overflowX !== 'visible') {
                visible.left = Math.max(visible.left, bounds.left + parent.clientLeft);
                visible.right = Math.min(visible.right, bounds.left + parent.clientLeft + parent.clientWidth);
            }
            if (style.overflowY !== 'visible') {
                visible.top = Math.max(visible.top, bounds.top + parent.clientTop);
                visible.bottom = Math.min(visible.bottom, bounds.top + parent.clientTop + parent.clientHeight);
            }
        }
        visible.left = Math.max(visible.left, 0);
        visible.right = Math.min(visible.right, innerWidth);
        visible.top = Math.max(visible.top, 0);
        visible.bottom = Math.min(visible.bottom, innerHeight);
        const walker = document.createTreeWalker(control, NodeFilter.SHOW_TEXT);
        const texts = [], lines = [];
        for (let node = walker.nextNode(); node; node = walker.nextNode()) {
            const text = node.textContent.trim();
            if (!text) continue;
            const ordinal = texts.length;
            texts.push({text, fontPx:parseFloat(getComputedStyle(node.parentElement).fontSize)});
            const range = document.createRange();
            range.selectNodeContents(node);
            for (const r of range.getClientRects()) {
                if (r.width && r.height) lines.push({text:ordinal, left:r.left, right:r.right, top:r.top, bottom:r.bottom});
            }
        }
        const overshootPx = Math.max(0, ...lines.flatMap(r =>
            [visible.left-r.left,r.right-visible.right,visible.top-r.top,r.bottom-visible.bottom]));
        let overlapPx = 0;
        for (let i=0; i<lines.length; i++) for (const other of lines.slice(i+1)) {
            const r = lines[i];
            const x = Math.min(r.right,other.right)-Math.max(r.left,other.left);
            const y = Math.min(r.bottom,other.bottom)-Math.max(r.top,other.top);
            if (x > 0.5 && y > 0.5) overlapPx = Math.max(overlapPx,Math.min(x,y));
        }
        return {texts, lines, overshootPx, overlapPx, boxWidth:box.width, boxHeight:box.height, visible};
    });
}

export async function checkCaptions(prepare) {
    const {chromium} = await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
    const out = process.env.GS_UI_ARTIFACTS;
    const records = [], contexts = [], failures = [];
    const browser = await chromium.launch({headless:true,executablePath:process.env.CHROME_BINARY || undefined});
    try {
        for (const theme of ['light','dark']) for (const [width,height] of [[320,568],[375,667],[430,932]]) {
            const fixture = await openFixture(browser,process.env.GS_UI_BUNDLE,{role:'admin',theme,viewport:{width,height},tab:'checklists'});
            const {page,state} = fixture;
            try {
                const main = page.getByRole('main',{name:'Shared checklists'});
                await main.getByText('Verify the sample label',{exact:true}).first().waitFor();
                await page.evaluate(()=>document.fonts.ready);
                if (prepare) await prepare(page);
                const targets = [
                    ['manage',main.getByRole('button',{name:'Manage checklists',exact:true}),['Manage checklists']],
                    ['entry',main.getByRole('navigation',{name:'Checklists'}).locator('button[aria-current="page"]'),['Desk checklist','0/1']],
                    ['progress',main.getByRole('group',{name:'Checklist view'}).getByRole('button',{name:'Update progress',exact:true}),['Update progress']],
                    ['readonly',main.getByRole('group',{name:'Checklist view'}).getByRole('button',{name:'Read only',exact:true}),['Read only']]
                ];
                const fonts = new Map();
                for (const scale of [1,2]) {
                    if (scale === 2) await large(page,'body',true,scale);
                    for (const [name,button,expected] of targets) {
                        assert.equal(await button.count(),1);
                        const geometry = await measureCaption(button);
                        const actual = geometry.texts.map(t=>t.text);
                        assert.deepEqual(actual,expected);
                        const sizes = geometry.texts.map(t=>t.fontPx);
                        if (scale === 1) fonts.set(name,sizes);
                        else assert.deepEqual(sizes,fonts.get(name).map(s=>s*2));
                        assert.equal(new Set(geometry.lines.map(l=>l.text)).size,expected.length);
                        const id = [theme,width,scale,name].join('-');
                        records.push({id,theme,width,height,scale,name,...geometry});
                        if (geometry.overshootPx > 0.5 || geometry.overlapPx > 0.5) {
                            failures.push({id,overshootPx:geometry.overshootPx,overlapPx:geometry.overlapPx});
                        }
                        await page.screenshot({path:path.join(out,id+'.png'),animations:'disabled'});
                    }
                }
            } finally {
                await fixture.close();
                const {writes,external,socketWrites,errors} = state;
                contexts.push({theme,width,writes:writes.length,external:external.length,
                    socketWrites:socketWrites.length,errors:errors.length,blockedTranslations:state.translations});
                assert.deepEqual([writes,external,socketWrites,errors],[[],[],[],[]]);
            }
        }
        assert.equal(records.length,48);
        console.log(records.length+' caption checks, '+failures.length+' failed');
        assert.deepEqual(failures,[],'Every visible caption and count fits its control and avoids overlapping text');
    } finally {
        await browser.close();
        await fs.writeFile(path.join(out,'checklist-captions.json'),JSON.stringify({records,contexts,failures},null,2)+'\n');
    }
}

if (pathToFileURL(process.argv[1]).href === import.meta.url) await checkCaptions();
