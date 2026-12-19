// The apogee planner's Launch weather card in the real web build (Settings ›
// Ground Station › Flight) against a mocked station: no plan, a future launch
// (forecast) saved from the form, a past launch (archive) with a typed wind
// shown as "typed", the station's note when it is too far ahead or offline, a
// read-only account (no inputs or buttons, the reason shown), a refused save
// (the station's reason, the view read again) and Clear plan with its
// confirmation. 430x932 and 1280x800, with the text audit and no horizontal
// scrolling. The views are the backend contract fixtures
// (tests/fixtures/backend-contract/launch-weather/) adapted per state; no
// station, weather service or board is contacted.
//
//   dx build --platform web
//   GS_UI_BUNDLE=target/dx/groundstation_frontend/debug/web/public PLAYWRIGHT_MODULE=… CHROME_BINARY=… \
//     node tests/launch-weather-browser.mjs
// Screenshots: GS_UI_ARTIFACTS=<dir>; LW_THEMES=default,light and LW_SCALES=1,2 add
// the light theme and 200 % text.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
import {auditText} from './lib/text-audit.mjs';

const source=fs.readFileSync('tests/navigation-checklists.mjs','utf8'),boundary=source.indexOf('try {\n const context=');
if(boundary<0)throw Error('Navigation fixture boundary changed');
let fixture=source.slice(0,boundary).replace("process.env.PLAYWRIGHT_MODULE || 'playwright'",JSON.stringify(process.env.PLAYWRIGHT_MODULE?pathToFileURL(path.resolve(process.env.PLAYWRIGHT_MODULE)).href:import.meta.resolve('playwright')));
fixture=fixture.replace("  if(pathname==='/api/checklists'||","  if(await globalThis.__launchWeather(pathname,req,res))return;\n  if(pathname==='/api/checklists'||");
fixture+='globalThis.__fixture={browser,origin,server,session};';

const contract=name=>JSON.parse(fs.readFileSync(`tests/fixtures/backend-contract/launch-weather/${name}.json`,'utf8'));
const clone=v=>JSON.parse(JSON.stringify(v));
const artifacts=process.env.GS_UI_ARTIFACTS;
const themes=(process.env.LW_THEMES||'default').split(',');
const scales=(process.env.LW_SCALES||'1').split(',').map(Number);

