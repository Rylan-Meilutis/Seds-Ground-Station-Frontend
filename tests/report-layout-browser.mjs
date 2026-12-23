// All evidence comes from the saved, synthetic route catalogue and the actual app bundle.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import {cases,digests,openReports,responses} from './fixtures/report-layout/desk.mjs';
import {reportLayout} from './lib/report-layout.mjs';
import {focusRings,large} from './lib/phone-width.mjs';
import {auditText} from './lib/text-audit.mjs';
const {chromium}=await import(process.env.PLAYWRIGHT_MODULE||'playwright');
const bundle=path.resolve(process.env.GS_UI_BUNDLE||'target/dx/groundstation_frontend/debug/web/public');
const output=process.env.GS_UI_ARTIFACTS;
const browser=await chromium.launch({headless:true,executablePath:process.env.CHROME_BINARY});
const rows=[],checks=[],errors=[],network=[];
const reportGrid='[data-saved-report-grid]';
const reportPane='[data-workspace-pane="primary"][data-workspace-tab="flight-review"]';
const widths=[[320,800],[375,812],[430,932],[768,1024],[1280,800]];
const accepted=cases.records.find(r=>r.case==='accepted'),rejected=cases.records.find(r=>r.case==='rejected');
const empty=cases.records.find(r=>r.case==='no-burn');
const waitPaint=page=>page.evaluate(async()=>{await document.fonts.ready;await new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)));});
function check(view,name,passed,detail=null){checks.push({view,name,passed,detail});}
async function selfTest() {
    const page=await browser.newPage();
    try{
        await page.setContent('<main style="width:600px"><dl style="display:grid;grid-template-columns:120px 1ch"><dt>Label</dt><dd style="margin:0;overflow-wrap:anywhere">UnmistakablyIndivisibleCatalogueEntry</dd></dl><button style="width:52px;height:18px">Open archived entry</button><select style="width:44px"><option>A long archived title</option></select></main>');
        const {issues}=await page.locator('main').evaluate(reportLayout);
        for(const kind of ['narrow-value-column','text-below-12ch','split-word','control-height','selected-label-clipped'])assert(issues.some(i=>i.kind===kind),'Missing positive control '+kind);
        await page.setContent('<main style="max-width:270px"><dl><dt>Name</dt><dd style="margin:0">A clean example with ordinary spaces between its words.</dd></dl><p>12 m</p></main>');
        assert.deepEqual((await page.locator('main').evaluate(reportLayout)).issues,[]);
    }finally{await page.close();}
}
async function frame(page,scope,view,theme,width,height,scale,screen='data-export'){
    await page.setViewportSize({width,height});
    const region=page.locator(scope);
    await region.waitFor();
    const nodes=await region.evaluateHandle(root=>[root,...root.querySelectorAll('h2,h3,h4,summary,button,select,dt,dd,p')]
        .filter(el=>el.checkVisibility()&&el.getClientRects().length).map(el=>[el,parseFloat(getComputedStyle(el).fontSize)]));
    try{
        if(scale===2)await large(page,scope,true,2);
        await waitPaint(page);
        const ratios=await nodes.evaluate(ns=>ns.filter(([el,px])=>el.isConnected&&px>0).map(([el,px])=>parseFloat(getComputedStyle(el).fontSize)/px));
        assert(ratios.length&&ratios.every(n=>Math.abs(n-scale)<0.005),view+' measured text scale');
        // This is a scroll position only; the viewport remains the requested outer dimensions.
        const anchor=view==='archive-details'?region.locator('summary').filter({hasText:/^Details$/}).first():region;
        await (await anchor.count()?anchor:region).evaluate(el=>el.scrollIntoView({block:'start',behavior:'instant'}));
        await waitPaint(page);
        const layout=await region.evaluate(reportLayout);
        if(view.startsWith('replay-format-')){
            const focus=await focusRings(page,scope);
            layout.focusRings=focus.rings;
            const choices=await region.locator('button[data-replay-format]:visible').count();
            if(focus.rings<choices)layout.issues.push({kind:'missing-replay-choice-focus',choices,rings:focus.rings});
            for(const label of focus.out)layout.issues.push({kind:'replay-choice-focus',label});
            await region.evaluate(el=>el.scrollIntoView({block:'start',behavior:'instant'}));
            await waitPaint(page);
        }
        const text=await page.evaluate(auditText,{root:scope});
        if(view==='archive-cards'){
            assert(await region.locator('[data-fire="fire-b"]').isVisible(),'Saved archive cards disappeared');
            assert.equal(await region.locator('[data-fire] details[open]').count(),0,'Archive cards must be collapsed before measuring the grid');
        }
        if(view==='archive-details')assert(await region.locator('details[open], [data-review-details]').first().isVisible(),'Expanded archive details disappeared');
        if(view==='data-export')assert(await region.locator('.gs26-capture').first().isVisible(),'Saved captures disappeared');
        const context=await region.evaluate(root=>{
            const active=root.closest('[data-workspace-pane]')||document.querySelector('[data-workspace-pane="primary"]');
            return {screen:active?.getAttribute('data-workspace-tab'),pane:active?.getAttribute('data-workspace-pane'),
                reportId:root.closest('[data-burn-report]')?.getAttribute('data-burn-report')||null,
                archiveId:root.closest('[data-fire]')?.getAttribute('data-fire')||null,
                viewport:[window.innerWidth,window.innerHeight],deviceScale:window.devicePixelRatio,
                textColor:getComputedStyle(root).color,contentBackground:getComputedStyle(active||root).backgroundColor,
                preferredTheme:matchMedia('(prefers-color-scheme: dark)').matches?'dark':'light'};
        });
        assert(!(await region.innerText()).includes('synthetic-archive-reader'),'Fixture credential in visible output');
        assert.equal(context.preferredTheme,theme);
        assert.equal(context.pane,'primary');
        assert.equal(context.screen,screen);
        assert.deepEqual(context.viewport,[width,height]);
        const file=[view,theme,width,scale*100].join('-')+'.png';
        if(output)await page.screenshot({path:path.join(output,file),animations:'disabled'});
        const r={view,theme,width,height,scale,file,context,fonts:ratios.length,fontRange:[Math.min(...ratios),Math.max(...ratios)],...layout,text};
        rows.push(r);
        console.log(view,theme,width,scale,'geometry='+r.issues.length,'overlap='+text.overlaps.length,'walls='+text.walls.length);
    }finally{if(scale===2)await large(page,scope,false);await nodes.dispose();}
}
async function matrix(page,scope,view,theme,full=true,screen='data-export'){
    for(const [w,h] of full?widths:[widths[2],widths[4]])for(const scale of full?[1,2]:[1])await frame(page,scope,view,theme,w,h,scale,screen);
}
async function captureError(label,fn){try{await fn();}catch(e){errors.push({state:label,error:String(e),stack:e.stack});console.error(label,String(e));}}
async function collect(theme,scenario,fn,options={}){
    const desk=await openReports(browser,bundle,theme,options);
    console.log('Opened',theme,scenario);
    try{await fn(desk);}finally{await desk.close();network.push({theme,scenario,...desk.log});}
}
const reportCard=(page,id)=>page.locator(reportGrid+' [data-archive-report-id="'+id+'"]');
async function backToReports(page){
    const pane=page.locator(reportPane);
    const back=pane.locator('[data-archive-back]');
    assert.equal(await back.getAttribute('type'),'button');
    assert.equal((await back.innerText()).trim(),'All reports');
    await back.click();
    await pane.locator(reportGrid).waitFor();
    assert.equal(await pane.locator('[data-burn-report]').count(),0);
}
async function openReport(d,record){
    const {page}=d;
    const card=reportCard(page,record.reportId);
    await card.waitFor();
    const matches=responses['/api/burn_reports'].body.reports.filter(r=>r.capture_label===record.label);
    const titles=page.locator(reportGrid+' [data-archive-report-id]').getByText(record.label,{exact:true});
    assert.equal(await titles.count(),matches.length,record.label+' chooser entries');
    assert.equal((await card.locator('[data-burn-choice-title]').innerText()).trim(),record.label);
    await card.click();
    const target='[data-burn-report="'+record.reportId+'"]';
    await page.locator(target).waitFor();
    assert(d.log.reads['/api/burn_reports/'+record.reportId]>0,'Expected detail GET');
    return target;
}
async function archiveChecks(page,theme,reviewer=false) {
    const archive=page.locator('[data-fire-archive]'),cards=archive.locator('[data-fire]');
    await cards.first().waitFor();
    check(theme,'accepted first',(await cards.first().getAttribute('data-fire'))==='fire-a');
    check(theme,'explicit no-burn hidden',await cards.locator('xpath=self::*[@data-fire="fire-d"]').count()===0);
    check(theme,'legacy unknown retained',await archive.locator('[data-fire="fire-e"]').count()===1);
    for(const r of cases.records.filter(r=>r.case!=='no-burn')){
        const card=archive.locator('[data-fire="'+r.fireId+'"]');
        await card.waitFor();
        const badge=card.locator('[data-review-state]'), expected={accepted:'Accepted',rejected:'Rejected',pending:'Pending review'}[r.archiveReview];
        check(theme,r.fireId+' compact pill',(await badge.innerText()).trim().toLowerCase()===expected.toLowerCase(),await badge.innerText());
        if(r.case==='rejected')check(theme,'rejection reason outside pill',!(await badge.innerText()).includes(r.note));
        const accept=card.getByRole('button',{name:'Accept',exact:true}), reject=card.getByRole('button',{name:'Reject',exact:true});
        if(!reviewer)check(theme,r.fireId+' no review actions for reader',await accept.count()+await reject.count()===0);
        else if(r.case==='accepted')check(theme,'only Reject offered on accepted record',await accept.count()===0 && await reject.isEnabled());
        else if(r.case==='rejected')check(theme,'only Accept offered on rejected record',await reject.count()===0 && await accept.isEnabled());
    }
}
const replayFormats=[
    {value:'html',label:'Offline HTML',option:'Offline HTML — opens without an app or server'},
    {value:'json',label:'Portable JSON',option:'Portable JSON — import into replay'},
];

