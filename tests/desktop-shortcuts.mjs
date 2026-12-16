// Synthetic desktop shell only: no browser, network, device, or command handler.
import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync,existsSync} from 'node:fs';
const file=new URL('../src/desktop_shortcuts/keys.js',import.meta.url);
const script=existsSync(file)?readFileSync(file,'utf8'):'';
function setup(platform,{editable=false,dialog=false,fullscreen=false}={}){
 const calls=[];const handlers=new Map();
 const make=(name)=>({click(){calls.push(name)},focus(){calls.push(name)},checkVisibility(){return true}});
 const pages=Array.from({length:9},(_,index)=>make('tab '+(index+1)));
 const focus={closest(){return editable?{}:null}};
 const doc={activeElement:focus,fullscreenElement:fullscreen?{}:null,exitFullscreen(){calls.push('exit fullscreen')},
  addEventListener(name,fn){handlers.set(name,fn)},removeEventListener(){},querySelector(sel){
   if(sel==='[aria-modal="true"], dialog[open]')return dialog?{}:null;
   if(sel==='[data-desktop-settings]')return make('settings');
   return null;
  },querySelectorAll(sel){
   if(sel==='#gs26-sidebar-navigation a[data-desktop-page]')return pages;
   if(sel.includes('search'))return [make('search')];
   return [];
  }};
 const win={};win.top=win;win.window=win;
 const bridge={send(name){calls.push(name)}};
 Function('document','window','dioxus','PLATFORM',script)(doc,win,bridge,platform);
 function key(value,modifiers={}){let prevented=false;handlers.get('keydown')?.({key:value,target:focus,defaultPrevented:false,isComposing:false,repeat:false,
   ...modifiers,preventDefault(){prevented=true},stopPropagation(){}});return prevented}
 return {calls,key,pages,replayNumber:()=>win.gs26ReplayShortcut(),menu:name=>win.gs26DesktopMenu?.(name)};
}
test('question mark opens shortcut help only outside text input',()=>{
 const a=setup('mac');assert.equal(a.key('?',{shiftKey:true}),true);assert.deepEqual(a.calls,['help']);
 const b=setup('mac',{editable:true});assert.equal(b.key('?',{shiftKey:true}),false);assert.deepEqual(b.calls,[]);
});
test('platform settings modifiers and documented find/navigation use ordinary shell elements',()=>{
 for(const [kind,settings] of [['mac',{metaKey:true}],['gnome',{ctrlKey:true}],['kde',{ctrlKey:true,shiftKey:true}]]){
  const a=setup(kind);assert.equal(a.key(',',settings),true);assert.deepEqual(a.calls,['settings']);
  const cmd=kind==='mac'?{metaKey:true}:{ctrlKey:true};
  assert.equal(a.key('f',cmd),true);assert.equal(a.key('3',cmd),true);assert.deepEqual(a.calls,['settings','search','tab 3']);
 }
 const win=setup('windows');assert.equal(win.key(',',{ctrlKey:true}),false);assert.deepEqual(win.calls,[]);
});
test('editable inputs, modal owners, repeat, composing, unrelated keys stay local',()=>{
 for(const kind of ['mac','windows','gnome','kde']){
  const mod=kind==='mac'?{metaKey:true}:{ctrlKey:true};
  for(const opts of [{editable:true},{dialog:true}]){const a=setup(kind,opts);for(const key of ['f',',','1','?'])assert.equal(a.key(key,mod),false);assert.deepEqual(a.calls,[]);}
  const a=setup(kind);for(const data of [{repeat:true},{isComposing:true},{altKey:true}])assert.equal(a.key('1',{...mod,...data}),false);
  for(const value of ['a','x','Enter',' ','Escape'])assert.equal(a.key(value),false);assert.deepEqual(a.calls,[]);
 }
});
test('escape dismisses the current full screen graph; menu find respects typing',()=>{
 const a=setup('gnome',{fullscreen:true});assert.equal(a.key('Escape'),true);assert.deepEqual(a.calls,['exit fullscreen']);
 const b=setup('mac',{editable:true});b.menu('find');assert.deepEqual(b.calls,[]);
 const c=setup('windows');c.menu('settings');assert.deepEqual(c.calls,['settings']);c.menu('arbitrary');assert.deepEqual(c.calls,['settings']);
});

test('window presentation keys follow the active platform',()=>{
 for(const kind of ['mac','windows','gnome','kde','linux']){
  const a=setup(kind);
  assert.equal(a.key('r',kind==='mac'?{metaKey:true}:{ctrlKey:true}),true);
  if(kind==='mac'){
   assert.equal(a.key('f',{metaKey:true,ctrlKey:true}),true);
   assert.equal(a.key('F5'),false);
  }else{
   assert.equal(a.key('F5'),true);assert.equal(a.key('F11'),true);
   assert.equal(a.key('F11',{ctrlKey:true}),false);
  }
  if(kind==='linux')assert.equal(a.key(',',{ctrlKey:true}),false);
  assert.equal(a.calls.filter(item=>item==='fullscreen').length,1);
 }
});
test('native menu routing and settings targeting do not call station or command code',()=>{
 const native=readFileSync(new URL('../src/desktop_shortcuts.rs',import.meta.url),'utf8');
 const menu=readFileSync(new URL('../src/desktop_shortcuts/menu.rs',import.meta.url),'utf8');
 assert.doesNotMatch(script+' '+native+' '+menu,/(?:fetch\s*\(|XMLHttpRequest|WebSocket|\/api\/|command_key|send_command)/);
 assert.match(menu,/PredefinedMenuItem::copy/);assert.match(menu,/PredefinedMenuItem::quit/);
 assert.match(menu,/"kde"\s*=>\s*Some\(\(cmd\s*\|\s*Modifiers::SHIFT,\s*Code::Comma/);
 const settings=readFileSync(new URL('../src/telemetry_dashboard/settings/layout_settings_tab.rs',import.meta.url),'utf8');
 assert.match(settings,/"keyboard", "Keyboard"/);
});

test('help names the current Replay number only in positions one through nine',()=>{
 const a=setup('mac');
 for(const page of a.pages)page.getAttribute=()=>"#";
 assert.equal(a.replayNumber(),0);
 const replay={getAttribute:name=>name==='href'?'/dashboard?tab=replay':null};
 a.pages.splice(2,0,replay);
 assert.equal(a.replayNumber(),3);
 a.pages.splice(2,1);
 a.pages.push(replay);
 assert.equal(a.replayNumber(),0);
 a.pages.shift();
 assert.equal(a.replayNumber(),9);
 assert.deepEqual(a.calls,[],'Reading the shortcut must not select a page');
});
