// Exercise the Stream Manager with a loopback station and generated example data.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
import {auditText} from './lib/text-audit.mjs';
import {large} from './lib/phone-width.mjs';

const common = fs.readFileSync('tests/dashboard-customization.mjs', 'utf8');
let fixture = common.slice(0, common.indexOf('try{\n  const context='));
fixture = fixture.replace("from './reset-confirmation-owned-shield.mjs'",
    'from ' + JSON.stringify(pathToFileURL(path.resolve('tests/reset-confirmation-owned-shield.mjs')).href));
fixture = fixture.replace("process.env.PLAYWRIGHT_MODULE || 'playwright'",
    JSON.stringify(process.env.PLAYWRIGHT_MODULE ? pathToFileURL(path.resolve(process.env.PLAYWRIGHT_MODULE)).href : import.meta.resolve('playwright')));
fixture += 'export {origin, browser, server, session};';
const {origin, browser, server, session} = await import('data:text/javascript;base64,' + Buffer.from(fixture).toString('base64'));
const directory = process.env.GS_UI_ARTIFACTS;
if (directory) fs.mkdirSync(directory, {recursive: true});
const sizes = process.env.GS_OBS_QUICK ? [[430,932]] : [[320,800],[375,812],[430,932],[1280,800]];
const themes = process.env.GS_OBS_QUICK ? ['dark'] : ['light','dark'];
const keyRoute = '/api/studio/obs-key';
let shots = 0;

