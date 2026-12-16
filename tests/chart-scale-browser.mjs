// A single-series scale has to fit beside the plotted area as text grows.
import assert from 'node:assert/strict';
import {openDesk} from './fixtures/time-axis/station.mjs';
import {capture,launch} from './lib/generic-settings-station.mjs';

function axisGeometry(plot) {
    const grid=plot.querySelector('.gs26-time-marker-area').getBoundingClientRect();
    const track=plot.querySelector('.gs26-time-track').getBoundingClientRect();
    const frame=plot.getBoundingClientRect();
    const issues=[];
    const ticks=[...plot.querySelectorAll('.gs26-value-scale span,.gs26-time-drawing span')]
        .filter(el=>/^[+-]?\d/.test(el.textContent)).map(el=>{
            const range=document.createRange();
            range.selectNodeContents(el);
            const r=range.getBoundingClientRect(),box=el.getBoundingClientRect();
            if(r.right>grid.left+.5 || r.left<frame.left-.5)issues.push('label crosses the plot or frame');
            if(r.width>box.width+1 || el.scrollWidth>el.clientWidth+1)issues.push('clipped label');
            if(range.getClientRects().length!==1)issues.push('split label');
            return {text:el.textContent,top:r.top,bottom:r.bottom,right:r.right,font:parseFloat(getComputedStyle(el).fontSize)};
        });
    if(ticks.length!==3 || ticks.some(t=>!Number.isFinite(Number(t.text))))issues.push('incomplete scale');
    for(let i=1;i<ticks.length;i++)if(ticks[i].top<ticks[i-1].bottom-.5)issues.push('labels overlap');
    if(grid.width<=0 || grid.height<=0)issues.push('empty plot');
    if(Math.max(Math.abs(grid.left-track.left),Math.abs(grid.right-track.right))>1.5)issues.push('time axis out of alignment');
    if(track.right>frame.right+1 || grid.right>frame.right+1 || plot.scrollWidth>plot.clientWidth+1)issues.push('overflow');
    return {ticks,gridLeft:grid.left,gridWidth:grid.width,axisLeft:track.left,axisWidth:track.width,issues};
}

const browser=await launch(),failures=[];
try {
    for(const theme of ['light','dark']){
        const desk=await openDesk(browser,process.env.GS_UI_BUNDLE,theme);
        try {
            const {page}=desk;
            await desk.tab('Data');
            await page.getByRole('button',{name:'Library copies',exact:true}).click();
            desk.samples();
            const plot=page.locator('[data-time-plot]').filter({has:page.locator('canvas')}).first();
            await plot.locator('.gs26-time-track').waitFor();
            await plot.evaluate(el=>el.setAttribute('data-scale-check',''));
            const normal=new Map();
            await capture(page,'[data-scale-check]','chart-scale',theme,plot.locator('canvas'),undefined,async frame=>{
                const result=await plot.evaluate(axisGeometry);
                const size=result.ticks[0]?.font;
                if(frame.scale===1)normal.set(frame.width,size);
                else if(Math.abs(size-2*normal.get(frame.width))>.5)result.issues.push('text not doubled');
                const passed=!result.issues.length;
                console.log(JSON.stringify({...frame,...result,passed}));
                if(!passed)failures.push({...frame,issues:result.issues});
            },[1,2]);
            assert.deepEqual(desk.writes,[]);
            assert.deepEqual(desk.errors,[]);
        } finally {await desk.close();}
    }
} finally {await browser.close();}
assert.deepEqual(failures,[],'Scale numbers must fit beside the plotted area and line up with the time cursor');