// ------------------------------------------------------------ the station's views
// The fixtures pin their labels ("fixture-label"); the station's own words go back in.
const LABELS={launch_site:'FC launch site',pad:'Pad',ground_station:'Ground station',rocket:'Rocket (latest GPS fix)'};
function worded(v,label){
 for(const [key,name] of Object.entries(LABELS))if(v.places?.[key])v.places[key].label=name;
 if(v.weather)v.label=label;
 return v;
}
const archiveTyped=worded(contract('view-archive-typed'),'launch weather: Open-Meteo archive for 2026-08-15T15:00 UTC, fetched 26 min ago');
// An editor on a station without a saved pad or a rocket fix.
const empty=Object.assign(worded(contract('view-empty')),{can_edit:true});
empty.places.pad=null;empty.places.rocket=null;
archiveTyped.weather.fetched_ms=Date.now()-26*60_000;
const outOfRange=worded(contract('view-out-of-range'),'launch weather: standard atmosphere and typed values for 2099-06-20T14:00 UTC');
const DAY=86_400_000;
// The Chicago date three days from now (the browser runs in America/Chicago).
const chicagoDate=ms=>new Intl.DateTimeFormat('en-CA',{timeZone:'America/Chicago',year:'numeric',month:'2-digit',day:'2-digit'}).format(new Date(ms));
const launchDate=chicagoDate(Date.now()+3*DAY);
const iso=ms=>new Date(ms).toISOString().slice(0,19)+'Z';
const value=(v,source,time)=>({value:v,source,time});
// A forecast answer for a saved plan at the FC launch site (invented weather).
function forecastFor(plan){
 const v=clone(archiveTyped);
 const launch=Date.parse(plan.time),hourMs=Math.round(launch/3_600_000)*3_600_000,hour=iso(hourMs).slice(0,16),t=hour+':00Z';
 const fetched=Date.now()-4*60_000;
 const o=plan.overrides||{};
 const pick=(key,service)=>o[key]!=null?value(o[key],'typed',t):value(service,'weather_service',t);
 Object.assign(v,{plan,revision:archiveTyped.revision+1,updated_by:'ui-test',label:`launch weather: Open-Meteo forecast for ${hour} UTC, fetched 4 min ago`,age_s:240,can_edit:true});
 Object.assign(v.weather,{plan,launch_time_ms:launch,hour_utc:hour,endpoint:'forecast',model:'Open-Meteo forecast (best-match models)',valid_time:t,fetched_ms:fetched,checked_ms:fetched,status:'fetched',note:null,
  request:`https://api.open-meteo.com/v1/forecast?latitude=31.76&longitude=-102.05&elevation=890&hourly=temperature_2m&start_hour=${hour}&end_hour=${hour}`,
  wind_profile:[[112,6.4,195,9.8],[340,8.9,205,8.1],[580,10.2,212,6.0],[1080,12.6,224,2.4],[1640,15.1,231,-1.3],[2840,19.4,238,-8.9],[4320,24.8,244,-18.6]].map(([h,s,d,tc])=>({height_agl_m:h,speed_m_s:s,from_deg:d,temperature_c:tc})),
  wind_profile_note:'7 forecast pressure levels above the site (up to 4320 m AGL); between them the wind is interpolated.'});
 v.weather.conditions={...v.weather.conditions,pressure_psia:pick('pressure_psia',13.27),temperature_c:pick('temperature_c',7.6),wind_m_s:pick('wind_m_s',4.3),
  wind_from_deg:pick('wind_from_deg',190),relative_humidity_pct:pick('relative_humidity_pct',48),wind_gust_m_s:value(7.9,'weather_service',t)};
 return v;
}
// Saved for a launch three days ahead while the station has no network: the
// standard atmosphere for the site's altitude, said so.
function offline(){
 const v=forecastFor({time:`${launchDate}T09:30:00-06:00`,time_zone:'America/Chicago',site:{saved:'launch_site'},overrides:{temperature_c:null,pressure_psia:null,wind_m_s:null,wind_from_deg:null,relative_humidity_pct:null}});
 const t=v.weather.hour_utc+':00Z';
 v.label=`launch weather: standard atmosphere and typed values for ${v.weather.hour_utc} UTC`;v.age_s=null;
 Object.assign(v.weather,{status:'offline',note:'Weather service not reachable. Standard atmosphere and typed values.',
  model:null,valid_time:null,fetched_ms:null,wind_profile:[],wind_profile_note:'No winds aloft: the surface wind (typed, else calm) is extrapolated with height.'});
 v.weather.conditions={place:v.weather.conditions.place,altitude_m:v.weather.conditions.altitude_m,pressure_psia:value(13.21,'standard_atmosphere',t),temperature_c:value(9.2,'standard_atmosphere',t)};
 return v;
}
const viewer=()=>Object.assign(clone(archiveTyped),{can_edit:false});

const lw={view:empty,puts:[],gets:0,refuse:null};
const send=(res,status,body)=>{res.statusCode=status;res.setHeader('Content-Type','application/json');res.setHeader('Cache-Control','no-store');res.end(JSON.stringify(body));};
// The planner's own view: just enough for the panel (the card sits in it).
const planner={settings:{target_apogee_m:3048,display_unit:'ft',weather_source:'auto',online_weather_enabled:true,
 manual_weather:{surface_temp_c:15,wind_mps:3,wind_from_deg:180,gust_mps:5}},
 online_request_preview:'https://api.open-meteo.com/v1/forecast?latitude=31.76&longitude=-102.05&elevation=890&hourly=temperature_2m'};
globalThis.__launchWeather=async(pathname,req,res)=>{
 if(pathname==='/api/apogee_planner'){send(res,200,planner);return true;}
 if(pathname!=='/api/launch_weather')return false;
 if(req.method==='PUT'){
  let raw='';for await(const part of req)raw+=part;
  const body=JSON.parse(raw);lw.puts.push(body);
  if(lw.refuse){send(res,lw.refuse.status,lw.refuse.body);return true;}
  assert.equal(body.expected_revision,lw.view.revision,'the revision it was served');
  lw.view=body.plan?forecastFor(body.plan):clone(empty);
  send(res,200,lw.view);return true;
 }
 lw.gets++;send(res,200,lw.view);return true;
};
await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64'));
const {browser,origin,server,session}=globalThis.__fixture;

