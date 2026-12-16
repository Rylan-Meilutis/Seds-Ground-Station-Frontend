// Local assets and synthetic station responses only. Tests explicitly implement any permitted PUT.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import {auditText} from './text-audit.mjs';

const origin = 'http://127.0.0.1:43210';
const bundle = path.resolve(process.env.GS_UI_BUNDLE || 'target/dx/groundstation_frontend/debug/web/public');
const mime = {'.html':'text/html','.js':'text/javascript','.wasm':'application/wasm','.css':'text/css','.png':'image/png','.svg':'image/svg+xml','.woff2':'font/woff2'};
const layout = {version:1,branding:{app_name:'Example bench',dashboard_title:'Example bench'},
    main_tabs:['state','calibration'],connection_tab:{sections:[]},actions_tab:{actions:[]},
    state_tab:{states:[]},data_tab:{tabs:[]}};
export const readJson = async file => JSON.parse(await fs.readFile(file,'utf8'));
export const shots = process.env.GS_UI_ARTIFACTS;
export const themes = shots ? ['light','dark'] : ['light'];

const modes = await readJson('tests/fixtures/backend-contract/station-modes/snapshot.json');
const profile = {label:'Bench',primary_interlocks:false,action_sections:[],section_labels:[],
    ground_test:'never',ground_test_settings:[],switch_note:null};
modes.modes = [{id:'normal',label:'Bench',profile}];
modes.options = modes.options.filter(mode=>mode.id==='normal');
modes.permissions = {can_change:false,can_cancel_transition:false};
const sourceSession = await readJson('tests/fixtures/backend-contract/auth/session-operator.json');
const operatingMode = {...sourceSession.operating_mode,mode_profile:profile};

export function deferred() {
    let resolve;
    const promise = new Promise(done=>{resolve=done;});
    return {promise,resolve};
}

export async function launch() {
    const {chromium} = await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
    return chromium.launch({headless:true,executablePath:process.env.CHROME_BINARY});
}

