// An offline visitor opens the account panel and moves between its two empty fields.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import {large} from '../lib/phone-width.mjs';
import {openDesk} from './station.mjs';

const {chromium}=await import(process.env.PLAYWRIGHT_MODULE||'playwright');
const bundle=path.resolve(process.env.GS_UI_BUNDLE);
const out=path.resolve(process.env.GS_UI_ARTIFACTS);
const panelSelector='section.gs26-account-dialog';
const cases=[];

async function paint(page) {
    await page.evaluate(async()=>{
        await document.fonts.ready;
        await new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)));
    });
}

async function inspect(field) {
    return field.evaluate(el=>{
        const box=el.getBoundingClientRect(),style=getComputedStyle(el);
        const center=document.elementFromPoint(box.left+box.width/2,box.top+box.height/2);
        return {active:el===document.activeElement,keyboard:el.matches(':focus-visible'),
            uncovered:el.contains(center), noticeAtCenter:Boolean(center?.closest('.gs26-connection-notice')),
            outline:style.outlineStyle,outlinePixels:parseFloat(style.outlineWidth),
            empty:el.value.length===0,fontPixels:parseFloat(style.fontSize),
            box:[box.x,box.y,box.width,box.height]};
    });
}

async function sample(browser,width,height,scale,theme) {
    const id=[width,theme,scale+'x'].join('-'),result={id,fields:[],failures:[]};
    cases.push(result);
    let desk;
    let stage='open guest dashboard';
    try {
        desk=await openDesk(browser,bundle,{role:'guest',theme,viewport:{width,height},closeSocket:true});
        const {page}=desk;
        const notice=page.locator('.gs26-connection-notice:visible').filter({hasText:'Station connection'});
        stage='wait for connection notice';
        await notice.waitFor();
        const title=notice.getByText('Station connection',{exact:true});
        await title.waitFor();
        stage='open sign-in panel';
        const rail=page.locator('#gs26-sidebar-navigation');
        if(!await rail.isVisible())await page.locator('.gs26-mobile-sidebar-toggle').press('Enter');
        await rail.getByRole('link',{name:'Sign in',exact:true}).press('Enter');
        const panel=page.locator(panelSelector),user=panel.getByLabel('Username',{exact:true});
        const pass=panel.getByLabel('Password',{exact:true});
        await pass.waitFor();
        await paint(page);
        const font=field=>field.evaluate(el=>parseFloat(getComputedStyle(el).fontSize));
        const original={Password:await font(pass),Username:await font(user)};
        if(scale!==1)await large(page,panelSelector,true,scale);
        await paint(page);
        await user.focus();
        for(const [key,name,field] of [['Tab','Password',pass],['Shift+Tab','Username',user]]) {
            stage=key+' to '+name;
            await page.keyboard.press(key);
            await paint(page);
            const data=await inspect(field);
            const noticeVisible=await title.isVisible();
            const noticeBox=noticeVisible?await notice.boundingBox():null;
            const file=id+'-'+name.toLowerCase()+'.png';
            result.fields.push({key,name,data,noticeVisible,noticeBox,file});
            if(!data.active||!data.keyboard||!data.empty)result.failures.push(name+' keyboard focus or empty field');
            if(!data.uncovered)result.failures.push(name+' center covered');
            if(data.outlinePixels<2||['hidden','none'].includes(data.outline))result.failures.push(name+' focus outline');
            if(Math.abs(data.fontPixels-original[name]*scale)>.5)result.failures.push(name+' text scale');
            if(!noticeVisible||!noticeBox||noticeBox.width<=0||noticeBox.height<=0)result.failures.push('Connection notice disappeared');
            await page.screenshot({path:path.join(out,file),animations:'disabled'});
        }
    }catch(error){
        result.failures.push(stage+' ('+error.name+')');
    }finally{
        if(desk){
            await desk.close();
            const s=desk.state;
            result.fixture={sockets:s.sockets,ticks:s.ticks,guestReads:s.sessions.length,
                writes:s.writes.length,socketWrites:s.socketWrites.length,external:s.external.length,errors:s.errors.length};
            if(!s.sessions.length||s.sessions.some(x=>x.role!=='guest'||x.stored)||!s.sockets||s.ticks||
                s.writes.length||s.socketWrites.length||s.external.length||s.errors.length)result.failures.push('Fixture isolation');
        }
    }
}

await fs.mkdir(out,{recursive:true});
const browser=await chromium.launch({headless:true,executablePath:process.env.CHROME_BINARY||undefined});
try{
    for(const theme of ['light','dark'])for(const [width,height,scale] of [[320,568,2],[430,932,1],[1280,800,1]])
        await sample(browser,width,height,scale,theme);
}finally{
    await browser.close();
    await fs.writeFile(path.join(out,'notice-focus.json'),JSON.stringify({cases},null,2)+'\n');
}
assert.deepEqual(cases.flatMap(c=>c.failures.map(f=>c.id+' '+f)),[]);
assert.equal(cases.reduce((sum,c)=>sum+c.fields.length,0),12);
console.log('12 keyboard focus observations with the station connection notice visible');
