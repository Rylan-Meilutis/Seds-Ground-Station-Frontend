// Only inspect navigation, change read-only mode, and focus links. No station mutations.
import fs from 'node:fs/promises';
import path from 'node:path';
import {auditText} from './lib/text-audit.mjs';
import {large} from './lib/phone-width.mjs';
import {checklistEditControls} from './lib/checklist-read-state.mjs';
import {openFixture,denied,lost} from './permission-station.mjs';
const {chromium}=await import(process.env.PLAYWRIGHT_MODULE||'playwright');
const bundle=path.resolve(process.env.GS_UI_BUNDLE),out=path.resolve(process.env.GS_UI_ARTIFACTS);
const repeat=process.argv.includes('--repeat');
const checks=[],pictures=[],fixtures=[],fatal=[];
const delay=ms=>new Promise(resolve=>setTimeout(resolve,ms));
async function until(predicate,message){
    const deadline=Date.now()+11000;
    while(Date.now()<deadline){if(await predicate())return;await delay(80);}
    throw Error(message);
}
function expect(id,actual,expected=true){
    const pass=JSON.stringify(actual)===JSON.stringify(expected);
    checks.push({id,pass,actual,expected});if(!pass)console.log('FAIL '+id+' '+JSON.stringify(actual));
}
const browser=await chromium.launch({headless:true,executablePath:process.env.CHROME_BINARY||undefined});
const viewports={phone:{width:430,height:932},desktop:{width:1280,height:800},short:{width:1280,height:460},compact:{width:375,height:667},small:{width:320,height:568},narrow:{width:320,height:480}};
async function shot(page,id){
    await page.screenshot({path:path.join(out,id+'.png'),animations:'disabled'});pictures.push(id+'.png');
}
async function audit(page,id,root){
    const result=await page.evaluate(auditText,{root});
    expect(id+'/text-audit',result,{walls:[],overlaps:[]});
}
async function scenario(name,options,test){
    let desk;
    try{
        desk=await openFixture(browser,bundle,options);
        await test(desk);
    }catch(e){fatal.push({name,error:e.message.split('\n').slice(0,5).join(' ')});console.log('ERROR '+name+' '+fatal.at(-1).error);}
    finally{if(desk){await desk.close();const s=desk.state;
        fixtures.push({name,sessionRoles:s.sessionRoles,checklistStatuses:s.statuses,networkTicks:s.ticks,blockedTranslations:s.translations,errors:s.errors,external:s.external,writes:s.writes,socketWrites:s.socketWrites});
        expect(name+'/read-only',[s.writes,s.socketWrites,s.external,s.errors],[[],[],[],[]]);}
    }
}
const principal=['signed-out','revoked','viewer','admin'];
const themes=repeat?['light']:['light','dark'];
const sizes=repeat?['desktop']:['phone','desktop','short','compact','small','narrow'];
const mainSel='main[aria-label="Shared checklists"]';
const sideSel='#gs26-sidebar-navigation';
const progress={name:'Update progress',exact:true};
for(const theme of themes)for(const size of sizes)for(const role of principal){
    const id=[role,theme,size].join('-'),viewport=viewports[size],phone=viewport.width<=900;
    await scenario(id,{role,theme,viewport,tab:'checklists'},async ({page,state})=>{
        const rail=page.locator(sideSel),main=page.locator(mainSel);
        if(role==='revoked'){
            expect(id+'/no-dashboard',await page.locator('.gs26-dashboard-shell').count(),0);
            expect(id+'/no-checklist-pane',await main.count(),0);
            expect(id+'/no-checklist-reads',state.statuses.length,0);
            expect(id+'/no-progress',await page.getByRole('button',progress).count(),0);
            await audit(page,id+'/gate','body');await shot(page,id+'-gate');
            return;
        }
        const link=name=>rail.getByRole('link',{name,exact:true,includeHidden:true});
        await until(()=>state.ticks>0,'station heartbeat did not settle');
        // A missing component should perform no GET, even briefly during stored-tab restoration.
        if(!['signed-out','revoked'].includes(role)||await main.count())await until(()=>state.statuses.length>0,'no checklist response');
        await delay(320);
        const allowed=!['signed-out','revoked'].includes(role);
        expect(id+'/persisted-pane',await main.isVisible(),allowed);
        expect(id+'/checklist-reads',state.statuses.length>0,allowed);
        expect(id+'/available-progress',await main.getByRole('button',progress).count(),allowed?1:0);
        expect(id+'/management',await main.getByRole('button',{name:'Manage checklists',exact:true}).count(),role==='admin'?1:0);
        const effective=await rail.locator('a[aria-current="page"]').getAttribute('aria-label');
        expect(id+'/active-destination',effective,allowed?'Checklists':'Dashboard');
        if(await main.count()){
            const actual=await main.innerText();
            expect(id+'/no-false-connecting',!/Connecting to [^\n]+…/.test(actual));
            if(!allowed)expect(id+'/refused-surface',actual.includes(denied),false);
            await audit(page,id+'/page',mainSel);
        }
        if(phone&&await rail.getAttribute('data-popout')!=='open')await page.locator('.gs26-mobile-sidebar-toggle').click();
        await rail.waitFor({state:'visible'});
        expect(id+'/rail-checklists',await link('Checklists').count(),allowed?1:0);
        expect(id+'/rail-warnings',await link('Warnings').count(),1);
        for(const entry of ['Voice Chat','Cameras & Recordings','Stream Manager']){
            expect(id+'/rail-'+entry,await link(entry).count(),role==='admin'?1:0);
        }
        const warningLabel=link('Warnings').locator('span').last();
        const baseFont=await warningLabel.evaluate(el=>parseFloat(getComputedStyle(el).fontSize));
        if(size==='narrow')await large(page,sideSel,true,2);
        const actualFont=await warningLabel.evaluate(el=>parseFloat(getComputedStyle(el).fontSize));
        expect(id+'/text-scale',Math.round(100*actualFont/baseFont),size==='narrow'?200:100);
        const surface=await rail.evaluate(el=>({viewport:[innerWidth,innerHeight],theme:matchMedia('(prefers-color-scheme: dark)').matches?'dark':'light',background:getComputedStyle(el).backgroundColor,color:getComputedStyle(el).color}));
        fixtures.push({name:id+'/surface',...surface,font:actualFont});
        expect(id+'/viewport',surface.viewport,[viewport.width,viewport.height]);expect(id+'/preferred-theme',surface.theme,theme);

        const clipped=await rail.evaluate(panel=>Array.from(panel.querySelectorAll('a[aria-label]')).flatMap(link=>{
            const span=link.querySelector('span');if(!span)return [];
            const range=document.createRange();range.selectNodeContents(span);
            const a=link.getBoundingClientRect(),s=span.getBoundingClientRect(),parent=panel.getBoundingClientRect();
            const clipsSpan=getComputedStyle(span).overflowX!=='visible';
            const left=Math.max(a.left,parent.left,clipsSpan?s.left:0),right=Math.min(a.right,parent.right,clipsSpan?s.right:innerWidth);
            const cut=Array.from(range.getClientRects()).some(r=>r.left<left-1||r.right>right+1||r.top<a.top-1||r.bottom>a.bottom+1);
            return cut?[link.getAttribute('aria-label')]:[];
        }));
        expect(id+'/full-rail-labels',clipped,[]);
        await audit(page,id+'/rail',sideSel);
        await shot(page,id+'-navigation');
        const last=link('Warnings');await rail.locator('nav').evaluate(el=>{el.scrollTop=el.scrollHeight;});
        // A click may select a page. Keyboard focus and hit-tests verify accessibility without activation.
        await page.keyboard.press('Tab');await last.focus();
        const geometry=await last.evaluate(el=>{
            const nav=el.closest('nav'),rail=el.closest('aside'),footer=rail.querySelector('footer');
            el.scrollIntoView({block:'nearest'});const r=el.getBoundingClientRect(),n=nav.getBoundingClientRect(),f=footer.getBoundingClientRect(),style=getComputedStyle(el);
            const probes=[[r.left+4,r.top+4],[r.right-4,r.bottom-4],[r.x+r.width/2,r.y+r.height/2]];
            const ring=Math.max(0,(parseFloat(style.outlineWidth)||0)+(parseFloat(style.outlineOffset)||0));
            return {ring,visible:r.top-ring>=n.top-1&&r.bottom+ring<=Math.min(n.bottom,f.top,innerHeight)+1&&r.left>=0&&r.right<=innerWidth+1,
                focus:document.activeElement===el&&el.matches(':focus-visible')&&style.outlineStyle!=='none',
                hit:probes.every(([x,y])=>el.contains(document.elementFromPoint(x,y))),navBottom:n.bottom,warningBottom:r.bottom,footerTop:f.top,navScroll:nav.scrollTop};
        });
        expect(id+'/warnings-visible-and-focused',geometry.visible&&geometry.focus&&geometry.hit);
        fixtures.push({name:id+'/warnings-geometry',...geometry});
        if(size==='short'||size==='narrow')await shot(page,id+'-warnings-focus');
        const settings=link('Settings');await page.keyboard.press('Tab');
        const settingReachable=await settings.evaluate(el=>{const r=el.getBoundingClientRect();return document.activeElement===el && el.matches(':focus-visible') && el.contains(document.elementFromPoint(r.x+r.width/2,r.y+r.height/2));});
        fixtures.push({name:id+'/settings-focus',settingReachable});
        // Footer may follow another link in the tab order. It must be reachable by keyboard.
        let reached=settingReachable;for(let step=0;step<30&&!reached;step++){await page.keyboard.press('Tab');reached=await settings.evaluate(el=>document.activeElement===el&&el.matches(':focus-visible')&&el.contains(document.elementFromPoint(el.getBoundingClientRect().x+6,el.getBoundingClientRect().y+6)));}
        expect(id+'/footer-reachable',reached);
        if(phone){await page.keyboard.press('Escape');if(await rail.getAttribute('data-popout')==='open')await page.locator('.gs26-mobile-sidebar-toggle').click();}
        if(size==='narrow')await large(page,sideSel,false,2);
        if(size==='desktop'||size==='phone')await shot(page,id+'-page');
    });
}
for(const role of principal){
    const id='picker-'+role;
    await scenario(id,{role,theme:'light',viewport:viewports.desktop,navigation:'tabs'},async({page,state})=>{
        const toggle=page.getByRole('button',{name:/Choose tab/});
        if(role==='revoked'){expect(id+'/no-picker',await toggle.count(),0);expect(id+'/no-reads',state.statuses.length,0);return;}
        await toggle.click();
        const options=page.getByRole('button',{name:'Checklists',exact:true});
        const allowed=!['signed-out','revoked'].includes(role);
        expect(id+'/listed',await options.count(),allowed?1:0);
        if(await options.count()){await options.click();await until(()=>state.statuses.length>0,'picker did not resolve checklist reads');}
        expect(id+'/internal-destination',await page.locator(mainSel).isVisible(),allowed);
        expect(id+'/internal-read',state.statuses.length>0,allowed);
    });
}
for(const theme of themes)for(const size of (repeat?['desktop']:['desktop','phone'])){
const id='documents-'+theme+'-'+size;
await scenario(id,{role:'viewer',theme,viewport:viewports[size],tab:'checklists',hold:true},async({page,state,release})=>{
    const main=page.locator(mainSel),readOnly=main.getByRole('button',{name:'Read only',exact:true});
    const update=main.getByRole('button',progress);
    await main.waitFor();
    expect(id+'/loading/no-mode-or-edits',await checklistEditControls(main),[]);
    const loading=main.getByText('Loading checklists…',{exact:true});
    // Older bundles initially show progress instead of the loading document. Record that first.
    expect(id+'/loading/notice',await loading.isVisible());
    if(!await loading.isVisible() && await readOnly.isVisible())await readOnly.click();
    await loading.waitFor();
    await audit(page,id+'/loading',mainSel);await shot(page,id+'-loading');
    state.phase='empty';release();
    await main.getByText('No checklists available.',{exact:true}).waitFor();
    await readOnly.click();
    expect(id+'/empty/read-only-pressed',await readOnly.getAttribute('aria-pressed'),'true');
    await audit(page,id+'/empty',mainSel);await shot(page,id+'-empty');
    const item=main.getByText('Verify the sample label',{exact:true}).first();
    async function currentDocument(){
        state.phase='current';
        await until(async()=>state.statuses.at(-1)===200 && await item.isVisible()
            && await main.getByText(lost,{exact:true}).count()===0
            && await main.getByText(denied,{exact:true}).count()===0,'current document did not return');
    }
    await currentDocument();await update.click();
    expect(id+'/current',await item.isVisible());await audit(page,id+'/current',mainSel);await shot(page,id+'-current');
    for(const [phase,code,reason] of [['lost',503,lost],['denied',403,denied]]){
        for(const [mode,button] of [['readonly',readOnly],['progress',update]]){
            await currentDocument();await button.click();
            expect(id+'/'+phase+'/'+mode+'/prior-mode-pressed',await button.getAttribute('aria-pressed'),'true');
            const startTicks=state.ticks;state.phase=phase;
            await until(()=>state.statuses.at(-1)===code,'missing response '+code);
            await until(async()=>(await main.textContent()).includes(reason),'missing exact station reason '+code);
            const text=await main.innerText(),stamp=id+'/'+phase+'/'+mode;
            expect(stamp+'/one-reason',text.split(reason).length-1,1);
            expect(stamp+'/no-false-connecting',!/Connecting to [^\n]+…/.test(text));
            expect(stamp+'/no-mode-or-edits',await checklistEditControls(main),[]);
            expect(stamp+'/cached-document',await item.isVisible(),phase==='lost');
            await until(()=>state.ticks>startTicks,'socket stopped during '+phase);
            expect(stamp+'/heartbeat',state.ticks>startTicks);
            await audit(page,stamp,mainSel);await shot(page,id+'-'+phase+'-'+mode);
        }
    }
    await currentDocument();expect(id+'/recovered',state.statuses.at(-1),200);
    await readOnly.click();expect(id+'/recovered/read-only',await readOnly.getAttribute('aria-pressed'),'true');
    expect(id+'/recovered/read-only-content',await item.isVisible() && await main.getByRole('checkbox').count()===0);
    await update.click();expect(id+'/recovered/progress',await update.getAttribute('aria-pressed'),'true');
    expect(id+'/recovered/progress-content',await main.getByRole('checkbox').count()>0);
    state.role='revoked';await until(()=>state.sessionRoles.includes('revoked'),'session refresh not observed');
    await delay(1100);
    const count=state.statuses.length;await delay(4100);
    expect(id+'/revoked/no-mounted-checklist',await main.count(),0);
    expect(id+'/revoked/no-checklist-link',await page.locator(sideSel+' a[aria-label="Checklists"]').count(),0);
    expect(id+'/revoked/no-further-document-reads',state.statuses.length,count);
    expect(id+'/revoked/no-progress',await page.getByRole('button',progress).count(),0);
    await shot(page,id+'-revoked');
});
}
await scenario('live-sign-out',{role:'viewer',theme:'light',viewport:viewports.desktop,tab:'checklists'},async({page,state})=>{
    const main=page.locator(mainSel);
    await main.getByText('Verify the sample label',{exact:true}).first().waitFor();
    state.role='signed-out';
    await until(()=>state.sessionRoles.includes('signed-out'),'signed-out session refresh not observed');
    await delay(1100);
    const reads=state.statuses.length;
    await delay(4100);
    expect('live-sign-out/no-later-reads',state.statuses.length,reads);
    expect('live-sign-out/no-pane',await main.count(),0);
    expect('live-sign-out/no-retained-entry',await page.getByText('Verify the sample label',{exact:true}).count(),0);
    expect('live-sign-out/no-link',await page.locator(sideSel+' a[aria-label="Checklists"]').count(),0);
    await shot(page,'session-signed-out');
});
await browser.close();
const failed=checks.filter(c=>!c.pass);
const receipt={mode:repeat?'repeat':'full',checks,fixtures,pictures,fatal};
await fs.writeFile(path.join(out,'receipt.json'),JSON.stringify(receipt,null,2)+'\n');
console.log(JSON.stringify({checks:checks.length,pass:checks.length-failed.length,fail:failed.length,fatal:fatal.length,pictures:pictures.length}));process.exitCode=fatal.length?2:failed.length?1:0;