// ------------------------------------------------------------ helpers
async function open({width,height,theme,metric}){
 const context=await browser.newContext({viewport:{width,height},timezoneId:'America/Chicago'});
 await context.addInitScript(({session,origin,theme,metric})=>{
  if(!URL.parse)URL.parse=(a,b)=>{try{return new URL(a,b)}catch{return null}};
  localStorage.setItem('navigation-style','sidebar');localStorage.setItem('gs_theme_preset',theme);
  localStorage.setItem('gs_map_distance_units',metric?'metric':'imperial');
  localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));
 },{session,origin,theme,metric});
 await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});await context.routeWebSocket(url=>url.pathname==='/ws',s=>s.onMessage(()=>{}));
 const page=await context.newPage(),errors=[];page.on('pageerror',e=>errors.push(e.message));page.setDefaultTimeout(30000);
 await page.goto(origin+'/dashboard');
 const link=page.locator('a[aria-label="Settings"]').first();
 await link.waitFor({state:'attached',timeout:60000});
 for(const name of ['Expand sidebar','Show navigation sidebar']){if(await link.isVisible())break;const toggle=page.getByRole('button',{name,exact:true});if(await toggle.isVisible())await toggle.click();}
 await link.click();
 await page.getByRole('navigation',{name:'Settings scope'}).getByRole('button',{name:'Ground Station',exact:true}).click();
 const list=page.getByRole('navigation',{name:'Ground Station settings sections'});await list.waitFor();
 await list.getByRole('button',{name:'Flight',exact:true}).click();
 const card=page.locator('fieldset[data-launch-weather=""]');await card.waitFor();
 return {context,page,errors,card};
}
let large=false;
async function check(page,card,label){
 const overflow=await page.evaluate(()=>document.scrollingElement.scrollWidth-window.innerWidth);
 assert(overflow<=1,`${label}: no horizontal page scroll (${overflow})`);
 const inner=await card.evaluate(e=>e.scrollWidth-e.clientWidth);
 const wide=inner>1?await card.evaluate(root=>{const right=root.getBoundingClientRect().right;return [...root.querySelectorAll('*')].filter(e=>e.getBoundingClientRect().right>right+1).map(e=>e.tagName+(e.className?'.'+e.className:'')+' '+(e.textContent||'').trim().slice(0,30)).slice(0,6);}):[];
 assert(inner<=1,`${label}: nothing wider than the card (${inner}): ${JSON.stringify(wide)}`);
 // The text audit at the normal text size (at 200 % every sentence is a "wall" on a phone).
 const audit=await page.evaluate(auditText,{root:'fieldset[data-launch-weather=""]'});
 if(!large)assert.deepEqual(audit,{walls:[],overlaps:[]},`${label}: text audit`);
 else assert.deepEqual(audit.overlaps,[],`${label}: no overlapping text`);
 // Nothing a user reads is cut off with an ellipsis or clipped.
 const clipped=await card.evaluate(root=>[...root.querySelectorAll('*')].filter(e=>e.childElementCount===0&&e.textContent.trim()&&e.scrollWidth>e.clientWidth+1&&getComputedStyle(e).overflow!=='visible').map(e=>e.textContent.trim()));
 assert.deepEqual(clipped,[],`${label}: no clipped text`);
}
let shotCount=0;
async function shot(page,card,name){
 if(!artifacts)return;
 fs.mkdirSync(artifacts,{recursive:true});
 // The whole app page down to the card's end: a viewport as tall as that, scrolled to the top.
 const size=page.viewportSize();
 for(let pass=0;pass<3;pass++){
  await page.evaluate(()=>{for(const e of [document.scrollingElement,...document.querySelectorAll('*')])if(e.scrollTop)e.scrollTop=0;});
  const bottom=await card.evaluate(c=>Math.ceil(c.getBoundingClientRect().bottom));
  if(bottom+40<=page.viewportSize().height)break;
  await page.setViewportSize({width:size.width,height:bottom+60});await page.waitForTimeout(300);
 }
 await page.screenshot({path:path.join(artifacts,name+'.png')});shotCount++;
 await page.setViewportSize(size);await page.waitForTimeout(200);
}
const textOf=async locator=>(await locator.innerText()).replace(/\s+/g,' ').trim();

let failures=0;
const run=async(label,fn)=>{try{await fn();console.log('PASS',label);}catch(e){failures++;console.error('FAIL',label,e.stack||e.message);}};

