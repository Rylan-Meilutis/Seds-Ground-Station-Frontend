// Supplement for the generic settings and checklist presentation. No write is armed.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import {capture, index, launch, navigate, paper} from './fixture.mjs';
import {caption,openSupplement} from './supplement-fixture.mjs';

const {GS_UI_ARTIFACTS:out,GS_UI_REVISION:revision,GS_UI_BUNDLE:bundle} = process.env;
assert(out && bundle && /^[a-f0-9]{40}$/.test(revision));
const seal = path.dirname(path.resolve(bundle));
for (const name of ['revision','complete']) assert.equal((await fs.readFile(path.join(seal,name),'utf8')).trim(),revision);
await fs.mkdir(out,{recursive:true});
assert.deepEqual(await fs.readdir(out),[]);
const browser = await launch();
const results = [], frames = [];
const row = id => '[data-station-select-id="'+id+'"]';

async function enterSettings(page) {
    await navigate(page,'Settings');
    await page.getByRole('navigation',{name:'Settings scope'}).getByRole('button',{name:'Ground Station',exact:true}).click();
    await page.locator('[data-station-section="mission"]').click();
    await page.locator(row(index)).waitFor();
}
async function agreesWithRowGrant(page) {
    await enterSettings(page);
    const current = page.locator(row(paper));
    await page.locator(row(index)).getByRole('combobox',{name:'Index style'}).waitFor();
    assert(await page.locator(row(index)).getByRole('combobox',{name:'Index style'}).isEnabled(),
        'A sibling with both grants remains editable');
    assert.match(await current.innerText(),/Dotted/);
    await current.screenshot({path:path.join(out,'admin-explicit-denial.png')});
    assert.equal(await current.locator('button[aria-pressed],select').count(),0,
        'An explicit per-field refusal gives the administrator a plain saved value');
}

