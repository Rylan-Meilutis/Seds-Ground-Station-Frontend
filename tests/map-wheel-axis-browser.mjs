// Vertical wheel/trackpad motion keeps the camera bearing and pitch in all map renderers.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
const repo=path.resolve(process.env.FRONTEND_ROOT || '.');
const pw=await import(process.env.PLAYWRIGHT_MODULE?pathToFileURL(path.resolve(process.env.PLAYWRIGHT_MODULE)).href:'playwright');
const runtime=await Promise.all((await fs.readdir(path.join(repo,'static/ground_map'))).filter(n=>n.endsWith('.js')).sort().map(n=>fs.readFile(path.join(repo,'static/ground_map',n),'utf8')));
const browser=await pw.chromium.launch({executablePath:process.env.CHROME_BINARY, args:['--enable-unsafe-swiftshader','--use-angle=swiftshader']});
const issues=[];
try{
 for(const renderer of ['maplibre','raster','three']){
  const page=await browser.newPage({viewport:{width:430,height:932}});
  await page.route('**/*',r=>{
   const url=new URL(r.request().url());
   if(url.hostname!=='axis.localhost')return r.abort();
   if(/^\/engine\/[A-Za-z0-9._-]+\.js$/.test(url.pathname))
    return r.fulfill({path:path.join(repo,'station_ui/rendering/three',path.basename(url.pathname)),contentType:'application/javascript'});
   return r.fulfill({contentType:'text/html',body:'<div id="ground-map" style="position:relative;width:400px;height:500px"></div>'});
  });
  await page.goto('http://axis.localhost');
  await page.addScriptTag({content:runtime.join('\n')});
  if(renderer==='maplibre')await page.addScriptTag({path:path.join(process.env.MAPLIBRE_ASSETS || path.join(repo,'static/vendor/maplibre-gl'),'maplibre-gl.js')});
  const results=await page.evaluate(async kind=>{
   const host=document.getElementById('ground-map'),results=[];
   let element=host,read;
   if(kind==='maplibre'){
    const map=groundMap=new maplibregl.Map({container:host,center:[2,1],zoom:6,attributionControl:false,style:{version:8,sources:{},layers:[{id:'bg',type:'background'}]}});
    await new Promise(resolve=>map.once('load',resolve));installCustomGestureHooks();element=map.getCanvasContainer();
    read=()=>[map.getBearing(),map.getPitch(),map.getZoom()];
   }else if(kind==='raster'){
    activateRasterFallback('local fixture',1,2,6);read=()=>[mapBearingDeg,0,rasterFallbackZoom];
   }else{
    const {attachMapGestures}=await import('/engine/replay-scene.js');
    let bearing=0,pitch=0,zoom=1;
    attachMapGestures(host,{release(){},turn(d){bearing+=d;},orbit(dx,dy){bearing+=dx;pitch+=dy;},tilt(d){pitch+=d;},pan(){},
      zoomAround(p,f){zoom*=f;},invalidate(){},disposed:()=>false,allowFling:()=>false});
    read=()=>[bearing,pitch,zoom];
   }
   const wheel=(x,y,extra={})=>element.dispatchEvent(new WheelEvent('wheel',{bubbles:true,cancelable:true,clientX:108,clientY:127,deltaX:x,deltaY:y,...extra}));
   const wait=ms=>new Promise(r=>setTimeout(r,ms));
   for(const [name,prime,delta] of [
      ['vertical',()=>{},[0,40,{}]],['sideways',()=>{},[38,0,{}]],['shift-vertical',()=>{},[0,40,{shiftKey:true}]],
      ['sideways-then-vertical',()=>wheel(35,2),[2,40,{}]],['pinch-then-vertical',()=>wheel(0,-8,{ctrlKey:true}),[1,40,{}]],
      ['after-explicit-drag',()=>{
        const ptr=(target,type,x,y,buttons)=>target.dispatchEvent(new PointerEvent(type,{bubbles:true,cancelable:true,pointerId:17,pointerType:'mouse',button:2,buttons,clientX:x,clientY:y}));
        ptr(element,'pointerdown',110,100,2);ptr(element,'pointermove',143,132,2);ptr(element,'pointerup',143,132,0);
        if(kind==='maplibre'){
          element.dispatchEvent(new MouseEvent('mousedown',{bubbles:true,button:2,buttons:2,clientX:110,clientY:100}));
          window.dispatchEvent(new MouseEvent('mousemove',{bubbles:true,button:2,buttons:2,clientX:142,clientY:132}));
          window.dispatchEvent(new MouseEvent('mouseup',{bubbles:true,button:2,buttons:0,clientX:142,clientY:132}));
        }
      },[1,40,{}]],
      ['focus-loss',()=>{window.dispatchEvent(new Event('blur'));},[0,40,{shiftKey:true}]],
      ['cancelled-drag',()=>{element.dispatchEvent(new PointerEvent('pointerdown',{bubbles:true,pointerId:42,pointerType:'mouse',button:2,buttons:2,clientX:110,clientY:100}));element.dispatchEvent(new PointerEvent('pointercancel',{bubbles:true,pointerId:42,pointerType:'mouse'}));},[1,40,{}]]
   ]){
     await wait(360);prime();await wait(70);const before=read();wheel(...delta);await wait(500);const after=read();
     results.push({name,before,after,stable:Math.abs(after[0]-before[0])<0.01&&Math.abs(after[1]-before[1])<0.01});
   }
   return results;
  },renderer);
  for(const x of results){console.log(renderer,x.name,x.stable?'PASS':'FAIL',JSON.stringify([x.before,x.after]));if(!x.stable)issues.push(renderer+'/'+x.name);}
  await page.close();
 }
 assert.deepEqual(issues,[]);
}finally{await browser.close();}
