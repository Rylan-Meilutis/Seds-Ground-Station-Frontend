// Only navigate empty fields in the local fixture. Never submit the form.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import {large} from '../lib/phone-width.mjs';
import {auditText} from '../lib/text-audit.mjs';
import {openDesk} from './station.mjs';

const {chromium}=await import(process.env.PLAYWRIGHT_MODULE||'playwright');
const bundle=path.resolve(process.env.GS_UI_BUNDLE),out=path.resolve(process.env.GS_UI_ARTIFACTS);
const browser=await chromium.launch({headless:true,executablePath:process.env.CHROME_BINARY||undefined});
const observations=[],failures=[],errors=[],contexts=[];
const selector='form:has(#gs26-login-username)';
const sizes=[[320,568],[375,667],[430,932],[1280,800]];
const paint=page=>page.evaluate(async()=>{
    await document.fonts.ready;
    await new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)));
});

async function openAccount(page){
    const rail=page.locator('#gs26-sidebar-navigation');
    if(!await rail.isVisible())await page.locator('.gs26-mobile-sidebar-toggle').click();
    await rail.waitFor({state:'visible'});
    const name=/^Sign in$/i;
    await rail.getByRole('button',{name}).or(rail.getByRole('link',{name})).first().click();
}

async function inspect(page,id,name,scale,original){
    const field=page.locator('#gs26-login-'+name);
    await paint(page);
    const data=await field.evaluate(el=>{
        const style=getComputedStyle(el),rect=el.getBoundingClientRect();
        const width=parseFloat(style.outlineWidth),offset=parseFloat(style.outlineOffset);
        const edge=width+offset;
        return {
            active:el===document.activeElement,keyboard:el.matches(':focus-visible'),
            width,offset,style:style.outlineStyle,color:style.outlineColor,
            font:parseFloat(style.fontSize),empty:!el.value,
            within:rect.left>=edge-.5 && rect.right+edge<=innerWidth+.5,
            visible:document.elementFromPoint(rect.left+rect.width/2,rect.top+rect.height/2)===el,
        };
    });
    const audit=await page.evaluate(auditText,{root:selector});
    const file=id+'-'+scale+'x-'+name+'.png';
    await page.screenshot({path:path.join(out,file),animations:'disabled'});
    const issues=[];
    if(!data.active||!data.keyboard||!data.visible||!data.empty)issues.push('focus');
    if(data.width<2||['none','hidden'].includes(data.style)||data.color==='rgba(0, 0, 0, 0)')issues.push('outline');
    if(!data.within||audit.walls.length||audit.overlaps.length)issues.push('layout');
    if(Math.abs(data.font-original*scale)>.5)issues.push('text scale');
    observations.push({file,id,name,scale,data,audit,issues});
    if(issues.length)failures.push({file,issues});
}

async function sample(role,theme,width,height){
    const id=[role,theme,width].join('-');
    const desk=await openDesk(browser,bundle,{role,theme,viewport:{width,height}});
    const {page,state}=desk;
    try{
        if(role==='guest')await openAccount(page);
        const user=page.locator('#gs26-login-username'),pass=page.locator('#gs26-login-password');
        await user.waitFor();await pass.waitFor();await paint(page);
        const size=field=>field.evaluate(el=>parseFloat(getComputedStyle(el).fontSize));
        const usernameSize=await size(user),passwordSize=await size(pass);
        for(const scale of [1,2]){
            if(scale===2)await large(page,selector,true,2);
            await user.focus();
            await page.keyboard.press('Tab');
            await inspect(page,id,'password',scale,passwordSize);
            await page.keyboard.press('Shift+Tab');
            await inspect(page,id,'username',scale,usernameSize);
        }
    }finally{
        await desk.close();
        const forbidden=[state.writes,state.socketWrites,state.errors,state.external].map(log=>log.length);
        contexts.push({id,forbidden});
        assert.deepEqual(forbidden,[0,0,0,0]);
    }
}

try{
    await fs.mkdir(out,{recursive:true});
    for(const role of ['guest','required'])for(const theme of ['light','dark'])for(const [w,h] of sizes){
        try{await sample(role,theme,w,h);}
        catch(e){errors.push({role,theme,w,problem:e.message.split('\n')[0]});}
    }
}finally{
    await browser.close();
    await fs.writeFile(path.join(out,'fields.json'),JSON.stringify({contexts,observations,failures,errors},null,2)+'\n');
}
assert.deepEqual(errors,[]);
assert.equal(observations.length,64);
assert.deepEqual(failures,[]);
console.log('64 visible keyboard focus checks across both sign-in forms');