export async function openStation(browser,{theme='light',allowed=false,canEditCalibration=false,recordPaths=[],username='Example reviewer',cachedLayouts={},reply,onSocket}) {
    const session = {authenticated:true,anonymous:false,username,roles:[],
        permissions:{view_data:true,send_commands:allowed},can_view_calibration:true,can_edit_calibration:canEditCalibration,
        operating_mode:operatingMode,station_name:'Example bench'};
    const context = await browser.newContext({viewport:{width:1280,height:800},colorScheme:theme,serviceWorkers:'block'});
    const unexpected = [], errors = [], puts = [], gets = [],records=[];
    for(const name of recordPaths)assert.ok(/^\/api\/calibration\/measurement-records\/[a-z0-9_-]+\/[a-z0-9_-]+$/.test(name));
    const timers = new Set();
    await context.addInitScript(({origin,session,theme,cachedLayouts})=>{
        for(const [key,value] of Object.entries(cachedLayouts)) {
            if(key.startsWith('gs_calibration_layout_v2_'))localStorage.setItem(key,value);
        }
        Object.defineProperty(navigator,'onLine',{configurable:true,get:()=>true});
        localStorage.setItem('navigation-style','sidebar');
        localStorage.setItem('gs_theme_preset',theme==='light'?'light':'default');
        localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),
            session:{token:'fixture',session,remember_me:true}}]}));
    },{origin,session,theme,cachedLayouts});
    await context.routeWebSocket('**/*',socket=>{
        const url = new URL(socket.url());
        if(url.origin !== origin.replace('http:','ws:') || url.pathname !== '/ws')return;
        socket.onMessage(data=>{
            try { if(JSON.parse(String(data))?.cmd)unexpected.push('client command'); }
            catch { unexpected.push('unidentified socket write'); }
        });
        const timer=setInterval(()=>socket.send(JSON.stringify({ty:'NetworkTime',data:{timestamp_ms:Date.now()}})),800);
        timers.add(timer);
        const stopClock = () => {clearInterval(timer);timers.delete(timer);};
        socket.onClose(stopClock);
        onSocket?.(() => {
            stopClock();
            return socket.close({code:1000,reason:'Fixture reconnect'});
        });
    });
    await context.route('**/*',async route=>{
        const request=route.request(),url=new URL(request.url()),name=url.pathname;
        if(url.origin!==origin)return route.abort();
        if(name.startsWith('/api/')){
            const method=request.method();
            if(name==='/api/i18n/translate' && method==='POST'){
                const {target_lang,texts}=request.postDataJSON();
                assert.ok(typeof target_lang==='string' && Array.isArray(texts));
                return route.fulfill({json:{lang:target_lang,translations:Object.fromEntries(texts.map(text=>[text,text]))}});
            }
            if(method==='GET' || method==='HEAD')gets.push(name);
            else if(name==='/api/station/parameters' && method==='PUT')puts.push(request.postDataJSON());
            else if(method==='PUT' && recordPaths.includes(name))records.push({path:name,body:request.postDataJSON()});
            else {
                unexpected.push(method+' '+name);
                return route.fulfill({status:405,json:{reason:'Unexpected fixture write.'}});
            }
            const response=await reply(request,name);
            if(response?.abort)return route.abort(response.abort);
            if(response)return route.fulfill(response);
            if(method==='PUT'){
                unexpected.push('unhandled preference PUT');
                return route.fulfill({status:405,json:{reason:'Read only.'}});
            }
            const common={'/api/auth/session':session,'/api/layout':layout,'/api/station-modes':modes,
                '/api/action_policy':{key_enabled:false,software_buttons_enabled:false,controls:[]}};
            return route.fulfill({json:common[name]??[]});
        }
        const file=path.resolve(bundle,name==='/dashboard'?'index.html':name.slice(1));
        assert.ok(file.startsWith(bundle+path.sep));
        try { return await route.fulfill({body:await fs.readFile(file),contentType:mime[path.extname(file)]||'application/octet-stream'}); }
        catch(error){if(error.code!=='ENOENT')throw error;return route.fulfill({status:404,body:'Missing fixture asset'});}
    });
    const page=await context.newPage();
    page.setDefaultTimeout(8000);
    page.on('pageerror',e=>errors.push(e.message));
    await page.goto(origin+'/dashboard');
    try {
        await page.getByRole('navigation',{name:'Mission navigation'}).waitFor();
    } catch(error){
        console.error('Dashboard did not mount',JSON.stringify({errors,firstReads:gets.slice(0,15),
            visible:await page.locator('body').innerText().then(text=>text.slice(0,350))}));
        throw error;
    }
    const end=Date.now()+16000;
    while(gets.filter(p=>p==='/api/station-modes').length<2 && Date.now()<end)await page.waitForTimeout(60);
    assert.ok(gets.filter(p=>p==='/api/station-modes').length>=2,'dashboard finished station startup');
    return {page,puts,gets,records,
        assertIsolated(){assert.deepEqual(unexpected,[]);assert.deepEqual(errors,[]);},
        async close(){for(const timer of timers)clearInterval(timer);await context.close();}};
}

export async function navigate(page,label) {
    const link=page.locator('#gs26-sidebar-navigation').getByRole('link',{name:label,exact:true});
    if(!await link.isVisible()){
        const opener=page.getByRole('button',{name:'Show navigation sidebar',exact:true});
        if(await opener.isVisible())await opener.click();
    }
    await link.click();
}

async function resizeText(region,factor) {
    await region.evaluate((root,factor)=>{
        const nodes=[root,...root.querySelectorAll('*')];
        for(const el of nodes){
            if(!el.hasAttribute('data-qa-font'))continue;
            const old=el.dataset.qaFont;
            if(old)el.style.setProperty('font-size',old,el.dataset.qaPriority);
            else el.style.removeProperty('font-size');
            delete el.dataset.qaFont;delete el.dataset.qaPriority;
        }
        if(factor===1)return;
        const sizes=nodes.map(el=>parseFloat(getComputedStyle(el).fontSize));
        nodes.forEach((el,i)=>{
            el.dataset.qaFont=el.style.getPropertyValue('font-size');
            el.dataset.qaPriority=el.style.getPropertyPriority('font-size');
            el.style.setProperty('font-size',sizes[i]*factor+'px','important');
        });
    },factor);
}

