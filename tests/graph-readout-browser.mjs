// Graph readout (README "Reading a chart"): hover with a mouse and tap on touch show the nearest
// sample's time and value, snapped to a real sample, beside the sample and inside the graph. It
// sends nothing: the fixture station counts every write. Synthetic samples only.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import {openDesk} from './fixtures/time-axis/station.mjs';
import {desk as archiveDesk} from './fixtures/replay-workspace/peer.mjs';
import {first} from './fixtures/replay-workspace/archive.mjs';
import {heights} from './fixtures/replay-workspace/screens.mjs';
const {chromium}=await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
if(!process.env.GS_UI_BUNDLE){console.log('SKIP: set GS_UI_BUNDLE');process.exit(77);}
const bundle=path.resolve(process.env.GS_UI_BUNDLE), output=process.env.GS_UI_ARTIFACTS;
const shots=process.env.GS_READOUT_SHOTS, before=process.env.GS_READOUT_BEFORE==='1';
const browser=await chromium.launch({executablePath:process.env.CHROME_BINARY,headless:true});
if(output)await fs.mkdir(output,{recursive:true});
if(shots)await fs.mkdir(shots,{recursive:true});
// Values the fixture sends: the seeded history ((i % 13) + 3) and the live samples.
const sent=new Set([...Array.from({length:13},(_,i)=>i+3),4,7,9,11,5,6]);

