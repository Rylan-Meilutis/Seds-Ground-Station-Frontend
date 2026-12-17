// Exercise the compiled navigation against the existing in-memory reader.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import fs from 'node:fs/promises';
import path from 'node:path';
import {origin, reader} from './fixtures/simulator-archive/reader.mjs';
import {closeSettings, openLayoutEditor, openSettingsSection} from './layout-editor-helpers.mjs';
import {large} from './lib/phone-width.mjs';
import {auditText} from './lib/text-audit.mjs';

const {chromium}=await import(process.env.PLAYWRIGHT_MODULE||'playwright');
assert.ok(process.env.GS_UI_BUNDLE && process.env.GS_UI_ARTIFACTS,'Provide the sealed bundle and an empty artifact directory');
const bundle=path.resolve(process.env.GS_UI_BUNDLE), out=path.resolve(process.env.GS_UI_ARTIFACTS);
const before=process.env.GS_ICON_BEFORE==='1';
const menu=await fs.readFile(new URL('../icons/menu/flightforge.svg',import.meta.url),'utf8');
const menuPaths=[...menu.matchAll(/<path\b[^>]*?\sd="([^"]+)"/g)].map(match=>match[1]);
assert.ok(menuPaths.length,'The menu asset must contain SVG paths');
const flask=['M9 3h6 M10 3v6l-6 10a1.5 1.5 0 0 0 1.3 2h13.4a1.5 1.5 0 0 0 1.3-2l-6-10V3 M7 15h10'];
const cases=[
    {id:'labelled-station',reply:{provider:'station',label:'FlightForge',title:'Simulator · FlightForge'},
        tab:'simulator',name:'FlightForge',heading:'Simulator · FlightForge',icon:'flightforge'},
    {id:'explicit-provider',reply:{provider:'flightforge',label:'FlightForge'},
        tab:'flightforge',name:'FlightForge',heading:'FlightForge',icon:'flightforge'},
    {id:'station',reply:{provider:'station',label:'Simulator'},tab:'simulator',name:'Simulator',heading:'Simulator',icon:'simulator'},
    {id:'missing-provider',reply:null,tab:'simulator',name:'Simulator',heading:'Simulator',icon:'simulator'},
];
const widths=new Map([[320,568],[375,812],[430,932],[768,1024],[1280,800]]);
const fixtures={version:1,branding:{app_name:'Library desk',dashboard_title:'Library desk'},
    main_tabs:['errors','simulator'],connection_tab:{sections:[]},actions_tab:{actions:[]},state_tab:{states:[]},data_tab:{tabs:[]}};
const proof={before,menuSha256:createHash('sha256').update(menu).digest('hex'),frames:[],contexts:[],issues:[]};
const byName=(scope,role,name)=>scope.getByRole(role,{name,exact:true});

// Only separators can differ. Every command, sign, coordinate and subpath remains significant.
function paths(value){return value.map(d=>typeof d==='string'?d.trim().replace(/[\s,]+/g,' '):null);}

function observe(el,{label,collapsed}) {
    const svgs=[...el.querySelectorAll('svg')];
    const icon=svgs[0];
    const rect=r=>({left:r.left,top:r.top,right:r.right,bottom:r.bottom,width:r.width,height:r.height});
    function contrast(path){
        const context=document.createElement('canvas').getContext('2d');
        const paint=color=>{context.fillStyle=color;context.fillRect(0,0,1,1);};
        const luminance=()=>{
            const rgb=[...context.getImageData(0,0,1,1).data].slice(0,3).map(c=>c/255)
                .map(c=>c<=.04045?c/12.92:((c+.055)/1.055)**2.4);
            return rgb[0]*.2126+rgb[1]*.7152+rgb[2]*.0722;
        };
        const ancestors=[];
        for(let node=path;node;node=node.parentElement)ancestors.push(node);
        paint('white');
        for(const node of ancestors.reverse())paint(getComputedStyle(node).backgroundColor);
        const background=luminance();
        paint(getComputedStyle(path).stroke);
        const stroke=luminance();
        return (Math.max(background,stroke)+.05)/(Math.min(background,stroke)+.05);
    }
    function clipped(start,box){
        const clip={left:0,top:0,right:innerWidth,bottom:innerHeight};
        for(let node=start;node;node=node.parentElement){
            const bounds=node.getBoundingClientRect(),style=getComputedStyle(node);
            if(style.overflowX!=='visible'){
                clip.left=Math.max(clip.left,bounds.left+node.clientLeft);
                clip.right=Math.min(clip.right,bounds.left+node.clientLeft+node.clientWidth);
            }
            if(style.overflowY!=='visible'){
                clip.top=Math.max(clip.top,bounds.top+node.clientTop);
                clip.bottom=Math.min(clip.bottom,bounds.top+node.clientTop+node.clientHeight);
            }
        }
        return box.left<clip.left-1||box.right>clip.right+1||box.top<clip.top-1||box.bottom>clip.bottom+1;
    }
    const walker=document.createTreeWalker(el,NodeFilter.SHOW_TEXT);
    const glyphs=[];
    for(let node=walker.nextNode();node;node=walker.nextNode()){
        if(node.data.trim()!==label)continue;
        const range=document.createRange();range.selectNodeContents(node);
        for(const box of range.getClientRects()){
            if(box.width && box.height)glyphs.push({box:rect(box),clipped:clipped(node.parentElement,box)});
        }
    }
    const issues=[];
    if(collapsed ? glyphs.length!==0 : glyphs.length!==1 || glyphs.some(g=>g.clipped))issues.push('Caption visibility or clipping');
    let box=null;
    if(icon){
        const bounds=icon.getBoundingClientRect();box=rect(bounds);
        if(bounds.width<12||bounds.height<12||clipped(icon.parentElement,bounds))issues.push('Icon size or clipping');
        const hit=document.elementFromPoint(bounds.left+bounds.width/2,bounds.top+bounds.height/2);
        if(!hit||(!el.contains(hit)&&!hit.contains(el)))issues.push('Icon is covered');
        if(glyphs.some(({box:r})=>Math.min(bounds.right,r.right)-Math.max(bounds.left,r.left)>1 &&
            Math.min(bounds.bottom,r.bottom)-Math.max(bounds.top,r.top)>1))issues.push('Icon overlaps caption');
    }
    return {font:parseFloat(getComputedStyle(el).fontSize),glyphs,box,issues,icons:svgs.map(svg=>({
        key:svg.dataset.simulatorIcon??null,hidden:svg.getAttribute('aria-hidden'),viewBox:svg.getAttribute('viewBox'),
        paths:[...svg.querySelectorAll('path')].map(p=>p.getAttribute('d')),
        strokes:[...svg.querySelectorAll('path')].map(p=>({contrast:contrast(p),stroke:getComputedStyle(p).stroke,
            color:getComputedStyle(p).color,fill:getComputedStyle(p).fill,width:parseFloat(getComputedStyle(p).strokeWidth)})),
    }))};
}

