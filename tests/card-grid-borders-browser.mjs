// Compare the shipped card CSS using inert example markup offline.
// GS_UI_ARTIFACTS saves the seven viewport widths in both themes and both text sizes.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import {pathToFileURL} from 'node:url';

const {chromium}=await import(process.env.PLAYWRIGHT_MODULE?pathToFileURL(path.resolve(process.env.PLAYWRIGHT_MODULE)).href:'playwright');
const files=['src/design_system.css','src/telemetry_dashboard/actions/actions_tab.css','src/telemetry_dashboard/admin/admin_console.css','src/telemetry_dashboard/media/stream_switcher.css'];
const css=(await Promise.all(files.map(file=>fs.readFile(file,'utf8')))).join('\n');
const shots=process.env.GS_UI_ARTIFACTS;
const reference=process.argv.includes('--reference');
if(reference)assert.ok(shots,'reference mode is only for paired screenshots');
if(shots)await fs.mkdir(shots,{recursive:true});
const browser=await chromium.launch({headless:true,executablePath:process.env.CHROME_BINARY});
const scenes=[];
try{
 for(const theme of ['dark','light']){
  for(const width of [320,375,430,768,1280,1920,2560]){
   const height=width===430?932:width===375?812:width>=1920?1080:800;
   for(const scale of [1,2]){
    const context=await browser.newContext({viewport:{width,height},colorScheme:theme});
    await context.route('**/*',route=>route.abort());
    const page=await context.newPage();
    await page.setContent('<meta name="viewport" content="width=device-width"><style>'+css+'</style><style>body{margin:12px;background:var(--gs-surface);color:var(--gs-text)}h2{font:600 1em var(--gs-font);margin:12px 0 6px}#samples,#stream-samples{display:grid;grid-template-columns:repeat(auto-fill,minmax(min(255px,100%),1fr));gap:8px}#stream-samples{background:var(--sw-bg);padding:8px}.sw-thumb-slot,.sw-slot{position:relative;min-height:36px}#samples .sw-new{min-height:36px}.gs26-action-card{--gs26-role-fill:var(--gs-surface-2);--gs26-role-text:var(--gs-text);--gs26-role-border:var(--gs-line);--gs26-role-glow:var(--gs-accent)}</style><main inert><h2>Cards</h2><div class="gs26-action-pack"></div><h2>Card states</h2><section id="samples"></section><h2>Stream cards</h2><section id="stream-samples" class="gs26-switcher"></section></main>');
    const result=await page.evaluate(({theme,scale})=>{
     if(theme==='light'){
      const style=document.documentElement.style;
      for(const [key,value] of Object.entries({'--gs26-panel-background':'#eff3f7','--gs26-panel-alt-background':'#dae3ec','--gs26-app-text':'#19283a','--gs26-border':'#73889f'}))style.setProperty(key,value);
     }
     const make=(tag,cls,text,parent)=>{
      const e=document.createElement(tag);e.className=cls;e.textContent=text;parent.appendChild(e);return e;
     };
     const pack=document.querySelector('.gs26-action-pack'),samples=document.querySelector('#samples');
     const styles=getComputedStyle(pack),gap=parseFloat(styles.columnGap),basis=parseFloat(styles.getPropertyValue('--gs26-pack-basis'));
     const columns=Math.max(1,Math.floor((pack.clientWidth+gap)/(basis+gap)));
     for(let i=0;i<=columns;i++){
      const item=make('div','gs26-action-cell','',pack);
      const card=make('button','gs26-action-card','Card '+(i+1),item);
      card.type='button';card.dataset.role='sample';
     }
     const states=[];
     for(const [name,cls,disabled] of [['Available','',false],['Selected','is-on',false],['Off','is-off',false],['Pending','is-pending',false],['Unconfirmed','is-unknown',false],['Unavailable','',true],['Selected, unavailable','is-on',true],['Off, unavailable','is-off',true],['Pending, unavailable','is-pending',true],['Unavailable, unconfirmed','is-unknown',true],['Priority','is-danger',false],['Priority unavailable','is-danger',true],['Priority selected','is-danger is-on',false],['Priority selected, unavailable','is-danger is-on',true]]){
      const button=make('button','gs26-action-card '+cls,'',samples);
      button.type='button';button.dataset.role='sample';button.disabled=disabled;
      make('span','gs26-action-name',disabled?'Unavailable':'Example',button);
      const badge=cls.includes('is-unknown')?'Unconfirmed':cls.includes('is-on')?'On':cls.includes('is-off')?'Off':cls.includes('is-pending')?'Pending':cls.includes('is-danger')?'Priority':'Ready';
      make('span','gs26-action-badge',badge,button);
      states.push([name,button]);
     }
     for(const [name,cls,disabled] of [['Default','',''],['Default off','is-off',''],['Default unknown','is-unknown',''],['Default priority','is-danger',''],['Default unavailable','',true],['Default selected, unavailable','is-on',true]]){
      const button=make('button','gs26-action-card '+cls,name,samples);
      button.type='button';button.disabled=Boolean(disabled);states.push([name,button]);
     }
     for(const [cls,name] of [['admin-user','Account enabled'],['admin-user is-disabled','Account disabled'],['sw-layout-choice sw-new','New layout'],['sw-slot','Populated slot'],['sw-slot','Empty slot'],['sw-thumb-slot','Populated thumbnail'],['sw-thumb-slot','Empty thumbnail']]){
      const parent=cls.startsWith('sw-')?document.querySelector('#stream-samples'):samples;
      const e=make(cls.includes('sw-new')?'button':'div',cls,name,parent);if(cls==='sw-slot'||cls==='sw-thumb-slot')e.dataset.empty=String(name.startsWith('Empty'));states.push([name,e]);
     }
     if(scale===2){
      const labels=[...document.querySelectorAll('main *')].filter(e=>[...e.childNodes].some(n=>n.nodeType===3&&n.textContent.trim()));
      const sizes=labels.map(e=>parseFloat(getComputedStyle(e).fontSize));labels.forEach((e,i)=>e.style.setProperty('font-size',2*sizes[i]+'px','important'));
     }
     const measurements=[...pack.children].map(n=>{const b=n.getBoundingClientRect();return {x:b.x,y:b.y,width:b.width};});
     const wide=make('div','gs26-action-wide','Wide panel',pack);
     const wideBounds=wide.getBoundingClientRect();
     const wideFits=Math.abs(wideBounds.left-pack.getBoundingClientRect().left)<1&&Math.abs(wideBounds.width-pack.clientWidth)<1;
     wide.remove();
     const borders=states.map(([name,e])=>{
      const style=getComputedStyle(e);
      return {name,border:style.borderStyle,opacity:style.opacity};
     });
     return {columns,wideFits,first:measurements[0],last:measurements.at(-1),packWidth:pack.clientWidth,borders,pageOverflow:document.documentElement.scrollWidth>innerWidth};
    },{theme,scale});
    if(shots)await page.screenshot({path:path.join(shots,'cards-'+theme+'-'+width+'-'+scale+'x.png'),fullPage:true});
    assert.ok(Math.abs(result.last.x-result.first.x)<1&&result.last.y>result.first.y,'last card starts its new row');
    assert.equal(result.wideFits,true,'explicit wide panels still fill the row');
    assert.equal(result.pageOverflow,false,'cards stay inside the viewport');
    const summary={theme,width,scale,...result};
    if(!reference){
     assert.ok(Math.abs(result.last.width-result.first.width)<=1,'lone card must keep its column width: '+JSON.stringify(summary));
     assert.deepEqual(result.borders.filter(s=>s.border!=='solid').map(s=>s.name),[],'every state retains a solid border');
    }
    scenes.push(summary);await context.close();
   }
  }
 }
 if(shots)await fs.writeFile(path.join(shots,'geometry.json'),JSON.stringify(scenes,null,2)+'\n');
 console.log((reference?'Reference':'Pass')+' · '+scenes.length+' viewports/themes/text sizes, '+scenes.reduce((a,r)=>a+r.borders.length,0)+' border samples; inert markup');
}finally{await browser.close();}