async function readout(host){
    return host.locator('.gs26-readout').evaluate(root=>{
        const pop=root.querySelector('[data-readout-pop]');
        const box=root.parentElement.getBoundingClientRect(), p=pop.getBoundingClientRect();
        const dots=[...root.querySelectorAll('.gs26-readout-dot')].map(d=>{const r=d.getBoundingClientRect();return {x:r.left+r.width/2,y:r.top+r.height/2,w:r.width};});
        // A graph too small for the pop-up on any side inside it gets it just above (side "outside").
        return {shown:!pop.hidden,text:pop.innerText,side:pop.dataset.side,inside:pop.dataset.side==='outside'?p.bottom<=box.top+0.5&&p.left>=box.left-0.5&&p.right<=box.right+0.5:p.left>=box.left-0.5&&p.right<=box.right+0.5&&p.top>=box.top-0.5&&p.bottom<=box.bottom+0.5,
            covers:dots.some(d=>d.x>=p.left&&d.x<=p.right&&d.y>=p.top&&d.y<=p.bottom),dots:dots.length,line:!root.querySelector('[data-readout-line]').hidden,
            background:getComputedStyle(pop).backgroundColor,color:getComputedStyle(pop).color};
    });
}
async function waitShown(host,shown=true){
    await host.locator('[data-readout-pop]').waitFor({state:shown?'visible':'hidden'});
    if(shown)await host.page().waitForFunction(el=>el.querySelector('[data-readout-pop]')?.childElementCount>1,await host.locator('.gs26-readout').elementHandle());
}
async function tap(page,x,y){
    const cdp=await page.context().newCDPSession(page);
    try{
        await cdp.send('Input.dispatchTouchEvent',{type:'touchStart',touchPoints:[{x,y,id:1}]});
        await cdp.send('Input.dispatchTouchEvent',{type:'touchEnd',touchPoints:[]});
    }finally{await cdp.detach();}
}
async function exercise(page,host,name,valueUnit,touch=true){
    const plot=await host.locator('[data-readout-plot]').first().boundingBox();
    assert.ok(plot&&plot.width>0,name+' has a plot box');
    const y=plot.y+plot.height/2;
    // Outside the graph: a caption that does nothing when pointed at or tapped.
    const caption=await (name==='replay'?host.locator('xpath=ancestor::figure[1]').locator('figcaption strong'):
        host.locator('xpath=ancestor::*[@data-time-plot][1]').locator('.gs26-time-tools output')).first().boundingBox();
    const away=[caption.x+4,caption.y+caption.height/2];
    // Mouse: the pop-up follows the pointer, beside the marked samples and inside the graph.
    for(const f of [0.15,0.5,0.92]){
        await page.mouse.move(plot.x+plot.width*f,y);
        await waitShown(host);
        const r=await readout(host);
        assert.ok(r.shown&&r.inside&&!r.covers&&r.dots>=1&&r.line,JSON.stringify({name,f,r}));
        assert.match(r.text,valueUnit,name);
    }
    const r=await readout(host);
    if(name==='data'){
        assert.match(r.text,/Time from window end/);
        const value=Number(r.text.split('\n').pop().replace('−','-').match(/-?[\d.]+/)[0]);
        assert.ok(sent.has(value),'snapped to a sent sample, not an interpolation: '+r.text);
    }
    await page.mouse.move(...away);
    await waitShown(host,false);
    if(!touch)return;
    // Touch: a tap shows it, a second tap on the same point hides it, a tap outside hides it.
    const x=plot.x+plot.width*0.4;
    await tap(page,x,y);await waitShown(host);
    assert.equal(await host.locator('.gs26-readout').getAttribute('data-readout-shown'),'touch');
    await page.waitForTimeout(300);
    assert.ok((await readout(host)).shown,'a tapped readout stays until dismissed');
    await tap(page,x,y);await waitShown(host,false);
    await tap(page,x,y);await waitShown(host);
    await tap(page,...away);await waitShown(host,false);
}
async function shoot(page,host,name,theme){
    if(!shots)return;
    for(const [width,height] of [[1280,800],[390,844]]){
        await page.setViewportSize({width,height});
        await host.scrollIntoViewIfNeeded();
        await page.waitForTimeout(250);
        const plot=await host.locator('[data-readout-plot]').first().boundingBox();
        if(!before&&plot){
            await page.mouse.move(plot.x+plot.width*0.62,plot.y+plot.height/2);
            await waitShown(host);
        }
        const box=await host.boundingBox();
        const clip={x:0,y:Math.max(0,box.y-60),width,height:Math.min(height,box.height+140)};
        await page.screenshot({path:path.join(shots,`${name}-${before?'before':'after'}-${theme}-${width}.png`),clip,animations:'disabled'});
        await page.mouse.move(1,height-1);
    }
    await page.setViewportSize({width:1280,height:800});
}
try{
    for(const theme of shots?['light','dark']:['dark']){
        const desk=await openDesk(browser,bundle,theme);const {page}=desk;
        try{
            await desk.tab('Data');await page.getByRole('button',{name:'Library copies',exact:true}).click();
            desk.samples();const canvas=page.locator('canvas[id^=gs26-chart-canvas]').first();await canvas.waitFor();
            await page.waitForFunction(id=>window.__gs26ChartCanvasCache?.get(id)?.latestData?.combined_paths?.some(d=>/[lL]/.test(d))===true,await canvas.getAttribute('id'));
            const drawing=page.locator('.gs26-time-drawing').filter({has:canvas}).first();
            await drawing.scrollIntoViewIfNeeded();
            if(!before)await exercise(page,drawing,'data',/Copies on shelf/);
            await shoot(page,drawing,'data-chart',theme);
            await desk.tab('Connection Status');await page.getByRole('button',{name:'More network diagnostics'}).click();
            await desk.intervals();
            const panel=page.locator('[data-panel-id="latency"]');await panel.getByText('Library desk (DESK)',{exact:true}).waitFor();
            const intervals=panel.locator('.gs26-time-drawing').first();await intervals.waitFor();
            await intervals.scrollIntoViewIfNeeded();
            if(!before){
                await exercise(page,intervals,'intervals',/Smoothed interval\s+[\d.]+ ms/);
                assert.match((await readout(intervals)).text,/Time from window end/);
            }
            await shoot(page,intervals,'connection-history',theme);
            assert.deepEqual(desk.errors,[]);
            assert.deepEqual(desk.writes,[],'the readout sends nothing');
            console.log('PASS',theme,before?'before shots':'data chart and connection history: hover, tap, snap, placement, read-only');
        }finally{await desk.close();}
    }
    // A Replay recorded graph: the readout reads the archive's samples in UTC network time and
    // never a gap. The archive peer rejects any command or write and checks that on close.
    if(!before&&!shots)for(const width of [430,1280]){
        const peer=await archiveDesk(browser,{width,height:heights[width],theme:'dark'});
        try{
            await peer.open(first.id);const page=peer.page;
            await page.locator('[data-r1-scrubber]').waitFor();
            await page.getByRole('button',{name:'Choose view for pane 1',exact:true}).click();
            const picker=page.getByRole('dialog',{name:'Choose view'});
            await picker.getByLabel('View',{exact:true}).selectOption({label:'Report graphs'});
            await picker.getByRole('button',{name:'Use view',exact:true}).click();
            const host=page.locator('[data-replay-chart="Shelf depth"] .gs26-readout-host');
            await host.waitFor();await host.scrollIntoViewIfNeeded();
            await exercise(page,host,'replay',/Network time\s+\d{2}:\d{2}:\d{2}\.\d{3}( [AP]M)?\s+Shelf depth\s+(17|2\d) cm/,width<=768);
            const plot=await host.locator('[data-readout-plot]').boundingBox();
            await page.mouse.move(plot.x+plot.width*0.999,plot.y+plot.height/2);await waitShown(host);
            assert.match((await readout(host)).text,/Shelf depth\s+27 cm/,'the last recorded sample, at the right edge');
            await page.mouse.move(plot.x+1,plot.y+plot.height/2);await waitShown(host);
            assert.match((await readout(host)).text,/Shelf depth\s+17 cm/,'the first recorded sample, at the left edge');
            await page.mouse.move(1,1);
            console.log('PASS replay graph at',width,'px: hover,'+(width<=768?' tap,':'')+' snap to recorded samples, read-only');
        }finally{await peer.close();}
    }
}finally{await browser.close();}
