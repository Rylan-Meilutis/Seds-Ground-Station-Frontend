// Actual optimized Wasm, inert localhost APIs; no commands or hardware access.
// The load-cell FFT analysis of a recorded fire (GroundStation26
// docs/loadcell-oscillation.md) in a recording's Motor & flight summary:
// the recommended filter is on by default and says what it changed; Off and
// Manual stay available; the peak table zooms the chart and adds manual
// notches; display toggles (dB, log frequency, harmonics, per-window
// spectra); the spectrum's hover readout and zoom reset; the spectrogram;
// custom FFT runs with the station's plan, refusals, the Advanced options
// and overlaid runs; the export ZIP and a run's CSV; saving the choice and a
// run only for an account the station lets save (hidden otherwise). Phone
// and desktop widths, large text, the text audit. All values are invented.
// With GS_SHOT_DIR set it also saves screenshots (light and dark, 1280 and
// 430 px, 200 % text).
import fs from 'node:fs';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
if(!URL.parse)URL.parse=(input,base)=>{try{return new URL(input,base)}catch{return null}};
const source=fs.readFileSync('tests/navigation-checklists.mjs','utf8');
const boundary=source.indexOf('try {\n const context=');
if(boundary<0)throw Error('Navigation fixture boundary changed');
let fixture=source.slice(0,boundary).replace("process.env.PLAYWRIGHT_MODULE || 'playwright'",JSON.stringify(pathToFileURL(path.resolve(process.env.PLAYWRIGHT_MODULE)).href));
fixture=fixture.replace('let lists={',`
const recordingId='launch.2027-01-15_09-00-00_fire';
const seeded=seed=>()=>{seed=(seed*1103515245+12345)%2147483648;return seed/2147483648-0.5;};
const thrustKg=t=>t<0.1?0:t<0.3?224*(t-0.1)/0.2:t<4?224-40*(t-0.3)/3.7:t<5?184*(5-t):0;
const lorentz=(f,f0,a,w)=>a/(1+((f-f0)/(w/2))**2);
function spectrum(peaks,floor,notched,step=0.2,top=500){const out=[];const n=seeded(7);for(let k=0;k*step<=top;k++){const f=+(k*step).toFixed(4);let a=floor*(1+0.3*n())+6/(1+(f/1.5)**2);for(const [f0,amp,w] of peaks)a+=notched.some(x=>Math.abs(f0-x)<1)?lorentz(f,f0,amp,w)*0.004:lorentz(f,f0,amp,w);out.push([f,+a.toPrecision(5)]);}return out;}
function series(withSine){const out=[];const n=seeded(3);for(let i=0;i<=2470;i++){const t=i*0.002;out.push([+t.toFixed(4),+(thrustKg(t)+(withSine&&t>0.3&&t<5?2.9*Math.sin(2*Math.PI*37.1*t):0)+0.3*n()).toFixed(4)]);}return out;}
function thrust(scale){const out=[];for(let i=0;i<=240;i++){const t=i*0.05;out.push([+t.toFixed(3),+(thrustKg(t)*9.80665*scale).toFixed(1)]);}return out;}
function spectrogram(){const times=[],freqs=[],db=[];for(let r=0;r<120;r++)freqs.push(+(r*500/119).toFixed(2));for(let c=0;c<60;c++){const t=-1+c*0.12;times.push(+t.toFixed(2));db.push(freqs.map(f=>+((t>0.3&&t<5?-10:-60)*(Math.abs(f-37.1)<5?0.2:1)-40-f/20).toFixed(1)));}return {times_s:times,freqs_hz:freqs,db,db_min:-100,db_max:-12,window:'Blackman-Harris (4-term)',segment_s:0.5,overlap:0.75,resolution_hz:2,enbw_bins:2.004};}
const windows=[{id:'pre',label:'Before ignition (quiet)',from_s:-5,to_s:-0.2},{id:'burn',label:'Burn',from_s:0,to_s:4.94},{id:'tail',label:'Tail-off',from_s:3.94,to_s:6.94},{id:'custom',label:'Custom',from_s:0,to_s:4.94}];
const peak=(freq_hz,amplitude,prominence_db,width_hz,q,stand,notch,reasons)=>({freq_hz,amplitude,floor:0.02,prominence_db,width_hz,excess_width_hz:width_hz*0.9,q,q_lower_bound:false,narrow:stand,in_reference_window:false,likely_stand_resonance:stand,notched:false,suggested_notch:notch,reasons});
const recommended={notches:[{freq_hz:37.08,q:13.1}],lowpass_hz:null,envelope_bandwidth_hz:4.38,notch_from_hz:8.75,ripple_kg:0.2,reasons:['Notch 37.08 Hz: a likely stand resonance above twice the thrust bandwidth.']};
const fftSignals=[{key:'kg1000',label:'Thrust load cell (KG1000)',unit:'kg',sources:[{id:'merged',label:'SD and network, merged',available:true,reason:null,sample_rate_hz:1000,from_s:-10,to_s:30,samples:40001},{id:'sd',label:'Board SD only',available:true,reason:null,sample_rate_hz:1000,from_s:-10,to_s:30,samples:40001},{id:'network',label:'Network telemetry only',available:false,reason:'no network samples',sample_rate_hz:null,from_s:null,to_s:null,samples:0}]},
 {key:'kg50',label:'Fill load cell (KG50)',unit:'kg',sources:[{id:'merged',label:'SD and network, merged',available:true,reason:null,sample_rate_hz:1000,from_s:-10,to_s:30,samples:40001}]},
 {key:'chamber',label:'Chamber pressure',unit:'psi',sources:[{id:'merged',label:'SD and network, merged',available:true,reason:null,sample_rate_hz:500,from_s:-10,to_s:30,samples:20001}]}];
const fftWindows=[['blackman_harris','Blackman-Harris (4-term)',false,0.35875,2.0044,1.9],['blackman_nuttall','Blackman-Nuttall (4-term)',false,0.3636,1.9761,1.87],['hann','Hann',false,0.5,1.5,1.44],['hamming','Hamming',false,0.54,1.3628,1.3],['flat_top','Flat-top (HFT90D)',false,0.2098,3.8832,3.84],['rectangular','Rectangular',false,1,1,0.89],['blackman_harris_7','Blackman-Harris (7-term)',true,0.271,2.6319,2.48],['kaiser','Kaiser',true,0.358,2.009,1.9],['dolph_chebyshev','Dolph-Chebyshev',true,0.338,2.121,2.01]].map(([id,label,advanced,coherent_gain,enbw_bins,half_power_bins])=>({id,label,advanced,coherent_gain,enbw_bins,half_power_bins,parameter:id==='kaiser'?{key:'kaiser_beta',label:'Kaiser β',unit:'',default:12,min:0,max:50}:id==='dolph_chebyshev'?{key:'sidelobe_db',label:'Sidelobe level',unit:'dB',default:120,min:20,max:300}:null}));
const defaults={label:'',signal:'kg1000',source:'merged',range:'burn',from_s:null,to_s:null,window:'blackman_harris',kaiser_beta:12,sidelobe_db:120,method:'single',segment_s:1,overlap_pct:50,pad:4,detrend:'linear',scale:'amplitude',nw:4,tapers:7,weighting:'adaptive',confidence_pct:null,adc_bits:24,adc_span:null,pre_floor:false,cross_signal:null,zoom_from_hz:null,zoom_to_hz:null,zoom_points:2001};
let savedRuns=[];
function analysis({canSave,mode,notches,lowpass,origin}){
 const applied=mode==='auto'?recommended.notches.map(n=>n.freq_hz):mode==='manual'?notches.map(n=>n.freq_hz):[];
 const filtered=applied.length>0||(mode==='manual'&&lowpass);
 const label=mode==='auto'?'Notch 37.1 Hz (Q 13.1)':mode==='manual'?notches.map(n=>'Notch '+n.freq_hz.toFixed(1)+' Hz (Q '+n.q.toFixed(1)+')').join(', '):'';
 const settings={window:'burn',custom_from_s:null,custom_to_s:null,mode,notches:mode==='manual'?notches:[],lowpass_hz:mode==='manual'?lowpass:null,thresholds:{min_hz:3,max_hz:null,prominence_db:14,floor_halfwidth_hz:5,max_peaks:10,resonance_q:8,narrow_widths:2,reference_prominence_db:6,match_tolerance_pct:3,impulse_change_limit_pct:1,notch_bandwidth_factor:2,lowpass_bandwidth_factor:8,broadband_share:0.02}};
 const stand=peak(37.08,2.874,42.7,1.42,26.1,true,{freq_hz:37.08,q:13.1},['Narrow peak (Q 26): typical of a structural resonance']);
 const broad=peak(112.4,0.142,17.9,8.8,12.8,false,{freq_hz:112.4,q:6.4},[]);
 stand.notched=applied.some(f=>Math.abs(f-37.08)<0.5);broad.notched=applied.some(f=>Math.abs(f-112.4)<0.5);
 const channel=(key,label,peaks,floor,sine)=>({key,label,unit:'kg',sources:['daq_sd'],samples:4941,sample_rate_hz:1000,nyquist_hz:500,resampled:false,gaps:0,max_gap_s:0.001,over_range_samples:0,
  window_name:'Blackman-Harris (4-term)',detrend:'linear',fft_size:19764,resolution_hz:0.20239,enbw_bins:2.0044,effective_resolution_hz:0.40567,window_width_hz:0.3846,step_hz:0.20239,
  spectrum:spectrum(peaks.map(p=>[p.freq_hz,p.amplitude,p.width_hz]),floor,[]),spectrum_filtered:filtered?spectrum(peaks.map(p=>[p.freq_hz,p.amplitude,p.width_hz]),floor,applied):[],
  window_spectra:[['pre','Before ignition (quiet)',-5,-0.2,0.004],['burn','Burn',0,4.94,floor],['tail','Tail-off',3.94,6.94,0.01]].map(([id,label,from_s,to_s,f])=>({id,label,from_s,to_s,resolution_hz:0.2,step_hz:0.2,spectrum:spectrum(id==='burn'?peaks.map(p=>[p.freq_hz,p.amplitude,p.width_hz]):[],f,[],0.4)})),
  spectrogram:spectrogram(),
  peaks,raw:series(sine),filtered:filtered?series(false):[],filters_applied:filtered?[label]:[],notes:[],error:null});
 return {format:'seds-gs-loadcell-oscillation',version:2,source_id:recordingId,label:'Test fire',simulated:false,ignition_ms:1800000000000,ignition_source:'main_valve_open',burn_end_s:4.94,
  settings,settings_origin:origin,saved:origin==='saved'?{saved_by:'ui-test',saved_ms:1800000100000}:null,can_save:canSave,windows,window:windows[1],reference_window:windows[0],
  channels:[channel('kg1000','Thrust load cell (KG1000)',[stand,broad],0.02,true),channel('kg50','Fill load cell (KG50)',[],0.006,false)],
  mode,mode_label:{auto:'Recommended',off:'Off',manual:'Manual'}[mode],applied:!!filtered,recommended,filter_label:label,impulse_change_pct:filtered?-0.014:null,
  derived:filtered?[{key:'peak_thrust',label:'Peak thrust',unit:'N',raw:2231.4,filtered:2197.0,change:-34.4,change_pct:-1.542,flag:null},{key:'total_impulse',label:'Total impulse',unit:'N·s',raw:9476.2,filtered:9474.9,change:-1.3,change_pct:-0.014,flag:null},{key:'burn_time',label:'Burn time',unit:'s',raw:4.84,filtered:4.84,change:0,change_pct:0,flag:null},{key:'average_thrust',label:'Average thrust',unit:'N',raw:1957.9,filtered:1957.6,change:-0.3,change_pct:-0.015,flag:null}]:[],
  thrust_raw:filtered?thrust(1.004):[],thrust_filtered:filtered?thrust(1):[],suggested_notches:[{freq_hz:37.08,q:13.1}],
  fft:{signals:fftSignals,windows:fftWindows,max_points:8000,defaults},runs:savedRuns,notes:[]};
}
function plan(spec,rate,samples){
 if(spec.method==='welch'&&spec.segment_s*rate>samples)return {error:'The segment ('+Math.round(spec.segment_s*rate)+' samples) is longer than the range ('+samples+' samples).'};
 const segment=spec.method==='welch'?Math.round(spec.segment_s*rate):samples;const hop=spec.method==='welch'?segment-Math.round(spec.overlap_pct/100*segment):segment;
 const averages=Math.floor((samples-segment)/hop)+1;const fft_size=segment*spec.pad;const w=fftWindows.find(x=>x.id===spec.window)||fftWindows[0];
 return {samples,sample_rate_hz:rate,segment,hop,averages,fft_size,bins:Math.floor(fft_size/2)+1,resolution_hz:+(rate/segment).toPrecision(6),enbw_bins:w.enbw_bins,effective_resolution_hz:+(w.enbw_bins*rate/segment).toPrecision(6),step_hz:+(rate/fft_size).toPrecision(6),coherent_gain:w.coherent_gain,half_power_bins:w.half_power_bins,dof:spec.method==='welch'?+(averages*1.9).toFixed(2):2,window:w.label,method:spec.method,detrend:spec.detrend};
}
function run(spec){
 const rate=1000,samples=4941;const p=plan(spec,rate,samples);if(p.error)return p;
 const psd=spec.scale==='psd';const label=spec.label||(spec.method==='welch'?'Welch '+spec.segment_s+' s':'Single');
 const conv=pts=>pts.map(([f,a])=>[f,psd?+(a*a/2/(p.enbw_bins*rate/p.segment)).toPrecision(5):a]);
 const sp=conv(spectrum([[37.08,2.874,1.42],[112.4,0.142,8.8]],0.02,[],Math.max(p.step_hz,0.5)));
 return {label,spec:{...defaults,...spec,label},signal_label:fftSignals.find(s=>s.key===spec.signal).label,unit:'kg',value_unit:psd?'kg²/Hz':'kg',source_label:'SD and network, merged',sources:['daq_sd'],from_s:0,to_s:4.94,resampled:false,plan:p,display_step_hz:Math.max(p.step_hz,0.5),spectrum:sp,
  confidence:spec.confidence_pct?{level_pct:spec.confidence_pct,dof:p.dof,lower:0.7,upper:1.5}:null,adc_floor:spec.adc_span?{bits:spec.adc_bits,span:spec.adc_span,lsb:spec.adc_span/2**spec.adc_bits,rms:spec.adc_span/2**spec.adc_bits/Math.sqrt(12),value:1e-5}:null,
  pre_floor:spec.pre_floor?conv(spectrum([],0.004,[],2)):[],
  cross:spec.cross_signal?{other_key:spec.cross_signal,other_label:'Fill load cell (KG50)',other_unit:'kg',transfer_unit:'kg/kg',threshold:0.153,averages:p.averages,effective_averages:+(p.dof/2).toFixed(2),coherence:sp.map(([f])=>[f,Math.abs(f-37.08)<2?0.95:0.05]),phase_deg:sp.map(([f])=>[f,+(-f*0.5%180).toFixed(2)]),transfer:sp.map(([f])=>[f,Math.abs(f-37.08)<2?2:0.1])}:null,
  zoom:spec.zoom_from_hz!=null?{from_hz:spec.zoom_from_hz,to_hz:spec.zoom_to_hz,step_hz:(spec.zoom_to_hz-spec.zoom_from_hz)/(spec.zoom_points-1),resolution_hz:0.2,enbw_bins:2.0044,spectrum:Array.from({length:spec.zoom_points},(_,i)=>{const f=spec.zoom_from_hz+i*(spec.zoom_to_hz-spec.zoom_from_hz)/(spec.zoom_points-1);return [+f.toFixed(4),+(0.02+lorentz(f,37.08,2.874,0.4)).toPrecision(5)];})}:null,
  notes:[]};
}
let canSave=false;const oscillationRequests=[];let current={mode:'auto',notches:[],lowpass:null,origin:'default'};
const realMotor={report_origin:'saved',simulated:false,ignition_ms:1800000000000,window_from_ms:1799999995000,window_to_ms:1800000017000,report:{id:'launch.fire',capture_label:'Test fire',status:'final',simulated:false,mode:'test_fire',total_impulse_ns:9476,burn_time_s:4.84,peak_thrust_n:2231,average_thrust_n:1958,impulse_sigma_ns:300,curve:thrust(1),quality_flags:[],flags:[]},series:{kg1000_kg:series(true).filter((_,i)=>i%10===0),kg50_kg:[[0,6],[5,0]],chamber_psi:[],tank_psi:[],sources:{kg1000:'daq_sd',kg50:'daq_sd'}}};
const liveReview={mode:'test_fire',mode_label:'Test fire',igt_active:false,firmware_sim:false,simulated:false,motor_simulated:false,flight_simulated:false,simulated_notice:null,show_motor:true,show_flight:false,capture:null,motor:null,flight:null,latest_capture_id:recordingId,latest_capture_label:'Test fire'};
const recordingReview={id:recordingId,source_kind:'capture',label:'Test fire',mode:'test_fire',mode_label:'Test fire',integrated_ground_test:false,simulated:false,motor_simulated:false,flight_simulated:false,simulated_notice:null,motor:realMotor,flight:null};
let lists={`);
fixture=fixture.replace("  if(pathname==='/api/checklists'||",`  if(pathname==='/api/flight_review/live'){res.setHeader('Content-Type','application/json');res.end(JSON.stringify(liveReview));return;}
  if(pathname==='/api/flight_review/recording/'+recordingId){res.setHeader('Content-Type','application/json');res.end(JSON.stringify(recordingReview));return;}
  if(pathname==='/api/flight_review/fft_plan'){
    let body='';for await(const chunk of req)body+=chunk;oscillationRequests.push({method:req.method,path:pathname,body});
    const b=JSON.parse(body);const p=plan({...defaults,...b.spec},b.sample_rate_hz,b.samples);res.setHeader('Content-Type','application/json');
    if(p.error){res.statusCode=422;res.end(JSON.stringify({error:p.error}));return;}res.end(JSON.stringify(p));return;
  }
  if(pathname.startsWith('/api/flight_review/recording/'+recordingId+'/oscillation')){
    let body='';for await(const chunk of req)body+=chunk;oscillationRequests.push({method:req.method,path:pathname,body,search:req.url.split('?')[1]||''});
    res.setHeader('Content-Type','application/json');
    const reply=()=>res.end(JSON.stringify(analysis({canSave,...current})));
    if(pathname.endsWith('/oscillation')&&req.method==='GET'){current={mode:'auto',notches:[],lowpass:null,origin:current.origin==='saved'?'saved':'default'};reply();return;}
    if(pathname.endsWith('/preview')&&req.method==='POST'){const s=JSON.parse(body);current={mode:s.mode,notches:s.notches||[],lowpass:s.lowpass_hz,origin:'request'};reply();return;}
    if(pathname.endsWith('/settings')&&req.method==='PUT'){if(!canSave){res.statusCode=403;res.end(JSON.stringify({error:'Saving needs settings permission (an administrator).'}));return;}const s=JSON.parse(body);current={mode:s.mode,notches:s.notches||[],lowpass:s.lowpass_hz,origin:'saved'};reply();return;}
    if(pathname.endsWith('/fft')&&req.method==='POST'){const r=run({...defaults,...JSON.parse(body)});if(r.error){res.statusCode=422;res.end(JSON.stringify(r));return;}res.end(JSON.stringify(r));return;}
    if(pathname.endsWith('/runs')&&req.method==='PUT'){if(!canSave){res.statusCode=403;res.end('{"error":"forbidden"}');return;}savedRuns=[...savedRuns,{id:'run-'+(savedRuns.length+1),spec:JSON.parse(body),saved_by:'ui-test',saved_ms:1800000200000}];res.end(JSON.stringify({runs:savedRuns}));return;}
    if(pathname.includes('/runs/')&&req.method==='DELETE'){if(!canSave){res.statusCode=403;res.end('{"error":"forbidden"}');return;}savedRuns=savedRuns.filter(r=>!pathname.endsWith('/'+r.id));res.end(JSON.stringify({runs:savedRuns}));return;}
    if(pathname.endsWith('/export.zip')){res.setHeader('Content-Type','application/zip');res.end(Buffer.from('PK\\x05\\x06'+'\\x00'.repeat(18),'binary'));return;}
    if(pathname.endsWith('/export.csv')||pathname.endsWith('/fft.csv')){res.setHeader('Content-Type','text/csv');res.end('# synthetic\\nfreq_hz,amplitude\\n1,0.1\\n');return;}
    res.statusCode=404;res.end('{}');return;
  }
  if(pathname==='/api/station_mode'){res.setHeader('Content-Type','application/json');res.end(JSON.stringify((b=>b&&typeof b.effective_mode==='string'?{...b,mode_profile:JSON.parse(process.getBuiltinModule('node:fs').readFileSync('tests/fixtures/backend-contract/station-modes/snapshot.json','utf8')).modes.find(m=>m.id===b.effective_mode)?.profile??null}:{...b,mode_profile:null})({effective_mode:'test_fire',synchronized:true,local_build_mode:'test_fire',primary:true})));return;}
  if(pathname==='/api/checklists'||`);
