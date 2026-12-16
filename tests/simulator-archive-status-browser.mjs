// Normal navigation, then observation of archive status and already-saved titles only.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import {large} from './lib/phone-width.mjs';
import {auditText} from './lib/text-audit.mjs';
import {reader,longReason} from './fixtures/simulator-archive/reader.mjs';
const {chromium}=await import(process.env.PLAYWRIGHT_MODULE||'playwright');
const bundle=path.resolve(process.env.GS_UI_BUNDLE),out=process.env.GS_UI_ARTIFACTS;
const before=process.env.GS_CATALOG_BEFORE==='1', red=process.env.GS_CATALOG_RED==='1';
const gridRed=process.env.GS_CATALOG_GRID_RED==='1';
const browser=await chromium.launch({executablePath:process.env.CHROME_BINARY,headless:true});
const failures=[],proof=[];
const statusCard='[data-sim-runs="unavailable"]', list='[data-sim-runs=""]';
function selectedCaptionFit(select) {
    const probe=select.cloneNode(false);
    probe.append(select.selectedOptions[0].cloneNode(true));
    probe.style.cssText=select.style.cssText;
    for (const [name,value] of Object.entries({position:'fixed',visibility:'hidden',width:'max-content','max-width':'none','min-width':'0'}))
        probe.style.setProperty(name,value,'important');
    select.after(probe);
    const fit={actual:select.getBoundingClientRect().width,needed:probe.getBoundingClientRect().width,label:select.selectedOptions[0].text};
    probe.remove();
    return fit;
}
async function desktopCards(page,expectedCount) {
    const cards=page.locator(list+' [data-sim-run-list]');
    await cards.getByRole('button',{name:'Reading room',exact:true}).first().waitFor();
    assert.equal(await cards.locator('li').count(),expectedCount);
    const geometry=await cards.evaluate(ul=>({
        width:ul.getBoundingClientRect().width,
        cards:[...ul.children].map(li=>{const r=li.getBoundingClientRect();return {top:r.top,width:r.width};}),
    }));
    if(expectedCount>1)assert.ok(Math.abs(geometry.cards[0].top-geometry.cards[1].top)<=1,
        'On a wide screen two saved archive cards should occupy the same grid row.');
    assert.ok(geometry.cards[0].width<geometry.width*0.6,'A lone card must retain its normal column width.');
    return geometry.cards[0].width;
}
async function capture(page,selector,state,theme,imageSelector=selector) {
    if(!out || red)return;
    const node=page.locator(imageSelector).first();
    for(const [width,height] of [[430,932],[1280,800],[375,812],[320,800]]) {
        await page.setViewportSize({width,height});
        for(const scale of [1,2]){
            const isNav=state==='navigation';
            if(isNav && width<=900 && !await page.getByRole('link',{name:'FlightForge',exact:true}).isVisible())await page.getByRole('button',{name:'Show navigation sidebar',exact:true}).click();
            if(scale===2)await large(page,selector,true,2);
            await node.scrollIntoViewIfNeeded();
            const geometry=await node.evaluate(el=>{
                const rect=el.getBoundingClientRect();return {width:rect.width,height:rect.height,client:el.clientWidth,scroll:el.scrollWidth,viewport:window.innerWidth};
            });
            if(geometry.width<1||geometry.width>width+1||geometry.scroll>geometry.client+2)failures.push({state,theme,width,scale,geometry});
            if(state==='list-filters'){
                const fit=await node.locator('[data-sim-sort]').evaluate(selectedCaptionFit);
                geometry.sort=fit;
                if(!before && fit.actual+1<fit.needed)failures.push({state,theme,width,scale,fit});
            }
            if(state==='list-data'&&!before){
                const titles=await node.locator('[data-sim-open]').evaluateAll(buttons=>buttons.map(button=>{
                    const range=document.createRange();
                    range.selectNodeContents(button);
                    const lines=Array.from(range.getClientRects());
                    const box=button.getBoundingClientRect();
                    const font=parseFloat(getComputedStyle(button).fontSize);
                    const fits=lines.every((line,index)=>line.top>=box.top-1 && line.bottom<=box.bottom+1 &&
                        (!index || line.top-lines[index-1].top>=font-1));
                    return {fits,lines:lines.length,font};
                }));
                geometry.titles=titles;
                if(titles.some(title=>!title.fits))failures.push({state,theme,width,scale,titles});
            }
            if(!before){
                const text=await page.evaluate(auditText,{root:imageSelector});
                if(text.walls.length||text.overlaps.length)failures.push({state,theme,width,scale,text});
            }
            // Isolate the read-only component visually, excluding the neighboring input editor.
            const file=state+'-'+theme+'-'+width+'-'+scale+'x.png';
            await node.screenshot({path:path.join(out,file),animations:'disabled',timeout:8000});
            proof.push({state,theme,width,height,scale,file,geometry});
            if(scale===2)await large(page,selector,false);
        }
    }
}
try{
    if(out)await fs.mkdir(out,{recursive:true});
    for(const theme of red||gridRed?['light']:['light','dark']){
        const fixture=await reader(browser,bundle,theme),{page}=fixture;
        try{
            if(gridRed){
                await fixture.visit('list-data');
                await desktopCards(page,2);
                continue;
            }
            if(red){
                await fixture.visit('list-denied');
                const owned=page.locator(list);
                await owned.getByRole('heading',{name:'Runs',exact:true}).waitFor();
                const reason=owned.getByText('The reading room catalog is restricted.',{exact:true});
                await Promise.race([reason.waitFor(),owned.getByText('No runs yet.',{exact:true}).waitFor()]);
                assert.equal(await reason.count(),1,'A refused archive listing must not appear empty');
                continue;
            }
            await fixture.visit('alternate');
            assert.equal(await page.getByRole('link',{name:'Simulator',exact:true}).count(),0);
            await capture(page,'#gs26-sidebar-navigation nav','navigation',theme);
            for(const [state,text] of [['loading',"Reading the station's simulator…"],['denied','Archive listing is restricted.'],['missing','This station does not provide the catalog.'],['invalid','The station returned an unreadable catalog.'],['outage','Station unavailable (HTTP 503).'],['offline','Could not reach the station.'],['long','Station response available.']]){
                await fixture.visit(state);
                const selector=state==='loading'?'[data-sim-runs="loading"]':statusCard;
                await page.locator(selector).getByText(text,{exact:true}).waitFor();
                assert.equal(await page.getByText('Invented proxy page',{exact:true}).count(),0);
                await capture(page,selector,state,theme);
                if(state==='long'){
                    await page.locator(selector).getByRole('button',{name:'About Station response'}).click();
                    const dialog=page.getByRole('dialog',{name:'Station response'});
                    await dialog.getByText(longReason,{exact:true}).waitFor();
                    // A reader must be able to keep reading through a connection health check.
                    const stayedOpen=await page.evaluate(reason=>new Promise(resolve=>{
                        const end=performance.now()+2200;
                        function check(){
                            const current=document.querySelector('[role="dialog"][aria-label="Station response"]');
                            if(!current?.getClientRects().length||!current.innerText.includes(reason))return resolve(false);
                            if(performance.now()>=end)return resolve(true);
                            requestAnimationFrame(check);
                        }
                        check();
                    }),longReason);
                    assert.ok(stayedOpen,'The station response must stay open until the reader closes it.');
                    await capture(page,'[role="dialog"][aria-label="Station response"]','reason-dialog',theme);
                    await dialog.getByRole('button',{name:'Close'}).click();
                }
            }
            for(const [state,expected] of [['list-loading','Reading saved runs…'],['list-denied','The reading room catalog is restricted.'],['list-invalid','The station returned an unreadable saved run list.'],['list-empty','No runs yet.'],['list-data','Reading room']]){
                await fixture.visit(state);
                const owned=page.locator(list).first();
                await owned.getByRole('heading',{name:'Runs',exact:true}).waitFor();
                if(before && ['list-denied','list-invalid','list-loading'].includes(state))await owned.getByText('No runs yet.',{exact:true}).waitFor();
                else if(state==='list-data'){
                    for(const name of ['East desk','West desk'])await owned.getByText(new RegExp(name)).first().waitFor();
                    assert.equal(await owned.locator('[data-sim-run-list] > li').count(),2);
                }else await owned.getByText(expected,{exact:true}).waitFor();
                if(state!=='list-empty'&&!before)assert.equal(await owned.getByText('No runs yet.',{exact:true}).count(),0);
                const imageSelector=state==='list-data'?list+' [data-sim-run-list]':
                    before||state==='list-empty'?list+' > p':list;
                await capture(page,list,state,theme,imageSelector);
                if(state==='list-data')await capture(page,list,'list-filters',theme,list+' > .gs26-sim-form-grid');
            }
            if(!before){
                await page.setViewportSize({width:1280,height:800});
                const regular=await desktopCards(page,2);
                await fixture.visit('list-single');
                const lone=await desktopCards(page,1);
                assert.ok(Math.abs(regular-lone)<=1,'One saved record keeps its normal desktop card width.');
                console.log('Desktop archive widths '+JSON.stringify({regular,lone}));
            }
            console.log('PASS '+theme+' navigation, catalog statuses and two distinct saved entries.');
        }catch(error){console.error(String(error));throw error;}finally{
            const {errors,mutations,foreign,unhandled}=fixture;
            await fixture.close();
            console.log(JSON.stringify({theme,errors,mutations,foreign,unhandled,catalogReads:fixture.reads}));
            assert.deepEqual([errors,mutations,foreign,unhandled],[[],[],[],[]]);
        }
    }
}finally{
    await browser.close();
    if(out)await fs.writeFile(path.join(out,'review.json'),JSON.stringify({before,proof,failures},null,2));
}
assert.deepEqual(failures,[]);
