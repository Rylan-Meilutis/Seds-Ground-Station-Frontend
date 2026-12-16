// Check the ordinary status header using a fictional archive and read-only station responses.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import {browser, openArchive, textSize, themes} from './lib/outage-station.mjs';

const at = 1730000000000;
const outage = {authority:'desk', occurrence_id:'desk:reader', key:'board_offline:Reader',
    source:'Reader', severity:'warning', state:'active', message:'Archive reader is offline.',
    raised_at_ms:at, updated_at_ms:at, resolved_at_ms:null};
const record = {...outage,occurrence_id:'desk:index',key:'archive_index:Reader',
    severity:'error',message:'Archive index is unavailable.'};
const snapshot = {authority:'desk', version:1, revision:1, complete:true, records:[outage,record],
    evaluated:[outage,record].map(({key,source})=>({key,source})), awaiting_evidence:[],
    active_display_occurrence_ids:[record.occurrence_id],
    outage_ack_targets:[{condition_authority:'desk',condition_occurrence_id:record.occurrence_id,
        outage_authority:'desk',outage_occurrence_id:outage.occurrence_id,source:record.source}]};
const archive = {clock:{timestamp_ms:at,utc_synced:true}, conditions:()=>snapshot,
    read(name) {
        if (name === '/api/alerts/disconnections') return {json:{can_acknowledge:true,
            boards:[{authority:'desk',occurrence_id:outage.occurrence_id,source:outage.source,
                label:'Archive reader',message:outage.message,raised_at_ms:at,connected:false,
                acknowledgement:null}]}};
    }};
const caption = 'Errors: 1 · 1 outage to review';
const output = process.env.GS_UI_ARTIFACTS;
if (output) await fs.mkdir(output,{recursive:true});

function geometry(button) {
    const box = button.getBoundingClientRect();
    const card = button.closest('.gs26-status-shell, [data-board-notice]').getBoundingClientRect();
    const viewport = {left:0,top:0,right:innerWidth,bottom:innerHeight};
    const fits = (inner,outer) => inner.left >= outer.left-1 && inner.right <= outer.right+1 &&
        inner.top >= outer.top-1 && inner.bottom <= outer.bottom+1;
    const occupied = new Map();
    let wordsFit = true;
    let words = 0;
    const nodes = document.createTreeWalker(button,NodeFilter.SHOW_TEXT);
    for (let node=nodes.nextNode(); node; node=nodes.nextNode()) {
        for (const word of node.data.matchAll(/\S+/gu)) {
            const range = document.createRange();
            range.setStart(node,word.index);
            range.setEnd(node,word.index+word[0].length);
            const parts = [...range.getClientRects()].filter(rect => rect.width && rect.height);
            words++;
            if (parts.length!==1 || !fits(parts[0],box)) wordsFit=false;
            for (const part of parts) {
                const top = Math.round(part.top);
                occupied.set(top,Math.max(occupied.get(top) ?? top,part.bottom));
            }
        }
    }
    const lines = [...occupied].sort(([a],[b])=>a-b);
    return {width:box.width,height:box.height,lines:lines.length,
        inside:fits(box,card) && fits(box,viewport), allTextVisible:words>0 && wordsFit,
        lineTops:lines.map(([top])=>Math.round(top-box.top)),
        linesOverlap:lines.some(([top],i)=>i>0 && top<lines[i-1][1]-1)};
}

const chromium = await browser();
const failures = [];
try {
    for (const theme of themes) {
        const ui = await openArchive(chromium,archive,theme);
        try {
            await ui.tab('Errors');
            const shell = ui.page.locator('.gs26-status-shell');
            const badge = shell.getByRole('button',{name:caption,exact:true});
            const note = ui.page.locator('[data-board-notice="true"][role="group"]');
            const review = note.getByRole('button',{name:'Acknowledge board outage',exact:true});
            await review.waitFor();
            for (const [width,height] of [[320,800],[375,812],[430,932],[1280,800]]) {
                await ui.page.setViewportSize({width,height});
                for (const [subject,container,button] of [['errors-header',shell,badge],['outage-note',note,review]]) {
                    for (const scale of [1,2]) {
                        await textSize(container,scale);
                        await button.scrollIntoViewIfNeeded();
                        const result = await button.evaluate(geometry);
                        const name = [subject,theme,width,scale+'x'].join('-');
                        if (output) await ui.page.screenshot({path:path.join(output,name+'.png'),animations:'disabled'});
                        const pass = result.inside && result.allTextVisible && !result.linesOverlap && result.height>=44;
                        console.log(pass?'PASS':'FAIL',name,JSON.stringify(result));
                        if (!pass) failures.push(name);
                    }
                    await textSize(container,1);
                }
            }
            assert.deepEqual(ui.writes,[]);
            assert.deepEqual(ui.errors,[]);
        } finally {await ui.close();}
    }
} finally {await chromium.close();}
assert.deepEqual(failures,[],'Both controls must contain all their words on separate, readable lines.');
