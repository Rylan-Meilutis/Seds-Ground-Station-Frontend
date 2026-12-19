import assert from 'node:assert/strict';
import path from 'node:path';
import {large} from '../../lib/phone-width.mjs';
import {auditText} from '../../lib/text-audit.mjs';

export const heights={320:568,375:667,430:932,768:1024,1280:800};
async function contrast(field,kind){
    return field.evaluate((el,kind)=>{
        const base=getComputedStyle(el);
        const style=kind==='placeholder'?getComputedStyle(el,'::placeholder'):base;
        const parts=s=>s.match(/[.0-9]+/g).map(Number);
        const surface=kind==='track'?getComputedStyle(el.closest('[data-r1-timeline]')):base;
        const bg=parts(surface.backgroundColor),fg=parts(kind==='track'?base.backgroundColor:style.color);
        const alpha=(fg[3]??1)*Number(style.opacity);
        const blend=fg.slice(0,3).map((value,i)=>alpha*value+(1-alpha)*bg[i]);
        const luminance=rgb=>rgb.slice(0,3).map(v=>v/255).map(v=>v<=.04045?v/12.92:((v+.055)/1.055)**2.4)
            .reduce((sum,v,i)=>sum+v*[.2126,.7152,.0722][i],0);
        const pair=[luminance(bg),luminance(blend)].sort((a,b)=>a-b);
        return (pair[1]+.05)/(pair[0]+.05);
    },kind);
}
export async function trackContrast(page) {
    const ratio=await contrast(page.locator('.gs26-r1-progress'),'track');
    assert.ok(ratio>=3,'Unplayed track contrast '+ratio);
}
export async function textContrast(field,placeholder=false) {
    const ratio=await contrast(field,placeholder?'placeholder':'text');
    assert.ok(ratio>=4.5,(placeholder?'Search':await field.innerText())+' text contrast '+ratio);
}
export async function capture(page,selector,label,receipt,out,beforeScreenshot){
    const region=page.locator(selector);
    await region.waitFor({state:'visible'});
    const sample=region.locator('button:not([hidden]),input,h2,h3,summary').filter({visible:true}).first();
    await sample.waitFor({state:'visible'});
    const font=()=>sample.evaluate(el=>parseFloat(getComputedStyle(el).fontSize));
    const normal=await font();
    for(const factor of [1,2]){
        try{
            if(factor===2)await large(page,selector,true,2);
            await page.evaluate(()=>new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(done))));
            if (beforeScreenshot) await beforeScreenshot(factor);
            const scale=(await font())/normal;
            const audit=await page.evaluate(auditText,{root:selector});
            // The shared text audit excludes dialogs. Check their rendered line boxes as well.
            const geometry=await region.evaluate(el=>{
                const root=el.getBoundingClientRect(), outside=[], crowded=[];
                for(const node of el.querySelectorAll('button,h1,h2,h3,label,p,dd,dt,summary')){
                    if(!node.checkVisibility() || node.closest('[aria-hidden=true],svg'))continue;
                    const box=node.getBoundingClientRect();
                    if(!box.width || !box.height || box.bottom<=0 || box.top>=innerHeight)continue;
                    const walker=document.createTreeWalker(node,NodeFilter.SHOW_TEXT);
                    for(let t=walker.nextNode();t;t=walker.nextNode()){
                        if(!t.textContent.trim()||t.parentElement.closest('svg,option'))continue;
                        const range=document.createRange();range.selectNodeContents(t);
                        if (node.matches('button.gs-btn') && range.getClientRects().length>1) {
                            const css=getComputedStyle(node);
                            if (parseFloat(css.lineHeight)<parseFloat(css.fontSize) || node.scrollHeight>node.clientHeight+2)
                                crowded.push(t.textContent.trim().slice(0,60));
                        }
                        if([...range.getClientRects()].some(r=>r.width>1&&(r.left < -2 || r.right > innerWidth+2))) {
                            outside.push(node.tagName);break;
                        }
                    }
                }
                return {documentOverflow:document.documentElement.scrollWidth-innerWidth,
                    horizontal:root.left < -2 || root.right > innerWidth+2,outside,crowded};
            });
            const file=[label,receipt.theme,receipt.width,factor+'x'].join('-')+'.png';
            await page.screenshot({path:path.join(out,file),animations:'disabled'});
            const ok=Math.abs(scale-factor)<.015 && !audit.error && !audit.walls.length && !audit.overlaps.length &&
                geometry.documentOverflow<=1 && !geometry.horizontal && !geometry.outside.length && !geometry.crowded.length;
            receipt.frames.push({file,label,factor,actualScale:scale,geometry,
                textAudit:{walls:audit.walls.length,overlaps:audit.overlaps.length,error:!!audit.error,
                    wallExamples:audit.walls.slice(0,12),overlapExamples:audit.overlaps.slice(0,12)},ok});
        }finally{if(factor===2)await large(page,selector,false);}
    }
}
// Scoped to the fixture's saved player and catalogue. Leave unrelated page contents out of receipts.
export function failurePage(page){
    return page.evaluate(()=>{
        const root=document.querySelector('[data-replay-workspace]');
        const readingRows=[...document.querySelectorAll('[data-replay-observations="sensors"] [data-replay-reading-state]')];
        return {
            tab:document.querySelector('[data-workspace-pane="primary"]')?.dataset.workspaceTab,
            online:navigator.onLine,
            drawer:document.querySelector('#gs26-sidebar-navigation')?.dataset.popout,
            recording:root?.dataset.recording,atMs:root?.dataset.atMs,playing:root?.dataset.playing,
            timelineMs:root?.querySelector('[data-r1-at-ms]')?.dataset.r1AtMs,
            pickerIds:[...document.querySelectorAll('[data-replay-pick]')].map(el=>el.dataset.replayPick).slice(0,12),
            archiveIds:[...document.querySelectorAll('.gs26-recording-store [data-replay-open]')].map(el=>el.dataset.replayOpen).slice(0,12),
            sensors:readingRows.slice(0,12).map(el=>({quality:el.dataset.replayReadingState,
                label:el.querySelector('dt')?.textContent.trim().slice(0,80),
                value:el.querySelector('dd > span')?.textContent.trim().slice(0,80)})),
            status:[...(root?.querySelectorAll('[role=status]')??[])].slice(0,6).map(el=>el.textContent.trim().slice(0,120)),
        };
    });
}
export async function waitFor(check,message,timeout=7000){
    const end=Date.now()+timeout;
    while(Date.now()<end){
        if(await check())return;
        await new Promise(done=>setTimeout(done,35));
    }
    assert.fail(message);
}