fixture+=`
const {auditText}=await import(${JSON.stringify(pathToFileURL(path.resolve('tests/lib/text-audit.mjs')).href)});
const {measure,large}=await import(${JSON.stringify(pathToFileURL(path.resolve('tests/lib/phone-width.mjs')).href)});
const shots=process.env.GS_SHOT_DIR;if(shots)fs.mkdirSync(shots,{recursive:true});
async function open(theme){
 const context=await browser.newContext({viewport:{width:1280,height:900},acceptDownloads:true});
 await context.addInitScript(({session,origin,theme})=>{if(!URL.parse)URL.parse=(input,base)=>{try{return new URL(input,base)}catch{return null}};localStorage.setItem('navigation-style','tabs');localStorage.setItem('gs_theme_preset',theme==='light'?'light':'default');localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));},{session,origin,theme});
 const commands=[],errors=[];await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});await context.routeWebSocket(url=>url.pathname==='/ws',socket=>{socket.onMessage(data=>commands.push(data));const beat=setInterval(()=>socket.send('{"ty":"TestBeat"}'),1000);socket.onClose(()=>clearInterval(beat));});
 const page=await context.newPage();lastPage=page;page.on('pageerror',error=>errors.push(error.message));await page.goto(origin+'/dashboard');await page.getByRole('button',{name:/Choose tab/}).click();await page.locator('#dashboard-tab-picker').getByRole('button',{name:'Motor & flight',exact:true}).click();
 await page.getByRole('button',{name:'Review and export it',exact:true}).click();
 const section=page.locator('[data-oscillation]');await section.locator('[data-fft-chart="spectrum-kg1000"]').waitFor({timeout:20000});
 return {context,page,section,commands,errors};
}
async function check(page,section,label){
 for(const [width,height] of [[1280,800],[430,932],[320,800]]){
  await page.setViewportSize({width,height});await page.waitForTimeout(250);
  for(const scale of [1,2]){
   if(scale===2)await large(page,'[data-oscillation]',true,2);
   const fit=await measure(page,'[data-oscillation]');
   // The graphs' zoom help is screen-reader text, one clipped pixel by design.
   fit.out=fit.out.filter(o=>!o.includes('[data-zoom-help]'));
   assert.deepEqual(fit.out,[],label+' '+width+' px x'+scale+': '+fit.out.join('; '));
   assert(fit.doc<=1,label+' '+width+' px: the page scrolls sideways by '+fit.doc);
   const audit=await page.evaluate(auditText,{root:'[data-oscillation]'});
   assert.deepEqual(audit.overlaps,[],label+' '+width+' px x'+scale+' overlaps');
   if(scale===2)await large(page,'[data-oscillation]',false);
  }
 }
 await page.setViewportSize({width:1280,height:800});
}
async function shoot(page,section,name,theme){
 if(!shots)return;
 for(const [width,height,scale] of [[1280,800,1],[430,932,1],[430,932,2]]){
  await page.setViewportSize({width,height});await page.waitForTimeout(300);
  if(scale===2)await large(page,'[data-oscillation]',true,2);
  const box=await section.boundingBox({timeout:5000}).catch(async e=>{await page.screenshot({path:path.join(shots,'FAIL-'+name+'-'+width+'.png')});throw e;});
  const tall=Math.min(16000,Math.ceil(box.height)+700);
  await page.setViewportSize({width,height:Math.max(height,tall)});await page.waitForTimeout(300);
  await section.screenshot({path:path.join(shots,name+'-'+theme+'-'+width+(scale===2?'-200pct':'')+'.png'),animations:'disabled'});
  if(scale===2)await large(page,'[data-oscillation]',false);
 }
 await page.setViewportSize({width:1280,height:800});
}
let lastPage=null;
const previews=()=>oscillationRequests.filter(r=>r.path.endsWith('/preview')).map(r=>JSON.parse(r.body));
try {
 for(const theme of shots?['light','dark']:['dark']){
  // A viewer: the recommended filter is applied by default and says what it changed.
  canSave=false;savedRuns=[];current={mode:'auto',notches:[],lowpass:null,origin:'default'};oscillationRequests.length=0;
  let {context,page,section,commands,errors}=await open(theme);
  let text=await section.innerText();
  for(const want of ['Load-cell FFT analysis','Thrust load cell (KG1000)','Fill load cell (KG50)','Recommended filter applied: Notch 37.1 Hz (Q 13.1). Total impulse changed −0.01 %.','Thrust bandwidth 4.38 Hz; notches only above 8.8 Hz.','Top peaks','37.08 Hz','42.7 dB','Notched','2.00 bins (effective resolution 0.406 Hz)','0.202 Hz steps, peak-held','Custom FFT runs'])assert(text.includes(want),want+' missing: '+text);
  assert(text.toLowerCase().includes('likely stand'),'the stand mark');
  assert(await section.locator('input[data-oscillation-mode-choice="auto"]').isChecked(),'Recommended is the default');
  assert.equal(await section.locator('[data-fft-chart="spectrum-kg1000"] [data-spectrum-peak]').count(),2,'both peaks are numbered on the chart');
  assert.equal(await section.locator('[data-fft-spectrogram="kg1000"] img').count(),1,'the spectrogram is drawn');
  assert.equal(await section.locator('[data-fft-spectrogram-legend]').count(),2,'with a colour legend');
  assert.equal(await section.locator('[data-oscillation-save]').count(),0,'the save is hidden for an account that may not save');
  const options=await section.locator('select[data-oscillation-window] option').allInnerTexts();
  assert.deepEqual(options,['Before ignition (quiet) (-5.0 to -0.2 s)','Burn (0.0 to 4.9 s)','Tail-off (3.9 to 6.9 s)','Custom'],'the station\\'s windows');
  await check(page,section,'viewer');
  await shoot(page,section,'1-recommended-default',theme);
  // Hover readout on the spectrum, and the zoom reset after a ctrl + wheel zoom.
  const chart=section.locator('[data-fft-chart="spectrum-kg1000"] .gs26-readout-host');
  await chart.scrollIntoViewIfNeeded();
  const plot=await chart.locator('[data-readout-plot]').boundingBox();
  await page.mouse.move(plot.x+plot.width*0.3,plot.y+plot.height/2);
  await chart.locator('[data-readout-pop]').waitFor({state:'visible'});
  assert.match(await chart.locator('[data-readout-pop]').innerText(),/Hz/);
  await page.keyboard.down('Control');await page.mouse.wheel(0,-600);await page.keyboard.up('Control');
  await chart.locator('[data-zoom-reset]').waitFor({state:'visible'});
  await chart.locator('[data-zoom-reset]').click();
  await chart.locator('[data-zoom-reset]').waitFor({state:'hidden'});
  // The peak table zooms the chart to a peak.
  await section.locator('[data-peak-zoom="1"]').first().click();
  await section.locator('[data-fft-focus]').waitFor();
  assert.match(await section.locator('[data-fft-focus]').innerText(),/Showing \\d\\d\\.\\d\\d to 4\\d\\.\\d\\d Hz/);
  await section.locator('[data-fft-show-all]').click();
  await section.locator('[data-fft-focus]').waitFor({state:'detached'});
  // Display toggles: linear, log frequency, harmonics, per-window spectra.
  await section.locator('input[data-fft-db]').uncheck();
  await section.getByText('Thrust load cell (KG1000): amplitude (kg)',{exact:true}).waitFor();
  await section.locator('input[data-fft-log-freq]').check();
  await section.getByText('Frequency (Hz, log scale)').first().waitFor();
  await section.locator('select[data-fft-harmonics]').selectOption('1');
  await section.locator('[data-fft-harmonic="2"]').first().waitFor({state:'attached'});
  await section.locator('input[data-fft-window-spectra]').check();
  assert((await section.locator('[data-fft-chart="spectrum-kg1000"]').innerText()).includes('Tail-off (3.9 to 6.9 s)'));
  await check(page,section,'display options');
  await shoot(page,section,'2-display-options',theme);
  await section.locator('input[data-fft-db]').check();await section.locator('input[data-fft-log-freq]').uncheck();await section.locator('input[data-fft-window-spectra]').uncheck();
  // Off previews at once.
  await section.locator('input[data-oscillation-mode-choice="off"]').check();
  await section.getByText('Filter off: the readings are analysed as recorded.').waitFor();
  assert.equal(previews().at(-1).mode,'off');
  // Add notch: Manual with the recommendation plus the peak's notch, previewed at once.
  await section.locator('input[data-oscillation-mode-choice="auto"]').check();
  await section.getByText('Recommended filter applied',{exact:false}).waitFor();
  await section.locator('[data-peak-add-notch="2"]').click();
  await section.locator('[data-oscillation-manual]').waitFor();
  await page.waitForFunction(()=>document.querySelector('[data-oscillation-filter-status]')?.innerText.startsWith('Manual filter applied'));
  let sent=previews().at(-1);
  assert.equal(sent.mode,'manual');assert.deepEqual(sent.notches,[{freq_hz:37.08,q:13.1},{freq_hz:112.4,q:6.4}]);assert.equal(sent.thresholds.prominence_db,14,'thresholds pass through');
  text=await section.innerText();
  for(const want of ['Effect on the burn values','2231.4 N → 2197.0 N (−1.54 %)','Preview, not saved','In the manual filter','Thrust load cell (KG1000), raw and filtered'])assert(text.includes(want),want+' missing: '+text);
  await check(page,section,'manual');
  await shoot(page,section,'3-manual-notches',theme);
  // Custom FFT runs: the plan first, refusals, then runs overlaid.
  const custom=section.locator('[data-fft-custom]');
  await custom.locator('[data-fft-plan]').waitFor();
  assert.match(await custom.locator('[data-fft-plan]').innerText(),/4941 samples at 1000 Hz · 1 average · 9883 bins \\(FFT 19764\\)/);
  assert((await custom.locator('select[data-fft-window] option').allInnerTexts()).includes('Kaiser (open Advanced)'),'advanced windows say why they wait');
  await custom.locator('select[data-fft-method]').selectOption('welch');
  await custom.getByRole('spinbutton',{name:'Welch segment length (s)'}).fill('10');
  await custom.locator('[data-fft-plan-refused]').waitFor();
  assert.match(await custom.locator('[data-fft-plan-refused]').innerText(),/longer than the range/);
  assert(await custom.locator('[data-fft-run]').isDisabled(),'Run waits for a possible plan');
  await custom.getByRole('spinbutton',{name:'Welch segment length (s)'}).fill('0.5');
  await custom.locator('[data-fft-plan]').waitFor();
  assert.match(await custom.locator('[data-fft-plan]').innerText(),/18 averages/);
  await custom.locator('[data-fft-run]').click();
  await custom.locator('[data-fft-run-row="1"]').waitFor();
  await custom.locator('[data-fft-chart="runs-amplitude"]').waitFor();
  // Advanced: PSD, a band, the floors, coherence against the fill cell and a zoom band.
  await custom.getByRole('button',{name:'Advanced options'}).click();
  assert.equal(await custom.getByRole('button',{name:'Hide advanced options'}).getAttribute('aria-expanded'),'true');
  await custom.locator('input[name="fft-scale"][value="psd"]').check();
  await custom.getByRole('spinbutton',{name:/Chi-squared confidence level/}).fill('95');
  await custom.getByRole('spinbutton',{name:/ADC full-scale span/}).fill('2000');
  await custom.getByRole('checkbox',{name:'Show the measured pre-ignition floor'}).check();
  await custom.locator('select[data-fft-cross]').selectOption('kg50');
  await custom.getByRole('spinbutton',{name:'Zoom FFT band start (Hz)'}).fill('30');
  await custom.getByRole('spinbutton',{name:'Zoom FFT band end (Hz)'}).fill('45');
  await custom.getByRole('textbox',{name:'Run label (legend text)'}).fill('PSD with extras');
  await custom.locator('[data-fft-plan]').waitFor();
  await custom.locator('[data-fft-run]').click();
  await custom.locator('[data-fft-run-row="2"]').waitFor();
  for(const id of ['runs-psd','coherence-2','phase-2','transfer-2','zoom-2'])await custom.locator('[data-fft-chart="'+id+'"]').waitFor();
  const fftBody=JSON.parse(oscillationRequests.filter(r=>r.path.endsWith('/fft')).at(-1).body);
  assert.deepEqual([fftBody.scale,fftBody.confidence_pct,fftBody.adc_span,fftBody.pre_floor,fftBody.cross_signal,fftBody.zoom_from_hz,fftBody.zoom_to_hz,fftBody.label],['psd',95,2000,true,'kg50',30,45,'PSD with extras']);
  assert((await custom.locator('[data-fft-chart="runs-psd"]').innerText()).includes('24-bit ADC floor'));
  assert.equal(await custom.locator('[data-fft-run-save]').count(),0,'a viewer cannot save a run');
  await check(page,section,'custom runs');
  await shoot(page,section,'4-custom-runs',theme);
  // Downloads: the run's CSV and the export ZIP.
  let download=page.waitForEvent('download');await custom.locator('[data-fft-run-csv="2"]').click();await download;
  const csv=oscillationRequests.filter(r=>r.path.endsWith('/fft.csv')).at(-1);
  assert(csv&&decodeURIComponent(csv.search).includes('"label":"PSD with extras"'),'the run CSV carries its settings');
  download=page.waitForEvent('download');await section.locator('[data-oscillation-export-zip]').click();assert.match((await download).suggestedFilename(),/^loadcell-fft-.*\\.zip$/);
  assert(!oscillationRequests.some(r=>r.method==='PUT'||r.method==='DELETE'),'a viewer never saves');
  assert.deepEqual(commands,[],'the analysis sends no command');assert.deepEqual(errors,[]);await context.close();
  // An account the station lets save: the choice and a run are saved after the confirmation.
  canSave=true;savedRuns=[];current={mode:'auto',notches:[],lowpass:null,origin:'default'};oscillationRequests.length=0;
  ({context,page,section,commands,errors}=await open(theme));
  assert.equal(await section.locator('[data-oscillation-save]').count(),1,'the save is shown');
  await section.locator('input[data-oscillation-mode-choice="off"]').check();
  await section.getByText('Filter off: the readings are analysed as recorded.').waitFor();
  await section.locator('[data-oscillation-save]').click();
  await page.locator('[data-setting-confirm="loadcell_oscillation"]').waitFor();
  assert(!oscillationRequests.some(r=>r.method==='PUT'),'nothing is saved before the confirmation');
  await shoot(page,page.locator('[data-setting-confirm="loadcell_oscillation"]'),'5-save-confirmation',theme);
  await page.getByTestId('setting-confirm-button').click();
  await section.getByText('Saved for this fire.',{exact:true}).waitFor();
  assert.equal(JSON.parse(oscillationRequests.find(r=>r.method==='PUT'&&r.path.endsWith('/settings')).body).mode,'off');
  assert((await section.innerText()).includes('Saved for this fire (by ui-test)'));
  const customAdmin=section.locator('[data-fft-custom]');
  await customAdmin.locator('[data-fft-plan]').waitFor();
  await customAdmin.locator('[data-fft-run]').click();
  await customAdmin.locator('[data-fft-run-save="1"]').click();
  await page.locator('[data-setting-confirm="loadcell_oscillation"]').waitFor();
  await page.getByTestId('setting-confirm-button').click();
  await customAdmin.locator('[data-fft-run-saved]').waitFor();
  assert.equal(savedRuns.length,1);
  await check(page,section,'admin saved');
  await shoot(page,section,'6-admin-saved',theme);
  await customAdmin.locator('[data-fft-run-remove="1"]').click();
  await page.locator('[data-setting-confirm="loadcell_oscillation"]').waitFor();
  await page.getByTestId('setting-confirm-button').click();
  await customAdmin.locator('[data-fft-run-row]').waitFor({state:'detached'});
  assert.equal(savedRuns.length,0);
  assert.deepEqual(commands,[],'saving sends no command');assert.deepEqual(errors,[]);await context.close();
 }
 console.log('PASS actual Wasm load-cell FFT analysis: recommended filter on by default with its impulse change; Off and Manual; peak table zoom and add-notch; dB/log/harmonics/per-window toggles; hover readout and zoom reset; spectrogram with legend; custom runs with plan, refusal, Advanced options and overlays; run CSV and export ZIP; saving the choice and a run confirmed and only with permission; 1280/430/320 px with 200 % text fit and pass the text audit; no commands');
}catch(error){if(shots&&lastPage)await lastPage.screenshot({path:path.join(shots,'FAIL.png'),fullPage:true}).catch(()=>{});throw error;}finally{await browser.close();server.closeAllConnections();await new Promise(resolve=>server.close(resolve));}`;
try{await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64'));}catch(error){console.error(error.name+': '+error.message);process.exitCode=1;}
