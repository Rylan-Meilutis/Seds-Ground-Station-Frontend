// R1 Replay at the original phone and desktop sizes. The archived notebook,
// trajectory, events and time are invented. The closed peer supplies the bundle.
import assert from 'node:assert/strict';
import {existsSync} from 'node:fs';
import path from 'node:path';
import {desk} from './fixtures/replay-workspace/peer.mjs';
import {first, mark} from './fixtures/replay-workspace/archive.mjs';
import {waitFor} from './fixtures/replay-workspace/screens.mjs';

process.env.GS_UI_BUNDLE ||= path.resolve('target/dx/groundstation_frontend/release/web/public');
if (!existsSync(path.join(process.env.GS_UI_BUNDLE,'index.html'))) {
    console.log('SKIP: no web bundle at '+process.env.GS_UI_BUNDLE);
    process.exit(77);
}
const {chromium}=await import(process.env.PLAYWRIGHT_MODULE||'playwright');
const browser=await chromium.launch({headless:true,executablePath:process.env.CHROME_BINARY});
const start=first.start_ms, end=first.end_ms;
const points=Array.from({length:301},(_,i)=>({
    timestamp_ms:start+i*40, latitude:2+i/200000, longitude:3+(i%31)/100000, altitude_m:4+i%25,
})).filter(p=>p.timestamp_ms<=start+8000 || p.timestamp_ms>=start+10000);
points.find(p=>p.timestamp_ms===start+10000).break_before=true;
const marks=[
    [start+1000,'First register entry'],
    [start+6000,mark],
    [start+10000,'Second register entry'],
];
const trajectory={recording:first.id,points,events:[0,2].map(i=>({
    kind:'entry',label:marks[i][1],t_ms:marks[i][0],
}))};

function overlaps(a,b) {
    return a && b && a.width>0 && b.width>0 && a.height>0 && b.height>0 &&
        a.x < b.x+b.width-.5 && b.x < a.x+a.width-.5 && a.y < b.y+b.height-.5 && b.y < a.y+a.height-.5;
}

// Count actual paints of the archived line. The unrelated grid uses its own stroke.
function observeTrace() {
    const proto=CanvasRenderingContext2D.prototype;
    const entries=new WeakMap();
    for(const name of ['beginPath','moveTo','lineTo','stroke']){
        const original=proto[name];
        proto[name]=function(...args){
            const host=this.canvas.closest('[data-r1-terrain]');
            if(host){
                let trace=entries.get(this);
                if(!trace){trace={path:[],draws:0};entries.set(this,trace);}
                if(name==='beginPath')trace.path=[];
                if(name==='moveTo'||name==='lineTo')trace.path.push(name);
                if(name==='stroke'&&this.lineWidth===2){
                    trace.draws++;
                    host.dataset.probePaints=String(trace.draws);
                    host.dataset.probePoints=String(trace.path.length);
                    host.dataset.probeSubpaths=String(trace.path.filter(n=>n==='moveTo').length);
                }
            }
            return original.apply(this,args);
        };
    }
}

// Sample the rendered cursor in its own monotonic time domain. A slow browser
// command or a clamped final frame must not be counted as playback at a rate.
async function measuredRate(root, rate, activate) {
    const probe = await root.evaluateHandle((el, {rate, end}) => {
        const samples = [];
        let finish;
        const result = new Promise(resolve => { finish = resolve; });
        const read = () => {
            if (Number(el.querySelector('[data-r1-speed]')?.value) !== rate) return;
            const cursor = Number(el.dataset.atMs);
            if (cursor >= end) { stop('reached end'); return; }
            if (el.dataset.playing !== 'true' || cursor === samples.at(-1)?.cursor) return;
            if (samples.length && cursor < samples.at(-1).cursor) { stop('moved backwards'); return; }
            samples.push({cursor, wall: performance.now()});
            if (samples.length >= 3 && samples.at(-1).wall - samples[0].wall >= 600) stop('measured');
        };
        const observer = new MutationObserver(read);
        observer.observe(el, {attributes: true, attributeFilter: ['data-at-ms', 'data-playing']});
        const timeout = setTimeout(() => stop('timed out'), 8000);
        function stop(reason) {
            observer.disconnect();
            clearTimeout(timeout);
            finish({reason, samples, cursor: el.dataset.atMs, playing: el.dataset.playing, speed: el.querySelector('[data-r1-speed]')?.value});
        }
        return {result, close: () => stop('closed')};
    }, {rate, end});
    try {
        await activate();
        const reading = await probe.evaluate(value => value.result);
        const evidence = JSON.stringify(reading);
        assert.equal(reading.reason, 'measured', rate + '× needs several advancing, nonterminal cursor samples: ' + evidence);
        const first = reading.samples[0], last = reading.samples.at(-1);
        const slope = (last.cursor - first.cursor) / (last.wall - first.wall);
        assert.ok(slope >= rate * .75 && slope <= rate * 1.25, rate + '× measured ' + slope.toFixed(2) + '×: ' + evidence);
        return slope;
    } finally {
        await probe.evaluate(value => value.close());
        await probe.dispose();
    }
}

