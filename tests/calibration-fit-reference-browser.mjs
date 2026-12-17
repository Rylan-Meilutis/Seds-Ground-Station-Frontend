// Actual production Wasm against a synthetic station. No hardware or commands.
// The Calibration Fit card draws points, line and zero in the current zero's
// reference (docs/calibration-fit-card.md). The case is the 50 kg P6
// calibration as the Pi served it in December 2026: six points without
// zero_raw_ref, their least-squares line, and the zero at 2.3790 mV where the
// fit reads 6.27 kg (no zero_changed_ms). Then an automatic zero moves only
// the zero by 1 kg. With GS_CALIBRATION_FIT_SHOT set, the card is saved there
// as a PNG first.
import fs from 'node:fs';
const original=fs.readFileSync('tests/calibration-page-lifetime.mjs','utf8');
const boundary=original.indexOf('fixture+=`try {');
if(boundary<0)throw Error('Lifetime fixture boundary changed');
let script=original.slice(0,boundary);
script+=String.raw`
const calibrationGet="  if(pathname==='/api/calibration'&&req.method==='GET'&&holdNextCalibrationGet)";
if(!fixture.includes(calibrationGet))throw Error('Calibration GET fixture changed');
fixture=fixture.replace(calibrationGet, "  if(pathname==='/api/calibration_config'){const config=example('calibration-config');for(const s of config.sensors){s.rezero=s.id==='KG50';if(s.expected_label==='kg')s.recalibrate_offset=2;}res.setHeader('Content-Type','application/json');res.end(JSON.stringify(config));return;}\n"+calibrationGet);
fixture+=\`try {
 const errors=[];
 calibration.version=2;calibration.revision=12;calibration.mcp_vref_v=2.4;
 calibration.extra_channels.ch0={linear:{m:14693.906,b:-28.686523},zero_raw:0.0023790319,zero_changed_ms:null,
  points:[{expected:24.005638,raw:0.0036034803},{expected:25.139618,raw:0.0036043602},{expected:22.871656,raw:0.0035247714},{expected:18.335733,raw:0.0032226066},{expected:13.799809,raw:0.0029090384},{expected:2.46,raw:0.0021049397}],
  fit:{type:'linear'},fitted_mcp_vref_v:2.4};
 const context=await browser.newContext({viewport:{width:1280,height:1000}});
 await context.addInitScript(({session,origin})=>{if(!URL.parse)URL.parse=(a,b)=>{try{return new URL(a,b)}catch{return null}};localStorage.setItem('navigation-style','sidebar');localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));},{session,origin});
 await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});await context.routeWebSocket(url=>url.pathname==='/ws',()=>{});
 const page=await context.newPage();page.on('pageerror',e=>errors.push(e.message));
 await page.goto(origin+'/dashboard');await page.getByRole('link',{name:'Calibration',exact:true}).click();
 const cal=page.locator('.gs26-calibration-page');await cal.getByRole('button',{name:'New sequence…',exact:true}).waitFor();
 await cal.getByRole('button',{name:'50kg',exact:true}).click();
 const plot=cal.locator('.gs26-cal-plot');await plot.waitFor();await page.waitForTimeout(500);
 const card=plot.locator('xpath=..');
 if(process.env.GS_CALIBRATION_FIT_SHOT){await card.scrollIntoViewIfNeeded();await card.screenshot({path:process.env.GS_CALIBRATION_FIT_SHOT});}
 // Points, line and zero in one reference, whatever reference the stored points are in.
 const oneReference=async()=>{
 const geometry=await plot.evaluate(root=>{
  const d=root.querySelector('path')?.getAttribute('d')||'';
  const line=[...d.matchAll(/[ML]([-0-9.]+),([-0-9.]+)/g)].map(m=>[+m[1],+m[2]]);
  const dots=[...root.querySelectorAll('circle.gs26-cal-dot')].map(c=>({kind:c.getAttribute('data-kind'),x:+c.getAttribute('cx'),y:+c.getAttribute('cy')}));
  return {line,dots};
 });
 const at=x=>{const l=geometry.line;for(let i=1;i<l.length;i++){if(x<=l[i][0]){const t=(x-l[i-1][0])/(l[i][0]-l[i-1][0]);return l[i-1][1]+t*(l[i][1]-l[i-1][1]);}}return NaN;};
 assert.ok(geometry.line.length>=40,'the line is drawn');
 // No clamp: the line keeps one slope over the whole plot.
 const slopes=geometry.line.slice(1).map((p,i)=>(p[1]-geometry.line[i][1])/(p[0]-geometry.line[i][0]));
 assert.ok(Math.max(...slopes)-Math.min(...slopes)<0.01,'the line is straight (no flat clamp): '+Math.min(...slopes)+'..'+Math.max(...slopes));
 const zero=geometry.dots.find(d=>d.kind==='zero');assert.ok(zero,'the zero is drawn as its own marker');
 assert.ok(Math.abs(at(zero.x)-zero.y)<1.5,'the line reads 0 at the zero');
 const points=geometry.dots.filter(d=>d.kind==='point');assert.equal(points.length,6);
 // Each point is on the line by its fit residual (at most 0.86 kg, a few px).
 for(const p of points)assert.ok(Math.abs(at(p.x)-p.y)<8,'point on the line: '+JSON.stringify(p)+' line '+at(p.x));
 return points;
 };
 const before=await oneReference();
 await cal.locator('.gs26-cal-fit-equation').getByText('intercept -34.9573 kg after the re-zero (fit b -28.6865 kg, re-zero offset -6.2707 kg)',{exact:false}).waitFor();
 await cal.locator('.gs26-cal-rezero-shift').getByText('Points moved to the current zero (+0.4268 mV = 6.271 kg since they were captured; points without a stored zero are relative to where the fit reads 0)',{exact:false}).waitFor();
 await cal.locator('.gs26-cal-recalibrate').getByText('more than 2 kg',{exact:false}).waitFor();
 await cal.getByText('fit residual -0.217 kg · reads -4.027 kg now (-6.487)',{exact:false}).waitFor();
 // An automatic zero (tare) 1 kg up: the station moves only zero_raw. The
 // points follow the zero, stay on the line, and the drift grows by 1 kg.
 const ch0=calibration.extra_channels.ch0;ch0.zero_raw=Math.fround(0.0023790319+1/14693.906);calibration.revision=13;
 await page.reload();await cal.getByRole('button',{name:'New sequence…',exact:true}).waitFor();
 await cal.getByRole('button',{name:'50kg',exact:true}).click();await plot.waitFor();await page.waitForTimeout(500);
 const after=await oneReference();
 assert.equal(after.length,before.length);
 const shift=await cal.locator('.gs26-cal-rezero-shift').textContent();
 assert.ok(shift.includes('Points moved to the current zero (+0.4948 mV = 7.271 kg since they were captured'),'after the automatic zero: '+shift);
 await cal.getByText('fit residual -0.217 kg · reads -5.027 kg now (-7.487)',{exact:false}).waitFor();
 assert.deepEqual(errors,[]);
 await context.close();console.log('PASS actual Wasm: the fit card draws the Pi-shaped calibration in the current zero, before and after an automatic zero');
}catch(error){console.error('CALIBRATION_FIT_FAILURE '+String(error));throw error;}finally{if(heldGetRelease)heldGetRelease();for(const release of postReleases.splice(0))release();await browser.close();for(const socket of serverSockets)socket.destroy();await new Promise(resolve=>server.close(resolve));}\`;
try{await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64'));}catch(error){console.error(error.name+': '+error.message);process.exitCode=1;}
`;
script=script.replaceAll('\\`','`');
try{await import('data:text/javascript;base64,'+Buffer.from(script).toString('base64'));}catch(error){console.error(error.name+': '+error.message);process.exitCode=1;}
