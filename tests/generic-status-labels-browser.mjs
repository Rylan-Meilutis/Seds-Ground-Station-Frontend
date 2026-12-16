// Station-authored names in existing, read-only status displays.
import assert from 'node:assert/strict';
import {capture, launch, navigate, openStation, readJson, themes} from './lib/generic-settings-station.mjs';

const sourceRow=await readJson('tests/fixtures/generic-status-labels/source-setting.json');
const statusPath='/api/board-config/status';
const region='section[aria-label="Board config sync"]';
const layout={version:1,branding:{app_name:'Example bench',dashboard_title:'Example bench'},
    main_tabs:['state','connection-status','calibration'],connection_tab:{sections:[{kind:'board_status',title:'Desk instruments'}]},
    actions_tab:{actions:[]},state_tab:{states:[]},data_tab:{tabs:[]}};
const instruments={
    boards:[
        {board:'Counter console',state:'synced',items:[
            {item:'site_label',label:'Shelf legend',state:'synced',message:'Seen on the counter.'},
            {item:'site_table',label:'Room worksheet',state:'synced',message:'Current worksheet.'}]},
        {board:'Library sign',state:'unknown',items:[
            {item:'site_fonts',label:'Letter spacing',state:'unknown',message:'No display reading.'}]}
    ]
};
async function displayNames(browser,theme) {
    const path='/api/station/settings/access';
    const label='Bench display source';
    const help='Names supplied by the example desk.';
    const options=['Near desk','Far desk'];
    // The real viewer response supplies the opaque option IDs. Only its text and simulated grant change here.
    const row={...sourceRow,label,editable:true,help,choices:[
        ...sourceRow.choices.map(({value},i)=>({value,label:options[i]})),
        {value:'unrecognized-example',label:'Unlisted desk'}]};
    assert.equal(sourceRow.editable,false);
    const app=await openStation(browser,{theme,allowed:true,reply:async(_req,name)=>{
        if(name===path)return {json:{version:1,settings:[row]}};
        if(name==='/api/fill_targets')return {status:503,json:{reason:'No current reading.'}};
        return null;
    }});
    try {
        const {page}=app;
        await navigate(page,'Settings');
        await page.getByRole('navigation',{name:'Settings scope'}).getByRole('button',{name:'Ground Station',exact:true}).click();
        await page.getByRole('navigation',{name:'Ground Station settings sections'}).locator('[data-station-section="loadcells"]').click();
        const field=page.getByRole('combobox',{name:label,exact:true});
        await field.waitFor();
        assert.ok(await field.isDisabled(),'fixture current source is unavailable');
        const unavailable=page.getByRole('button',{name:'About Source unavailable',exact:true});
        await unavailable.click();
        const reason=page.getByRole('dialog',{name:'Source unavailable',exact:true});
        await reason.getByText('No current reading.',{exact:true}).waitFor();
        await capture(page,'[role=dialog][aria-label="Source unavailable"]','station-source-unavailable-detail',theme);
        await reason.getByRole('button',{name:'Close',exact:true}).click();
        const shown=await field.locator('option').evaluateAll(items=>items.map(item=>item.textContent.trim()));
        for(const name of options)assert.ok(shown.includes(name));
        assert.ok(!shown.includes('Unlisted desk'));
        const info=page.getByRole('button',{name:'About '+label,exact:true});
        await info.click();
        const dialog=page.getByRole('dialog',{name:label,exact:true});
        await dialog.getByText(help,{exact:true}).waitFor();
        await capture(page,'[role=dialog][aria-label="Bench display source"]','station-display-labels-help',theme);
        await dialog.getByRole('button',{name:'Close',exact:true}).click();
        assert.ok(app.gets.includes(path));
        assert.deepEqual(app.puts,[]);assert.deepEqual(app.records,[]);
        app.assertIsolated();
        console.log('PASS',theme,'optional station text on an existing disabled field, unknown label omitted; no source selection or write');
    } finally {await app.close();}
    const viewer=await openStation(browser,{theme,reply:async(_req,name)=>name===path
        ? {json:{version:1,settings:[sourceRow]}} : null});
    try {
        await navigate(viewer.page,'Settings');
        const scope=viewer.page.getByRole('navigation',{name:'Settings scope'});
        const ground=scope.getByRole('button',{name:'Ground Station',exact:true});
        await ground.waitFor();
        if(await ground.isEnabled())await ground.click();
        await viewer.page.waitForFunction(()=>document.querySelector('[data-settings-access=none]') ||
            document.querySelector('[aria-label="Ground Station settings sections"]'));
        const entry=viewer.page.locator('[data-station-section=loadcells]');
        assert.ok(!await entry.count() || await entry.isDisabled(),'ordinary viewer cannot open the unavailable editor');
        assert.equal(await viewer.page.locator('[data-setting-select="fill-cutoff-loadcell"]').count(),0);
        assert.deepEqual(viewer.puts,[]);assert.deepEqual(viewer.records,[]);
        viewer.assertIsolated();
        console.log('PASS',theme,'actual viewer metadata grants no access to the unavailable section');
    } finally {await viewer.close();}
}
const browser=await launch();
try{
    for(const theme of themes){
        const app=await openStation(browser,{theme,reply:async(_request,path)=>{
            if(path==='/api/layout')return {json:layout};
            if(path===statusPath)return {json:instruments};
            return null;
        }});
        try{
            await navigate(app.page,'Connection Status');
            await app.page.getByRole('button',{name:'More network diagnostics',exact:true}).click();
            const panel=app.page.locator(region);
            for(const board of instruments.boards){
                await panel.getByText(board.board,{exact:true}).waitFor();
                for(const item of board.items) {
                    await panel.getByText(item.label,{exact:true}).waitFor();
                    await panel.getByText(item.message,{exact:true}).waitFor();
                }
            }
            assert.equal(await panel.getByRole('button').count(),0);
            assert.ok(app.gets.includes(statusPath));
            await capture(app.page,region,'board-described-items',theme);
            assert.deepEqual(app.puts,[]);assert.deepEqual(app.records,[]);
            app.assertIsolated();
            console.log('PASS',theme,'two alternate consoles and three station item descriptions appear from the actual status GET without writes');
        }finally{await app.close();}
        await displayNames(browser,theme);
    }
}finally{await browser.close();}