// The shared audit compares text in different elements. Also catch a single button label
// colliding with its own second line when the layout keeps a fixed line height.
function overlappingButtonLines(root) {
    const findings=[];
    for(const button of root.querySelectorAll('button')){
        if(!button.checkVisibility())continue;
        const text=document.createTreeWalker(button,NodeFilter.SHOW_TEXT);
        for(let node=text.nextNode();node;node=text.nextNode()){
            if(!node.textContent.trim())continue;
            const range=document.createRange();
            range.selectNodeContents(node);
            const lines=Array.from(range.getClientRects()).filter(r=>r.width>0 && r.height>0);
            for(let i=1;i<lines.length;i++){
                const a=lines[i-1],b=lines[i];
                const overlap=a.bottom-b.top;
                if(b.top>a.top+1 && overlap>Math.min(a.height,b.height)/3){
                    findings.push(button.innerText.replace(/\s+/g,' ').trim());
                    break;
                }
            }
        }
    }
    return [...new Set(findings)];
}

// Ask this browser for the native width of just the visible caption, including its own arrow.
function selectedOptionWidth(field) {
    const probe=field.cloneNode(false);
    probe.removeAttribute('id');
    probe.tabIndex=-1;
    probe.setAttribute('aria-hidden','true');
    probe.append(new Option(field.selectedOptions[0].textContent));
    probe.style.setProperty('position','absolute','important');
    probe.style.setProperty('visibility','hidden','important');
    probe.style.setProperty('width','max-content','important');
    probe.style.setProperty('min-width','0','important');
    probe.style.setProperty('max-width','none','important');
    field.after(probe);
    try {
        return {actual:field.getBoundingClientRect().width,required:probe.getBoundingClientRect().width};
    } finally {probe.remove();}
}

export async function capture(page,selector,state,theme,focus,selectedOption,checkFrame,scales=shots?[1,2]:[1]) {
    const region=page.locator(selector);
    await region.waitFor({state:'visible'});
    if(shots)await fs.mkdir(shots,{recursive:true});
    for(const [width,height] of (shots?[[1280,800],[430,932],[375,812],[320,800]]:[[430,932],[320,800]])){
        await page.setViewportSize({width,height});
        for(const scale of scales){
            await resizeText(region,scale);
            await region.scrollIntoViewIfNeeded();
            if(selectedOption){
                const option=await selectedOption.evaluate(selectedOptionWidth);
                if(option.actual+1<option.required){
                    console.error('FAIL selected caption',JSON.stringify({state,theme,width,scale,option}));
                    process.exitCode=1;
                }
            }
            const audit=await page.evaluate(auditText,{root:selector});
            const buttonLines=await region.evaluate(overlappingButtonLines);
            if(buttonLines.length){
                console.error('FAIL button lines',JSON.stringify({state,theme,width,scale,buttonLines}));
                process.exitCode=1;
            }
            if(audit.error || audit.walls.length || audit.overlaps.length){
                console.error('FAIL layout',JSON.stringify({state,theme,width,scale,audit}));
                process.exitCode=1;
            }
            const bounds=await region.boundingBox();
            const pageFits=await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth);
            if(!bounds || bounds.x < -1 || bounds.x+bounds.width > width+1 || !pageFits){
                console.error('FAIL bounds',JSON.stringify({state,theme,width,scale,bounds,pageFits}));
                process.exitCode=1;
            }
            if(shots && focus)await focus.evaluate(node=>node.scrollIntoView({block:'center',inline:'nearest'}));
            if(checkFrame)await checkFrame({state,theme,width,scale});
            if(shots)await page.screenshot({path:path.join(shots,[state,theme,width,scale+'x'].join('-')+'.png'),animations:'disabled'});
        }
    }
    await resizeText(region,1);
    await page.setViewportSize({width:1280,height:800});
}
