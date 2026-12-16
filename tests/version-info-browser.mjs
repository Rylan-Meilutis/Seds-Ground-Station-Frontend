// Run against a real web build. The station and its coverage, credits and layout
// come from local read-only fixtures. No external service is contacted.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import {auditText} from './lib/text-audit.mjs';

const {chromium}=await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const bundle=path.resolve(process.env.GS_UI_BUNDLE || 'target/dx/groundstation_frontend/debug/web/public');
const shots=process.env.GS_UI_ARTIFACTS;
const origin='http://127.0.0.1:43210';
const example=async name=>JSON.parse(await fs.readFile(`docs/api-examples/${name}.json`,'utf8'));
const layout=await example('layout.full');
const session={...await example('auth-session.anonymous'),authenticated:true,anonymous:false,
    username:'reviewer',roles:['observer'],permissions:{view_data:true,send_commands:false}};
const credit={id:'example',kind:'map_data',name:'Sample map source',text:'Sample imagery attribution.'};
const secondCredit={id:'sample-software',kind:'software',name:credit.name,text:'Sample software attribution.'};
const types={'.html':'text/html','.js':'text/javascript','.wasm':'application/wasm','.css':'text/css','.svg':'image/svg+xml','.png':'image/png'};
const browser=await chromium.launch({headless:true,executablePath:process.env.CHROME_BINARY});
try {
    if(shots)await fs.mkdir(shots,{recursive:true});
    for(const scheme of (shots?['light','dark']:['light'])){
        const context=await browser.newContext({viewport:{width:1280,height:800},colorScheme:scheme,serviceWorkers:'block'});
        let terrainReads=0, creditsReads=0, releaseCredits, response;
        let waitForCredits;
        await context.addInitScript(({session,origin,scheme})=>{
            localStorage.setItem('navigation-style','sidebar');
            localStorage.setItem('gs_theme_preset',scheme==='light'?'light':'default');
            localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'fixture',session,remember_me:true}}]}));
        },{session,origin,scheme});
        await context.routeWebSocket('**/*',()=>{});
        await context.route('**/*',async route=>{
            const url=new URL(route.request().url()),name=url.pathname;
            if(url.origin!==origin)return route.abort();
            if(name==='/api/credits'){creditsReads++;await waitForCredits;return route.fulfill(response);}
            if(name==='/api/terrain/status'){
                terrainReads++;
                return route.fulfill({json:{dem:{available:true},imagery:{available:true},check:{lat_deg:0,lon_deg:0,radius_m:1000,dem:[],imagery:[]},download_hint:'Sample coverage hint'}});
            }
            if(name.startsWith('/api/') && route.request().method()!=='GET')return route.abort();
            if(name.startsWith('/api/'))return route.fulfill({json:({'/api/auth/session':session,'/api/layout':layout})[name]??[]});
            const file=path.resolve(bundle,name==='/dashboard'?'index.html':name.slice(1));
            assert.ok(file.startsWith(bundle+path.sep));
            try{return await route.fulfill({body:await fs.readFile(file),contentType:types[path.extname(file)]||'application/octet-stream'});}
            catch(e){if(e.code!=='ENOENT')throw e;return route.fulfill({status:404,body:'Missing asset'});}
        });
        const page=await context.newPage();
        await page.goto(origin+'/dashboard');
        await page.getByRole('navigation',{name:'Mission navigation'}).waitFor();
        async function open(){
            let button=page.getByRole('button',{name:'Version',exact:true});
            if(!await button.isVisible())await page.getByText('Tools',{exact:true}).filter({visible:true}).first().click();
            await button.click();
            await page.getByRole('heading',{name:'Version',exact:true}).waitFor();
        }
        async function capture(state){
            const version=page.getByRole('heading',{name:'Version',exact:true}).locator('..');
            const backdrop=version.locator('../..');
            await version.getByText('Runtime',{exact:true}).first().waitFor();
            await version.getByText('Critical Package Info',{exact:true}).waitFor();
            assert.equal(await version.locator('.gs26-offline-map-status').count(),0,'Version must not display terrain inventory');
            assert.equal(terrainReads,0,'Version must not fetch terrain inventory');
            if(!shots)return;
            // The page has no CSS text-size control. Enlarge its actual computed
            // text in the fixture to exercise 200% text at each viewport.
            for(const [width,height] of [[1280,800],[430,932],[375,812],[320,800]]){
                await page.setViewportSize({width,height});
                for(const scale of [1,2]){
                    await version.evaluate((root,scale)=>{
                        for(const el of root.querySelectorAll('[data-original-font]')){el.style.fontSize=el.dataset.originalFont;delete el.dataset.originalFont;}
                        if(scale===2){
                            const text=[...root.querySelectorAll('*')].filter(el=>[...el.childNodes].some(node=>node.nodeType===3 && node.textContent.trim()));
                            const sizes=text.map(el=>parseFloat(getComputedStyle(el).fontSize));
                            text.forEach((el,i)=>{el.dataset.originalFont=el.style.fontSize;el.style.fontSize=2*sizes[i]+'px';});
                        }
                        root.dataset.testVersion='true';
                    },scale);
                    assert.equal(await page.evaluate(()=>document.documentElement.scrollWidth>innerWidth),false);
                    const audit=await page.evaluate(auditText,{root:'[data-test-version]'});
                    assert.deepEqual(audit,{walls:[],overlaps:[]},JSON.stringify({state,scheme,width,scale,audit}));
                    await backdrop.evaluate(node=>node.scrollTop=0);
                    await page.screenshot({path:path.join(shots,`${state}-${scheme}-${width}-${scale}x.png`)});
                    if(state==='populated'){
                        await backdrop.evaluate(node=>node.scrollTop=node.scrollHeight);
                        assert.ok(await backdrop.evaluate(node=>node.scrollTop>0 || node.scrollHeight<=node.clientHeight));
                        await page.screenshot({path:path.join(shots,`credits-${scheme}-${width}-${scale}x.png`)});
                        await backdrop.evaluate(node=>node.scrollTop=0);
                    }
                }
            }
            await page.setViewportSize({width:1280,height:800});
        }
        for(const [kind,reply] of [['populated',{json:{credits:[credit,secondCredit]}}],['empty',{json:{credits:[]}}],['unavailable',{status:503,body:'Unavailable'}],['forbidden',{status:403,body:'Permission required'}]]){
            response=reply;
            waitForCredits=new Promise(resolve=>{releaseCredits=resolve;});
            let pending=page.waitForRequest(r=>new URL(r.url()).pathname==='/api/credits');
            await open(); await pending;
            if(kind==='populated')await capture('loading');
            const received=page.waitForResponse(r=>new URL(r.url()).pathname==='/api/credits');
            releaseCredits();await received;
            if(kind==='populated'){
                await page.getByText(credit.text,{exact:true}).waitFor();
                await page.getByText(secondCredit.text,{exact:true}).waitFor();
                assert.equal(await page.getByRole('listitem').getByText(credit.name,{exact:true}).count(),2);
            }
            else assert.equal(await page.locator('.gs26-station-credits').count(),0,'missing attribution has no entries');
            await capture(kind);
            const overlay=page.getByRole('heading',{name:'Version',exact:true}).locator('../..');
            await overlay.getByRole('button',{name:'Close',exact:true}).click();
            await page.getByRole('heading',{name:'Version',exact:true}).waitFor({state:'detached'});
        }
        assert.equal(creditsReads,4,'each visit loads fresh credits');
        // The map is opened after the Version checks so it owns any coverage reads.
        const mapCoverage=page.waitForRequest(r=>new URL(r.url()).pathname==='/api/terrain/status',{timeout:10000});
        await page.getByRole('link',{name:'Recovery Map',exact:true}).click();
        await mapCoverage;
        assert.ok(terrainReads>0,'Map still reads the coverage endpoint');
        console.log('PASS Version loading, populated, empty, unavailable and forbidden credits, zero Version terrain requests and Map coverage preserved ('+scheme+')');
        await context.close();
    }
} finally {await browser.close();}
