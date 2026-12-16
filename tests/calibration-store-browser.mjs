// Actual production Wasm against a synthetic station. No hardware or commands.
// The calibration tab is generic: a sensor whose calibration lives in another
// station document (`sensors[].store`, here the HTFP's) is rendered from the
// station's config alone (its label as the station names it), loaded from that
// document's endpoint and saved there, one channel at a time, never into
// /api/calibration.
import fs from 'node:fs';
const original=fs.readFileSync('tests/calibration-page-lifetime.mjs','utf8');
const boundary=original.indexOf('fixture+=`try {');
if(boundary<0)throw Error('Lifetime fixture boundary changed');
let script=original.slice(0,boundary);
script+=String.raw`fixture=fixture.replace('let failNextInput=false;', 'let failNextInput=false;const storePosts=[],defaultPosts=[],storeGets=[];let htfp={version:2,revision:4,extra_channels:{htfp_pt:{linear:{m:200,b:0},zero_raw:0.5,points:[{expected:0,raw:0.5},{expected:500,raw:3}],fit:{type:"linear"}}}};');
const calibrationGet="  if(pathname==='/api/calibration'&&req.method==='GET'&&holdNextCalibrationGet)";
if(!fixture.includes(calibrationGet))throw Error('Calibration GET fixture changed');
fixture=fixture.replace(calibrationGet, "  if(pathname==='/api/calibration'&&req.method==='POST'){defaultPosts.push(pathname);}\n  if(pathname==='/api/calibration_config'){const config=example('calibration-config');config.sensors.push({id:'htfp_pt',label:'HTFP Chamber PT',data_type:'HTFP_PT_V',channel:'htfp_pt',sender_id:'HTFP',fit_color:'#60a5fa',raw_label:'V',expected_label:'psi',fit_modes:[],store:{id:'htfp',endpoint:'/api/calibration/htfp'},requires_paired:'HTFP'});res.setHeader('Content-Type','application/json');res.end(JSON.stringify(config));return;}\n  if(pathname==='/api/calibration/htfp'){if(req.method==='POST'){assert.equal(req.headers.authorization,'Bearer ui-token');let raw='';for await(const c of req)raw+=c;const sent=JSON.parse(raw);storePosts.push(sent);if(sent.revision!==htfp.revision){res.statusCode=409;res.end('stale');return;}const next=sent.calibration.extra_channels[sent.channel];if(next)htfp.extra_channels[sent.channel]=next;else delete htfp.extra_channels[sent.channel];htfp.revision+=1;}else storeGets.push(pathname);res.setHeader('Content-Type','application/json');res.end(JSON.stringify(htfp));return;}\n"+calibrationGet);
fixture+=\`try {
 const errors=[],commands=[];
 calibration.version=2;calibration.revision=5;calibration.mcp_vref_v=2.4;
 const context=await browser.newContext({viewport:{width:1280,height:900}});
 await context.addInitScript(({session,origin})=>{if(!URL.parse)URL.parse=(a,b)=>{try{return new URL(a,b)}catch{return null}};localStorage.setItem('navigation-style','sidebar');localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));},{session,origin});
 await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});await context.routeWebSocket(url=>url.pathname==='/ws',socket=>socket.onMessage(data=>commands.push(data)));
 const page=await context.newPage();page.on('pageerror',e=>errors.push(e.message));page.on('dialog',d=>{errors.push('Unexpected native dialog');d.dismiss();});
 await page.goto(origin+'/dashboard');await page.getByRole('link',{name:'Calibration',exact:true}).click();
 const cal=page.locator('.gs26-calibration-page');await cal.getByRole('button',{name:'New sequence…',exact:true}).waitFor();
 assert.equal(storeGets.length,0,'another document is loaded only for its own sensor');
 // The station's label and unit, from the config alone.
 const loaded=page.waitForResponse(r=>r.url().endsWith('/api/calibration/htfp')&&r.request().method()==='GET');
 await cal.getByRole('button',{name:'HTFP Chamber PT',exact:true}).click();assert.equal((await loaded).status(),200);
 await cal.getByText('Calibration loaded',{exact:true}).waitFor();
 await cal.getByText('Live reading (V)',{exact:true}).waitFor();
 // Edit and save: the save goes to the sensor's own document with its revision.
 await cal.getByRole('button',{name:'Reset Channel',exact:true}).click();await cal.getByText('Unsaved',{exact:true}).waitFor();
 const saved=page.waitForResponse(r=>r.url().endsWith('/api/calibration/htfp')&&r.request().method()==='POST');
 await cal.getByRole('button',{name:'Save',exact:true}).click();await cal.page().getByTestId('setting-confirm-button').click();assert.equal((await saved).status(),200);
 await cal.getByText('Selected sensor saved; other calibrations preserved',{exact:true}).waitFor();
 assert.equal(storePosts.length,1);assert.equal(storePosts[0].channel,'htfp_pt');assert.equal(storePosts[0].revision,4);
 assert.equal(htfp.revision,5);assert.equal(htfp.extra_channels.htfp_pt,undefined,'the reset channel was saved as reset');
 assert.deepEqual(defaultPosts,[],'nothing was written into the station calibration');
 // Back to a station sensor: its document again.
 const back=page.waitForResponse(r=>r.url().endsWith('/api/calibration')&&r.request().method()==='GET');
 await cal.getByRole('button',{name:'50kg',exact:true}).click();assert.equal((await back).status(),200);
 assert.deepEqual(commands,[]);assert.deepEqual(errors,[]);
 await context.close();console.log('PASS actual Wasm: a sensor of another station document is rendered from the config, loaded and saved through its own endpoint only');
}catch(error){console.error('CALIBRATION_STORE_FAILURE '+String(error));throw error;}finally{if(heldGetRelease)heldGetRelease();for(const release of postReleases.splice(0))release();await browser.close();for(const socket of serverSockets)socket.destroy();await new Promise(resolve=>server.close(resolve));}\`;
try{await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64'));}catch(error){console.error(error.name+': '+error.message);process.exitCode=1;}
`;
script=script.replaceAll('\\`','`');
try{await import('data:text/javascript;base64,'+Buffer.from(script).toString('base64'));}catch(error){console.error(error.name+': '+error.message);process.exitCode=1;}