async function replayFormatChecks(page,studio,theme){
    const group=studio.getByRole('group',{name:'Replay file format',exact:true});
    const select=studio.getByRole('combobox',{name:/^Replay file format\b/});
    const grouped=await group.count()===1;
    assert.equal((await group.count())+(await select.count()),1,'Exactly one replay format editor');
    check(theme,'replay format exposes the two visible choices',grouped);
    const control=grouped?group:select.locator('xpath=ancestor::label[1]');
    await control.evaluate(el=>el.setAttribute('data-layout-probe','replay-formats'));
    const scope='[data-layout-probe="replay-formats"]';
    if(grouped){
        assert.equal(await group.getByRole('button').count(),2,'Replay format has two buttons');
        for(const format of replayFormats){
            const button=group.locator('button[data-replay-format="'+format.value+'"]');
            assert.equal(await button.count(),1);
            assert.equal(await group.getByRole('button',{name:format.label,exact:true}).count(),1);
            assert.equal((await button.innerText()).trim(),format.label);
            assert(await button.isEnabled());
        }
    }else{
        const options=await select.locator('option').evaluateAll(items=>items.map(o=>[o.value,o.label]));
        assert.deepEqual(options,replayFormats.map(f=>[f.value,f.option]));
        assert(await select.isEnabled());
    }
    async function expectChoice(expected){
        if(grouped){
            for(const f of replayFormats){
                const button=group.locator('[data-replay-format="'+f.value+'"]');
                assert.equal(await button.getAttribute('aria-pressed'),String(f.value===expected),f.label+' pressed state');
            }
        }else assert.equal(await select.inputValue(),expected);
    }
    const adjacent=studio.getByRole('combobox',{name:/^File format\b/});
    assert.equal(await adjacent.count(),1,'Recording File format uses its own control');
    const unchanged=await adjacent.inputValue();
    await expectChoice('html');
    for(const [i,format] of [replayFormats[1],replayFormats[0]].entries()){
        if(grouped){
            const button=group.locator('[data-replay-format="'+format.value+'"]');
            if(i===0)await button.click();
            else {await button.focus();await page.keyboard.press('Space');}
        }else await select.selectOption(format.value);
        await waitPaint(page);
        await expectChoice(format.value);
        assert.equal(await adjacent.inputValue(),unchanged,'Recording file format changed with replay format');
        await matrix(page,scope,'replay-format-'+format.value,theme);
        await expectChoice(format.value);
    }
}
async function mainViews(theme) {
    // Each independently mounted view owns its saved selection and transport session.
    const run=(name,screen,fn)=>captureError(theme+' '+name,()=>collect(theme,name,async d=>{
        const exp=await d.tab(screen);
        await fn(d,d.page,exp);
    }));
        await run('data export','data-export',async(d,page,exp)=>{
            const captures=page.locator('.gs26-capture');await captures.first().waitFor();
            await matrix(page,exp+' .gs26-recording-store','data-export',theme);
            const download=page.getByRole('button',{name:'Download full recording CSV',exact:true});
            const replay=page.getByRole('button',{name:'Replay selected recording',exact:true});
            assert(await download.isDisabled() && await replay.isDisabled());
            const choices=download.locator('xpath=..');
            assert.equal(await choices.getByRole('button',{name:'Recording to download',exact:true}).count(),1);
            await choices.evaluate(el=>el.setAttribute('data-layout-probe','unselected-export'));
            await frame(page,'[data-layout-probe="unselected-export"]','unselected-export',theme,320,800,2);
            await captures.nth(1).evaluate(el=>el.setAttribute('data-layout-probe','saved-capture'));
            await matrix(page,'[data-layout-probe="saved-capture"]','capture-details',theme);
        });
        await run('archive cards','data-export',async(d,page,exp)=>{
            await archiveChecks(page,theme);
            await matrix(page,exp+' [data-fire-archive]','archive-cards',theme);
        });
        await run('archive details','data-export',async(d,page)=>{
            const card=page.locator('[data-fire="fire-b"]');
            const toggle=card.locator('details[data-section-id="flight.fire_archive.fire.fire-b"] > summary').or(card.getByRole('button',{name:'Details',exact:true})).first();
            await toggle.click();
            await page.waitForFunction(()=>!!document.querySelector('[data-fire="fire-b"] details[open], [data-fire="fire-b"] [data-review-details], [role="dialog"] [data-review-details]'));
            const modal=page.locator('[role="dialog"]:visible').filter({has:page.locator('[data-review-details]')});
            const scope=await modal.count()?'[role="dialog"]:has([data-review-details])':'[data-fire="fire-b"]';
            await matrix(page,scope,'archive-details',theme);
            if(await modal.count())await page.keyboard.press('Escape');else await toggle.click();
        });
        await run('burn chooser','data-export',async(d,page,exp)=>{
            const source=page.locator(exp);
            const link=source.getByRole('region',{name:'Burn reports',exact:true}).getByRole('button',{name:'Open reports',exact:true});
            await link.waitFor();
            assert.equal(await source.locator('[data-burn-reports]').count(),0);
            assert.equal(d.log.reads['/api/burn_reports']||0,0,'Data Export opens no report index');
            await link.click();
            const pane=page.locator(reportPane);
            await pane.getByRole('heading',{name:'Motor & flight',exact:true}).waitFor();
            await pane.locator(reportGrid).waitFor();
            assert.equal(await pane.locator('[data-burn-reports]').count(),1);
            assert.equal(await pane.locator('[data-fire-archive]').count(),0);
            await reportCard(page,accepted.reportId).waitFor();
            await frame(page,reportGrid,'burn-choices',theme,320,800,2,'flight-review');
        });
        await run('burn reports','flight-review',async(d,page)=>{
            for(const r of [accepted,rejected]){
                if(r===rejected)await backToReports(page);
                const detail=await openReport(d,r);
                const note=page.locator(detail).getByText(r.note,{exact:true});
                await note.first().waitFor();
                check(theme,r.reportId+' keeps the flag once',await note.count()===1
                    && await page.locator(detail+' [data-flag]').filter({hasText:r.note}).count()===1);
            }
            await matrix(page,'[data-burn-report="rep-b"]','burn-report',theme,true,'flight-review');
            const report=page.locator('[data-burn-report="rep-b"]');
            check(theme,'summary tiles precede details',await report.evaluate(root=>{const m=root.querySelector('[data-review-metrics]'),d=root.querySelector('[data-review-details]');return !!(m&&d&&(m.compareDocumentPosition(d)&Node.DOCUMENT_POSITION_FOLLOWING));}));
            await backToReports(page);
            const none=await openReport(d,empty),note=page.locator(none);
            check(theme,'no-burn explanation only',/^no burn detected[.!]?$/i.test((await note.innerText()).trim()) && !(await note.locator('dl,svg,[data-review-metrics]').count()));
            await matrix(page,none,'no-burn',theme,false,'flight-review');
        });
        await run('recording preview','data-export',async(d,page,exp)=>{
            await page.getByRole('button',{name:'Recording to download',exact:true}).click();
            const dialog=page.getByRole('dialog',{name:'Choose a recording'});
            await dialog.getByRole('searchbox').fill(accepted.label);
            for(const r of [accepted,rejected])await dialog.locator('[data-recording-id="'+r.captureId+'"]').waitFor();
            await dialog.locator('[data-recording-id="'+rejected.captureId+'"]').click();
            await dialog.waitFor({state:'hidden'});
            const url=page.waitForRequest(req=>new URL(req.url()).pathname==='/api/recordings/report');
            await page.getByRole('button',{name:'Load / refresh graphs',exact:true}).click();
            const query=JSON.parse(new URL((await url).url()).searchParams.get('request'));
            assert.equal(query.recording,rejected.captureId);assert.equal(query.format,'preview');
            await page.getByText(/Archive catalogue count/).first().waitFor();
            const studio=page.getByRole('button',{name:'Load / refresh graphs',exact:true}).locator('xpath=ancestor::section[1]');
            // The selector only identifies this section for the shared font and range probes.
            await studio.evaluate(el=>el.setAttribute('data-layout-probe','recording-preview'));
            const target='[data-layout-probe="recording-preview"]';
            for(const title of ['Recording preview','Channel details'])check(theme,'preview includes '+title,await studio.getByRole('heading',{name:title,exact:true}).count()===1);
            const recorded=studio.locator('[data-review-details]').filter({has:page.getByRole('heading',{name:'Channel details',exact:true})});
            for(const [label,value] of [['Recorded by','Archive desk'],['Unit','items'],['Samples','0'],['Numeric values','0']]){
                const valueCell=recorded.locator('dt').filter({hasText:new RegExp('^'+label+'$')}).locator('xpath=following-sibling::dd[1]');
                check(theme,'recorded channel retains '+label,await valueCell.count()===1 && (await valueCell.innerText()).trim()===value);
            }
            await matrix(page,target,'recording-preview',theme);
            await replayFormatChecks(page,studio,theme);
        });
        await run('motor and flight','flight-review',async(d,page)=>{
            await page.getByRole('button',{name:'Review and export it',exact:true}).click();
            await page.locator('[data-recording-review] [data-review-section="motor"]').waitFor();
            assert(d.log.reads['/api/flight_review/recording/cap-b']);
            await matrix(page,'[data-recording-review]','motor-flight',theme,true,'flight-review');
        });
}
async function retainedArchive(theme) {
    const route='/api/fire_archive', response=structuredClone(responses[route]);
    const fires=new Map(response.body.fires.map(fire=>[fire.id,fire]));
    const retained=[
        ['fire-a','Accepted','The reviewer kept this entry with the archive.'],
        ['fire-e','Pending review','The imported entry has no recorded measurements.'],
        ['fire-c','Pending review','The stored readings are incomplete and need review.'],
    ];
    for(const [id,status,reason] of retained){
        const fire=fires.get(id);
        Object.assign(fire,{burn_detected:false,status_label:status,reason});
        fire.review.reason='An earlier catalogue note for '+id+'.';
        fire.review.notes='';
    }
    delete fires.get('fire-b').status_label;
    delete fires.get('fire-b').reason;
    Object.assign(fires.get('fire-a'),{impulse_ns:0,peak_thrust_n:0});
    Object.assign(fires.get('fire-c'),{impulse_ns:0,peak_thrust_n:0});
    const imported=fires.get('fire-e');
    Object.assign(imported,{source:'import',label:'Imported entry',display_label:'Imported entry',burn_report_id:null});
    for(const key of ['impulse_ns','peak_thrust_n','burn_time_s','fill_kg','ambient_c','result'])delete imported[key];
    // Current rows arrive in station order. Include both legacy rows to exercise the fallback.
    response.body.fires=['fire-a','fire-e','fire-c','fire-b','fire-d'].map(id=>fires.get(id));
    const access=structuredClone(cases.settingsAccess);
    access.settings.find(s=>s.id==='fire_review').editable=true;
    await collect(theme,'station-retained archive records',async d=>{
        await d.tab('data-export');
        const page=d.page, grid='[data-fire-archive]', archive=page.locator(grid);
        const card=id=>archive.locator('[data-fire="'+id+'"]');
        // This legacy row exists on both bundles, even when all three current rows disappear.
        await card('fire-b').waitFor();
        await matrix(page,grid,'retained-cards',theme);
        const ids=await archive.locator('[data-fire]').evaluateAll(nodes=>nodes.map(el=>el.dataset.fire));
        check(theme,'station-retained records in archive order',ids.join(',')==='fire-a,fire-e,fire-c,fire-b',ids);
        check(theme,'unlisted legacy non-burn stays hidden',await card('fire-d').count()===0);
        const eligible=card('fire-b').getByRole('button',{name:'Accept',exact:true});
        check(theme,'archive review access is active',await eligible.count()===1 && await eligible.isEnabled());
        const noBurn=/\bno burn (?:was )?detected\b/i;
        for(const [id,status,reason] of retained){
            const row=card(id), present=await row.isVisible();
            const badge=await row.locator('[data-review-state]:visible').allInnerTexts();
            const text=await row.locator('p[data-review-reason]:visible').allInnerTexts();
            check(theme,id+' has the station status pill',present && badge.length===1 && badge[0].trim()===status,badge);
            check(theme,id+' has the station reason in a separate paragraph',present && text.length===1 && text[0].trim()===reason,text);
            check(theme,id+' offers no Accept for an undetected measurement',present && await row.getByRole('button',{name:'Accept',exact:true}).count()===0);
            check(theme,id+' has no categorical no-burn explanation',present && !noBurn.test(await row.innerText()));
        }
        const row=card('fire-e'), detail='[data-fire="fire-e"] details[data-section-id="flight.fire_archive.fire.fire-e"]';
        const toggle=row.locator('summary').filter({hasText:/^Details$/});
        if(await toggle.isVisible()){await toggle.click();await waitPaint(page);}
        const opened=page.locator(detail+'[open]'), visible=await opened.isVisible();
        check(theme,'retained import opens its Details',visible);
        const source=opened.locator('dt:visible').filter({hasText:/^Source$/}).locator('xpath=following-sibling::dd[1]');
        const values=await source.allInnerTexts();
        check(theme,'sparse retained details show the saved source',visible && values.length===1 && values[0].trim()==='Imported record',values);
        const labels=await opened.locator('dt:visible').allInnerTexts();
        check(theme,'unmeasured import omits absent measurements',visible && !labels.some(label=>['Total impulse','Peak thrust','Burn time'].includes(label.trim())),labels);
        check(theme,'retained import details have no erroneous no-burn message',visible && !noBurn.test(await opened.innerText()));
        // The pre-fix grid is still evidence; an absent card must never block either matrix.
        await matrix(page,visible?detail+'[open]':grid,'retained-details',theme);
    },{responses:{[route]:response,'/api/station/settings/access':{status:200,body:access}}});
}
async function states(theme) {
    await retainedArchive(theme);
    for(const [state,status] of [['empty',200],['denied',403],['unavailable',503]]){
        const override={};
        for(const [name,key] of [['/api/burn_reports','reports'],['/api/fire_archive','fires']])
            override[name]={status,body:status===200?{[key]:[]}:{reason:'Example catalogue is unavailable.'}};
        await collect(theme,state,async d=>{
            await d.tab('flight-review');
            const panel=d.page.locator('[data-burn-reports]');
            const statusText=panel.getByRole('status');
            if(status===200)await statusText.filter({hasText:/^No saved reports yet\.$/}).waitFor();
            else await statusText.filter({hasText:'Example catalogue is unavailable.'}).waitFor();
            assert.equal(await panel.locator('[data-burn-report]').count(),0);
            if(status!==200){
                const text=await panel.innerText();
                check(theme,state+' uses the plain reason',text.includes('Example catalogue is unavailable.')
                    && !/Export request failed|[{}]|"reason"/.test(text),text);
            }
            await matrix(d.page,'[data-burn-reports]',state,theme,false,'flight-review');
            if(status!==200){
                for(const [label,scope,screen] of [['report','[data-burn-reports]','flight-review'],['archive','[data-fire-archive]','data-export']]){
                    if(label==='archive')await d.tab(screen);
                    const warning=d.page.locator(scope).getByRole('status').filter({hasText:'Example catalogue is unavailable.'});
                    await warning.waitFor();
                    check(theme,state+' '+label+' retains the complete reason once',await warning.count()===1
                        && (await warning.innerText()).trim()==='Example catalogue is unavailable.');
                    await frame(d.page,scope,label+'-'+state+'-warning',theme,320,800,2,screen);
                }
            }
        },{responses:override});
    }
    await collect(theme,'loading and stale selection',async d=>{
        const release=d.hold('/api/burn_reports');await d.tab('flight-review');
        await d.page.locator('[data-burn-reports]').getByText('Reading saved reports…',{exact:true}).waitFor();
        await matrix(d.page,'[data-burn-reports]','loading',theme,false,'flight-review');release();
        const choice=reportCard(d.page,accepted.reportId);
        await choice.waitFor();
        const finish=d.hold('/api/burn_reports/rep-a');
        const prior=d.page.waitForRequest(req=>new URL(req.url()).pathname==='/api/burn_reports/rep-a');
        await choice.click();await prior;
        await d.page.locator('[data-burn-reports]').getByText('Reading the report…',{exact:true}).waitFor();
        await backToReports(d.page);
        await openReport(d,rejected);
        const settled=d.page.waitForResponse(res=>new URL(res.url()).pathname==='/api/burn_reports/rep-a');
        finish();await (await settled).finished();await waitPaint(d.page);
        check(theme,'late prior response preserves selected ID',await d.page.locator('[data-burn-report="rep-b"]').isVisible());
    });
    const sparse=structuredClone(responses['/api/burn_reports/rep-c']);
    const longTitle='An archived notebook entry with a long descriptive title and a second line';
    const list=structuredClone(responses['/api/burn_reports']);
    list.body.reports.find(r=>r.id==='rep-c').capture_label=longTitle;
    sparse.body.capture_label=longTitle;
    sparse.body.comparison=[{id:'catalogue-count',label:'Catalogue count',unit:'items',measured:0}];
    await collect(theme,'sparse recorded fields',async d=>{
        await d.tab('flight-review');
        const choice=reportCard(d.page,'rep-c');
        await choice.getByText(longTitle,{exact:true}).waitFor();
        await frame(d.page,reportGrid,'long-choices',theme,320,800,2,'flight-review');
        await choice.click();const scope='[data-burn-report="rep-c"]';
        await d.page.locator(scope).waitFor();assert(d.log.reads['/api/burn_reports/rep-c']);
        const row=d.page.locator(scope+' [data-comparison-row="catalogue-count"]');
        await row.getByText('Catalogue count',{exact:true}).waitFor();
        const content=await row.innerText();
        check(theme,'present zero and written unit retained',/0(?:\.0+)? items/.test(content),content);
        check(theme,'absent catalogue values omitted',!content.includes('—'),content);
        await frame(d.page,scope+' [data-motor-comparison]','sparse-fields',theme,320,800,2,'flight-review');
    },{responses:{'/api/burn_reports':list,'/api/burn_reports/rep-c':sparse}});
    const authored=structuredClone(responses['/api/fire_archive']);
    const saved=authored.body.fires.find(f=>f.id==='fire-b');
    saved.status_label='Archived review';saved.reason='The copy is stored in the desk catalogue.';
    await collect(theme,'supplied archive labels',async d=>{
        await d.tab('data-export');
        const row=d.page.locator('[data-fire="fire-b"]'), badge=row.locator('[data-review-state]');
        await badge.waitFor();
        check(theme,'source status label takes precedence',(await badge.innerText()).trim()===saved.status_label);
        let reason=row.getByText(saved.reason,{exact:true});
        if(!await reason.isVisible())await row.locator('summary').filter({hasText:/^Details$/}).click();
        check(theme,'source reason available separately',await reason.isVisible() && !(await badge.innerText()).includes(saved.reason));
    },{responses:{'/api/fire_archive':authored}});
    const editable=structuredClone(cases.settingsAccess);editable.settings[0].editable=true;
    const access='/api/station/settings/access';
    // Data Export reads the access list once per reader on entry: the archive's review
    // grant, and the delete grant of Recordings and of the Fire archive
    // (saved_data_delete::use_controls, one check per collection).
    const entryReads=3;
    for(const grant of ['refused','allowed']){
        const response=grant==='allowed'?{status:200,body:editable}:{status:403,body:{reason:'Review unavailable.'}};
        await collect(theme,'permissions '+grant,async d=>{
            const release=d.hold(access);
            await d.tab('data-export');
            const archive=d.page.locator('[data-fire-archive]');
            await archive.locator('[data-fire]').first().waitFor();
            await waitPaint(d.page);
            const decisions=archive.getByRole('button',{name:/^(?:Accept|Reject)$/});
            check(theme,grant+' review controls hidden before grant',await decisions.count()===0);
            const requested=d.log.reads[access]===entryReads;
            check(theme,grant+' reads the grant on direct entry',requested,d.log.reads[access]||0);
            const reply=requested?d.page.waitForResponse(res=>new URL(res.url()).pathname===access):null;
            release();
            if(reply){
                await (await reply).finished();
                await archive.getByText('Checking review access…',{exact:true}).waitFor({state:'hidden'});
            }
            await waitPaint(d.page);
            await archiveChecks(d.page,theme+' '+grant,grant==='allowed');
            if(grant==='refused'){
                check(theme,'no edit buttons on refused grant',await decisions.count()===0);
                check(theme,'one refusal reason',await archive.getByText('Review access unavailable.',{exact:true}).count()===1);
            }
            await matrix(d.page,'[data-fire-archive]','review-'+grant,theme,false);
            check(theme,grant+' no extra requests',d.log.reads[access]===entryReads,d.log.reads[access]||0);
        },{responses:{[access]:response}});
    }
}
try{
    if(output)await fs.mkdir(output,{recursive:true});
    await captureError('positive controls',selfTest);
    for(const theme of ['light','dark']){
        await captureError(theme+' main',()=>mainViews(theme));
        await captureError(theme+' states',()=>states(theme));
    }
}finally{
    await browser.close();
    const summary={};
    for(const row of rows){
        const s=summary[row.view]||={captures:0,geometry:0,overlaps:0,walls:0,kinds:{}};
        s.captures++;s.geometry+=row.issues.length;s.overlaps+=row.text.overlaps.length;s.walls+=row.text.walls.length;
        for(const issue of row.issues)s.kinds[issue.kind]=(s.kinds[issue.kind]||0)+1;
    }
    if(output)await fs.writeFile(path.join(output,'report-layout.json'),JSON.stringify({digests,summary,rows,checks,errors,network},null,2)+'\n');
}
const failures=rows.reduce((n,r)=>n+r.issues.length+r.text.overlaps.length+r.text.walls.length,0)+checks.filter(c=>!c.passed).length;
console.log(rows.length+' captures; '+failures+' layout/content findings; '+errors.length+' setup errors.');
for(const item of network)assert(!item.writes.length&&!item.socketWrites.length&&!item.foreign.length&&!item.errors.length,JSON.stringify(item));
assert.deepEqual(errors,[],'All target views and states must render');
assert.equal(failures,0,'Report layout and archive semantics');