try{
 for(const theme of themes)for(const scale of scales)for(const [width,height] of [[430,932],[1280,800]].filter(([w])=>!process.env.LW_WIDTHS||process.env.LW_WIDTHS.split(',').includes(String(w)))){
  large=scale===2;
  const tag=`${width}-${theme==='light'?'light':'dark'}${scale===2?'-200pct':''}`;
  const opened=async metric=>{const o=await open({width,height,theme,metric});if(scale===2){await o.page.addStyleTag({content:'html{font-size:200% !important}'});await o.page.waitForTimeout(300);}return o;};

  await run(`no plan, then a future launch saved (forecast) ${tag}`,async()=>{
   lw.view=clone(empty);lw.puts=[];lw.refuse=null;
   const {context,page,errors,card}=await opened(false);
   try{
    await card.locator('[data-launch-weather-empty]').waitFor();
    assert.match(await textOf(card.locator('[data-launch-weather-empty]')),/No launch plan/);
    assert.equal(await card.locator('[data-launch-weather-advisory]').count(),1,'the advisory once');
    // More than three places: a select; a place the station cannot use is disabled with the reason.
    const options=await card.locator('select[data-setting-select="launch-weather-place"] option').evaluateAll(o=>o.map(x=>({v:x.value,t:x.textContent.trim(),d:x.disabled})));
    assert.equal(options.length,5,JSON.stringify(options));
    assert.deepEqual(options.at(-1),{v:'typed',t:'Typed coordinates',d:false});
    for(const o of options.filter(o=>o.d))assert.match(o.t,/\((not saved|no position|no altitude)\)$/,JSON.stringify(o));
    assert(!options.find(o=>o.v==='launch_site').d,'the FC launch site is choosable');
    await shot(page,card,`01-no-plan-${tag}`);
    await check(page,card,'no plan');
    await card.locator('[data-launch-weather-date]').fill(launchDate);
    await card.locator('[data-launch-weather-time]').fill('09:30');
    await card.locator('[data-launch-weather-zone]').waitFor();
    assert.match(await textOf(card.locator('[data-launch-weather-zone]')),/America\/Chicago, UTC-06:00/);
    await card.locator('[data-launch-weather-save]').click();
    await card.locator('[data-launch-weather-result="ok"]').waitFor();
    assert.equal(lw.puts.length,1);
    const sent=lw.puts[0].plan;
    assert.equal(sent.time,`${launchDate}T09:30:00-06:00`,'the time with the device offset for that date');
    assert.equal(sent.time_zone,'America/Chicago');
    assert.deepEqual(sent.site,{saved:'launch_site'});
    assert.deepEqual(Object.values(sent.overrides).filter(v=>v!==null),[],'no typed values');
    assert.equal(await card.getAttribute('data-launch-weather'),'');
    await card.locator('[data-launch-weather-result-status="fetched"]').waitFor();
    const text=await textOf(card);
    assert.match(text,/Open-Meteo forecast for .* UTC, fetched 4 min ago/);
    assert.match(text,/Open-Meteo forecast \(best-match models\)/);
    assert.match(text,new RegExp(`${launchDate} 09:30 America/Chicago \\(UTC-06:00\\)`));
    assert.equal(await card.locator('[data-launch-weather-profile] tbody tr').count(),7);
    assert.match(await textOf(card.locator('[data-launch-weather-value="Temperature"]')),/45\.7 °F weather service/);
    assert.match(await textOf(card.locator('[data-launch-weather-value="Wind speed"]')),/9\.6 mph weather service/);
    assert.match(await textOf(card.locator('[data-launch-weather-value="Site pressure (psia)"]')),/13\.27 psia/);
    assert.match(await textOf(card.locator('[data-launch-weather-profile-note]')),/7 forecast pressure levels/);
    assert.equal(await card.locator('[data-launch-weather-note]').count(),0,'no note on a clean fetch');
    await check(page,card,'forecast');
    await shot(page,card,`02-forecast-${tag}`);
    assert.deepEqual(errors,[]);
   }finally{await context.close();}
  });

  await run(`a past launch (archive) with a typed wind ${tag}`,async()=>{
   lw.view=clone(archiveTyped);lw.puts=[];lw.refuse=null;
   const {context,page,errors,card}=await opened(true);
   try{
    await card.locator('[data-launch-weather-result-status]').waitFor();
    const typed=await card.locator('[data-launch-weather-source="typed"]').all();
    assert(typed.length>=1,'a typed value');
    for(const row of typed)assert.match(await textOf(row),/ typed$/);
    const archive=lw.view.weather;
    assert.equal(archive.endpoint,'archive');
    assert.match(await textOf(card),/archive/i);
    // The typed value is in its field, in the user's unit.
    const o=archive.plan.overrides;
    if(o.wind_m_s!=null)assert.equal(await card.locator('[data-launch-weather-field="wind"] input').inputValue(),String(Math.round(o.wind_m_s*10)/10));
    assert.match(await textOf(card.locator('[data-launch-weather-profile-note]')),/./);
    await check(page,card,'archive');
    await shot(page,card,`03-archive-typed-${tag}`);
    assert.deepEqual(errors,[]);
   }finally{await context.close();}
  });

  for(const [name,make] of [['too far ahead',()=>clone(outOfRange)],['offline',offline]]){
   await run(`${name}: the station's note ${tag}`,async()=>{
    lw.view=make();lw.puts=[];lw.refuse=null;
    const {context,page,errors,card}=await opened(false);
    try{
     const note=card.locator('[data-launch-weather-note]');await note.waitFor();
     assert.equal(await textOf(note),lw.view.weather.note,'shown as sent');
     assert.match(await note.getAttribute('class'),/gs-notice--warn/);
     assert.match(await textOf(card),/standard atmosphere/);
     await check(page,card,name);
     await shot(page,card,`04-${name.replace(/ /g,'-')}-${tag}`);
     assert.deepEqual(errors,[]);
    }finally{await context.close();}
   });
  }

  await run(`read-only account ${tag}`,async()=>{
   lw.view=viewer();lw.puts=[];lw.refuse=null;
   const {context,page,errors,card}=await opened(false);
   try{
    await card.locator('[data-launch-weather-read-only]').waitFor();
    assert.equal(await textOf(card.locator('[data-launch-weather-read-only]')),'Read-only: changing the launch plan needs the simulator settings permission.');
    assert.equal(await card.locator('input,select,textarea').count(),0,'no inputs');
    assert.equal(await card.locator('button.gs-btn').count(),0,'no buttons');
    assert(await card.locator('[data-launch-weather-source="typed"]').count()>=1,'the plan is still shown');
    await check(page,card,'read-only');
    await shot(page,card,`05-read-only-${tag}`);
    assert.deepEqual(errors,[]);
   }finally{await context.close();}
  });

  if(theme==='default'&&scale===1)await run(`refused save, then Clear plan ${tag}`,async()=>{
   lw.view=clone(archiveTyped);lw.puts=[];
   const reason='The launch plan changed since you loaded it; reload and try again.';
   lw.refuse={status:409,body:{error:reason,current:clone(archiveTyped)}};
   const {context,page,errors,card}=await opened(false);
   try{
    await card.locator('[data-launch-weather-result-status]').waitFor();
    const before=lw.gets;
    await card.locator('[data-launch-weather-save]').click();
    const refused=card.locator('[data-launch-weather-result="refused"]');await refused.waitFor();
    assert.equal(await textOf(refused),`Not saved: the station refused it. Reason: ${reason}`);
    await page.waitForFunction(()=>true);await page.waitForTimeout(500);
    assert(lw.gets>before,'the view is read again after a refusal');
    await check(page,card,'refused');
    await shot(page,card,`06-refused-${tag}`);
    lw.refuse=null;
    await card.locator('[data-launch-weather-clear]').click();
    const dialog=page.getByRole('alertdialog',{name:'Clear the launch plan?'});await dialog.waitFor();
    assert.equal(await page.evaluate(()=>document.activeElement?.textContent),'Cancel','Cancel is focused');
    await dialog.getByRole('button',{name:'Clear plan',exact:true}).click();
    await card.locator('[data-launch-weather-empty]').waitFor();
    assert.equal(lw.puts.at(-1).plan,null,'null clears the plan');
    assert.equal(await textOf(card.locator('[data-launch-weather-result="ok"]')),'Plan cleared.');
    assert.deepEqual(errors,[]);
   }finally{await context.close();}
  });
 }
}finally{await browser.close();await new Promise(r=>server.close(r));}
if(artifacts)console.log(`${shotCount} screenshot(s) in ${artifacts}`);
if(failures){console.error(`${failures} failure(s)`);process.exit(1);}
console.log('launch-weather-browser: all passed');
