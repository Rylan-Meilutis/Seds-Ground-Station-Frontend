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
    field('stock','Paper stock',many,{configured:true,value:'retired'}),field('unused','Spare list',[],{default:null})];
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
        const caption = row.getByText(expected,{exact:true});
        await caption.waitFor();
        const visible = await caption.evaluate(text => {
            const row = text.closest('[data-station-select-id]');
            const box = row.getBoundingClientRect();
            const walker = document.createTreeWalker(text, NodeFilter.SHOW_TEXT);
            let words = 0, fits = true, wholeWords = true;
            for (let node=walker.nextNode(); node; node=walker.nextNode()) {
                for (const word of node.textContent.matchAll(/\S+/g)) {
                    const range = document.createRange();
                    range.setStart(node,word.index);
                    range.setEnd(node,word.index+word[0].length);
                    const lines = [...range.getClientRects()].filter(line=>line.width && line.height);
                    words++;
                    wholeWords &&= lines.length===1;
                    fits &&= lines.every(line=>line.left>=box.left-1 && line.right<=box.right+1 &&
                        line.top>=box.top-1 && line.bottom<=box.bottom+1);
                    for (let el=text; el && el!==row; el=el.parentElement) {
                        const style=getComputedStyle(el), clip=el.getBoundingClientRect();
                        if (['hidden','clip','auto','scroll'].includes(style.overflowX))
                            fits &&= lines.every(line=>line.left>=clip.left-1 && line.right<=clip.right+1);
                        if (['hidden','clip','auto','scroll'].includes(style.overflowY))
                            fits &&= lines.every(line=>line.top>=clip.top-1 && line.bottom<=clip.bottom+1);
                    }
                }
            }
            return {visible:text.checkVisibility({opacityProperty:true,visibilityProperty:true}) &&
                !text.closest('[aria-hidden=true]'), fits:words>0 && fits, wholeWords};
        });
        assert.deepEqual(visible,{visible:true,fits:true,wholeWords:true},JSON.stringify(frame));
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
            await capture(page,'[data-settings-header]','readout-before',theme);
            return;
        }
        await page.getByText('Reading station choices…',{exact:true}).waitFor();
        await capture(page,'[data-station-select-status]','readout-loading',theme);
        gate.resolve({json:{version:1,settings:rows}});
        const card=page.locator(selector).filter({has:page.getByRole('heading',{name:group,exact:true})});
        await card.waitFor();
        await capture(page,'[data-settings-header]','readout-subhead',theme);
        const pageField=card.locator('[data-station-select-id="page"]');
        const retiredField=card.locator('[data-station-select-id="stock"]');
        const index=card.locator('[data-station-select-id="index"]');
        const spare=card.locator('[data-station-select-id="unused"]');
        assert.equal(await card.locator('select,button[aria-pressed]').count(),0,'a viewer sees plain values');
        assert.equal(await card.getByRole('button',{name:'Save',exact:true}).count(),0);
        await pageField.getByText('Columns',{exact:true}).waitFor();
        await pageField.locator('.gs-disabled-reason').filter({hasText:'The desk is closed.'}).waitFor();
        await retiredField.getByText('Saved choice unavailable',{exact:true}).waitFor();
        assert.match(await index.innerText(),/\bColumns\b/);
        await index.getByText('Default',{exact:true}).waitFor();
        await spare.getByText('No selection',{exact:true}).waitFor();
        assert.doesNotMatch(await card.innerText(),/\bNot set\b|\b\d+ options?\b|View only\./i);
        await capture(page,selector,'readout-values',theme,pageField,undefined,readableSelection(pageField,'Columns'));
        await capture(page,selector,'readout-retired',theme,retiredField,undefined,readableSelection(retiredField,'Saved choice unavailable'));
        const info=pageField.getByRole('button',{name:'About Page format',exact:true});
        await info.focus();await page.keyboard.press('Enter');
        const dialog=page.getByRole('dialog',{name:'Page format',exact:true});
        await dialog.waitFor();
        const help=await dialog.innerText();
        for(const item of many){
            assert.ok(help.includes(item.value), 'Help identifies each offered value');
            assert.ok(help.includes(item.label), 'Help includes the supplied option label');
            if(item.reason)assert.ok(help.includes(item.reason), 'Help includes the station refusal');
        }
        assert.equal(await dialog.locator('input,select,a[href]').count(),0);
        assert.deepEqual(await dialog.getByRole('button').allTextContents(),['Close']);
        await capture(page,'[role="dialog"][aria-label="Page format"]','readout-reasons',theme);
        await dialog.getByRole('button',{name:'Close',exact:true}).click();
        assert.deepEqual(station.puts,[]);assert.deepEqual(station.records,[]);
        assert.equal(station.gets.filter(p=>p===path).length,1);
        station.assertIsolated();
    } finally {gate.resolve({json:{version:1,settings:[]}});await station.close();}
}
async function state(browser,theme,which) {
    let accessReads=0;
    const duplicateCase=which==='duplicate-editor' || which==='legacy-viewer';
    const station=await openStation(browser,{theme,allowed:which==='contract',reply:async(req,name)=>{
        if(which==='retry' && name==='/api/station/settings/access'){
            accessReads++;
            return accessReads===1?{status:503,json:{reason:'Desk permissions unavailable.'}}:
                {json:{version:1,settings:[{id:'example_desk',section:'network',label:'Desk access',editable:true}]}};
        }
        if(name==='/api/station/parameters')return {json:{version:1,revision:0,parameters:[],warnings:[]}};
        if(which==='mixed-grants' && name==='/api/station/settings/access')
            return {json:{version:1,settings:[
                {id:'page',section,label:'Page format',editable:false},
                {id:'index',section,label:'Index style',editable:true}]}};
        if(duplicateCase && name==='/api/station/settings/access')
            return {json:{version:1,settings:[{id:'page',section,label:'Page format',editable:true}]}};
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
            if(which==='mixed-grants')return {json:{version:1,revision:3,settings:[
                field('page','Page format',many,{configured:true,value:'ruled',editable:true}),
                field('index','Index style',short,{configured:true,value:'short',editable:false})]}};
            if(duplicateCase)return {json:{version:1,...(which==='duplicate-editor'?{revision:3}:{}),
                settings:[field('page','Page format',many,{configured:true,value:'long',edit_permission:'edit_settings'})]}};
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
            await p.locator('[data-station-section="motor"]').click();
            await p.getByRole('heading',{name:'Motor',level:2,exact:true}).waitFor();
            const card = p.locator(selector).filter({has:p.getByRole('heading',{name:'Notebook entries',exact:true})});
            await card.waitFor();
            const rows = card.locator('[data-station-select-id]');
            assert.deepEqual(await rows.evaluateAll(fields=>fields.map(f=>f.dataset.stationSelectId)), ['flightforge_motor','motor_grain']);
            const first = rows.nth(0).getByRole('button',{name:'Sample catalogue',exact:true});
            const second = rows.nth(1).getByRole('button',{name:'Filed',exact:true});
            for(const choice of [first, second]){
                await choice.waitFor();
                assert.equal(await choice.getAttribute('aria-pressed'),'true');
                assert.ok(await choice.isEnabled());
            }
            assert.ok(await rows.nth(0).getByRole('button',{name:/^Desk notes/}).isDisabled());
            assert.equal(await rows.getByText(example.setup.motor.name,{exact:true}).count(),0);
            assert.equal(station.gets.filter(name=>name===path).length,1);
            await capture(p,selector,'readout-contract',theme);
        }else if(which==='mixed-grants'){
            await sectionPage(p);
            const card=p.locator(selector);
            await card.locator('[data-station-select-id="page"]').getByText('Ruled',{exact:true}).waitFor();
            const index=card.locator('[data-station-select-id="index"]');
            await index.waitFor();
            assert.match(await index.innerText(),/\bColumns\b/);
            assert.equal(await card.locator('select,button[aria-pressed]').count(),0,
                'row permission and independent settings access are both required');
        }else if(duplicateCase){
            await sectionPage(p);
            const row=p.locator('[data-station-select-id="page"]');
            await row.waitFor();
            if(which==='duplicate-editor'){
                const select=row.getByRole('combobox',{name:'Page format',exact:true});
                await select.waitFor();
                assert.ok(await select.isEnabled());
                assert.equal(await select.inputValue(),'long');
                const options=await select.locator('option').evaluateAll(items=>items.map(o=>[o.value,o.disabled]));
                assert.deepEqual(options,[['short',false],['long',true],['grid',true],['ruled',false]]);
                assert.equal(await select.getByRole('option',{name:/^Columns\b/}).count(),2);
            }else{
                assert.equal(await row.locator('select,button[aria-pressed]').count(),0,
                    'matching grants cannot edit without a station revision');
                await row.getByText('Columns',{exact:true}).waitFor();
            }
            await row.locator('.gs-disabled-reason').filter({hasText:'The desk is closed.'}).waitFor();
        }else if(which==='reader'){
            await sectionPage(p);const card=p.locator(selector);await card.waitFor();
            assert.equal(await card.locator('select,button[aria-pressed]').count(),0);
            await card.getByText('Columns',{exact:true}).waitFor();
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
            await (async b=>{if(await b.count()&&await b.isVisible())await b.click();})(p.getByRole('button',{name:'Back to all Ground Station settings'}));
            await p.locator('[data-station-section=network]').waitFor();assert.equal(accessReads,2);
            assert.equal(station.gets.filter(name=>name===path).length,1);
        }else if(which==='custom'){
            const card=p.locator(selector);await card.getByRole('heading',{name:'Paper trays'}).waitFor();await capture(p,selector,'readout-custom-section',theme);
        }else if(which==='denied'||which==='error'||which==='malformed'){
            const status=p.locator('[data-station-select-status]');await status.getByText(which==='denied'?'Reader access paused.':which==='malformed'?'Choice list unreadable.':'Desk catalogue unavailable.',{exact:true}).waitFor();
            assert.equal(await p.locator('[data-station-select-id]').count(),0);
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
    for(const theme of themes){await exercise(browser,theme);if(!before)for(const name of ['contract','duplicate-editor','legacy-viewer','mixed-grants','reader','retry','custom','empty','older','shell','malformed','denied','error'])await state(browser,theme,name);}
    console.log('PASS station choice presentation,',before?'prior UI':'configured and unavailable values, permission, disabled reasons, zero writes');
} finally {await browser.close();}