async function check(width, height, theme, enlarged) {
    const context = await browser.newContext({viewport:{width,height}, colorScheme:theme, serviceWorkers:'block'});
    const secret = 'fixture-address-for-copy-only';
    let unblock;
    const gate = new Promise(resolve => {unblock=resolve;});
    let finishCreate;
    const creation = new Promise(resolve => {finishCreate=resolve;});
    let key = null;
    let fail = false;
    let initialFailure = true;
    const unexpectedWrites=[];
    let writes = 0;
    await context.addInitScript(({origin,session,theme}) => {
        localStorage.setItem('navigation-style','tabs');
        localStorage.setItem('gs_theme_preset',theme);
        localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));
        Object.defineProperty(navigator,'clipboard',{value:{writeText:async value => {window.obsCopy=value;}}});
    },{origin,session,theme});
    await context.route('**/*', async route=>{
        const req=route.request(),url=new URL(req.url());
        if(url.origin!==origin) return route.abort();
        if(!['GET','HEAD'].includes(req.method()) && url.pathname!=='/api/i18n/translate'){
            unexpectedWrites.push(req.method()+' '+url.pathname);
            return route.fulfill({status:405,body:'Disabled in this test'});
        }
        await route.continue();
    });
    await context.route('**/api/studio/obs-key**', async route => {
        const request=route.request();
        const target=new URL(request.url()).pathname;
        if(request.method()==='GET'){
            await gate;
            if(initialFailure){initialFailure=false;return route.fulfill({status:503,json:{reason:'Source status unavailable.',code:'unavailable'}});}
            return route.fulfill(fail ? {status:503,json:{reason:'Station is busy.',code:'unavailable'}} : {json:{key_id:key}});
        }
        writes++;
        if(fail) return route.fulfill({status:409,json:{reason:'Station is busy.',code:'obs_key_changed',error:'Station is busy.'}});
        if(request.method()==='POST'){
            assert.deepEqual(request.postDataJSON(),key?{replace_key_id:key}:{});
            if(writes===1) await creation;
            key='example-'+writes;
            return route.fulfill({status:201,json:{key_id:key,program_url:'/api/media-assets/program?clean=1&ticket='+secret}});
        }
        assert.equal(request.method(),'DELETE');
        assert.equal(target,keyRoute+'/'+key);
        key=null;
        return route.fulfill({json:{key_id:null}});
    });
    const page=await context.newPage();
    try {
        await page.goto(origin);
        await page.getByRole('button',{name:/Choose tab/}).click();
        await page.getByRole('button',{name:'Stream Manager',exact:true}).click();
        const settings=page.getByRole('button',{name:/^(Hide broadcast settings|Broadcast settings)$/});
        await settings.waitFor();
        if(await settings.innerText()==='Broadcast settings') await settings.click();
        await page.getByText('OBS browser source',{exact:true}).first().click();
        const selector='[data-obs-source]';
        const panel=page.locator(selector);
        await panel.waitFor({timeout:5000});
        async function capture(state) {
            if(enlarged){
                const line=panel.locator('button,p,h4').first();
                const before=await line.evaluate(el=>parseFloat(getComputedStyle(el).fontSize));
                await large(page,selector,true,2);
                const after=await line.evaluate(el=>parseFloat(getComputedStyle(el).fontSize));
                assert(Math.abs(after-before*2)<0.05,state+' uses 200% type');
            }
            await panel.scrollIntoViewIfNeeded();
            assert.equal(await panel.evaluate(el=>el.scrollWidth<=el.clientWidth+1),true,state+' panel fits');
            assert(!await panel.evaluate((el,value)=>el.outerHTML.includes(value),secret));
            const colours=await panel.locator('button:enabled').evaluateAll(buttons=>buttons.map(button=>{
                const rgb=value=>value.match(/[\d.]+/g).map(Number);
                const luminance=channels=>channels.slice(0,3).reduce((sum,n,i)=>{
                    const part=n/255;
                    return sum+[0.2126,0.7152,0.0722][i]*(part<=0.04045?part/12.92:((part+0.055)/1.055)**2.4);
                },0);
                let parent=button;
                let background;
                while(parent){
                    const candidate=rgb(getComputedStyle(parent).backgroundColor);
                    if(candidate.length===3||candidate[3]===1){background=candidate;break;}
                    parent=parent.parentElement;
                }
                const foreground=luminance(rgb(getComputedStyle(button).color));
                const surface=luminance(background??[255,255,255]);
                return {label:button.textContent,fg:getComputedStyle(button).color,bg:background,ratio:(Math.max(foreground,surface)+0.05)/(Math.min(foreground,surface)+0.05)};
            }));
            for(const colour of colours) assert(colour.ratio>=4.5,theme+' '+state+' '+colour.label+' contrast '+colour.ratio.toFixed(2)+' ('+colour.fg+' on '+colour.bg+')');
            const audit=await page.evaluate(auditText,{root:selector});
            for(const [kind,errors] of Object.entries(audit)) if(Array.isArray(errors)) assert.deepEqual(errors,[],state+' '+kind);
            if(directory){await page.screenshot({path:path.join(directory,[width,theme,enlarged?'200':'100',state].join('-')+'.png')});shots++;}
            if(enlarged) await large(page,selector,false);
        }
        await panel.getByText('Loading source status…',{exact:true}).waitFor();
        await capture('loading');
        assert.equal(writes,0);
        unblock();
        await panel.getByText('Source status unavailable.',{exact:true}).waitFor();
        await capture('unavailable');
        await panel.getByRole('button',{name:'Refresh status'}).click();
        await panel.getByText('No address yet.',{exact:true}).waitFor();
        await capture('empty');
        await panel.getByRole('button',{name:'Create address'}).click();
        const dialog=panel.getByRole('alertdialog');
        assert(await dialog.getByRole('button',{name:'Cancel'}).evaluate(el=>el===document.activeElement));
        await capture('confirm-create');
        await dialog.getByRole('button',{name:'Cancel'}).click();
        assert.equal(writes,0);
        await panel.getByRole('button',{name:'Create address'}).click();
        await dialog.getByRole('button',{name:'Create address'}).click();
        await panel.getByText('Waiting for the station…',{exact:true}).waitFor();
        await capture('creating');
        finishCreate();
        const copy=panel.getByRole('button',{name:'Copy address'});
        await copy.waitFor();
        await copy.click();
        assert.equal(await page.evaluate(()=>window.obsCopy),origin+'/api/media-assets/program?clean=1&ticket='+secret);
        await capture('created');
        await page.getByRole('button',{name:'Hide broadcast settings',exact:true}).click();
        await page.getByRole('button',{name:'Broadcast settings',exact:true}).click();
        const summary=page.getByText('OBS browser source',{exact:true}).first();
        if(!await summary.evaluate(el=>el.closest('details')?.open)) await summary.click();
        await panel.getByText('Replace the address to copy it again.',{exact:true}).waitFor();
        assert(await copy.isDisabled());
        await capture('saved');
        await panel.getByRole('button',{name:'Replace address'}).click();
        await capture('confirm-replace');
        await dialog.getByRole('button',{name:'Replace address'}).click();
        await panel.getByText('Address replaced.',{exact:true}).waitFor();
        await capture('replaced');
        await panel.getByRole('button',{name:'Revoke address'}).click();
        await capture('confirm-revoke');
        fail=true;
        await dialog.getByRole('button',{name:'Revoke address'}).click();
        await panel.getByText('Station is busy.',{exact:true}).waitFor();
        await capture('error');
        fail=false;
        await panel.getByRole('button',{name:'Refresh status'}).click();
        await panel.getByRole('button',{name:'Revoke address'}).click();
        await dialog.getByRole('button',{name:'Revoke address'}).click();
        await panel.getByText('No address yet.',{exact:true}).waitFor();
        await capture('revoked');
        assert.equal(writes,4);
        assert.deepEqual(unexpectedWrites,[]);
    } finally {unblock();finishCreate();await context.close();}
}

