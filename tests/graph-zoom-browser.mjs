// Graph zoom and pan (README "Zoom and pan"): ctrl + wheel and pinch zoom, dragging pans, the
// reset button shows only while zoomed, linked graphs move together, a zoomed live chart stays
// on its times, and the page still scrolls over a graph. It sends nothing: both fixtures count
// every write. Synthetic samples only.
import assert from 'node:assert/strict';
import path from 'node:path';
import {openDesk} from './fixtures/time-axis/station.mjs';
import {desk as archiveDesk} from './fixtures/replay-workspace/peer.mjs';
import {first, archiveReply} from './fixtures/replay-workspace/archive.mjs';
import {heights} from './fixtures/replay-workspace/screens.mjs';
const {chromium}=await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
if(!process.env.GS_UI_BUNDLE){console.log('SKIP: set GS_UI_BUNDLE');process.exit(77);}
path.resolve(process.env.GS_UI_BUNDLE);
const browser=await chromium.launch({executablePath:process.env.CHROME_BINARY,headless:true});

// Everything scrolled on the page: the window and every scrolling element.
const scrolled=page=>page.evaluate(()=>[...document.querySelectorAll('*')].reduce((n,el)=>n+el.scrollTop,0)+window.scrollY);
const resetOf=host=>host.locator('[data-zoom-reset]');
const shown=async host=>await resetOf(host).count()>0;
async function center(host){
    const plot=await host.locator('[data-readout-plot]').first().boundingBox();
    assert.ok(plot&&plot.width>0,'a plot box');
    return {plot,x:plot.x+plot.width/2,y:plot.y+plot.height/2};
}
async function ctrlWheel(page,x,y,dy){
    await page.mouse.move(x,y);
    await page.keyboard.down('Control');
    await page.mouse.wheel(0,dy);
    await page.keyboard.up('Control');
}
// A live chart's view in network time, from its time axis: [start, end] in ms.
const liveView=drawing=>drawing.evaluate(d=>{
    const plot=d.closest('[data-time-plot]'), axis=plot.querySelector('.gs26-time-axis');
    const ticks=axis.querySelector('[data-time-ticks]');
    const end=Number(axis.style.getPropertyValue('--gs26-time-end')), duration=Number(axis.style.getPropertyValue('--gs26-time-duration'));
    const low=parseFloat(ticks.style.getPropertyValue('--gs26-time-low')||'0'), high=parseFloat(ticks.style.getPropertyValue('--gs26-time-high')||'1');
    return {start:end-(1-low)*duration,end:end-(1-high)*duration,low,high,windowEnd:end};
});
async function pinch(page,y,[a0,b0],[a1,b1]){
    const cdp=await page.context().newCDPSession(page);
    try{
        await cdp.send('Input.dispatchTouchEvent',{type:'touchStart',touchPoints:[{x:a0,y,id:1},{x:b0,y,id:2}]});
        for(let i=1;i<=4;i++){
            const t=i/4;
            await cdp.send('Input.dispatchTouchEvent',{type:'touchMove',touchPoints:[{x:a0+(a1-a0)*t,y,id:1},{x:b0+(b1-b0)*t,y,id:2}]});
        }
        await cdp.send('Input.dispatchTouchEvent',{type:'touchEnd',touchPoints:[]});
    }finally{await cdp.detach();}
}
async function touchScroll(page,x,y,distance){
    const cdp=await page.context().newCDPSession(page);
    // A finger moving by `distance` px (positive: down, so the page scrolls back up).
    try{
        await cdp.send('Input.dispatchTouchEvent',{type:'touchStart',touchPoints:[{x,y,id:1}]});
        for(let i=1;i<=10;i++){
            await cdp.send('Input.dispatchTouchEvent',{type:'touchMove',touchPoints:[{x,y:y+distance*i/10,id:1}]});
            await page.waitForTimeout(16);
        }
        await cdp.send('Input.dispatchTouchEvent',{type:'touchEnd',touchPoints:[]});
        await page.waitForTimeout(200);
    }finally{await cdp.detach();}
}