function measureCaption(select, expected) {
    const row = select.closest('[data-station-select-id]');
    const box = select.getBoundingClientRect();
    const normal = getComputedStyle(select);
    const overlay = row.querySelector('.gs26-readout-caption');
    if (!overlay) {
        // A fully visible, natively painted select can also satisfy the same contract.
        const probe = select.cloneNode(false);
        probe.append(new Option(expected));
        probe.style.cssText += ';position:absolute!important;visibility:hidden!important;width:max-content!important;max-width:none!important;min-width:0!important;';
        select.after(probe);
        const required = probe.getBoundingClientRect().width;
        probe.remove();
        const ink = normal.webkitTextFillColor || normal.color;
        return {fits:box.width+1 >= required, ordered:true, painted:ink !== 'transparent' && ink !== 'rgba(0, 0, 0, 0)',
            reachable:select.matches(':enabled'), font:parseFloat(normal.fontSize), lines:1};
    }
    const style = getComputedStyle(overlay);
    const ink = style.webkitTextFillColor || style.color;
    const walker = document.createTreeWalker(overlay,NodeFilter.SHOW_TEXT);
    // A separate painted caption must leave the native arrow clear and keep each word intact.
    const edge = box.right-Math.max(12,parseFloat(style.paddingRight));
    const lineTops = new Set();
    let words=0, fits=true, ordered=true, last;
    for (let node=walker.nextNode(); node; node=walker.nextNode()) {
        for (const match of node.textContent.matchAll(/\S+/g)) {
            const range=document.createRange();
            range.setStart(node,match.index); range.setEnd(node,match.index+match[0].length);
            const pieces=[...range.getClientRects()].filter(r=>r.width && r.height);
            if (pieces.length !== 1) {fits=false; continue;}
            const r=pieces[0];
            lineTops.add(Math.round(r.top));
            fits &&= r.left >= box.left-1 && r.right <= edge+1 && r.top >= box.top-1 && r.bottom <= box.bottom+1;
            if (last) ordered &&= Math.abs(last.top-r.top)<=1 || r.top>=last.bottom-1;
            last=r; words++;
        }
    }
    const hit = document.elementFromPoint(box.x+box.width/2,box.y+box.height/2);
    return {fits:fits && words>0,ordered,
        painted:overlay.innerText.trim()===expected && overlay.checkVisibility({opacityProperty:true,visibilityProperty:true})
            && ink !== 'transparent' && ink !== 'rgba(0, 0, 0, 0)',
        reachable:select.matches(':enabled') && hit===select, font:parseFloat(style.fontSize), lines:lineTops.size};
}
async function visibleSelect(page,theme) {
    await enterSettings(page);
    const field = page.locator(row(index)), select=field.getByRole('combobox',{name:'Index style'});
    await select.waitFor();
    assert.equal(await select.locator('option:checked').textContent(),caption);
    assert.equal(await select.inputValue(),'tab_002');
    assert(await select.isEnabled());
    const normal = new Map(), ownFrames=[];
    await capture(page,row(index),'editable-index-caption',theme,select,undefined,async frame=>{
        const measurement=await select.evaluate(measureCaption,caption);
        if(frame.scale===1)normal.set(frame.width,measurement.font);
        const sizeOk=Math.abs(measurement.font-normal.get(frame.width)*frame.scale)<.2;
        const pass=measurement.fits && measurement.ordered && measurement.painted && measurement.reachable && sizeOk;
        const record={...frame,...measurement,sizeOk,pass};
        frames.push(record);ownFrames.push(record);
    });
    assert.equal(ownFrames.length,8);
    assert(ownFrames.every(frame=>frame.pass),'A painted long select caption overlaps, clips, scales incorrectly or blocks the picker');
}
async function unavailableLink(page,theme,kind) {
    await navigate(page,'Checklists');
    const main=page.getByRole('main',{name:'Shared checklists'});
    await main.getByRole('button',{name:'Read only',exact:true}).click();
    await main.getByRole('button',{name:'Desk inventory',exact:true}).click();
    const summary=main.locator('[data-checklist-file-summary]');
    const reason=kind==='absent' ? /does not provide|not provided|no file details/i : /unavailable|denied|restricted|could not/i;
    await summary.getByRole('status').filter({hasText:reason}).waitFor();
    await summary.screenshot({path:path.join(out,[kind,theme,'summary.png'].join('-'))});
    const link=summary.getByRole('link',{name:'View file details',exact:true});
    if (await link.count()) assert(await link.isDisabled(),'A confirmed missing destination must have no usable link');
    assert.equal(await main.locator('[data-station-file-details]').count(),0);
}
async function run(theme,kind,body) {
    const result={theme,kind};
    results.push(result);
    const {desk,reads}=await openSupplement(browser,theme,kind);
    try {
        await body(desk.page,theme,kind);
        assert(reads.catalogue>0);
        if (['admin','caption'].includes(kind)) assert(reads.access>0 && reads.session>0);
        result.pass=true;
    } catch(error) {
        result.pass=false;result.error=error.message.split('\n').slice(0,3).join(' ');
    } finally {
        result.reads=reads;result.traffic=desk.traffic();
        try {assert.equal(desk.puts.length,0);await desk.close();}
        catch(error) {result.pass=false;result.isolation=error.message.split('\n')[0];}
    }
}
try {
    await run('light','admin',agreesWithRowGrant);
    for(const theme of ['light','dark']){
        await run(theme,'caption',visibleSelect);
        for(const kind of ['absent','refused']) await run(theme,kind,unavailableLink);
    }
} finally {
    const version=browser.version();
    await browser.close();
    await fs.writeFile(path.join(out,'supplement.json'), JSON.stringify({revision,browser:version,results,frames},null,2)+'\n',{flag:'wx'});
}
for(const r of results) console.log((r.pass?'PASS ':'FAIL ')+r.theme+'/'+r.kind+(r.error?' — '+r.error:''));
if(results.some(r=>!r.pass))process.exitCode=1;
