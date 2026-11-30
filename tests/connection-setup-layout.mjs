// Native connection-page CSS geometry fixture; not a compiled iOS UI test.
// The fixture mirrors the page's structure with its production styles: on
// phones the TLS control and every bottom-row button (Open replay file among
// them) are on screen without scrolling, and no button text is clipped.
import fs from 'node:fs';
import assert from 'node:assert/strict';
const {chromium}=await import(process.env.PLAYWRIGHT_MODULE||'playwright');
const source=fs.readFileSync('src/app_connect_page.rs','utf8');
const shell=fs.readFileSync('src/app_shell.rs','utf8');
const css=fs.readFileSync('src/connection_setup.css','utf8');
const replayCss=fs.readFileSync('src/open_replay.css','utf8');
const global=shell.match(/const GLOBAL_CSS: &str = r#"([\s\S]*?)"#;/)[1];
const productionStyle=start=>source.split('\n').map(s=>s.trim()).find(s=>s.startsWith('"'+start)).slice(1).replace(/",$/,'').replaceAll('{}','#334155');
const pageStyle=productionStyle('min-height:var(--gs26-app-height)');
const addressStyle=productionStyle('position:relative; display:grid;');
const protocolStyle=productionStyle('position:relative; min-width:0; border-right:');
const selectStyle=productionStyle('width:100%; height:100%; min-width:0; min-height:44px;');
const inputStyle=productionStyle('width:100%; min-width:0; padding:12px; border:none;');
const cardHeight=productionStyle('height:auto; max-height:');
const button=shell.match(/fn shell_button_alt_style[^]*?format!\(\s*"([^"]+)"/)[1].replaceAll('{}','#334155');
assert.match(source,/include_str!\("connection_setup.css"\)/);
assert.match(source,/use_effect\((move \|\| )?discover_stations(\(\))?\)/,'discovery begins without trusting or selecting hints');
assert(!/Watch a recording with no station/.test(source),'the replay description block is gone');
assert(!/OpenReplayFile \{/.test(source),'the connect page has no separate replay block');
const actions=source.slice(source.indexOf('class: "gs26-connect-actions"'));
for(const needle of ['"Explore offline"','OpenReplayButton {','"Discover"','"Test Connection"','"Connect"'])assert(actions.includes(needle),'bottom row holds '+needle);
const tls='Disable TLS certificate verification for this host (self-signed certs)';
assert(source.includes(tls));
const labels=['Explore offline','Open replay file','Discover','Test Connection','Connect'];
const fixture=(station)=>`<style>${global}${css}${replayCss}</style><main id="main"><div class="gs26-connect-screen" style="${pageStyle}"><div class="gs26-connect-card" style="width:min(760px,100%);padding:24px;border:1px solid #334155;border-radius:16px;display:flex;flex-direction:column;overflow:hidden;${cardHeight}"><div class="gs26-connect-header" style="display:flex;align-items:flex-start;justify-content:space-between;gap:12px;margin-bottom:12px"><h1 style="margin:0;font-size:20px">UBSEDS GS</h1><div style="display:flex;gap:10px;flex-wrap:wrap"><button style="${button}">Settings</button><button style="${button}">Version</button></div></div><div class="gs26-connect-body" style="flex:1 1 auto;min-height:0;overflow:auto;padding-right:4px"><div class="gs26-connect-replay"></div><p style="margin:0 0 16px 0">Enter the station host and port. Example: <code>your-ground-station-url.com</code></p><div style="margin-bottom:16px;display:flex;flex-direction:column;gap:8px"><div role="status" style="font-size:13px">${station?'Select a station, then Connect.':"No stations found. Check this device's Wi-Fi and local-network access, or enter the station address below."}</div>${station?`<button class="discovered-station" style="${button}">GroundStation · https://${'long-station-name-'.repeat(12)}.local</button>`:''}</div><div class="gs26-station-address" style="${addressStyle}"><div style="${protocolStyle}"><select id="station-scheme" aria-label="Connection protocol" style="${selectStyle}"><option value="https://">https</option><option value="http://">http</option></select></div><input id="station-host" aria-label="Station host and port" style="${inputStyle}" value="192.168.3.7"></div><div style="margin-top:12px;display:flex;align-items:center;gap:10px"><input type="checkbox" aria-label="TLS"><div class="tls" style="font-size:13px">${tls}</div></div></div><div class="gs26-connect-actions" style="display:flex;gap:12px;margin-top:16px;padding-top:16px;align-items:center;flex-wrap:wrap;border-top:1px solid #334155"><div class="gs26-connect-offline-actions"><button class="gs26-connect-explore" style="${button}">Explore offline</button><label class="gs26-open-replay-button" style="${button}"><input type="file" aria-label="Open replay file">Open replay file</label></div><div class="gs26-connect-primary-actions"><button id="discover-stations" style="${button}">Discover</button><button style="${button}">Test Connection</button><button style="${button}">Connect</button></div></div></div></div></main>`;
const inView=(box,width,height)=>box&&box.x>=0&&box.y>=0&&box.x+box.width<=width+0.5&&box.y+box.height<=height+0.5;
const browser=await chromium.launch({headless:true,executablePath:process.env.CHROME_BINARY});
try {
 const page=await browser.newPage();
 // Phones: iPhone 17 Pro Max, a small phone (iPhone SE), the narrowest
 // supported width, a mid phone and landscape.
 for(const [width,height,phone] of [[440,956,true],[375,667,true],[320,568,false],[390,844,true],[844,390,false]]) for(const station of [false,true]) {
  await page.setViewportSize({width,height});
  await page.setContent(fixture(station));
  const rect=await page.locator('.gs26-connect-card').boundingBox();
  assert(rect.x>=0&&rect.x+rect.width<=width+1,'card fits '+width);
  assert(rect.y>=0&&rect.y+rect.height<=height+1,'card fits height '+height);
  const row=await page.locator('.gs26-station-address').boundingBox();
  const input=await page.locator('#station-host').boundingBox();
  assert(input.width>=140,'host remains usable '+width);
  assert(input.x+input.width<=row.x+row.width+1,'host fits address row');
  assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),'no horizontal page scroll');
  const body=page.locator('.gs26-connect-body');
  assert.equal(await body.evaluate(e=>e.scrollTop),0);
  const bodyBox=await body.boundingBox();
  // The whole of every bottom-row control is on screen, inside the card, with its label unclipped.
  for(const label of labels) {
   const control=label==='Open replay file'?page.locator('.gs26-open-replay-button'):page.getByRole('button',{name:label,exact:true});
   const box=await control.boundingBox();
   assert(inView(box,width,height),`${label} on screen at ${width}x${height}`);
   assert(box.x>=rect.x&&box.x+box.width<=rect.x+rect.width+0.5&&box.y+box.height<=rect.y+rect.height+0.5,`${label} inside the card at ${width}`);
   assert(box.height>=44&&box.height<=48,`${label} one line, touch height at ${width}: ${box.height}`);
   assert(await control.evaluate(e=>e.scrollWidth<=e.clientWidth+1),`${label} text not clipped at ${width}`);
  }
  if(!station&&phone) {
   // A phone with no stations listed (the first launch): the TLS control shows without scrolling.
   for(const target of [page.getByRole('checkbox',{name:'TLS'}),page.locator('.tls')]) {
    const box=await target.boundingBox();
    assert(inView(box,width,height)&&box.y>=bodyBox.y&&box.y+box.height<=bodyBox.y+bodyBox.height+0.5,`TLS control visible without scrolling at ${width}x${height}`);
   }
  }
  const protocol=page.getByRole('combobox',{name:'Connection protocol'});
  const box=await protocol.boundingBox();
  assert(box.height>=44&&box.x>=0&&box.x+box.width<=width,'native protocol picker fits with touch target');
  await protocol.selectOption('http://');assert.equal(await protocol.inputValue(),'http://');
  await protocol.selectOption('https://');assert.equal(await protocol.inputValue(),'https://');
  console.log(JSON.stringify({width,height,station,card:rect,host:input}));
 }
 console.log('PASS native connection-screen geometry: TLS control and all five bottom-row buttons on screen at phone sizes, no replay description');
} finally {await browser.close();}