// Live data charts: two chart groups on one tab, so the link shows.
{
    const desk=await openDesk(browser,process.env.GS_UI_BUNDLE,'dark');const {page}=desk;
    try{
        const layout={version:1,branding:{app_name:'Library desk',dashboard_title:'Library desk'},
            main_tabs:['state','data','connection-status'],actions_tab:{actions:[]},state_tab:{states:[]},
            connection_tab:{sections:[{kind:'latency',title:'Desk packet intervals'}]},
            data_tab:{tabs:[{id:'LIBRARY_COPIES',label:'Library copies',channels:['Copies on shelf'],chart:{enabled:true},
                chart_groups:[{title:'Copies on shelf',data_type:'LIBRARY_COPIES',channels:[0]},
                    {title:'Copies on shelf, second chart',data_type:'LIBRARY_COPIES',channels:[0]}]}]}};
        await page.route('**/api/layout',route=>route.fulfill({json:layout}));
        await page.reload();await page.getByRole('navigation',{name:'Mission navigation'}).waitFor();
        await desk.tab('Data');await page.getByRole('button',{name:'Library copies',exact:true}).click();
        desk.samples();
        const drawings=page.locator('.gs26-time-drawing').filter({has:page.locator('canvas')});
        await page.waitForFunction(()=>document.querySelectorAll('.gs26-time-drawing canvas').length>=2);
        await page.waitForFunction(()=>[...document.querySelectorAll('.gs26-time-axis')].every(a=>Number(a.style.getPropertyValue('--gs26-time-end'))>0));
        const [one,two]=[drawings.nth(0),drawings.nth(1)];
        await one.scrollIntoViewIfNeeded();
        assert.ok(!await shown(one)&&!await shown(two),'no reset button at the default view');

        // A plain wheel over the chart scrolls the page and does not zoom.
        await page.setViewportSize({width:430,height:640});
        await one.evaluate(el=>el.scrollIntoView({block:'center'}));
        let c=await center(one);
        const before=await scrolled(page);
        await page.mouse.move(c.x,c.y);await page.mouse.wheel(0,240);
        await page.waitForFunction(b=>[...document.querySelectorAll('*')].reduce((n,el)=>n+el.scrollTop,0)+window.scrollY!==b,before);
        assert.ok(!await shown(one),'a plain wheel does not zoom');
        // A one-finger vertical drag on the chart scrolls the page too (touch-action: pan-y).
        await one.evaluate(el=>el.scrollIntoView({block:'center'}));c=await center(one);
        const beforeTouch=await scrolled(page);
        // Finger moves down: the page scrolls back up (it was scrolled down above).
        await touchScroll(page,c.x,c.y,180);
        assert.notEqual(await scrolled(page),beforeTouch,'a vertical touch drag over a graph scrolls the page');
        assert.ok(!await shown(one),'a vertical touch drag does not zoom or pan');
        // Sideways scrolling over a chart at its default view is left to the page.
        await page.mouse.move(c.x,c.y);await page.mouse.wheel(120,0);
        assert.ok(!await shown(one));

        // Ctrl + wheel (a trackpad pinch in a browser) zooms at the pointer; both charts follow.
        await page.setViewportSize({width:1280,height:800});
        await one.scrollIntoViewIfNeeded();c=await center(one);
        await ctrlWheel(page,c.x,c.y,-400);
        await resetOf(one).waitFor({state:'visible'});
        await resetOf(two).waitFor({state:'visible'});
        const zoomed=await liveView(one), linked=await liveView(two);
        assert.ok(zoomed.high-zoomed.low<0.9,JSON.stringify(zoomed));
        assert.ok(Math.abs(zoomed.start-linked.start)<250&&Math.abs(zoomed.end-linked.end)<250,'linked charts show the same times: '+JSON.stringify({zoomed,linked}));
        const box=await resetOf(one).boundingBox(), host=await one.boundingBox();
        assert.ok(box.height>=44,'the reset button keeps the 44 px hit size');
        assert.ok(box.x+box.width<=host.x+host.width+0.5&&box.x+box.width>=host.x+host.width-24&&box.y<=host.y+24,'reset sits in the upper-right corner');
        assert.ok(box.width<host.width/2,'reset is not full width');

        // A zoomed live chart stays on its times while samples arrive.
        await page.waitForTimeout(1500);
        const later=await liveView(one);
        assert.ok(later.windowEnd-zoomed.windowEnd>=500,'samples kept arriving: '+JSON.stringify({zoomed,later}));
        assert.ok(Math.abs(later.start-zoomed.start)<=60&&Math.abs(later.end-zoomed.end)<=60,'the zoomed view stays put: '+JSON.stringify({zoomed,later}));

        // Dragging pans (to earlier times when dragged right); both charts follow.
        await page.mouse.move(c.x,c.y);await page.mouse.down();
        await page.mouse.move(c.x+160,c.y,{steps:6});await page.mouse.up();
        const panned=await liveView(one), pannedTwo=await liveView(two);
        assert.ok(panned.start<later.start-50,'a drag pans: '+JSON.stringify({later,panned}));
        assert.ok(Math.abs(panned.start-pannedTwo.start)<250,'the linked chart pans too');
        // A plain wheel still scrolls the page while zoomed; a sideways wheel pans.
        await page.mouse.move(c.x,c.y);await page.mouse.wheel(-200,0);
        await page.waitForFunction(([id,s])=>{
            const a=document.getElementById(id), t=a.querySelector('[data-time-ticks]');
            return Number(a.style.getPropertyValue('--gs26-time-end'))-(1-parseFloat(t.style.getPropertyValue('--gs26-time-low')))*Number(a.style.getPropertyValue('--gs26-time-duration'))<s-50;
        },[await one.locator('xpath=ancestor::*[@data-time-plot][1]').locator('.gs26-time-axis').getAttribute('id'),panned.start]);

        // Reset: both charts return to the whole window and follow the newest samples again.
        await resetOf(one).click();
        await resetOf(one).waitFor({state:'hidden'});await resetOf(two).waitFor({state:'hidden'});
        const back=await liveView(one);
        assert.ok(back.low===0&&back.high===1,JSON.stringify(back));

        // Touch pinch on the chart zooms.
        await one.scrollIntoViewIfNeeded();c=await center(one);
        await pinch(page,c.y,[c.x-40,c.x+40],[c.x-160,c.x+160]);
        await resetOf(one).waitFor({state:'visible'});
        const pinched=await liveView(one);
        assert.ok(pinched.high-pinched.low<0.8,'pinching out zooms in: '+JSON.stringify(pinched));
        // The axis keys zoom the same view; 0 resets it.
        const axis=page.getByRole('slider',{name:'Time cursor'}).first();
        await axis.focus();await axis.press('0');
        await resetOf(one).waitFor({state:'hidden'});
        await axis.press('+');await resetOf(two).waitFor({state:'visible'});
        await axis.press('0');await resetOf(two).waitFor({state:'hidden'});
        assert.deepEqual(desk.errors,[]);
        assert.deepEqual(desk.writes,[],'zooming sends nothing');
        console.log('PASS live charts: plain wheel and touch scroll the page, ctrl+wheel/pinch/keys zoom, drag pans, linked, stays put, reset');
    }finally{await desk.close();}
}

