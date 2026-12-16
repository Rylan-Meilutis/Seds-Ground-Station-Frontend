// Action card paint (actions_tab.css, design_system.css --gs-paint-*), in the real Wasm
// against the Actions fixture of actions-layout-browser.mjs (the station's own layout,
// loopback only). Visual only: the test checks the look, never what a card does.
// - An enabled card is glossy metallic paint (a gloss and a colour gradient over its role
//   fill, a lit edge); a disabled card is matte (no gradient, no edge light), in both themes.
// - Pressed (and held, the same look: the app has no hold state) an enabled card loses the
//   gloss and sinks in; a disabled card does not change.
// - An open valve keeps its glow, enabled or disabled. Abort keeps its ring and bloom when
//   enabled; disabled (aria-disabled) it stays red but matte: its ring only, no gloss, lit
//   edge or bloom. GS_CHAMBER_LAYOUT needs an Abort action for that case.
// - No card is pressed for real: pressed and held are the browser's :active, forced
//   through DevTools, so nothing is clicked or sent.
// GS_PAINT_SHEET=<dir> saves every card in every state and one combined sheet.
//
//   GS_CHAMBER_LAYOUT=../GroundStation26/backend/layout/layout.json node tests/action-paint-browser.mjs
import fs from 'node:fs';
const source=fs.readFileSync('tests/actions-layout-browser.mjs','utf8'),cut=source.indexOf('fixture+=`try {');
if(cut<0)throw Error('Actions fixture boundary changed');
const body=String.raw`
fixture+=String.raw` + '`' + String.raw`try {
 const sheet=process.env.GS_PAINT_SHEET;if(sheet)fs.mkdirSync(sheet,{recursive:true});
 const valves={Dump:true,NormallyOpen:true,Pilot:false,Nitrogen:false,Nitrous:false,RetractPlumbing:false};
 const base=JSON.parse(JSON.stringify(actionPolicy));
 const shots={};
 async function open(theme,enabled){
  actionPolicy=JSON.parse(JSON.stringify(base));
  for(const c of actionPolicy.controls){if(c.cmd in valves)c.actuated=valves[c.cmd];if(!enabled){c.enabled=false;c.disabled_reason='Actions disabled.';}}
  const context=await browser.newContext({viewport:{width:1280,height:1000}});
  await context.addInitScript(({session,origin,theme})=>{localStorage.setItem('navigation-style','sidebar');localStorage.setItem('gs_theme_preset',theme);localStorage.setItem('auth_session_v1',JSON.stringify({entries:[{host_scope:origin,updated_at_ms:Date.now(),session:{token:'ui-token',session,remember_me:true}}]}));},{session,origin,theme});
  await context.routeWebSocket(url=>url.pathname==='/_dioxus',()=>{});
  await context.routeWebSocket(url=>url.pathname==='/ws',s=>s.onMessage(()=>{}));
  const page=await context.newPage(),errors=[];page.on('pageerror',e=>errors.push(e.message));
  await page.goto(origin+'/dashboard');
  await page.getByRole('link',{name:'Actions',exact:true}).click({timeout:60000});
  await page.getByRole('heading',{name:'Actions',exact:true}).first().waitFor();
  for(const toggle of await page.locator('.gs26-action-section-toggle[aria-expanded="false"]').all())await toggle.click();
  await page.waitForTimeout(1200);
  return {context,page,errors};
 }
 const look=card=>card.evaluate(c=>{const s=getComputedStyle(c);return {fill:s.backgroundColor,img:s.backgroundImage,shadow:s.boxShadow,disabled:c.disabled,aria:c.getAttribute('aria-disabled')==='true',on:c.classList.contains('is-on'),danger:c.classList.contains('is-danger'),cmd:c.dataset.dispatchCommand||c.dataset.sequenceCommand||'',name:c.querySelector('.gs26-action-name')?.textContent.trim()};});
 const cardsOf=page=>page.locator('.gs26-actions-body .gs26-action-card[data-role]').filter({visible:true});
 for(const theme of ['default','light']){
  for(const enabled of [true,false]){
   const {context,page,errors}=await open(theme,enabled);
   const cdp=await context.newCDPSession(page);await cdp.send('DOM.enable');await cdp.send('CSS.enable');
   // Each card by its command, so a redraw cannot shift the list under the test.
   const selectors=await cardsOf(page).evaluateAll(list=>list.map(c=>c.dataset.dispatchCommand?'[data-dispatch-command="'+c.dataset.dispatchCommand+'"]':c.dataset.sequenceCommand?'[data-sequence-command="'+c.dataset.sequenceCommand+'"]':null).filter(Boolean));
   const count=selectors.length;
   assert(count>=8,theme+': the station\'s actions are cards ('+count+')');
   for(let i=0;i<count;i++){
    const card=page.locator('.gs26-actions-body .gs26-action-card[data-role]'+selectors[i]).first();await card.evaluate(c=>c.scrollIntoView({block:'center'}));
    const rest=await look(card),key=rest.name;
    const where=theme+' '+(enabled?'enabled':'disabled')+' '+key;
    // A disabled Abort still takes the press (aria-disabled) to say why nothing was sent.
    const matteAbort=rest.danger&&rest.aria&&!rest.on;
    if(rest.disabled){
     assert.equal(rest.img,'none',where+': disabled is matte (no gloss, no gradient) '+rest.img);
     if(!rest.on&&!rest.danger)assert.equal(rest.shadow,'none',where+': disabled has no edge light');
    }else if(matteAbort){
     assert.equal(rest.img,'none',where+': disabled Abort is matte '+rest.img);
    }else{
     assert(/linear-gradient.*linear-gradient/.test(rest.img),where+': enabled is glossy paint '+rest.img);
     assert(/inset/.test(rest.shadow),where+': enabled has a lit edge');
    }
    if(rest.on)assert(/16px 2px|22px 4px/.test(rest.shadow),where+': an open valve keeps its glow '+rest.shadow);
    if(rest.danger&&!matteAbort)assert(/12px 1px|22px 4px/.test(rest.shadow),where+': Abort keeps its bloom '+rest.shadow);
    if(matteAbort){
     assert(/0px 0px 0px 1px/.test(rest.shadow)&&!/inset|12px 1px/.test(rest.shadow),where+': disabled Abort has its ring only '+rest.shadow);
     const scale=rest.fill.startsWith('color(srgb')?255:1,[r,g,b]=(rest.fill.replace(/^color\(srgb/,'').match(/[\d.]+/g)||[]).map(n=>Number(n)*scale);
     assert(r>g+40&&r>b+40,where+': disabled Abort stays red '+rest.fill);
    }
    const entry=shots[key]??={};const col=(theme==='light'?'light':'dark')+'-';
    if(sheet)entry[col+(enabled?'enabled':'disabled')]=(await card.screenshot()).toString('base64');
    // Pressed: the browser's :active, forced (nothing is pointed at, nothing sent).
    const selector='[data-paint-probe="'+i+'"]';await card.evaluate((c,i)=>c.setAttribute('data-paint-probe',String(i)),i);
    // The DevTools node of this card (looked up again if the page redrew it meanwhile).
    const force=async classes=>{for(let attempt=0;;attempt++){try{await card.evaluate((c,i)=>c.setAttribute('data-paint-probe',String(i)),i);const {root}=await cdp.send('DOM.getDocument',{depth:-1});const {nodeId}=await cdp.send('DOM.querySelector',{nodeId:root.nodeId,selector});await cdp.send('CSS.forcePseudoState',{nodeId,forcedPseudoClasses:classes});return;}catch(e){if(attempt>=5)throw Error(where+': '+e.message);await page.waitForTimeout(100);}}};
    await force(['active']);
    const pressed=await look(card);
    if(rest.disabled||matteAbort)assert.deepEqual([pressed.img,pressed.shadow],[rest.img,rest.shadow],where+': a disabled card does not react to a press');
    else{
     assert(!pressed.img.includes('rgba(255, 255, 255, 0.2)'),where+': pressed loses the gloss '+pressed.img);
     assert.notEqual(pressed.img,rest.img,where+': pressed looks different');
     assert(/0px 2px 6px 0px inset/.test(pressed.shadow),where+': pressed sinks in '+pressed.shadow);
    }
    if(sheet&&enabled)entry[col+'pressed']=(await card.screenshot()).toString('base64');
    // Held: still pressed 1.2 s later. The app has no hold state, so held is the pressed look.
    // A card the page redraws in the meantime (Valve self-test) is pressed again.
    if(enabled){await page.waitForTimeout(1200);await force(['active']);}
    const held=await look(card);
    assert.deepEqual([held.img,held.shadow],[pressed.img,pressed.shadow],where+': held looks pressed');
    if(sheet&&enabled)entry[col+'held']=(await card.screenshot()).toString('base64');
    await force([]);
   }
   if(sheet){const abort=page.locator('button[class*=gs26-header-abort]').filter({visible:true}).first();if(await abort.count())(shots['Header ABORT (not changed)']??={})[(theme==='light'?'light':'dark')+'-'+(enabled?'enabled':'disabled')]=(await abort.screenshot()).toString('base64');
    await page.locator('.gs26-actions-body').screenshot({path:path.join(sheet,'actions-'+(theme==='light'?'light':'dark')+'-'+(enabled?'enabled':'disabled')+'.png')});}
   assert.deepEqual(errors,[]);await context.close();
   console.log('PASS paint '+theme+' '+(enabled?'enabled':'disabled')+': '+count+' cards');
  }
 }
 if(sheet){
  const cols=['dark-enabled','dark-pressed','dark-held','dark-disabled','light-enabled','light-pressed','light-held','light-disabled'];
  const cell=(row,c)=>row[c]?'<td><img src="data:image/png;base64,'+row[c]+'"></td>':'<td class=na>n/a</td>';
  const html='<!doctype html><meta charset=utf-8><style>body{margin:16px;font:13px system-ui,sans-serif;background:#7b8494;color:#111}h1{font-size:18px;margin:0 0 8px}table{border-collapse:separate;border-spacing:6px}th{text-align:left;font-weight:700;padding:2px 4px}td{vertical-align:middle;padding:6px;border-radius:8px}td:nth-child(n+2):nth-child(-n+5){background:#020617}td:nth-child(n+6){background:#f1f5f9}td img{display:block;width:200px;height:60px;object-fit:cover;object-position:left center}.na{color:#94a3b8;text-align:center}</style><h1>Action buttons: paint by state (dark | light). Pressed = :active; held = still :active 1.2 s later (the app has no hold state)</h1><table><tr><th>Action</th>'+cols.map(c=>'<th>'+c.replace('-',' ')+'</th>').join('')+'</tr>'+Object.entries(shots).map(([name,row])=>'<tr><th>'+name+'</th>'+cols.map(c=>cell(row,c)).join('')+'</tr>').join('')+'</table>';
  fs.writeFileSync(path.join(sheet,'sheet.html'),html);
  const context=await browser.newContext({viewport:{width:1800,height:1000}});const page=await context.newPage();
  await page.setContent(html);await page.screenshot({path:path.join(sheet,'button-paint-sheet.png'),fullPage:true});await context.close();
 }
}finally{await browser.close();await new Promise(r=>server.close(r));}` + '`' + String.raw`;
`;
const outer=source.slice(0,cut)+body+"try{await import('data:text/javascript;base64,'+Buffer.from(fixture).toString('base64'));}catch(error){console.error(error.stack);process.exitCode=1;}\n";
try{await import('data:text/javascript;base64,'+Buffer.from(outer).toString('base64'));}catch(error){console.error(error.stack);process.exitCode=1;}
