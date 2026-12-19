// The live predicted apogee: the actual web bundle against the read-only
// archive-desk fixture station (loopback only) serving the station's own
// live_prediction contract fixture as if in flight. The Dashboard and the
// Map tab show "Predicted apogee" with its Prediction badge, the 90 % band
// and how old it is; with no newer prediction it turns Stale in place; it
// fits at 430 and 320 px with doubled text; outside flight there is no card;
// and the page writes nothing to the station.
//
//   GS_UI_BUNDLE=target/dx/groundstation_frontend/release/web/public node tests/live-apogee-browser.mjs
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
const {chromium}=await import(process.env.PLAYWRIGHT_MODULE||'playwright');
const root=path.resolve(process.env.GS_UI_BUNDLE||'target/dx/groundstation_frontend/release/web/public');
if(!fs.existsSync(path.join(root,'index.html'))){console.log('SKIP: no web bundle at '+root);process.exit(77);}
const {openReports,responses,cases}=await import('./fixtures/report-layout/desk.mjs');
const {large}=await import('./lib/phone-width.mjs');
const fixture=JSON.parse(fs.readFileSync('tests/fixtures/backend-contract/live-prediction/status.json','utf8'));
assert(fixture.in_flight?.apogee,'the station fixture carries a live apogee');

// In flight, made half a second before the fixture's station clock starts.
const status=stage=>{
    const s=structuredClone(fixture);
    s.stage_now=stage;
    s.in_flight.created_ms=cases.stationUtcMs-500;
    s.in_flight.stale=false;
    return {status:200,body:s};
};
const layout=structuredClone(responses['/api/layout']);
layout.body.main_tabs=['state','map'];
const mapConfig={status:200,body:{default_center_lat:31.758,default_center_lon:-102.046,default_zoom:13,map_title:'Map',max_display_zoom:18,max_native_zoom:17,tracked_asset_label:'Rocket'}};
const fits=card=>card.evaluate(el=>{
    const r=el.getBoundingClientRect();
    const clipped=[...el.querySelectorAll('*')].filter(n=>n.scrollWidth>n.clientWidth+1&&getComputedStyle(n).overflowX!=='visible');
    return r.left>=0&&r.right<=document.documentElement.clientWidth+1&&el.scrollWidth<=el.clientWidth+1&&clipped.length===0;
});

const browser=await chromium.launch({headless:true,executablePath:process.env.CHROME_BINARY||undefined});
const failures=[];
const check=(label,ok)=>{if(!ok)failures.push(label);};
try{
    for(const theme of ['light','dark']){
        // Dashboard: fresh, then stale in place.
        let d=await openReports(browser,root,theme,{responses:{'/api/live_prediction':status('in_flight')}});
        try{
            const card=d.page.locator('[data-live-apogee="dashboard"]');
            await card.waitFor({timeout:15000});
            const text=await card.innerText();
            for(const part of ['Predicted apogee','90 %','Updated'])check(`${theme} dashboard shows ${part}`,text.includes(part));
            check(`${theme} labelled as a prediction`,/prediction/i.test(text));
            check(`${theme} in the station's display unit`,/\d ft\b/.test(text));
            for(const width of [430,320]){
                await d.page.setViewportSize({width,height:900});
                await large(d.page,'body',true,2);
                check(`${theme} card fits at ${width} px with doubled text`,await fits(card));
                await large(d.page,'body',false);
            }
            await d.page.setViewportSize({width:1280,height:800});
            await d.page.locator('[data-live-apogee="dashboard"][data-stale="true"]').waitFor({timeout:12000});
            const stale=await card.innerText();
            check(`${theme} stale badge`,await card.locator('[data-live-apogee-stale]').isVisible());
            check(`${theme} stale says so`,stale.includes('No new prediction for'));
            check(`${theme} dashboard wrote nothing`,d.log.writes.length===0);
            check(`${theme} no page errors`,d.log.errors.length===0);
        }finally{await d.close();}
        // The Map tab carries the same card.
        d=await openReports(browser,root,theme,{responses:{'/api/live_prediction':status('in_flight'),'/api/layout':layout,'/api/map_config':mapConfig}});
        try{
            await d.page.getByRole('navigation',{name:'Mission navigation'}).getByRole('link',{name:'Map',exact:true}).click();
            await d.page.locator('[data-live-apogee="map"]').waitFor({timeout:15000});
            check(`${theme} map wrote nothing`,d.log.writes.length===0);
        }finally{await d.close();}
    }
    // Outside flight: no card.
    const d=await openReports(browser,root,'light',{responses:{'/api/live_prediction':status('post_landing')}});
    try{
        await d.page.waitForFunction(()=>document.body.innerText.includes('Dashboard'));
        await d.page.waitForTimeout(2000);
        check('no card outside flight',await d.page.locator('[data-live-apogee]').count()===0);
        check('read the live prediction',(d.log.reads['/api/live_prediction']||0)>0);
    }finally{await d.close();}
}finally{await browser.close();}
assert.deepEqual(failures,[]);
console.log('live apogee browser: ok');