// Replay graphs (drawn by Rust): two recorded series share the recording's clock.
for(const width of [430,1280]){
    const peer=await archiveDesk(browser,{width,height:heights[width],theme:'light'});
    try{
        const page=peer.page;
        await page.route(/\/replay\/overlays$/,route=>{
            const reply=archiveReply(new URL(route.request().url()),{viewData:true,denied:null});
            const series=reply.json.series;
            if(series.length)series.push({...series[0],label:'Shelf depth, second sensor'});
            return route.fulfill({json:reply.json});
        });
        await peer.open(first.id);
        await page.locator('[data-r1-scrubber]').waitFor();
        await page.getByRole('button',{name:'Choose view for pane 1',exact:true}).click();
        const picker=page.getByRole('dialog',{name:'Choose view'});
        await picker.getByLabel('View',{exact:true}).selectOption({label:'Report graphs'});
        await picker.getByRole('button',{name:'Use view',exact:true}).click();
        const one=page.locator('[data-replay-chart="Shelf depth"] .gs26-readout-host');
        const two=page.locator('[data-replay-chart="Shelf depth, second sensor"] .gs26-readout-host');
        await one.waitFor();await two.waitFor();await one.scrollIntoViewIfNeeded();
        const ticks=host=>host.locator('xpath=following-sibling::*[contains(@class,"gs26-replay-plot-ticks")]').innerText();
        // The stretch of the drawing: the exact view (tick labels read to the second).
        const view=host=>host.locator('svg g[transform]').getAttribute('transform');
        const startTicks=await ticks(one);
        assert.ok(!await shown(one)&&!await shown(two));
        await page.waitForFunction(el=>el.getAttribute('role')==='group',await one.elementHandle());
        assert.match(await one.getAttribute('aria-label'),/Shelf depth, zoomable/);
        // The zoom help is the graph's accessible description, read from a hidden element that
        // takes no space (docs/ui-text.md).
        {
            const help=page.locator('[data-replay-chart="Shelf depth"] [data-zoom-help]');
            assert.ok(await help.evaluate(el=>el.hidden&&el.getClientRects().length===0),'the zoom help takes no space');
            const cdp=await page.context().newCDPSession(page);
            try{
                const {result}=await cdp.send('Runtime.evaluate',{expression:'document.querySelector(\'[data-replay-chart="Shelf depth"] .gs26-readout-host\')'});
                const {nodes}=await cdp.send('Accessibility.getPartialAXTree',{objectId:result.objectId,fetchRelatives:false});
                assert.equal(nodes[0].description?.value,(await help.textContent()).trim(),'screen readers get the zoom help');
            }finally{await cdp.detach();}
        }
        let c=await center(one);
        if(width>768){
            await ctrlWheel(page,c.x,c.y,-300);
        }else{
            await pinch(page,c.y,[c.x-30,c.x+30],[c.x-140,c.x+140]);
        }
        await resetOf(one).waitFor({state:'visible'});await resetOf(two).waitFor({state:'visible'});
        await page.waitForFunction(([a,b])=>a!==b,[startTicks,await ticks(one)]).catch(()=>{});
        assert.notEqual(await ticks(one),startTicks,'the time ticks show the zoomed part');
        assert.equal(await ticks(one),await ticks(two),'linked graphs show the same times');
        const transform=await view(one);
        assert.equal(transform,await view(two),'linked graphs share the view');
        assert.match(transform,/^matrix\((?!1 )/,'the drawing is stretched: '+transform);
        // Drag to pan (mouse) or a one-finger sideways drag (touch).
        const zoomedView=await view(one);
        if(width>768){
            await page.mouse.move(c.x,c.y);await page.mouse.down();await page.mouse.move(c.x-120,c.y,{steps:5});await page.mouse.up();
        }else{
            const cdp=await page.context().newCDPSession(page);
            try{
                await cdp.send('Input.dispatchTouchEvent',{type:'touchStart',touchPoints:[{x:c.x,y:c.y,id:1}]});
                for(let i=1;i<=5;i++)await cdp.send('Input.dispatchTouchEvent',{type:'touchMove',touchPoints:[{x:c.x-i*24,y:c.y,id:1}]});
                await cdp.send('Input.dispatchTouchEvent',{type:'touchEnd',touchPoints:[]});
            }finally{await cdp.detach();}
        }
        await page.waitForTimeout(300);
        assert.notEqual(await view(one),zoomedView,'dragging pans');
        assert.ok(await one.isVisible(),'a sideways pan over a graph does not page the Replay panes');
        assert.equal(await view(one),await view(two),'the linked graph pans too');
        // Keyboard: the reset button is reachable and returns both graphs to the default view;
        // focus stays on the graph.
        await resetOf(one).focus();await page.keyboard.press('Enter');
        await resetOf(one).waitFor({state:'hidden'});await resetOf(two).waitFor({state:'hidden'});
        assert.equal(await ticks(one),startTicks);
        assert.ok(await one.evaluate(el=>el===document.activeElement),'focus returns to the graph');
        await page.keyboard.press('+');
        await resetOf(one).waitFor({state:'visible'});await resetOf(two).waitFor({state:'visible'});
        const keyed=await view(one);
        await page.keyboard.press('ArrowRight');
        await page.waitForTimeout(300);
        assert.notEqual(await view(one),keyed,'arrow keys pan');
        await page.keyboard.press('0');await resetOf(one).waitFor({state:'hidden'});
        // The page still scrolls with a plain wheel over a graph.
        await page.setViewportSize({width,height:Math.min(heights[width],520)});
        await one.evaluate(el=>el.scrollIntoView({block:'center'}));c=await center(one);
        const beforeWheel=await scrolled(page);
        await page.mouse.move(c.x,c.y);await page.mouse.wheel(0,200);
        await page.waitForTimeout(300);
        assert.notEqual(await scrolled(page),beforeWheel,'a plain wheel over a graph scrolls the page');
        assert.ok(!await shown(one));
        console.log('PASS replay graphs at',width,'px: zoom, linked, pan, keyboard, reset, page scroll');
    }finally{await peer.close();}
}
await browser.close();
