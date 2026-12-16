// Invented stationery preferences on the real Settings page; no settings writes.
import assert from 'node:assert/strict';
import {capture, deferred, launch, navigate, openStation, readJson, themes} from './lib/generic-settings-station.mjs';

const path='/api/station/motor-prediction', before=process.argv.includes('--before');
const section='mission', group='Notebook appearance';
const example = await readJson('tests/fixtures/station-choice-readout.json');
const short=[{value:'short',label:'Columns'},{value:'long',label:'Columns'}];
const many=[short[0],{...short[1],disabled:true,reason:'The desk is closed.'},{value:'grid',label:'Grid',disabled:true,reason:'The sample has no grid.'},{value:'ruled',label:'Ruled'}];
const field=(id,label,options,extra={})=>({id,label,section,group,type:'select',options:options.map(o=>({disabled:false,reason:null,...o})),
    value:null,default:'short',configured:false,editable:true,help:'Office sample.',...extra});
const rows=[field('page','Page format',many,{configured:true,value:'long'}),field('index','Index style',short),
    field('stock','Paper stock',many,{configured:true,value:'retired'}),field('unused','Spare list',[])];
const selector='[data-station-select-group]';
async function enter(page){
    await navigate(page,'Settings');
    await page.getByRole('navigation',{name:'Settings scope'}).getByRole('button',{name:'Ground Station',exact:true}).click();
}
async function sectionPage(page){
    await page.locator('[data-station-section="mission"]').click();
}
function readableSelection(row, expected) {
    return async frame => {
        const visible = await row.evaluate(root => {
            const caption = root.querySelector('.gs26-readout-caption');
            const field = root.querySelector('select:disabled');
            if (!field || !caption?.checkVisibility({opacityProperty:true, visibilityProperty:true})) return null;
            const range = document.createRange();
            range.selectNodeContents(caption);
            const box = field.getBoundingClientRect();
            const lines = [...range.getClientRects()].filter(line => line.width && line.height);
            const fits = lines.length > 0 && lines.every(line =>
                line.left >= box.left && line.right <= box.right - 12 &&
                line.top >= box.top - 1 && line.bottom <= box.bottom + 1);
            const wholeWords = [...caption.textContent.matchAll(/\S+/g)].every(match => {
                const word = document.createRange();
                word.setStart(caption.firstChild, match.index);
                word.setEnd(caption.firstChild, match.index + match[0].length);
                return word.getClientRects().length === 1;
            });
            return {text:caption.textContent, fits, wholeWords, hidden:caption.getAttribute('aria-hidden')};
        });
        assert.deepEqual(visible, {text:expected, fits:true, wholeWords:true, hidden:'true'}, JSON.stringify(frame));
    };
}
async function exercise(browser,theme) {
    let gate=deferred();
    const station=await openStation(browser,{theme,reply: async(req,name)=>{
        if(name==='/api/station/parameters')return {json:{version:1,revision:0,parameters:[],warnings:[]}};
        if(name==='/api/station/settings/access') return {json:{version:1,settings:[{id:'example_notebook',section,label:'Desk notebook',editable:true}]}};
        if(name===path){assert.equal(req.method(),'GET');return gate.promise;}
        return null;
    }});
    const {page}=station;
    try {
        await enter(page);
        await sectionPage(page);
        if(before){
            if(process.argv.includes('--red'))assert.equal(await page.locator(selector).count(),1,'the station-described choice group is missing');
            assert.equal(await page.locator(selector).count(),0);
            console.log('BASELINE: the station-described choice group is absent');
            await capture(page,'.gs26-station-subhead','readout-before',theme);
            return;
        }
        await page.getByText('Reading station choices…',{exact:true}).waitFor();
        await capture(page,'[data-station-select-status]','readout-loading',theme);
        gate.resolve({json:{version:1,settings:rows}});
        const card=page.locator(selector).filter({has:page.getByRole('heading',{name:group,exact:true})});
        await card.waitFor();
        await capture(page,'.gs26-station-subhead','readout-subhead',theme);
        const selected=card.getByRole('combobox',{name:'Page format'}), retired=card.getByRole('combobox',{name:'Paper stock'});
        assert.ok(await selected.isDisabled()); assert.equal(await selected.inputValue(),'long');
        assert.equal(await selected.locator('option:checked').textContent(),'Columns — The desk is closed.');
        await card.locator('[data-station-select-id=page] p.gs-disabled-reason').filter({hasText:'The desk is closed.'}).waitFor();
        assert.equal(await retired.inputValue(),'');assert.equal(await retired.locator('option:checked').textContent(),'Saved choice unavailable');
        const index=card.locator('[data-station-select-id="index"]');
        assert.equal(await index.getByRole('button',{name:'Columns',exact:true}).count(),2);
        assert.equal(await index.locator('[aria-pressed=true]').count(),0);
        await index.getByText('Not set',{exact:true}).waitFor(); await card.getByText('No options',{exact:true}).waitFor();
        await card.getByText('4 options',{exact:true}).first().waitFor();
        const pageField=card.locator('[data-station-select-id="page"]');
        await capture(page,selector,'readout-values',theme,pageField,undefined,readableSelection(pageField,'Columns'));
        const retiredField=card.locator('[data-station-select-id="stock"]');
        await capture(page,selector,'readout-retired',theme,retiredField,undefined,readableSelection(retiredField,'Saved choice unavailable'));
        const info=card.getByRole('button',{name:'About Options for Page format',exact:true});
        await info.focus();await page.keyboard.press('Enter');
        const dialog=page.getByRole('dialog',{name:'Options for Page format'});
        await dialog.getByText(/The sample has no grid\./).waitFor();
        await capture(page,'[role="dialog"][aria-label="Options for Page format"]','readout-reasons',theme);
        await dialog.getByRole('button',{name:'Close',exact:true}).click();
        assert.deepEqual(station.puts,[]);assert.deepEqual(station.records,[]);
        assert.equal(station.gets.filter(p=>p===path).length,1);
        station.assertIsolated();
    } finally {gate.resolve({json:{version:1,settings:[]}});await station.close();}
}
async function state(browser,theme,which) {
    let accessReads=0;
    const station=await openStation(browser,{theme,allowed:which==='contract',reply:async(req,name)=>{
        if(which==='retry' && name==='/api/station/settings/access'){
            accessReads++;
            return accessReads===1?{status:503,json:{reason:'Desk permissions unavailable.'}}:
                {json:{version:1,settings:[{id:'example_desk',section:'network',label:'Desk access',editable:true}]}};
        }
        if(name==='/api/station/parameters')return {json:{version:1,revision:0,parameters:[],warnings:[]}};
        if(which==='contract' && name==='/api/station/settings/access'){
            const settings=example.settings.map(({id,label,section,editable,edit_permission})=>
                ({id,label,section,editable,requires:[[edit_permission]]}));
            return {json:{version:1,settings}};
        }
        if(name==='/api/station/settings/access')return which==='reader'?{status:503,json:{reason:'Editors unavailable.'}}:{json:{version:1,settings:[]}};
        if(which==='reader' && name==='/api/station-modes')return {status:503,json:{reason:'Editor policy unavailable.'}};
        if(name===path){
            assert.equal(req.method(),'GET');
            if(which==='contract')return {json:example};
            if(which==='shell')return {status:200,contentType:'text/html',body:'<!doctype html><html lang="en"></html>'};
            if(which==='malformed')return {status:200,contentType:'text/plain',body:'unreadable sample'};
            if(which==='custom')return {json:{settings:[field('custom','Desk book',[],{section:'custom-paper',group:'Paper trays'})]}};
            if(which==='reader'||which==='retry')return {json:{version:1,settings:[field('notebook','Desk colour',short,{editable:false,configured:true,value:'short'})]}};
            return {status:{denied:403,error:503,older:404,empty:200}[which],
                json:which==='empty'?{version:1,settings:[]}:{reason:which==='denied'?'Reader access paused.':'Desk catalogue unavailable.'}};
        }
        return null;
    }});
    try{
        const p=station.page;await enter(p);
        if(which==='contract'){
            await sectionPage(p);
            const card = p.locator(selector).filter({has:p.getByRole('heading',{name:'Notebook entries',exact:true})});
            await card.waitFor();
            const rows = card.locator('[data-station-select-id]');
            assert.deepEqual(await rows.evaluateAll(fields=>fields.map(f=>f.dataset.stationSelectId)), ['flightforge_motor','motor_grain']);
            const first = rows.nth(0).getByRole('button',{name:'Sample catalogue',exact:true});
            const second = rows.nth(1).getByRole('button',{name:'Filed',exact:true});
            for(const choice of [first, second]){
                assert.equal(await choice.getAttribute('aria-pressed'),'true');
                assert.ok(await choice.isDisabled());
            }
            assert.equal(await card.getByText(example.setup.motor.name,{exact:true}).count(),0);
            assert.equal(await card.getByRole('button',{name:'Save',exact:true}).count(),0);
            assert.equal(station.gets.filter(name=>name===path).length,1);
            await capture(p,selector,'readout-contract',theme);
        }else if(which==='reader'){
            await sectionPage(p);const card=p.locator(selector);await card.waitFor();assert.equal(await card.locator('button[aria-pressed=true]').count(),1);
            assert.equal(await p.locator('[data-station-parameter]').count(),0);await capture(p,selector,'readout-reader',theme);
        }else if(which==='retry'){
            const error=p.locator('[data-settings-access=failed]');await error.getByRole('button',{name:'Try again'}).waitFor();
            await error.getByText('Desk permissions unavailable.',{exact:true}).waitFor();
            assert.doesNotMatch(await error.innerText(),/Export request failed|\{"reason"/);
            await sectionPage(p);await p.locator(selector).getByText('Desk colour',{exact:true}).waitFor();
            await capture(p,'[data-settings-access=failed]','readout-access-refused',theme);
            await error.getByRole('button',{name:'Try again'}).click();
            await p.waitForFunction(()=>!document.querySelector('[data-settings-access=failed]')&&!document.querySelector('[data-settings-access=loading]'));
            await p.locator(selector).getByText('Desk colour',{exact:true}).waitFor();
            await p.getByRole('button',{name:'Back to all Ground Station settings'}).click();
            await p.locator('[data-station-section=network]').waitFor();assert.equal(accessReads,2);
            assert.equal(station.gets.filter(name=>name===path).length,1);
        }else if(which==='custom'){
            const card=p.locator(selector);await card.getByRole('heading',{name:'Paper trays'}).waitFor();await capture(p,selector,'readout-custom-section',theme);
        }else if(which==='denied'||which==='error'||which==='malformed'){
            const status=p.locator('[data-station-select-status]');await status.getByText(which==='denied'?'Reader access paused.':which==='malformed'?'Choice list unreadable.':'Desk catalogue unavailable.',{exact:true}).waitFor();
            await capture(p,'[data-station-select-status]','readout-'+which,theme);
        }else{
            await p.waitForFunction(()=>document.querySelector('[data-settings-access=none]')&&!document.querySelector('[data-station-select-status]'));
            await p.locator('[data-settings-access=none]').getByText('No editable settings.',{exact:true}).waitFor();
            assert.equal(await p.locator(selector).count(),0);await capture(p,'[data-settings-access=none]','readout-'+which,theme);
        }
        assert.deepEqual(station.puts,[]);assert.deepEqual(station.records,[]);station.assertIsolated();
    } finally {await station.close();}
}
const browser=await launch();
try {
    for(const theme of themes){await exercise(browser,theme);if(!before)for(const name of ['contract','reader','retry','custom','empty','older','shell','malformed','denied','error'])await state(browser,theme,name);}
    console.log('PASS station choice presentation,',before?'prior UI':'configured and unavailable values, permission, disabled reasons, zero writes');
} finally {await browser.close();}
