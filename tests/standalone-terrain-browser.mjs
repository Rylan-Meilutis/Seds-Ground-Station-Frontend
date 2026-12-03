// The actual Rust-exported standalone replay HTML with the station's terrain
// embedded (recording_download `standalone_html_export_carries_terrain_and_imagery`),
// opened from file:// with the browser offline: the flight scene draws the
// heightmap as terrain (with its finer near grid) and paints the embedded imagery,
// and draws the embedded buildings as the 3D map does (facades, imagery roofs,
// the map's light), with no request.
//
//   GS_REPLAY_TERRAIN_HTML_PROOF=/tmp/terrain.html cargo test -- standalone_html_export_carries_terrain
//   GS_REPLAY_TERRAIN_HTML_PROOF=/tmp/terrain.html PLAYWRIGHT_MODULE=… CHROME_BINARY=… node tests/standalone-terrain-browser.mjs
import path from 'node:path';
import assert from 'node:assert/strict';
import {pathToFileURL} from 'node:url';
const {chromium}=await import(process.env.PLAYWRIGHT_MODULE||'playwright');
const html=process.env.GS_REPLAY_TERRAIN_HTML_PROOF;
if(!html){console.error('SKIP standalone-terrain-browser.mjs: GS_REPLAY_TERRAIN_HTML_PROOF must name the Rust-exported standalone replay HTML; scripts/run-browser-suite.sh produces it');process.exit(77);}
const shots=process.env.GS_UI_ARTIFACTS;
const browser=await chromium.launch({headless:true,executablePath:process.env.CHROME_BINARY,args:['--use-angle=swiftshader','--enable-unsafe-swiftshader']});
try{
 const context=await browser.newContext({viewport:{width:1100,height:900}});await context.setOffline(true);
 const page=await context.newPage(),errors=[],network=[];
 page.on('pageerror',e=>errors.push(e.message));page.on('request',r=>{if(/^https?:/.test(r.url()))network.push(r.url());});
 await page.goto(pathToFileURL(path.resolve(html)).href);
 await page.waitForFunction(()=>typeof player!=='undefined'&&player.visual?.canvas?.dataset.terrain==='dem',null,{timeout:60000});
 // Imagery from the file is painted on both terrain textures.
 await page.waitForFunction(()=>['terrain-near','terrain-far'].every(n=>player.visual.scene.getObjectByName(n)?.material?.map),null,{timeout:30000});
 // The station's buildings travel in the file: drawn with their appearance, roofs on the imagery.
 await page.waitForFunction(()=>{const b=player.visual.buildings;return b&&b.stats.built>0&&b.stats.imagery===2;},null,{timeout:30000});
 const scene=await page.evaluate(()=>{const v=player.visual,b=v.buildings,mesh=b.group.children.find(c=>c.isMesh);
  return {buildings:Number(v.canvas.dataset.buildings),styled:Number(v.canvas.dataset.buildingsStyled),near:v.scene.getObjectByName('terrain')?.userData?.near?.gridSize,
   look:!!mesh?.geometry.getAttribute('look'),pitched:mesh?.geometry.userData.pitched};});
 assert.deepEqual([scene.buildings,scene.styled],[4,4],'the embedded v2 buildings are drawn with their appearance');
 assert.equal(scene.near,17,'the embedded near grid replaces the inner quarter');
 assert(scene.look&&scene.pitched>=1,'textured walls and a pitched roof');
 const note=await page.evaluate(()=>document.getElementById('replay').innerText);
 assert.match(note,/Terrain: Mapzen\/Tilezen/,'the heightmap attribution is shown');
 assert.match(note,/Imagery: Esri/,'the imagery attribution is shown');
 assert.match(note,/Buildings: © OpenStreetMap contributors/,'the buildings\' OpenStreetMap (ODbL) attribution is shown');
 if(shots)await page.screenshot({path:`${shots}/standalone-replay-terrain.png`,fullPage:true});
 assert.deepEqual(network,[],'no network request');assert.deepEqual(errors,[]);
 console.log('PASS: the standalone replay HTML draws its embedded terrain (with the near grid), imagery and textured buildings offline from file://');
}finally{await browser.close();}
