// Exercise read-only session snapshots; never submit the account form.
import fs from 'node:fs/promises';
import path from 'node:path';
import {auditText} from '../lib/text-audit.mjs';
import {large} from '../lib/phone-width.mjs';
import {openDesk,person} from './station.mjs';
const {chromium}=await import(process.env.PLAYWRIGHT_MODULE||'playwright');
const bundle=path.resolve(process.env.GS_UI_BUNDLE),out=path.resolve(process.env.GS_UI_ARTIFACTS);
const repeat=process.argv.includes('--repeat'),checks=[],shots=[],contexts=[],fatal=[],observations=[];
const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms));
const shell='.gs26-dashboard-shell',rail='#gs26-sidebar-navigation',pane='[data-workspace-pane="primary"]';
const size={desktop:{width:1280,height:800},phone:{width:430,height:932},compact:{width:375,height:667},narrow:{width:320,height:568}};
const themes=repeat?['light']:['light','dark'];
const browser=await chromium.launch({headless:true,executablePath:process.env.CHROME_BINARY||undefined});
function check(id,actual,expected=true){
    const pass=JSON.stringify(actual)===JSON.stringify(expected);checks.push({id,pass,actual,expected});
    if(!pass)console.log('FAIL '+id+' '+JSON.stringify(actual));
}
async function until(fn,why,limit=12000){
    const end=Date.now()+limit;while(Date.now()<end){if(await fn())return;await sleep(80);}throw Error(why);
}
async function scenario(id,options,run){
    let desk;try{desk=await openDesk(browser,bundle,options);await run(desk);}
    catch(e){fatal.push({id,error:e.message.split('\n').slice(0,3).join(' ')});console.log('ERROR '+id+' '+fatal.at(-1).error);}
    finally{if(desk){await desk.close();const s=desk.state;
        contexts.push({id,...s});check(id+'/read-only',[s.writes,s.socketWrites,s.external,s.errors],[[],[],[],[]]);}}
}
async function shot(page,id){await page.screenshot({path:path.join(out,id+'.png'),animations:'disabled'});shots.push(id+'.png');}
async function audit(page,id,root){check(id+'/text',await page.evaluate(auditText,{root}),{walls:[],overlaps:[]});}
async function checkState(page,id,view,theme){
    const result=await page.evaluate(()=>({viewport:[innerWidth,innerHeight],dark:matchMedia('(prefers-color-scheme: dark)').matches,
        scroll:document.documentElement.scrollWidth,client:document.documentElement.clientWidth}));
    check(id+'/viewport',result.viewport,[view.width,view.height]);check(id+'/theme',result.dark,theme==='dark');check(id+'/page-width',result.scroll<=result.client+1);
}
async function visibleRail(page){
    const panel=page.locator(rail);
    if(!await panel.isVisible())await page.locator('.gs26-mobile-sidebar-toggle').click();
    await panel.waitFor({state:'visible'});return panel;
}
function entry(panel,label){return panel.getByRole('link',{name:label}).or(panel.getByRole('button',{name:label})).first();}
const signIn=/^Sign in$/i,account=/^(Account(?:\b.*)?|Sample reviewer)$/i;
async function settingsAccount(page,panel){
    await panel.getByRole('link',{name:'Settings',exact:true}).click();
    const card=page.getByTestId('account-settings');
    const scope=page.getByRole('navigation',{name:'Settings scope'});
    if(await scope.getByRole('button',{name:'Client',exact:true}).isVisible())await scope.getByRole('button',{name:'Client',exact:true}).click();
    if(!await card.isVisible())await page.locator('[data-settings-tab="account"]').click();
    await card.waitFor();return card;
}
async function passiveHeader(page,id){
    const result=await page.evaluate(()=>{
        const candidates=[...document.querySelectorAll('button,[role=button]')].filter(el=>(el.getAttribute('aria-label')||el.textContent||'').trim().toUpperCase()==='ABORT');
        return candidates.flatMap(el=>{const r=el.getBoundingClientRect();
            if(r.width<1||r.height<1)return [];
            return [{visible:r.bottom>0&&r.top<innerHeight,uncovered:el.contains(document.elementFromPoint(r.x+r.width/2,r.y+r.height/2))}];
        });
    });observations.push({id,passiveHeader:result});
}
async function transition(state,next){
    const start=state.sessions.length;state.role=next;
    await until(()=>state.sessions.slice(start).some(x=>x.role===next&&x.status===200),'session refresh did not read '+next);
    await sleep(800);
}
async function marker(page){
    return page.evaluateHandle(()=>({shell:document.querySelector('.gs26-dashboard-shell'),pane:document.querySelector('[data-workspace-pane="primary"]')}));
}
async function preserved(page,handle){
    return page.evaluate(previous=>({shell:previous.shell===document.querySelector('.gs26-dashboard-shell')&&previous.shell?.isConnected,
        pane:previous.pane===document.querySelector('[data-workspace-pane="primary"]')&&previous.pane?.isConnected}),handle);
}
async function noFalseReload(page,state,id){
    check(id+'/no-false-layout-log',state.changeMessages.length,0);
    check(id+'/no-false-layout-prompt',/station(?:’s|'s)? layout changed/i.test(await page.locator('body').innerText()),false);
}
const mainSizes=repeat?['desktop']:Object.keys(size);
for(const theme of themes)for(const dimensions of mainSizes)for(const role of ['guest','reader','required']){
    const view=size[dimensions],id=[role,theme,dimensions].join('-');
    await scenario(id,{role,theme,viewport:view,tab:'state'},async({page})=>{
        await checkState(page,id,view,theme);
        if(role==='required'){
            check(id+'/login-gate',await page.getByRole('heading',{name:/sign in required/i}).isVisible());
            check(id+'/dashboard-absent',await page.locator(shell).count(),0);
            await passiveHeader(page,id);await audit(page,id,'body');await shot(page,id);return;
        }
        check(id+'/normal-dashboard',await page.locator(shell).isVisible());
        check(id+'/no-takeover',await page.getByRole('heading',{name:/sign in required/i}).count(),0);
        if(dimensions==='desktop'||dimensions==='phone')await shot(page,id+'-page');
        const panel=await visibleRail(page),visitor=role==='guest';
        check(id+'/rail-entry',await entry(panel,visitor?signIn:account).isVisible());
        check(id+'/checklists',await panel.getByRole('link',{name:'Checklists',exact:true}).isVisible(),!visitor);
        if(dimensions==='narrow'){
            const el=panel.getByRole('link',{name:'Warnings',exact:true}).locator('span').last();
            const before=await el.evaluate(e=>parseFloat(getComputedStyle(e).fontSize));
            await large(page,rail,true,2);
            check(id+'/measured-text-percent',Math.round(100*(await el.evaluate(e=>parseFloat(getComputedStyle(e).fontSize)))/before),200);
        }
        await passiveHeader(page,id);await audit(page,id,rail);await shot(page,id+'-navigation');
        if(dimensions==='narrow')await large(page,rail,false,2);
        if(dimensions==='phone'||dimensions==='desktop'){
            const target=entry(panel,visitor?signIn:account);
            const original=await marker(page);
            if(await target.isVisible())await target.click();
            else {const old=await settingsAccount(page,panel);if(visitor)await old.getByRole('button',{name:signIn}).click();}
            if(visitor){
                await page.locator('input[type=password]').waitFor();check(id+'/sign-in-preserves-shell',(await preserved(page,original)).shell);
                check(id+'/sign-in-keeps-dashboard-route',new URL(page.url()).pathname,'/dashboard');
                check(id+'/sign-in-form',await page.locator('input[type=password]').count(),1);
            }else{
                check(id+'/signed-out-control',await page.getByRole('button',{name:/^sign out$/i}).isVisible());
            }
            const accountScope=await page.getByTestId('account-settings').isVisible()?'[data-testid="account-settings"]':'body';
            await audit(page,id+'/account',accountScope);await passiveHeader(page,id+'-account');await shot(page,id+'-account');
        }
    });
}
for(const theme of themes)for(const dimensions of (repeat?['desktop']:['desktop','phone'])){
    const id='expiry-'+theme+'-'+dimensions;
    await scenario(id,{role:'reader',theme,viewport:size[dimensions],tab:'checklists'},async({page,state})=>{
        const main=page.getByRole('main',{name:'Shared checklists'});await main.getByText('Review the sample heading',{exact:true}).waitFor();
        const original=await marker(page);await transition(state,'expired');
        check(id+'/verified-expiry',state.sessions.some(r=>r.role==='expired'&&r.status===401));
        check(id+'/still-browsing',await page.locator(shell).isVisible());
        check(id+'/preserves-dashboard',(await preserved(page,original)).shell);
        check(id+'/no-login-wall',await page.getByRole('heading',{name:/sign in required/i}).count(),0);
        check(id+'/nonblocking-notice',await page.getByText(/signed out\s*[—–-]\s*sign in again/i).isVisible());
        check(id+'/leaves-protected-page',await main.count(),0);
        check(id+'/no-old-document',await page.getByText('Review the sample heading',{exact:true}).count(),0);
        check(id+'/removed-link',await page.locator(rail+' a[aria-label="Checklists"]').count(),0);
        await checkState(page,id,size[dimensions],theme);
        await audit(page,id,await main.count()?'main[aria-label="Shared checklists"]':pane);
        await passiveHeader(page,id);await noFalseReload(page,state,id);await shot(page,id);
    });
}
await scenario('grant-draft',{role:'admin',theme:'light',viewport:size.desktop,tab:'checklists'},async({page,state})=>{
    const main=page.getByRole('main',{name:'Shared checklists'});await main.getByRole('button',{name:'Manage checklists',exact:true}).click();
    const input=main.getByRole('textbox',{name:'Checklist name',exact:true});await input.fill('Unsaved example heading');
    await input.evaluate(el=>el.setSelectionRange(2,9,'backward'));
    const range=el=>[el.selectionStart,el.selectionEnd,el.selectionDirection];
    const originalRange=await input.evaluate(range);
    check('grant-draft/selection-established',originalRange,[2,9,'backward']);
    await passiveHeader(page,'admin-before-grant');await shot(page,'grant-draft-before');
    const old=await marker(page),inputRef=await input.elementHandle(),before=state.layoutRoles.length;
    await transition(state,'admin-extra');
    check('grant-draft/preserved-shell',(await preserved(page,old)).shell);
    check('grant-draft/preserved-pane',(await preserved(page,old)).pane);
    check('grant-draft/draft',await input.count()?await input.inputValue():null,'Unsaved example heading');
    check('grant-draft/focus',await page.evaluate(el=>el.isConnected&&document.activeElement===el,inputRef));
    check('grant-draft/selection',await input.count()?await input.evaluate(range):null,originalRange);
    const save=main.getByRole('button',{name:'Save changes',exact:true});
    check('grant-draft/retired-save-inactive',!await save.count()||await save.isDisabled());
    check('grant-draft/reread-same-hash-layout',state.layoutRoles.length>before);
    await noFalseReload(page,state,'grant-draft');await shot(page,'grant-draft-after');
    if(!await input.count())await main.getByRole('button',{name:'Manage checklists',exact:true}).click();
    await input.fill('Unsubmitted private sample');check('grant-draft/draft-present-before-revocation',await input.inputValue(),'Unsubmitted private sample');
    await transition(state,'reader');
    check('grant-draft/removes-editor',await main.getByRole('button',{name:'Save changes',exact:true}).count(),0);
    check('grant-draft/removes-admin-grant',await main.getByRole('button',{name:'Manage checklists',exact:true}).count(),0);
    check('grant-draft/no-exposed-draft',await input.count(),0);
    check('grant-draft/old-input-detached',await page.evaluate(el=>!el.isConnected,inputRef));
    await passiveHeader(page,'reader-after-grant');
    await transition(state,'admin');
    const manage=main.getByRole('button',{name:'Manage checklists',exact:true});
    await manage.waitFor();
    check('grant-draft/regrant-starts-clean',await input.count(),0);
    await manage.click();
    check('grant-draft/reopened-current-document',await input.inputValue(),'Desk checklist');
    check('grant-draft/no-writes-during-refresh',state.writes,[]);
});
// Deliver a role invalidation immediately after a successful read. This
// distinguishes the pushed change from the dashboard's five-second poll.
await scenario('pushed-grants',{role:'reader',theme:'dark',viewport:size.desktop,tab:'raw-streams'},async({page,state,notify})=>{
    await until(()=>state.ticks>0,'no session socket');
    const input=page.getByRole('textbox',{name:'Filter streams',exact:true});
    await input.fill('Keep this filter');
    const before=await marker(page),voice=page.locator(rail+' a[aria-label="Voice Chat"]');
    check('pushed-grants/no-initial-voice',await voice.count(),0);
    const first=state.sessions.length;
    await until(()=>state.sessions.length>first,'no fallback read');
    // An unsupported frame carrying grants must never itself change access.
    notify({ty:'SessionChanged',data:{permissions:{voice_transmit:true}}});
    await sleep(150);
    check('pushed-grants/never-accept-inline-grants',await voice.count(),0);
    const layoutCount=state.layoutRoles.length;
    const push=async (role,wanted)=>{
        const before=state.sessions.length;
        state.role=role;notify({ty:'SessionChanged'});
        const end=Date.now()+2200;
        while(Date.now()<end && (state.sessions.length===before||await voice.count()!==wanted))await sleep(50);
        check('pushed-grants/'+role+'/immediate-session-read',state.sessions.slice(before).some(s=>s.role===role));
        check('pushed-grants/'+role+'/authorized-link',await voice.count(),wanted);
    };
    await push('reviewer',1);
    check('pushed-grants/layout',state.layoutRoles.length>layoutCount);
    await push('reader',0);
    check('pushed-grants/same-page',await preserved(page,before),{shell:true,pane:true});
    check('pushed-grants/filter',await input.inputValue(),'Keep this filter');
    await noFalseReload(page,state,'pushed-grants');
});
await scenario('unchanged-pane',{role:'reader',theme:'light',viewport:size.desktop,tab:'raw-streams'},async({page,state})=>{
    const input=page.getByRole('textbox',{name:'Filter streams',exact:true});await input.fill('Unsent filter');
    const original=await marker(page),inputRef=await input.elementHandle();
    const scroll=await page.locator(rail+' nav').evaluate(el=>{el.scrollTop=125;return el.scrollTop;});
    check('unchanged-pane/scrolled',scroll>0);
    await transition(state,'reviewer');
    check('unchanged-pane/identity',(await preserved(page,original)),{shell:true,pane:true});
    check('unchanged-pane/focus',await page.evaluate(el=>el.isConnected&&document.activeElement===el,inputRef));
    check('unchanged-pane/filter',await input.count()?await input.inputValue():null,'Unsent filter');
    check('unchanged-pane/scroll',await page.locator(rail+' nav').evaluate(el=>el.scrollTop),scroll);
    check('unchanged-pane/new-voice-link',await page.locator(rail+' a[aria-label="Voice Chat"]').count(),1);
    await transition(state,'reader');
    check('unchanged-pane/removes-voice-link',await page.locator(rail+' a[aria-label="Voice Chat"]').count(),0);
    await noFalseReload(page,state,'unchanged-pane');
});
await scenario('session-switch',{role:'guest',theme:'light',viewport:size.desktop,tab:'state'},async({page,state})=>{
    const original=await marker(page);
    await transition(state,'reader');check('session-switch/signed-in-shell',(await preserved(page,original)).shell);
    check('session-switch/signed-in-entry',await entry(page.locator(rail),account).isVisible());
    const signed=await marker(page);await transition(state,'guest');
    check('session-switch/signed-out-shell',(await preserved(page,signed)).shell);
    check('session-switch/signed-out-entry',await entry(page.locator(rail),signIn).isVisible());
    check('session-switch/no-unauthorized-checklists',await page.locator(rail+' a[aria-label="Checklists"]').count(),0);
    await noFalseReload(page,state,'session-switch');
});
await scenario('station-settings',{role:'reader',theme:'light',viewport:size.desktop,tab:'state'},async({page,state,notify})=>{
    const endpoint='/api/station/settings/access';await page.locator(rail).getByRole('link',{name:'Settings',exact:true}).click();
    await page.getByRole('navigation',{name:'Settings scope'}).getByRole('button',{name:'Ground Station',exact:true}).click();
    const section=page.locator('.gs26-ground-station-settings');await section.waitFor();
    await until(()=>state.reads[endpoint]>0,'station settings access not read initially');
    const reads=state.reads[endpoint];const ref=await section.elementHandle();await transition(state,'reviewer');
    check('station-settings/stays-open',await section.isVisible());check('station-settings/access-reread',state.reads[endpoint]>reads);
    observations.push({id:'station-settings',sameRegion:await page.evaluate(el=>el.isConnected,ref),initialReads:reads,afterReads:state.reads[endpoint]});
    // A per-setting change may leave the account and all session fields equal.
    // An ordinary poll should be quiet. A genuine station hint should renew the
    // open settings and layout, with the same page and socket.
    const quietReads=state.reads[endpoint], signed=state.sessions.length;
    await until(()=>state.sessions.length>signed,'no scheduled session check');
    await sleep(250);
    check('station-settings/unchanged-poll-keeps-catalogue',state.reads[endpoint],quietReads);
    state.settingRows=[{id:'sample',label:'Sample setting',section:'sample',editable:false}];
    const old={...state.reads},sockets=state.sockets,layouts=state.layoutRoles.length;
    const before=await marker(page);notify({ty:'SessionChanged'});
    const deadline=Date.now()+2200;
    while(Date.now()<deadline && (state.reads[endpoint]===old[endpoint]||state.layoutRoles.length===layouts))await sleep(50);
    check('station-settings/same-role-rereads-catalogue',state.reads[endpoint]>old[endpoint]);
    check('station-settings/same-role-rereads-layout',state.layoutRoles.length>layouts);
    check('station-settings/same-role-keeps-socket',state.sockets,sockets);
    check('station-settings/same-role-keeps-page',(await preserved(page,before)).pane && await section.isVisible());
    await noFalseReload(page,state,'station-settings');
});
await scenario('paused-replay',{role:'reader',theme:'light',viewport:size.desktop,tab:'data-export'},async({page,state})=>{
    await page.locator('#recording-picker-export').click();
    const dialog=page.getByRole('dialog');await dialog.getByRole('searchbox',{name:'Search recordings'}).fill('Sample desk clip');
    await dialog.getByRole('button',{name:/Sample desk clip/i}).click();
    await page.getByRole('button',{name:'Replay selected recording',exact:true}).click();
    const replay=page.locator('[data-replay="true"]'),slider=replay.getByRole('slider',{name:'Replay position'});
    await slider.waitFor();await slider.focus();await slider.press('Home');
    for(let step=0;step<12;step++)await slider.press('ArrowRight');
    const before=Number(await slider.inputValue());check('paused-replay/has-position',before>0);
    check('paused-replay/paused-before',await replay.getByRole('button',{name:'Play',exact:true}).isVisible());
    await shot(page,'paused-replay-before');
    await transition(state,'reviewer');
    check('paused-replay/remains-open',await replay.count(),1);
    check('paused-replay/recording',await replay.getByRole('heading',{name:/desk-clip/}).count(),1);
    check('paused-replay/cursor',await slider.count()?Number(await slider.inputValue()):null,before);
    check('paused-replay/paused-after',await replay.getByRole('button',{name:'Play',exact:true}).isVisible());
    await shot(page,'paused-replay-after');
});
if(!repeat){
    await scenario('definitions',{role:'reader',theme:'light',viewport:size.desktop,tab:'state'},async({page,state})=>{
        await until(()=>state.definitions.length>=2,'second definitions poll did not arrive',26000);
        const original=await marker(page);const stableReads=state.layoutRoles.length,seen=state.definitions.length;
        await until(()=>state.definitions.length>seen,'stable definitions poll absent',22000);await sleep(400);
        check('definitions/stable-hash-no-layout-read',state.layoutRoles.length,stableReads);
        check('definitions/stable-dashboard',(await preserved(page,original)).shell);await noFalseReload(page,state,'definitions');
        state.hash='new-layout';await until(()=>state.definitions.includes('new-layout'),'changed hash poll absent',22000);
        await until(()=>state.layoutRoles.length>stableReads,'changed hash did not request layout',8000);
        check('definitions/genuine-change-one-read',state.layoutRoles.length-stableReads,1);
    });
}
await browser.close();const failures=checks.filter(c=>!c.pass);
await fs.writeFile(path.join(out,'receipt.json'),JSON.stringify({checks,shots,contexts,observations,fatal},null,2)+'\n');
console.log(JSON.stringify({checks:checks.length,passed:checks.length-failures.length,failed:failures.length,fatal:fatal.length,screenshots:shots.length}));
process.exitCode=fatal.length?2:failures.length?1:0;
