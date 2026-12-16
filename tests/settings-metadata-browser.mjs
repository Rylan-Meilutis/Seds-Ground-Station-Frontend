// Actual Settings pages with an isolated stationery example. Only existing reads are answered.
import assert from 'node:assert/strict';
import {capture, launch, navigate, openStation, themes} from './lib/generic-settings-station.mjs';
import {reportLayout} from './lib/report-layout.mjs';

const title = 'The library notebook catalogue for the upstairs reading room and the downstairs stationery cupboard';
const saved = (label, additional={})=>({selected_profile_id:'desk',profiles:[{id:'desk',label,...additional}]});
const documents = {'mission/saved_flight_setup':{heads:[
    {clock:{gs:2,rrls:1},value:saved(title,{wind_level:0})},
    {clock:{gs:1,rrls:2},value:saved('Desk copy')},
]}};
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

async function audit(page, group, state, theme) {
    await group.waitFor();
    const terms=await group.getByRole('term').count();
    assert(terms>0);
    assert.equal(await group.getByRole('definition').count(),terms);
    await group.evaluate((node,id)=>{node.dataset.metadataAudit=id;},state);
    const selector='[data-metadata-audit="'+state+'"]';
    await capture(page,selector,state,theme,group,undefined,async frame=>{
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
            await settings.locator('[data-settings-tab="maintenance"]').click();
            const storage=group('Used Storage');
            await storage.getByText('Measured total',{exact:true}).waitFor();
            assert.match(await storage.innerText(),/\b\d+(?:\.\d+)? (?:B|KiB|MiB|GiB)\b/);
            await audit(page,storage,'settings-storage',theme);

            await settings.getByRole('button',{name:'Back to all settings',exact:true}).click();
            await settings.locator('[data-settings-tab="about"]').click();
            const runtime=group('Runtime');
            await runtime.waitFor();
            assert.deepEqual(await runtime.locator('dd').allTextContents(),['Rust + Dioxus','MapLibre GL JS','Web']);
            await audit(page,runtime,'settings-runtime',theme);
            assert(await group('Critical Package Info').getByRole('term').count()>0);
            assert(await group('Build').getByRole('definition').count()>0);

            await settings.getByRole('navigation',{name:'Settings scope'}).getByRole('button',{name:'Ground Station',exact:true}).click();
            await settings.locator('[data-station-section="network"]').click();
            const versions=settings.locator('.paired-versions .paired-version');
            await versions.nth(1).waitFor();
            assert.equal(await versions.count(),2);
            for(const [index,label] of [title,'Desk copy'].entries()){
                const version=versions.nth(index);
                const details=version.locator('[data-review-details]');
                const opener=version.getByRole('button',{name:'Inspect saved values',exact:true});
                if(index===0){
                    assert.equal(await details.getByText(label,{exact:true}).count(),0,'Keep the long value in the wide inspector');
                    assert.equal(await opener.innerText(),'Profile details');
                }else{
                    await details.getByText(label,{exact:true}).waitFor();
                }
                await opener.focus();
                await page.keyboard.press('Enter');
                const inspector=page.getByRole('dialog',{name:'Saved values',exact:true});
                const profile=inspector.locator('[data-review-details]');
                await profile.getByText(label,{exact:true}).waitFor();
                assert.equal(await profile.getByRole('term').innerText(),'Profile');
                assert.equal(await profile.getByRole('definition').textContent(),label);
                const raw=JSON.parse(await inspector.locator('pre').textContent());
                assert.equal(raw.profiles.find(item=>item.id===raw.selected_profile_id)?.label,label);
                assert(!(await inspector.innerText()).includes(index===0?'Desk copy':title));
                const measured=await profile.evaluate(reportLayout);
                assert.equal(measured.rows,1);
                assert.deepEqual(measured.issues,[]);
                const close=inspector.getByRole('button',{name:'Close',exact:true});
                await close.waitFor();
                if(index===0)await page.keyboard.press('Escape');
                else await close.click();
                await inspector.waitFor({state:'detached'});
                await opener.evaluate(node=>new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve))));
                assert(await opener.evaluate(node=>node===document.activeElement),'Restore the version that opened the inspector');
                assert.equal(await details.getByText('Wind level',{exact:true}).count(),index===0?1:0);
                if(index===0)await details.getByText('0',{exact:true}).waitFor();
                assert.equal(await version.getByRole('button',{name:'Inspect saved values'}).count(),1);
                assert.equal(await version.getByRole('button',{name:/^Use /}).count(),0);
                await audit(page,details,'settings-conflict-'+index,theme);
            }
            station.assertIsolated();
            assert.deepEqual(station.puts,[]);
            assert.deepEqual(station.records,[]);
        } finally { await station.close(); }
    }
    console.log('PASS accessible storage, version and saved conflict metadata');
} finally { await browser.close(); }
