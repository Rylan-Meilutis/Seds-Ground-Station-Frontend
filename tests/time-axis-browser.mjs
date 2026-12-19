// Read-only Web proof through Data and Connection Status on the same app.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import {openDesk} from './fixtures/time-axis/station.mjs';
const {chromium}=await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const bundle=path.resolve(process.env.GS_UI_BUNDLE), output=process.env.GS_UI_ARTIFACTS, before=process.env.GS_TIME_AXIS_BEFORE==='1';
const browser=await chromium.launch({executablePath:process.env.CHROME_BINARY,headless:true});
if(output)await fs.mkdir(output,{recursive:true});
async function matrix(page,root,name,theme){
    const sizes=output?[[320,800],[375,812],[430,932],[1280,800]]:[[320,800],[1280,800]];
    for(const [width,height] of sizes){
        await page.setViewportSize({width,height});
        for(const factor of output?[1,2]:[1]) {
            await root.evaluate((r,factor)=>{
                const nodes=[r,...r.querySelectorAll('*')];
                for(const n of nodes)if(n.hasAttribute('data-axis-original-size')){
                    if(n.dataset.axisOriginalSize)n.style.setProperty('font-size',n.dataset.axisOriginalSize,n.dataset.axisPriority);
                    else n.style.removeProperty('font-size');
                    delete n.dataset.axisOriginalSize;delete n.dataset.axisPriority;
                }
                if(factor===1)return;
                const sizes=nodes.map(n=>parseFloat(getComputedStyle(n).fontSize));
                nodes.forEach((n,i)=>{n.dataset.axisOriginalSize=n.style.getPropertyValue('font-size');n.dataset.axisPriority=n.style.getPropertyPriority('font-size');n.style.setProperty('font-size',sizes[i]*factor+'px','important');});
            },factor);
            await root.scrollIntoViewIfNeeded();
            if(!before){
                // A font-only change may not resize the plot. Re-measure with actual label geometry.
                const ticks=root.locator('[data-time-ticks] > span');
                await ticks.first().waitFor();
                const boxes=await ticks.evaluateAll(nodes=>nodes.map(n=>({left:n.getBoundingClientRect().left,right:n.getBoundingClientRect().right,text:n.textContent})));
                assert.ok(boxes.length>=2,JSON.stringify({name,width,factor,boxes}));
                assert.ok(boxes.every((box,i)=>!i||box.left>=boxes[i-1].right-1),JSON.stringify({name,width,factor,boxes}));
                assert.ok(boxes.every(box=>/ (ms|s|min)$/.test(box.text)));
            }
            assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=window.innerWidth));
            if(output)await page.screenshot({path:path.join(output,name+'-'+theme+'-'+width+'-'+factor+'x.png'),animations:'disabled'});
        }
    }
    await page.setViewportSize({width:1280,height:800});
}
async function exercise(page,root){
    const axis=root.getByRole('slider',{name:'Time cursor'});await axis.waitFor();
    const min=()=>axis.getAttribute('aria-valuemin');
    await axis.press('Home');const original=Number(await min());assert.ok(original<0);
    await axis.press('ArrowRight');assert.ok(Number(await axis.getAttribute('aria-valuenow'))>original);
    await axis.press('+');assert.ok(Number(await axis.getAttribute('aria-valuemax'))-Number(await min())< -original);
    await root.getByRole('button',{name:'Reset zoom'}).click();
    // A plain wheel over the axis scrolls the page; ctrl (a trackpad pinch) and the wheel zooms.
    await axis.hover();await page.keyboard.down('Control');await page.mouse.wheel(0,-250);await page.keyboard.up('Control');
    await page.waitForFunction(([id,initial])=>document.getElementById(id)?.querySelector('[role=slider]').getAttribute('aria-valuemin')!==String(initial),
        [await root.locator('.gs26-time-axis').getAttribute('id'),original]);
    await root.getByRole('button',{name:'Reset zoom'}).click();await axis.scrollIntoViewIfNeeded();
    const box=await axis.boundingBox();const x=box.x+box.width*.2,y=box.y+box.height*.5;
    await page.mouse.move(x,y);await page.mouse.down();await page.mouse.move(x+box.width*.5,y,{steps:5});await page.mouse.up();
    assert.ok(Number(await min())>original);await axis.press('0');
    const touches=await page.context().newCDPSession(page);
    const point=(fraction,id)=>({x:box.x+box.width*fraction,y,id});
    try {
        await touches.send('Input.dispatchTouchEvent',{type:'touchStart',touchPoints:[point(.4,1),point(.6,2)]});
        await touches.send('Input.dispatchTouchEvent',{type:'touchMove',touchPoints:[point(.2,1),point(.8,2)]});
        await touches.send('Input.dispatchTouchEvent',{type:'touchEnd',touchPoints:[]});
        assert.ok(Number(await min())>original,'pinching the actual axis changes its visible interval');
    }finally{await touches.detach();}
    await axis.press('0');
    await root.getByRole('button',{name:'Full screen',exact:true}).click();
    await root.getByRole('button',{name:'Exit full screen'}).click();
    assert.equal(Number(await min()),original);
}
try{
    for(const theme of output?['light','dark']:['light']){
        const desk=await openDesk(browser,bundle,theme);const {page}=desk;
        try{
            await desk.tab('Data');await page.getByRole('button',{name:'Library copies',exact:true}).click();
            desk.samples();const canvas=page.locator('canvas[id^=gs26-chart-canvas]').first();await canvas.waitFor();
            await page.waitForFunction(id=>{
                const payload=window.__gs26ChartCanvasCache?.get(id)?.latestData;
                return payload?.combined_paths?.some(d=>/[lL]/.test(d)) === true;
            },await canvas.getAttribute('id'));
            const data=before?canvas.locator('../..'):page.locator('[data-time-plot]').filter({has:canvas}).first();
            if(before)assert.equal(await page.getByRole('slider',{name:'Time cursor'}).count(),0);else await exercise(page,data);
            await matrix(page,data,'data-counts',theme);
            await desk.tab('Connection Status');await page.getByRole('button',{name:'More network diagnostics'}).click();
            await desk.intervals();
            const panel=page.locator('[data-panel-id="latency"]');await panel.getByText('Library desk (DESK)',{exact:true}).waitFor();
            // Horizontal SVG paths have visible strokes but a zero-height geometry box.
            // Verify the containing drawing is visible and has a real sampled path.
            const path=panel.locator('polyline[points]').first();
            await path.waitFor({state:'attached'});
            assert.ok(await path.evaluate(node=>{
                const svg=node.closest('svg');
                const rect=svg?.getBoundingClientRect();
                return rect && rect.width>0 && rect.height>0 && getComputedStyle(svg).visibility!=='hidden';
            }), 'visible SVG contains the observed interval line');
            assert.ok((await path.getAttribute('points')).trim().split(/\s+/).length>=2);
            const intervals=before?panel:panel.locator('[data-time-plot]').first();
            if(before)assert.equal(await panel.getByRole('slider',{name:'Time cursor'}).count(),0);
            else {
                await exercise(page,intervals);
                await intervals.locator('summary').click();
                const event=intervals.getByRole('button',{name:/Samples resumed after gap/});
                assert.equal(await event.count(),2);await event.first().click();
                assert.match(await intervals.locator('output').innerText(),/Cursor/);
            }
            await matrix(page,intervals,'connection-intervals',theme);
            assert.deepEqual(desk.errors,[]);assert.deepEqual(desk.writes,[]);
            console.log('Read-only local label lookups:',desk.translations.length,'Mutation requests:',desk.writes.length);
            console.log('PASS',theme,before?'legacy chart entrance and missing axis':'both chart entrances, labeled intervals, cursor, zoom, fullscreen and gap events');
        }finally{await desk.close();}
    }
}finally{await browser.close();}
