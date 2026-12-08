// Actual production Wasm against a synthetic station. No hardware or commands.
// Re-zero is generic: offered for the sensors the station marks `rezero`, sent
// to the sensor's store endpoint + /rezero. The station's refusal is shown; a
// measurement is confirmed in a dialog showing the old and new zero before
// only the zero is saved; Undo (confirmed) puts the old zero back.
import fs from 'node:fs';
const original=fs.readFileSync('tests/calibration-page-lifetime.mjs','utf8');
const boundary=original.indexOf('fixture+=`try {');
if(boundary<0)throw Error('Lifetime fixture boundary changed');
let script=original.slice(0,boundary);
script+=String.raw`fixture=fixture.replace('let failNextInput=false;', 'let failNextInput=false;const rezeroPosts=[],calPosts=[];let refuseNextPreview=true;');
const calibrationGet="  if(pathname==='/api/calibration'&&req.method==='GET'&&holdNextCalibrationGet)";
if(!fixture.includes(calibrationGet))throw Error('Calibration GET fixture changed');
fixture=fixture.replace(calibrationGet, "  if(pathname==='/api/calibration'&&req.method==='POST'){calPosts.push(pathname);}\n  if(pathname==='/api/calibration_config'){const config=example('calibration-config');for(const s of config.sensors)s.rezero=s.id==='KG50';res.setHeader('Content-Type','application/json');res.end(JSON.stringify(config));return;}\n  if(pathname==='/api/calibration/rezero'){assert.equal(req.method,'POST');assert.equal(req.headers.authorization,'Bearer ui-token');let raw='';for await(const c of req)raw+=c;const sent=JSON.parse(raw);rezeroPosts.push(sent);const ch=calibration.extra_channels.ch0;res.setHeader('Content-Type','application/json');\n    if(sent.action==='preview'){if(refuseNextPreview){refuseNextPreview=false;res.statusCode=409;res.end('No fresh live 50kg sample (none in the last 500 ms): the zero is taken from the live stream. Check the board is streaming; nothing was changed.');return;}res.end(JSON.stringify({preview_id:'p-1',sensor_id:'KG50',channel:'ch0',store:'loadcell',revision:calibration.revision,previous_zero_raw:ch.zero_raw,zero_raw:0.0125,reading_before:0.25,previous_zero_reading_after:-0.25,raw_unit:'Raw',unit:'kg',samples:40,window_ms:2000,first_sample_ms:1,last_sample_ms:2,expires_ms:3}));return;}\n    const before=ch.zero_raw,prev=calibration.revision;\n    if(sent.action==='apply'){assert.equal(sent.preview_id,'p-1');ch.zero_raw=0.0125;}else{assert.equal(sent.action,'undo');assert.equal(sent.revision,calibration.revision);assert.equal(sent.from_zero_raw,ch.zero_raw);ch.zero_raw=sent.to_zero_raw;}\n    calibration.revision+=1;res.end(JSON.stringify({kind:'zero',action:sent.action==='apply'?'rezero':'undo',sensor_id:'KG50',channel:'ch0',store:'loadcell',previous_zero_raw:before,zero_raw:ch.zero_raw,previous_revision:prev,revision:calibration.revision,at_ms:1,calibration:ch}));return;}\n"+calibrationGet);
fixture+=\`try {
 const errors=[],commands=[];
 calibration.version=2;calibration.revision=7;calibration.mcp_vref_v=2.4;
 calibration.extra_channels.ch0={linear:{m:20,b:0},zero_raw:0.01,points:[{expected:0,raw:0.01},{expected:10,raw:0.51}],fit:{type:'linear'}};
 const fitBefore=JSON.stringify({...calibration.extra_channels.ch0,zero_raw:null});
 const context=await browser.newContext({viewport:{width:1280,height:900}});
 await context.addInitScript(({session,origin})=>{if(!URL.parse)URL.parse=(a,b)=>{try{return new URL(a,b)}catch{return null}};localStorage.setItem('navigation-style','sidebar');localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));},{session,origin});
 await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});await context.routeWebSocket(url=>url.pathname==='/ws',socket=>socket.onMessage(data=>commands.push(data)));
 const page=await context.newPage();page.on('pageerror',e=>errors.push(e.message));page.on('dialog',d=>{errors.push('Unexpected native dialog');d.dismiss();});
 await page.goto(origin+'/dashboard');await page.getByRole('link',{name:'Calibration',exact:true}).click();
 const cal=page.locator('.gs26-calibration-page');await cal.getByRole('button',{name:'New sequence…',exact:true}).waitFor();
 await cal.getByRole('button',{name:'50kg',exact:true}).click();
 const rezero=cal.getByTestId('calibration-rezero');await rezero.waitFor();
 // Only the sensors the station marks get the action.
 await cal.getByRole('button',{name:'Ox Tank Pressure',exact:true}).click();await page.waitForTimeout(300);
 assert.equal(await cal.getByTestId('calibration-rezero').count(),0,'a sensor without rezero has no Re-zero');
 await cal.getByRole('button',{name:'50kg',exact:true}).click();await rezero.waitFor();
 // A refusal shows the station's reason and changes nothing.
 await rezero.click();await cal.getByTestId('calibration-rezero-message').getByText('No fresh live 50kg sample',{exact:false}).waitFor();
 assert.equal(calibration.revision,7);
 // Measure, confirm with old and new zero shown, save only the zero.
 await rezero.click();const dialog=page.getByTestId('calibration-rezero-dialog');await dialog.waitFor();
 await dialog.getByText('Re-zero 50kg?',{exact:true}).waitFor();
 const rows=await dialog.locator('tbody tr').allInnerTexts();
 assert.deepEqual(rows.map(r=>r.split('\t')),[['Old zero','0.010000 V','0.000 kg','-0.250 kg'],['New zero','0.012500 V','0.250 kg','0.000 kg']]);
 await dialog.getByText('Averaged 40 live samples over the last 2 s',{exact:false}).waitFor();
 const reload=page.waitForResponse(r=>r.url().endsWith('/api/calibration')&&r.request().method()==='GET');
 await dialog.getByTestId('calibration-rezero-apply').click();await reload;
 await cal.getByText('50kg re-zeroed (revision 8)',{exact:true}).waitFor();
 await cal.getByTestId('calibration-rezero-last').getByText('Zero changed 0.010000 V → 0.012500 V',{exact:true}).waitFor();
 assert.equal(calibration.extra_channels.ch0.zero_raw,0.0125);assert.equal(JSON.stringify({...calibration.extra_channels.ch0,zero_raw:null}),fitBefore,'fit and points kept');
 // Undo asks first, then restores the old zero as a new revision.
 await cal.getByTestId('calibration-rezero-undo').click();await cal.getByText('Put back 0.010000 V?',{exact:true}).waitFor();
 await cal.getByTestId('calibration-rezero-undo-confirm').click();await cal.getByText('50kg zero restored (revision 9)',{exact:true}).waitFor();
 await page.waitForFunction(()=>!document.querySelector('[data-testid="calibration-rezero-last"]'));
 assert.equal(calibration.extra_channels.ch0.zero_raw,0.01);
 assert.deepEqual(rezeroPosts.map(p=>p.action),['preview','preview','apply','undo']);
 assert.deepEqual(rezeroPosts[3],{action:'undo',sensor_id:'KG50',revision:8,from_zero_raw:0.0125,to_zero_raw:0.01});
 assert.deepEqual(calPosts,[],'a re-zero never saves the calibration document');
 assert.deepEqual(commands,[]);assert.deepEqual(errors,[]);
 await context.close();console.log('PASS actual Wasm: re-zero refusal shown, old/new zero confirmed, only the zero saved, undo restores it');
}catch(error){console.error('CALIBRATION_REZERO_FAILURE '+String(error));throw error;}finally{if(heldGetRelease)heldGetRelease();for(const release of postReleases.splice(0))release();await browser.close();for(const socket of serverSockets)socket.destroy();await new Promise(resolve=>server.close(resolve));}\`;
try{await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64'));}catch(error){console.error(error.name+': '+error.message);process.exitCode=1;}
`;
script=script.replaceAll('\\`','`');
try{await import('data:text/javascript;base64,'+Buffer.from(script).toString('base64'));}catch(error){console.error(error.name+': '+error.message);process.exitCode=1;}