async function run(width,height) {
    const peer=await desk(browser,{theme:'light',width,height});
    const page=peer.page, root=page.locator('[data-replay-workspace]');
    try {
        await page.addInitScript(observeTrace);
        // Leave every other archive, asset, permission and transport check to the original peer.
        await page.route(u=>u.origin==='http://127.0.0.1:43219'&&u.pathname==='/api/recordings/'+first.id+'/replay/trajectory',
            async route=>{
                assert.equal(route.request().method(),'GET');
                assert.equal(new URL(route.request().url()).searchParams.get('upper_id'),'3');
                await route.fulfill({json:trajectory});
            });
        await peer.open();await peer.tab('Replay');
        await page.locator('[data-replay-picker]').waitFor();
        assert.equal(await page.getByRole('button',{name:'Go live',exact:true}).count(),0);
        await page.locator('[data-replay-pick="'+first.id+'"]').click();
        const range=page.locator('[data-r1-scrubber]');
        await range.waitFor();
        const pane=page.locator('[data-r1-terrain]:visible').first();
        await pane.waitFor();
        await waitFor(async()=>await pane.getAttribute('data-scenery-state')==='unavailable','Wireframe finished checking the empty cache');
        const time=async()=>Number(await root.getAttribute('data-at-ms'));
        async function checkAt(t,fix) {
            await waitFor(async()=>await time()===t &&
                (await page.locator('[data-r1-at-ms]').getAttribute('data-r1-at-ms'))===String(t) &&
                (await pane.getAttribute('data-map-cursor'))===String(t) &&
                (await pane.getAttribute('data-recorded-fix'))===(fix==null?'':String(fix)),
                'Workspace, timeline and map agree at '+t);
            const kept=points.filter(p=>p.timestamp_ms<=t);
            assert.equal(Number(await pane.getAttribute('data-probe-points')),kept.length,'Only saved fixes through the scrubber are painted');
            assert.equal(Number(await pane.getAttribute('data-probe-subpaths')),kept.filter((p,i)=>i===0||p.break_before).length,'Explicit gaps start a separate stroke');
        }
        await checkAt(start,start);
        const timeline=page.locator('[data-r1-timeline]'), surface=pane.locator('[data-terrain-surface]');
        const bar=await timeline.boundingBox(), mapBox=await surface.boundingBox();
        assert.ok(bar && mapBox && !overlaps(mapBox,bar),'The timeline and map have separate space');
        const controls=await timeline.locator('button:visible,select:visible').evaluateAll(nodes=>nodes.map(n=>n.getBoundingClientRect().toJSON()));
        assert.equal(controls.length,3);
        for(const [i,rect] of controls.entries()){
            assert.ok(rect.height>=44 && rect.x>=-.5 && rect.right<=width+.5,'Transport control fits');
            for(const other of controls.slice(i+1))assert.ok(!overlaps(rect,other),'Transport controls do not overlap');
        }
        for(const el of await page.locator('.gs26-header-abort-mobile:visible,.gs26-header-abort-menu:visible,.gs26-toast-dock > :visible').all()){
            const rect=await el.boundingBox();
            assert.ok(!overlaps(rect,bar),'Visible header controls and notices clear the timeline');
        }
        assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth+1),'No sideways scroll');
        await page.getByRole('button',{name:'Choose view for pane 1',exact:true}).click();
        const choose=page.getByRole('dialog',{name:'Choose view'});
        const use=choose.getByRole('button',{name:'Use view',exact:true});
        assert.ok(await use.evaluate(b=>{const r=b.getBoundingClientRect();return b.contains(document.elementFromPoint(r.x+r.width/2,r.y+r.height/2));}),'Pane controls remain reachable');
        await use.click();
        assert.deepEqual(await timeline.locator('[data-r1-marker-ms]').evaluateAll(list=>list.map(e=>[Number(e.dataset.r1MarkerMs),e.textContent])),marks);
        await range.scrollIntoViewIfNeeded();
        const box=await range.boundingBox(), y=box.y+box.height/2;
        const prior=Number(await pane.getAttribute('data-probe-paints'));
        await page.mouse.move(box.x+box.width*.3,y);await page.mouse.down();
        await page.mouse.move(box.x+box.width*.5,y,{steps:30});await page.mouse.up();
        const midpoint=start+(end-start)/2;
        await waitFor(async()=>Math.abs(await time()-midpoint)<=(end-start)/box.width*1.5,'Pointer drag selects its recorded time');
        const selected=await time(),last=points.filter(p=>p.timestamp_ms<=selected).at(-1);
        await checkAt(selected,last.timestamp_ms);
        const paints=Number(await pane.getAttribute('data-probe-paints'))-prior;
        assert.ok(paints>0 && paints<=40,'30 pointer moves produced '+paints+' trace paints');
        assert.ok((await range.getAttribute('aria-valuetext')).includes(await page.locator('[data-r1-at-ms]').innerText()),'The accessible cursor announces the visible recorded time');
        await range.focus();await range.press('Home');await checkAt(start,start);
        await range.press('ArrowRight');await checkAt(start+1000,start+1000);
        await range.press('ArrowLeft');await checkAt(start,start);
        await range.press('End');await checkAt(end,end);
        await range.press('ArrowLeft');await range.press('ArrowLeft');await range.press('ArrowLeft');
        await checkAt(start+9000,null);
        await timeline.locator('[data-r1-events]').click();
        const dialog=page.getByRole('dialog',{name:'Recorded events'});
        const rows=dialog.locator('[data-r1-event-ms]');
        assert.deepEqual(await rows.evaluateAll(list=>list.map(e=>Number(e.dataset.r1EventMs))),marks.map(([ms])=>ms));
        for(const [i,[,label]] of marks.entries())await rows.nth(i).getByText(label,{exact:true}).waitFor();
        await rows.nth(1).locator('[data-r1-jump]').click();await checkAt(start+6000,start+6000);
        await range.press('Home');await checkAt(start,start);
        const speed=timeline.locator('[data-r1-speed]'),play=timeline.locator('[data-r1-play]');
        assert.deepEqual(await speed.locator('option').evaluateAll(list=>list.map(o=>Number(o.value))),[.25,.5,1,2,4,8]);
        await speed.selectOption('4');
        const rate4=await measuredRate(root,4,()=>play.click());
        const rate8=await measuredRate(root,8,async()=>{
            // Reuse the whole interval while changing speed on a running player.
            await range.press('Home');
            assert.equal(await root.getAttribute('data-playing'),'true','Seeking during playback keeps it running');
            await speed.selectOption('8');
        });
        assert.ok(rate8>rate4*1.5,'8× must be faster than 4× (measured '+rate8.toFixed(2)+'× and '+rate4.toFixed(2)+'×)');
        await play.click();await waitFor(async()=>await root.getAttribute('data-playing')==='false','Paused');
        const paused=await time();await page.waitForTimeout(400);assert.equal(await time(),paused);
        assert.equal(peer.state.cacheMisses,0,'Cache miss used the wireframe without requesting imagery');
        const retained=await pane.elementHandle();
        await peer.tab('Data Export');
        await root.waitFor({state:'detached'});
        await waitFor(()=>retained.evaluate(e=>!e.isConnected&&!e.r1Terrain),'Leaving releases the pane and its cursor');
        assert.equal(await page.locator('[data-r1-terrain], [data-r1-scrubber]').count(),0);
        console.log('PASS recorded path, gaps, archive marks, transport, layout and teardown at '+width+'×'+height);
    } finally { await peer.close(); }
}

try {
    await run(390,844);
    await run(1440,900);
} finally { await browser.close(); }
