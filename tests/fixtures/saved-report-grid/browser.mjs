// Serve the real app locally and intercept every station and socket request.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import {auditText} from '../../lib/text-audit.mjs';

const root = path.resolve(process.env.GS_UI_BUNDLE || 'target/dx/groundstation_frontend/debug/web/public');
const origin = 'http://127.0.0.1:43210';
const shots = process.env.GS_UI_ARTIFACTS;
export const themes = shots ? ['light','dark'] : ['light'];
const preset = async name => JSON.parse(await fs.readFile('tests/fixtures/backend-contract/'+name+'.json','utf8'));
const modes = await preset('station-modes/snapshot');
const baseSession = await preset('auth/session-operator');
const profile = {label:'Archive',primary_interlocks:false,action_sections:[],section_labels:[],
    ground_test:'never',ground_test_settings:[],switch_note:null};
modes.modes=[{id:'normal',label:'Archive',profile}];
modes.options=modes.options.filter(row=>row.id==='normal');
modes.permissions={can_change:false,can_cancel_transition:false};
const viewer={username:'Archive reader',authenticated:true,anonymous:false,roles:[],
    permissions:{view_data:true,send_commands:false},can_view_calibration:false,can_edit_calibration:false,
    station_name:'Sample archive',operating_mode:{...baseSession.operating_mode,mode_profile:profile}};
const layout={version:1,branding:{app_name:'Sample archive',dashboard_title:'Sample archive'},
    main_tabs:['state','data'],connection_tab:{sections:[]},actions_tab:{actions:[]},state_tab:{states:[]},data_tab:{tabs:[]}};
const types={'.html':'text/html','.js':'text/javascript','.wasm':'application/wasm','.css':'text/css',
    '.png':'image/png','.svg':'image/svg+xml','.woff2':'font/woff2'};