async function run(browser,fixture,width,height,theme){
    const peer=await reader(browser,bundle,theme);
    const {page}=peer;
    const mobile=width<=900;
    let metadataReads=0, layoutReads=0;
    const unexpectedSockets=[];
    const rail='#gs26-sidebar-navigation', picker='#dashboard-tab-picker', title='.gs26-header-title';
    const oldKind=(surface)=>{
        if(['header','picker','picker-header'].includes(surface))return null;
        if(surface==='settings-pages')return 'simulator';
        return fixture.tab==='flightforge'?'flightforge':'simulator';
    };
    async function picture(surface,target,scope){
        const caption=fixture.name, collapsed=surface==='collapsed';
        const expected=before?oldKind(surface):fixture.icon;
        const captionIcon=['header','picker','picker-header'].includes(surface);
        await target.waitFor({state:'visible'});
        assert.equal(await target.count(),1,surface+' has one target');
        const normal=await target.evaluate(el=>parseFloat(getComputedStyle(el).fontSize));
        for(const scale of [1,2]){
            try{
                if(scale===2)await large(page,scope,true,2);
                await target.scrollIntoViewIfNeeded();
                await page.evaluate(()=>new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(done))));
                const state=await target.evaluate(observe,{label:caption,collapsed});
                const issues=[...state.issues];
                if(Math.abs(state.font/normal-scale)>.015)issues.push('Text scale');
                if(state.icons.length!==(expected?1:0))issues.push('Unexpected icon count');
                if(expected && state.icons.length===1){
                    const svg=state.icons[0], reference=expected==='flightforge'?menuPaths:flask;
                    if(JSON.stringify(paths(svg.paths))!==JSON.stringify(paths(reference)))issues.push('SVG path mismatch');
                    if(svg.viewBox!=='0 0 24 24'||svg.hidden!=='true')issues.push('View box or accessible label');
                    if(captionIcon && svg.key!==expected)issues.push('Caption icon key');
                    if(svg.strokes.some(s=>s.fill!=='none'||s.stroke!==s.color||s.width<=0))issues.push('Monochrome stroke');
                    if(svg.strokes.some(s=>s.contrast<3))issues.push('Icon contrast below 3:1');
                }
                const audit=await page.evaluate(auditText,{root:await target.elementHandle()});
                if(audit.error||audit.walls.length||audit.overlaps.length)issues.push('Text audit');
                const filename=[fixture.id,surface,theme,width,scale+'x'].join('-')+'.png';
                await page.screenshot({path:path.join(out,filename),animations:'disabled'});
                proof.frames.push({filename,fixture:fixture.id,surface,width,theme,scale,expected,
                    observed:state,audit,issues});
                for(const issue of issues)proof.issues.push(filename+': '+issue);
            }finally{if(scale===2)await large(page,scope,false);}
        }
    }
    async function openRail(){
        if(mobile && await page.locator(rail).getAttribute('data-popout')!=='open'){
            await byName(page,'button','Show navigation sidebar').click();
        }
        await page.locator(rail+' nav').waitFor();
    }
    async function verifyPage(){
        const pane=page.locator('[data-workspace-pane="primary"][data-workspace-tab="'+fixture.tab+'"]');
        await byName(pane,'heading',fixture.heading).first().waitFor();
        if(fixture.icon==='simulator'){
            const visible=await page.locator('svg:visible').evaluateAll(svgs=>svgs.map(svg=>
                [...svg.querySelectorAll('path')].map(p=>p.getAttribute('d'))));
            assert.ok(!visible.some(svg=>JSON.stringify(paths(svg))===JSON.stringify(paths(menuPaths))),
                'A station with the default simulator has no visible FlightForge mark');
        }
    }
    try{
        await page.setViewportSize({width,height});
        await page.routeWebSocket(url=>url.host!==new URL(origin).host || !['/ws','/_dioxus'].includes(url.pathname),ws=>{
            unexpectedSockets.push(new URL(ws.url()).pathname);ws.close();
        });
        await page.route(origin+'/api/layout',route=>{
            if(route.request().method()!=='GET')return route.fallback();
            layoutReads++;
            return route.fulfill({json:fixtures});
        });
        await page.route(origin+'/api/station/simulator',route=>{
            if(route.request().method()!=='GET')return route.fallback();
            metadataReads++;
            return fixture.reply?route.fulfill({json:fixture.reply}):route.fulfill({status:404,body:''});
        });
        const response=page.waitForResponse(r=>r.url()===origin+'/api/station/simulator');
        await page.goto(origin+'/dashboard');
        assert.equal((await response).status(),fixture.reply?200:404);
        await openRail();
        const nav=page.getByRole('navigation',{name:'Mission navigation'});
        const link=byName(nav,'link',fixture.name);
        await link.waitFor();
        assert.equal(await byName(nav,'link',fixture.name==='Simulator'?'FlightForge':'Simulator').count(),0);
        if(!mobile && await page.locator(rail).getAttribute('data-collapsed')==='true'){
            await byName(page.locator(rail),'button','Expand sidebar').click();
        }
        await picture(mobile?'mobile-rail':'expanded',link,rail);
        if(!mobile){
            await byName(page.locator(rail),'button','Collapse sidebar').click();
            await picture('collapsed',link,rail);
        }
        await link.click();
        await verifyPage();
        await picture('header',page.locator(title+' .gs26-desktop-tab-title'),title);

        await openRail();
        await byName(page.locator(rail),'link','Settings').click();
        await openLayoutEditor(page,'pages');
        const editor=page.locator('#gs26-layout-editor'), row=editor.locator('[data-ld-item="simulator"]');
        await row.getByText(fixture.name,{exact:true}).waitFor();
        await picture('settings-pages',row,'#gs26-layout-editor');
        await byName(editor,'button','Back to Settings').first().click();
        await openSettingsSection(page,'layout');
        await byName(page,'combobox','Navigation').selectOption('tabs');
        await closeSettings(page);

        const choose=page.locator(title+' .gs26-title-tab-toggle');
        await choose.click();
        await byName(page.locator(picker),'button','Errors').click();
        await page.locator('[data-workspace-pane="primary"][data-workspace-tab="errors"]').waitFor();
        await choose.click();
        const option=byName(page.locator(picker),'button',fixture.name);
        assert.equal(await byName(page.locator(picker),'button',fixture.name==='Simulator'?'FlightForge':'Simulator').count(),0);
        await picture('picker',option,picker);
        await option.click();
        await verifyPage();
        assert.equal(await choose.getAttribute('aria-label'),'Choose tab · '+fixture.name);
        await picture('picker-header',choose,title);
        assert.ok(layoutReads>0 && metadataReads>0,'Both the synthetic layout and provider metadata were read');
        assert.deepEqual([peer.mutations,peer.foreign,peer.unhandled,peer.errors,unexpectedSockets],[[],[],[],[],[]]);
        proof.contexts.push({fixture:fixture.id,theme,width,tab:fixture.tab,layout:fixtures.main_tabs,
            layoutReads,metadataReads,unexpectedTraffic:0});
    }finally{await peer.close();}
}

await fs.mkdir(out,{recursive:true});
assert.deepEqual(await fs.readdir(out),[],'Use a new artifact directory');
const browser=await chromium.launch({headless:true,executablePath:process.env.CHROME_BINARY||undefined});
try{
    const themes=process.env.GS_ICON_THEME?[process.env.GS_ICON_THEME]:['light','dark'];
    const selected=process.env.GS_ICON_WIDTH?[Number(process.env.GS_ICON_WIDTH)]:[...widths.keys()];
    assert.ok(themes.every(t=>['dark','light'].includes(t)) && selected.every(w=>widths.has(w)));
    for(const theme of themes)for(const width of selected)for(const fixture of cases){
        await run(browser,fixture,width,widths.get(width),theme);
    }
    assert.equal(proof.frames.length,themes.length*cases.length*selected.reduce((n,w)=>n+(w>900?12:10),0));
    assert.deepEqual(proof.issues,[],'Icon artwork, geometry and text');
    console.log('PASS '+proof.contexts.length+' local provider contexts and '+proof.frames.length+' icon frames');
}finally{
    try{await fs.writeFile(path.join(out,'icons.json'),JSON.stringify(proof,null,2)+'\n');}
    finally{await browser.close();}
}
