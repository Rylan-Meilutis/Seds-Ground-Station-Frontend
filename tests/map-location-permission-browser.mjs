// Real compiled map with an invented read-only station and an in-page fake location provider.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import {auditText} from './lib/text-audit.mjs';
const {chromium} = await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const root = path.resolve(process.env.GS_UI_BUNDLE || 'target/dx/groundstation_frontend/debug/web/public');
const out = process.env.GS_UI_ARTIFACTS;
const before = process.env.GS_UI_PHASE === 'before';
const origin = 'http://127.0.0.1:43210';
const fixture = async id => JSON.parse(await fs.readFile('tests/fixtures/backend-contract/' + id + '.json'));
const baseSession = await fixture('auth/session-operator');
const modes = await fixture('station-modes/snapshot');
const profile = {label:'Map',primary_interlocks:false,action_sections:[],section_labels:[],ground_test:'never',ground_test_settings:[],switch_note:null};
modes.modes = [{id:'normal',label:'Map',profile}];
modes.options = modes.options.filter(row => row.id === 'normal');
modes.permissions = {can_change:false,can_cancel_transition:false};
const viewer = {username:'Map reader',authenticated:true,anonymous:false,roles:[],permissions:{view_data:true,send_commands:false},
  station_name:'Example station',operating_mode:{...baseSession.operating_mode,mode_profile:profile}};
const layout = {version:1,branding:{app_name:'Example map',dashboard_title:'Example map'},main_tabs:['state','map'],
  connection_tab:{sections:[]},actions_tab:{actions:[]},state_tab:{states:[]},data_tab:{tabs:[]}};