async function checkViewer(width,height,theme,enlarged) {
    const context=await browser.newContext({viewport:{width,height},colorScheme:theme,serviceWorkers:'block'});
    const viewer={...session,roles:[],permissions:{...session.permissions,send_commands:false}};
    let keyRequests=0;
    try {
        await context.addInitScript(({origin,viewer,theme})=>{
            localStorage.setItem('gs_theme_preset',theme);
            localStorage.setItem('navigation-style','tabs');
            localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session:viewer,remember_me:true}}]}));
        },{origin,viewer,theme});
        await context.route('**/api/auth/session',route=>route.fulfill({json:viewer}));
        await context.route('**/api/live_streams',route=>route.fulfill({json:{
            ...JSON.parse(fs.readFileSync('docs/api-examples/live-streams.json','utf8')),
            can_manage_stream:false,can_preview_live:false,program_url:'',streams:[],
        }}));
        await context.route('**/api/studio/obs-key**',route=>{keyRequests++;return route.fulfill({status:403,body:'Stream manager required'});});
        const page=await context.newPage();
        await page.goto(origin);
        await page.getByRole('button',{name:/Choose tab/}).click();
        assert.equal(await page.getByRole('button',{name:'Stream Manager',exact:true}).count(),0);
        assert.equal(await page.locator('[data-obs-source]').count(),0);
        assert.equal(keyRequests,0);
        if(directory){
            const picker='#dashboard-tab-picker';
            await page.locator(picker).waitFor();
            if(enlarged) await large(page,picker,true,2);
            await page.screenshot({path:path.join(directory,[width,theme,enlarged?'200':'100','viewer'].join('-')+'.png')});
            shots++;
        }
    } finally {await context.close();}
}
try {
    for(const [width,height] of sizes) for(const theme of themes) {
        for(const enlarged of (process.env.GS_OBS_QUICK?[false]:[false,true])){
            await check(width,height,theme,enlarged);
            await checkViewer(width,height,theme,enlarged);
        }
    }
    console.log('PASS OBS source manager. Screenshots saved:',shots);
} finally {
    await browser.close();
    await new Promise(resolve=>server.close(resolve));
}