export async function browser(){
    const {chromium}=await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
    return chromium.launch({headless:true,executablePath:process.env.CHROME_BINARY});
}
export async function until(check, why){
    const end=Date.now()+15000;
    while(Date.now()<end){if(await check())return;await new Promise(r=>setTimeout(r,45));}
    assert.fail('Timed out waiting for '+why);
}
export async function openApp(chromium,peer,theme){
    const context=await chromium.newContext({viewport:{width:1280,height:800},colorScheme:theme,timezoneId:'UTC',serviceWorkers:'block'});
    const reads=[],writes=[],errors=[],sockets=new Set(),timers=new Set();
    let connected=true;
    await context.addInitScript(({origin,viewer,theme})=>{
        if(location.origin !== origin)return;
        Object.defineProperty(navigator,'onLine',{get:()=>true,configurable:true});
        localStorage.setItem('navigation-style','sidebar');
        localStorage.setItem('gs_theme_preset',theme==='light'?'light':'default');
        localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),
            session:{token:'synthetic-archive-reader',session:viewer,remember_me:true}}]}));
    },{origin,viewer,theme});
    await context.routeWebSocket('**/*',socket=>{
        const url=new URL(socket.url());
        if(!connected||url.origin!==origin.replace('http:','ws:')||url.pathname!=='/ws'){
            socket.close({code:1000,reason:'Fixture connection closed'});return;
        }
        sockets.add(socket);
        queueMicrotask(()=>{
            const message=peer.initial?.();
            if(sockets.has(socket)&&message)socket.send(JSON.stringify(message));
        });
        socket.onMessage(payload=>{
            try{if(JSON.parse(String(payload))?.cmd)writes.push('Unexpected socket command');}
            catch{writes.push('Unrecognized socket message');}
        });
        const timer=setInterval(()=>socket.send(JSON.stringify({ty:'NetworkTime',data:{timestamp_ms:Date.now()}})),700);
        timers.add(timer);
        socket.onClose(()=>{clearInterval(timer);timers.delete(timer);sockets.delete(socket);});
    });
    await context.route('**/*',async route=>{
        const request=route.request(),url=new URL(request.url()),name=url.pathname,method=request.method();
        if(url.origin!==origin)return route.abort();
        if(name.startsWith('/api/')){
            if(!connected)return route.abort('connectionfailed');
            if(name==='/api/i18n/translate'&&method==='POST'){
                const {texts,target_lang}=request.postDataJSON();
                return route.fulfill({json:{lang:target_lang,translations:Object.fromEntries(texts.map(text=>[text,text]))}});
            }
            if(method!=='GET'&&method!=='HEAD'){writes.push(method+' '+name);return route.fulfill({status:405,body:'Metadata only'});}
            reads.push(name);
            const result=await peer.read(name);
            if(result)return route.fulfill(result);
            const common={'/api/auth/session':viewer,'/api/layout':layout,'/api/station-modes':modes,
                '/api/action_policy':{controls:[],key_enabled:false,software_buttons_enabled:false}};
            return route.fulfill({json:common[name]??[]});
        }
        const file=path.resolve(root,name==='/dashboard'?'index.html':name.slice(1));
        assert.ok(file.startsWith(root+path.sep));
        try{return await route.fulfill({body:await fs.readFile(file),contentType:types[path.extname(file)]||'application/octet-stream'});}
        catch(error){if(error.code!=='ENOENT')throw error;return route.fulfill({status:404,body:'Unknown fixture asset'});}
    });
    const page=await context.newPage();
    page.setDefaultTimeout(8000);
    page.on('pageerror',e=>errors.push(e.message));
    await page.goto(origin+'/dashboard');
    await page.getByRole('navigation',{name:'Mission navigation'}).waitFor({timeout:22000});
    await until(()=>sockets.size>0 && reads.filter(p=>p==='/api/station-modes').length>=2,'connected archive session');
    return {page,reads,writes,errors,
        async tab(label){
            const item=page.locator('#gs26-sidebar-navigation').getByRole('link',{name:label,exact:true});
            if(!await item.isVisible())await page.getByRole('button',{name:'Show navigation sidebar',exact:true}).click();
            await item.click();
        },
        publish(ty,data){for(const socket of sockets)socket.send(JSON.stringify({ty,data}));},
        disconnect(){connected=false;for(const socket of sockets)socket.close({code:1000,reason:'Synthetic archive disconnected'});},
        reconnect(){connected=true;},
        connected(){return sockets.size>0;},
        assertReadOnly(){assert.deepEqual(writes,[]);assert.deepEqual(errors,[]);},
        async close(){for(const timer of timers)clearInterval(timer);await context.close();}
    };
}
async function scale(region, factor){
    await region.evaluate((root,factor)=>{
        const nodes=[root,...root.querySelectorAll('*')];
        for(const el of nodes.filter(n=>n.hasAttribute('data-qa-report-font'))){
            if(el.dataset.qaReportFont)el.style.setProperty('font-size',el.dataset.qaReportFont,el.dataset.qaReportPriority);
            else el.style.removeProperty('font-size');
            delete el.dataset.qaReportFont;delete el.dataset.qaReportPriority;
        }
        if(factor===1)return;
        const sizes=nodes.map(el=>parseFloat(getComputedStyle(el).fontSize));
        for(const [i,el] of nodes.entries()){
            el.dataset.qaReportFont=el.style.getPropertyValue('font-size');
            el.dataset.qaReportPriority=el.style.getPropertyPriority('font-size');
            el.style.setProperty('font-size',sizes[i]*factor+'px','important');
        }
    },factor);
}
export async function capture(page,selector,label,theme,scaleSelector=selector,inspect){
    const region=page.locator(selector);
    const scaleRegion=page.locator(scaleSelector);
    await region.waitFor();
    if(shots)await fs.mkdir(shots,{recursive:true});
    for(const [width,height] of shots?[[1280,800],[430,932],[375,812],[320,800]]:[[430,932],[320,800]]){
        await page.setViewportSize({width,height});
        for(const factor of [1,2]){
            await scale(scaleRegion,factor);await region.scrollIntoViewIfNeeded();
            if(inspect)await inspect(page,width,factor);
            const bounds=await region.boundingBox();
            const splitWords = await region.locator('dt, dd').evaluateAll(fields => {
                const split = [];
                for (const field of fields) {
                    const walker = document.createTreeWalker(field, NodeFilter.SHOW_TEXT);
                    for (let text = walker.nextNode(); text; text = walker.nextNode()) {
                        for (const word of text.data.matchAll(/[\p{L}\p{N}]+/gu)) {
                            const range = document.createRange();
                            range.setStart(text, word.index);
                            range.setEnd(text, word.index + word[0].length);
                            const lines = [...range.getClientRects()].filter(rect => rect.width > 0);
                            if (lines.some(rect => Math.abs(rect.top - lines[0].top) > 1)) split.push(word[0]);
                        }
                    }
                }
                return split;
            });
            const backFits = await page.locator('[data-archive-back]').evaluateAll(buttons => buttons.every(button => {
                const bounds = button.getBoundingClientRect();
                const range = document.createRange();
                range.selectNodeContents(button);
                const lines = Array.from(range.getClientRects()).filter(line => line.width > 0);
                return lines.every((line, index) => line.top >= bounds.top - 1 &&
                    line.bottom <= bounds.bottom + 1 && (!index || lines[index - 1].bottom <= line.top + 1));
            }));
            assert.ok(backFits, `Back button has overlapping or clipped text at ${width}px, ${factor * 100}%.`);
            // The browser accepts the resolved element even when Playwright used a text selector.
            const element = await region.elementHandle();
            const audit = await page.evaluate(auditText, {root:element}).finally(() => element.dispose());
            const scroll=await page.evaluate(()=>document.documentElement.scrollWidth>innerWidth);
            const clipped=await region.evaluate(el=>{
                const bounds=el.getBoundingClientRect();
                const walker=document.createTreeWalker(el,NodeFilter.SHOW_TEXT);
                const problems=[];
                for(let node=walker.nextNode();node;node=walker.nextNode()){
                    if(!node.textContent.trim()||!node.parentElement.checkVisibility())continue;
                    const range=document.createRange();range.selectNodeContents(node);
                    for(const line of range.getClientRects()){
                        if(line.width && (line.left<bounds.left-2||line.right>bounds.right+2||line.right>innerWidth+2||line.left< -2)){
                            problems.push(node.textContent.trim());break;
                        }
                    }
                }
                return problems;
            });
            if(!bounds||bounds.x< -1||bounds.x+bounds.width>width+1||scroll||clipped.length||splitWords.length||audit.error||audit.walls.length||audit.overlaps.length){
                console.error('FAIL layout',JSON.stringify({label,theme,width,factor,bounds,scroll,clipped,splitWords,audit}));process.exitCode=1;
            }
            if(shots)await page.screenshot({path:path.join(shots,[label,theme,width,factor+'x'].join('-')+'.png'),animations:'disabled'});
        }
    }
    await scale(scaleRegion,1);await page.setViewportSize({width:1280,height:800});
}
