// The mock archive supplies only invented index and detail records.
import assert from 'node:assert/strict';
import {browser, openApp, capture, themes} from './fixtures/saved-report-grid/browser.mjs';
const gallery='[data-saved-report-grid]';
const reports='section[data-burn-reports]';
const listPath='/api/burn_reports';
const entries=[
    {id:'c',capture_label:'Paper register',mode:'Archive review',created_ms:Date.UTC(2031,5,13,9),status:'final',burn_detected:true,total_impulse_ns:0,peak_thrust_n:0,peak_thrust_kgf:0},
    {id:'b',capture_label:'Paper register',created_ms:Date.UTC(2031,5,14,11),status:'final',burn_detected:false,total_impulse_ns:0},
    {id:'a',capture_label:'Library copy',created_ms:Date.UTC(2031,5,14,16),status:'final',total_impulse_ns:0},
    {id:'d',capture_label:'Undated binder',status:'final'}
];
function archive({rows=entries,listCode=200,detailCode=200,listWait,detailWait}={}){
    return {async read(name){
        if(name==='/api/flight_review/live')return {json:{}};
        if(name==='/api/fire_archive')return {json:{fires:[]}};
        if(name===listPath){if(listWait)await listWait;return listCode===200?{json:{reports:rows}}:{status:listCode,json:{reason:'Folder unavailable.'}};}
        if(name.startsWith(listPath+'/')){
            if(detailWait)await detailWait;
            const item=rows.find(x=>x.id===name.slice(listPath.length+1));
            if(detailCode!==200||!item)return {status:detailCode===200?404:detailCode,json:{reason:'Archive copy unavailable.'}};
            return {json:{...item,measured_thrust_label:'Archive marker',curve:[]}};
        }
    }};
}
function gate(){let release;const pending=new Promise(resolve=>release=resolve);return {pending,release};}
async function group(chromium,theme,options,run){
    const app=await openApp(chromium,archive(options),theme);
    try{await run(app);app.assertReadOnly();}finally{await app.close();}
}
const status=page=>page.locator(reports).getByRole('status');
async function before(chromium,theme){
    await group(chromium,theme,{},async app=>{
        await app.tab('Data Export');
        await app.page.locator(reports+' ul button').filter({hasText:'Paper register'}).first().waitFor();
        await capture(app.page,reports,'previous-export',theme);
        await app.tab('Motor & flight');
        await app.page.locator('[data-flight-review]').waitFor();
        assert.equal(await app.page.locator(gallery).count(),0);
        await capture(app.page,'[data-flight-review]','destination-before',theme);
        console.log('EXPECTED BEFORE',theme,'reports in Data Export; Motor & flight has no saved gallery');
    });
}
async function catalog(chromium,theme){
    await group(chromium,theme,{},async app=>{
        await app.tab('Data Export');
        await app.page.locator('.gs26-recording-store').waitFor();
        const archivePanel=app.page.locator('[data-fire-archive]');
        await archivePanel.getByText('No fires archived yet.',{exact:true}).waitFor();
        assert.equal(await archivePanel.count(),1);
        assert.equal(app.reads.filter(path=>path==='/api/fire_archive').length,1);
        assert.equal(await app.page.locator(reports).count(),0);
        assert.equal(app.reads.includes(listPath),false);
        await app.tab('Motor & flight');
        const region=app.page.locator(gallery);
        await region.waitFor();
        assert.equal(await archivePanel.count(),0);
        assert.equal(await app.page.locator(reports).count(),1);
        assert.deepEqual(await region.locator('[data-report-day]').allTextContents(),['2031-06-14 UTC','2031-06-13 UTC','Date unavailable']);
        assert.deepEqual(await region.locator('[data-archive-report-id]').evaluateAll(nodes=>nodes.map(node=>node.dataset.archiveReportId)),['a','b','c','d']);
        const checked=region.locator('[data-archive-report-id="c"]');
        assert.match(await checked.innerText(),/Burn detected/);assert.match(await checked.innerText(),/Impulse 0 N·s/);
        assert.match(await checked.innerText(),/Reported peak 0 N/);assert.match(await checked.innerText(),/Reported peak 0 kgf/);
        const absent=region.locator('[data-archive-report-id="b"]');assert.match(await absent.innerText(),/No burn detected/);assert.doesNotMatch(await absent.innerText(),/N·s/);
        const unknown=region.locator('[data-archive-report-id="a"]');assert.match(await unknown.innerText(),/Burn result unavailable/);assert.doesNotMatch(await unknown.innerText(),/N·s/);
        assert.equal(await region.locator('img,svg,canvas').count(),0,'There is no supplied thumbnail.');
        assert.equal(app.reads.filter(p=>p.startsWith(listPath+'/')).length,0);
        await capture(app.page,gallery,'report-grid',theme);
        for(const width of [320,430,1280,2560]){
            await app.page.setViewportSize({width,height:800});
            const first=region.locator('[data-archive-report-id="a"]'),single=region.locator('[data-archive-report-id="c"]');
            const a=await first.boundingBox(),c=await single.boundingBox();
            assert.ok(Math.abs(a.width-c.width)<2,`Lone card grew at ${width}: ${a.width}, ${c.width}`);
            assert.equal(await single.evaluate(el=>getComputedStyle(el).borderTopStyle),'solid');
            assert.ok(await single.evaluate(el=>Array.from(el.children).every(child=>
                child.getBoundingClientRect().bottom<=el.getBoundingClientRect().bottom+1
            )), 'All card text must fit inside its solid border');
        }
        await region.locator('[data-archive-report-id="b"]').click();
        const report=app.page.locator('[data-burn-report="b"]');await report.waitFor();
        assert.equal(await report.getByText('Archive marker',{exact:true}).count(),1);
        assert.equal(app.reads.filter(p=>p.startsWith(listPath+'/')).length,1);
        await capture(app.page,reports+' [data-archive-back]','open-report',theme,reports);
        await capture(app.page,'[data-burn-report="b"] dl','report-readings',theme,reports);
        assert.equal(await report.locator('h4').innerText(),'FINAL Paper register');
        const sourceEntries = report.locator('dl').getByRole('listitem');
        assert.deepEqual(await sourceEntries.allTextContents(), ['DAQ SD no (0 rows)', 'GS telemetry no (0 rows)']);
        await app.page.locator(reports+' [data-archive-back]').click();
        await region.waitFor();assert.equal(await report.count(),0);
        await region.locator('[data-archive-report-id="c"]').click();
        const namedTitle = app.page.locator('[data-burn-report="c"] h4');
        await namedTitle.waitFor();
        assert.equal(await namedTitle.innerText(),'FINAL Paper register (Archive review)');
        await capture(app.page,'[data-burn-report="c"] h4','report-title',theme,reports);
    });
}
async function recordedPreview(chromium, theme) {
    const curve_preview = [[0, 0], [1, 2], [2, 1], [3, 3]];
    const rows = [
        {...entries[0], curve_preview, peak_thrust_n: 3, peak_thrust_kgf: 0.3},
        {...entries[1], curve_preview, peak_thrust_n: 9, peak_thrust_kgf: 2},
        {...entries[2], curve_preview: [[2, 0], [1, 1]]},
        {...entries[3], curve_preview}
    ];
    await group(chromium, theme, {rows}, async app => {
        await app.tab('Motor & flight');
        const region = app.page.locator(gallery);
        await region.waitFor();
        const card = id => region.locator(`[data-archive-report-id="${id}"]`);
        const preview = card('c').getByRole('img', {name:'Recorded thrust curve'});
        assert.equal(await preview.count(), 1, 'A supplied recorded preview must appear on its card.');
        const points = await preview.locator('polyline').getAttribute('points');
        assert.equal(points.trim().split(/\s+/).length, curve_preview.length);
        assert.match(await card('c').innerText(), /Reported peak 3 N/);
        assert.match(await card('c').innerText(), /Reported peak 0.3 kgf/);
        assert.equal(await card('b').locator('svg').count(), 0, 'No-burn row');
        assert.doesNotMatch(await card('b').innerText(), /Reported peak/, 'Explicit no-burn suppresses saved peak values.');
        assert.equal(await card('a').locator('svg').count(), 0, 'Invalid preview');
        assert.match(await card('d').innerText(), /Burn result unavailable/);
        assert.equal(await card('d').getByRole('img', {name:'Recorded thrust curve'}).count(), 1);
        assert.equal(app.reads.filter(path => path.startsWith(listPath + '/')).length, 0);
        await capture(app.page, gallery, 'recorded-preview', theme);
    });
}

