// An isolated pair of invented positions. Only existing reads are answered.
import assert from 'node:assert/strict';
import {capture, launch, navigate, openStation, themes} from './lib/generic-settings-station.mjs';
import {reportLayout} from './lib/report-layout.mjs';

const position=latitude=>({latitude,longitude:12.25,altitude_m:null,accuracy_m:null,source:'manual'});
const versionsKey='mission/saved_station_positions';
const revisions=[
    {clock:{gs:2,rrls:1},value:{ground_station:position(0),rrls:null}},
    {clock:{gs:1,rrls:2},value:{ground_station:position(1.25)}},
];
const documents = {[versionsKey]:{heads:revisions}};
const summaries=[
    [['GroundStation','0.000000, 12.250000'],['RRLS','Not saved']],
    [['GroundStation','1.250000, 12.250000']],
];

async function checkRows(section, expected) {
    await section.getByText(expected[0][1],{exact:true}).waitFor();
    assert.deepEqual(await section.getByRole('term').allTextContents(),expected.map(row=>row[0]));
    assert.deepEqual(await section.getByRole('definition').allTextContents(),expected.map(row=>row[1]));
}
const reply = async (request, endpoint)=>{
    if(request.method()!=='GET')return;
    switch(endpoint){
    case '/api/station/settings/access':
        return {json:{version:1,settings:[{id:'paired_settings',section:'network',label:'Paired settings',editable:true}]}};
    case '/api/mission-settings':
        return {json:{enabled:true,link_available:true,pending:0,conflicts:1,waiting_for_idle:false,error:null}};
    case '/api/mission-settings/conflicts':
        return {json:documents};
    case '/api/credits':
        return {json:{credits:[]}};
    }
};

async function audit(page, group, state, theme, card) {
    const region=card ?? group;
    await group.waitFor();
    const terms=await group.getByRole('term').count();
    assert(terms>0);
    assert.equal(await group.getByRole('definition').count(),terms);
    await region.evaluate((node,id)=>{node.dataset.metadataAudit=id;},state);
    const selector='[data-metadata-audit="'+state+'"]';
    await capture(page,selector,state,theme,region,undefined,async frame=>{
        if(card){
            const source=card.locator(':scope > strong');
            const fits=await source.evaluate(el=>{
                const ink=document.createRange();
                ink.selectNodeContents(el);
                const bounds=el.getBoundingClientRect();
                return [...ink.getClientRects()].every(r=>r.left>=bounds.left-1 && r.right<=bounds.right+1);
            });
            assert(fits,'The source name fits the enlarged version card');
        }
        const result=await group.evaluate(reportLayout);
        assert.equal(result.rows,terms);
        assert.deepEqual(result.issues,[],JSON.stringify({...frame,issues:result.issues}));
        if(frame.width<=430){
            const stacked=await group.locator('dt').evaluateAll(labels=>labels.every(label=>
                label.getBoundingClientRect().bottom<=label.nextElementSibling.getBoundingClientRect().top+1));
            assert(stacked,'Each narrow row puts its value below its label');
        }
    });
}

const browser=await launch();
try {
    for(const theme of themes){
        const station=await openStation(browser,{theme,allowed:false,reply});
        const {page}=station;
        try {
            await navigate(page,'Settings');
            const settings=page.locator('.gs26-settings');
            const group=heading=>settings.locator('[data-review-details]').filter({has:page.getByRole('heading',{name:heading,exact:true})});
            await settings.locator('[data-settings-scope=client],'+'[data-settings-tab="maintenance"]').first().waitFor();if(await settings.locator('[data-settings-scope=client]').count())await settings.locator('[data-settings-scope=client]').click();await settings.locator('[data-settings-tab="maintenance"]').click();
            const storage=group('Used Storage');
            await storage.getByText('Measured total',{exact:true}).waitFor();
            assert.match(await storage.innerText(),/\b\d+(?:\.\d+)? (?:B|KiB|MiB|GiB)\b/);
            await audit(page,storage,'settings-storage',theme);

            await (async b=>{if(await b.count()&&await b.isVisible())await b.click();})(settings.getByRole('button',{name:'Back to all settings',exact:true}));
            await settings.locator('[data-settings-scope=client],'+'[data-settings-tab="about"]').first().waitFor();if(await settings.locator('[data-settings-scope=client]').count())await settings.locator('[data-settings-scope=client]').click();await settings.locator('[data-settings-tab="about"]').click();
            const runtime=group('Runtime');
            await runtime.waitFor();
            assert.deepEqual(await runtime.locator('dd').allTextContents(),['Rust + Dioxus','MapLibre GL JS','Web']);
            await audit(page,runtime,'settings-runtime',theme);
            assert(await group('Critical Package Info').getByRole('term').count()>0);
            assert(await group('Build').getByRole('definition').count()>0);

            // The Client / Ground Station choice is at the root.
            const up=settings.locator('[data-settings-to-choice]');
            if(await up.isVisible())await up.click();else await settings.locator('[data-settings-header] nav button').first().click();
            await settings.getByRole('navigation',{name:'Settings scope'}).getByRole('button',{name:'Ground Station',exact:true}).click();
            await settings.locator('[data-station-section="network"]').click();
            const versions=settings.locator('.paired-versions .paired-version');
            await versions.nth(1).waitFor();
            assert.equal(await versions.count(),2);
            for(const [index,expected] of summaries.entries()){
                const version=versions.nth(index);
                const details=version.locator('[data-review-details]');
                const opener=version.getByRole('button',{name:'Inspect saved values',exact:true});
                const source=index===0?'GroundStation':'RRLS';
                assert.equal(await version.locator(':scope > strong').innerText(),source);
                assert.equal(await opener.innerText(),'Details');
                await checkRows(details,expected);
                await opener.focus();
                await page.keyboard.press('Enter');
                const inspector=page.getByRole('dialog',{name:'Saved values',exact:true});
                const summary=inspector.locator('[data-review-details]');
                await checkRows(summary,expected);
                assert.equal(await inspector.locator('h3').innerText(),'Saved station positions · '+source);
                const raw=JSON.parse(await inspector.locator('pre').textContent());
                assert.deepEqual(raw,revisions[index].value);
                assert.notDeepEqual(raw,revisions[1-index].value);
                const measured=await summary.evaluate(reportLayout);
                assert.equal(measured.rows,expected.length);
                assert.deepEqual(measured.issues,[]);
                const close=inspector.getByRole('button',{name:'Close',exact:true});
                await close.waitFor();
                if(index===0)await page.keyboard.press('Escape');
                else await close.click();
                await inspector.waitFor({state:'detached'});
                await opener.evaluate(node=>new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve))));
                assert(await opener.evaluate(node=>node===document.activeElement),'Restore the version that opened the inspector');
                await checkRows(details,expected);
                assert.equal(await version.getByRole('button',{name:'Inspect saved values'}).count(),1);
                assert.equal(await version.getByRole('button',{name:/^Use /}).count(),0);
                await audit(page,details,'settings-conflict-'+index,theme,version);
            }
            station.assertIsolated();
            assert.deepEqual(station.puts,[]);
            assert.deepEqual(station.records,[]);
        } finally { await station.close(); }
    }
    console.log('PASS accessible storage, version and saved conflict metadata');
} finally { await browser.close(); }