const mime = {'.html':'text/html','.wasm':'application/wasm','.js':'text/javascript','.css':'text/css','.svg':'image/svg+xml','.png':'image/png','.woff2':'font/woff2'};
async function frame(page,label,theme) {
  const stage = page.locator('.gs26-map-stage'), location = stage.locator('.gs26-map-location').filter({hasText:'No location'});
  for (const [w,h] of (out ? [[1280,800],[430,932],[375,812],[320,800]] : [[320,800]])) {
    await page.setViewportSize({width:w,height:h});
    for (const scale of (out ? [1,2] : [2])) {
      await page.evaluate(scale=>{
        const nodes=[...document.querySelectorAll('.gs26-map-chips, .gs26-map-chips *')];
        const sizes=nodes.map(el=>parseFloat(getComputedStyle(el).fontSize));
        window.restoreMapFonts=nodes.map(el=>[el,el.style.getPropertyValue('font-size'),el.style.getPropertyPriority('font-size')]);
        if(scale===2)nodes.forEach((el,i)=>el.style.setProperty('font-size',sizes[i]*2+'px','important'));
      },scale);
      try {
        if (!before && label !== 'fix') {
          const rect = await location.boundingBox(), controls = await stage.locator('.gs26-map-view-buttons').boundingBox();
          assert(rect && controls && rect.x+rect.width <= controls.x && rect.y <= controls.y+100, 'top-left status clear of control column');
          const button = location.getByRole('button',{name:'Allow location'});
          const text = await button.evaluate(el=>{
            const range=document.createRange(); range.selectNodeContents(el);
            const lines=[...range.getClientRects()].filter(line=>line.width).map(line=>line.top);
            return {size:parseFloat(getComputedStyle(el).fontSize),lines};
          });
          for(let i=1;i<text.lines.length;i++)assert(text.lines[i]-text.lines[i-1]>=text.size-1,
            'wrapped Allow location words need at least one text height between baselines');
          const stats = await page.evaluate(auditText,{root:'.gs26-map-location'});
          assert.deepEqual(stats.overlaps,[], 'location notice labels and action');
          assert.equal(await page.evaluate(()=>document.documentElement.scrollWidth>innerWidth),false,'page width');
        }
        if (out) await page.screenshot({path:path.join(out,[label,theme,w,scale+'x'].join('-')+'.png'),animations:'disabled'});
      } finally {
        await page.evaluate(()=>{for(const [el,value,priority] of window.restoreMapFonts) {
          if(value)el.style.setProperty('font-size',value,priority);else el.style.removeProperty('font-size');
        }});
      }
    }
  }
}
async function run(browser,theme) {
  const ctx = await browser.newContext({viewport:{width:1280,height:800},colorScheme:theme,serviceWorkers:'block'});
  const writes=[], timers=[];
  await ctx.addInitScript(({origin,viewer,theme})=>{
    if(location.origin!==origin)return;
    localStorage.setItem('gs_theme_preset',theme==='light'?'light':'default');
    localStorage.setItem('navigation-style','sidebar');
    localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'synthetic-reader',session:viewer,remember_me:true}}]}));
    window.fixtureCalls=0;
    Object.defineProperty(navigator,'geolocation',{configurable:true,value:{
      watchPosition(){return 1;},clearWatch(){},
      getCurrentPosition(ok,fail){window.fixtureCalls++;window.fixtureLocate={ok,fail};}
    }});
  },{origin,viewer,theme});
  await ctx.routeWebSocket('**/*',socket=>{
    if(new URL(socket.url()).pathname!=='/ws'){socket.close();return;}
    timers.push(setInterval(()=>socket.send(JSON.stringify({ty:'NetworkTime',data:{timestamp_ms:Date.now()}})),650));
    socket.onMessage(raw=>{if(JSON.parse(String(raw))?.cmd)writes.push('socket command');});
  });
  await ctx.route('**/*',async route=>{
    const req=route.request(),u=new URL(req.url());
    if(u.origin!==origin) return route.abort();
    if(u.pathname.startsWith('/api/')){
      if(u.pathname==='/api/i18n/translate'&&req.method()==='POST'){
        const body=req.postDataJSON();return route.fulfill({json:{lang:body.target_lang,translations:Object.fromEntries(body.texts.map(t=>[t,t]))}});
      }
      if(!['GET','HEAD'].includes(req.method())){writes.push(req.method()+' '+u.pathname);return route.fulfill({status:405,body:''});}
      return route.fulfill({json:({'/api/layout':layout,'/api/station-modes':modes,'/api/auth/session':viewer,'/api/map_config':{map_title:'Example map'},'/api/action_policy':{controls:[],key_enabled:false,software_buttons_enabled:false}})[u.pathname]??[]});
    }
    const file=path.resolve(root,u.pathname==='/dashboard'?'index.html':u.pathname.slice(1));
    if(!file.startsWith(root+path.sep))return route.abort();
    try{return route.fulfill({body:await fs.readFile(file),contentType:mime[path.extname(file)]||'application/octet-stream'});}
    catch{return route.fulfill({status:404,body:''});}
  });
  try {
    const page=await ctx.newPage();page.setDefaultTimeout(15000);
    await page.goto(origin+'/dashboard');
    await page.locator('#gs26-sidebar-navigation').getByRole('link',{name:'Map',exact:true}).click();
    const stage=page.locator('.gs26-map-stage');await stage.waitFor();
    const status=stage.locator('.gs26-map-location').filter({hasText:'No location'});
    if(before){
      assert.equal(await status.count(),0);
      await frame(page,'before-map',theme);
      console.log('EXPECTED BEFORE',theme,'no foreground permission action in map status');return;
    }
    await status.waitFor();
    assert.equal(await page.locator('.gs26-toast-dock [data-floating-notice="location"]').count(),0);
    assert.equal(await page.evaluate(()=>window.fixtureCalls),0);
    await frame(page,'offer',theme);
    await status.getByRole('button',{name:'Allow location'}).click();
    await page.waitForFunction(()=>Boolean(window.fixtureLocate));
    assert(await status.getByRole('button',{name:'Allow location'}).isDisabled());
    await frame(page,'pending',theme);
    await page.evaluate(()=>window.fixtureLocate.fail({code:1}));
    await status.getByText(/access denied/i).waitFor();
    await frame(page,'denied',theme);
    await status.getByRole('button',{name:'Allow location'}).click();
    await page.waitForFunction(()=>window.fixtureCalls===2);
    await page.evaluate(()=>window.fixtureLocate.ok({coords:{latitude:13,longitude:-31,accuracy:4},timestamp:Date.now()}));
    await status.waitFor({state:'detached'});
    await frame(page,'fix',theme);
    assert.deepEqual(writes,[]);
    console.log('PASS',theme,'map-only request, pending, refusal, retry and returned device fix');
  } finally {for(const timer of timers) clearInterval(timer);await ctx.close();}
}
if(out)await fs.mkdir(out,{recursive:true});
const browser=await chromium.launch({headless:true,executablePath:process.env.CHROME_BINARY});
try{for(const theme of (out?['light','dark']:['light']))await run(browser,theme);}
finally{await browser.close();}