async function states(chromium,theme){
    await group(chromium,theme,{rows:'Unexpected document'},async app=>{
        await app.tab('Motor & flight');
        await status(app.page).filter({hasText:'Cannot read the saved report data.'}).waitFor();
        assert.doesNotMatch(await app.page.locator(reports).innerText(),/Unexpected document/);
        assert.equal(await app.page.locator('[data-archive-report-id]').count(),0);
    });
    for(const [label,rows,code,word] of [['empty',[],200,'No saved reports'],['denied',entries,403,'Folder unavailable.']]){
        await group(chromium,theme,{rows,listCode:code},async app=>{
            await app.tab('Motor & flight');
            await status(app.page).filter({hasText:word}).waitFor();
            assert.equal(await app.page.locator('[data-archive-report-id]').count(),0);
            await capture(app.page,reports,label,theme);
        });
    }
    const index=gate();
    try{await group(chromium,theme,{listWait:index.pending},async app=>{
        await app.tab('Motor & flight');await status(app.page).filter({hasText:/Reading/}).waitFor();
        await capture(app.page,reports,'loading',theme);index.release();await app.page.locator(gallery).waitFor();
    });}finally{index.release();}
    const detail=gate();
    try{await group(chromium,theme,{detailWait:detail.pending,detailCode:403},async app=>{
        await app.tab('Motor & flight');
        await app.page.locator('[data-archive-report-id="c"]').click();
        await status(app.page).filter({hasText:'Reading the report'}).waitFor();
        await capture(app.page,reports,'detail-loading',theme);detail.release();
        await status(app.page).filter({hasText:'Archive copy unavailable.'}).waitFor();
        await capture(app.page,reports,'detail-denied',theme);
        await app.page.locator(reports+' [data-archive-back]').click();await app.page.locator(gallery).waitFor();
    });}finally{detail.release();}
}
const chromium=await browser();
try{
    for(const theme of themes){
        if(process.env.GS_GRID_BASELINE==='1'){await before(chromium,theme);continue;}
        await recordedPreview(chromium,theme); console.log('PASS',theme,'recorded previews, supplied units and outcomes');
        await catalog(chromium,theme);console.log('PASS',theme,'archive navigation, date grouping, details and orphan widths');
        await states(chromium,theme);console.log('PASS',theme,'empty, loading and denied reads');
    }
    if(process.env.GS_GRID_BASELINE==='1')process.exitCode=20;
}finally{await chromium.close();}
