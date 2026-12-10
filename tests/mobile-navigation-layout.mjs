// Production workspace CSS geometry of the pop-out and the column, without a backend.
import fs from 'node:fs';
import assert from 'node:assert/strict';
const {chromium}=await import(process.env.PLAYWRIGHT_MODULE||'playwright');
const shell=fs.readFileSync('src/app_shell.rs','utf8');
const global=shell.match(/const GLOBAL_CSS: &str = r#"([\s\S]*?)"#;/)[1];
const css=fs.readFileSync('src/telemetry_dashboard/page_layout/navigation_rail.css','utf8');
const browser=await chromium.launch({headless:true,executablePath:process.env.CHROME_BINARY||'/Applications/Google Chrome.app/Contents/MacOS/Google Chrome'});
try {
 const page=await browser.newPage();
 for(const [width,height] of [[320,568],[390,844],[844,390],[1280,800]]) {
  await page.setViewportSize({width,height});
  await page.setContent(`<style>${global}${css}</style><main id="main"><div class="gs26-dashboard-shell" data-navigation="sidebar" data-streamer="false" data-rail-collapsed="true" data-popout="closed" style="height:100dvh;box-sizing:border-box;overflow:hidden"><aside id="gs26-sidebar-navigation" class="gs26-navigation-rail" data-collapsed="true" data-popout="closed"><button class="gs26-rail-toggle" aria-label="Toggle desktop sidebar">‹</button><nav><div class="gs26-navigation-group"><p>Mission</p>${['Dashboard','Mission','Map','Checklists','Detailed info'].map(x=>`<a href="#"><svg viewBox="0 0 24 24"><path d="M3 3h18v18H3z"/></svg><span>${x}</span></a>`).join('')}</div></nav><footer><a href="#"><svg viewBox="0 0 24 24"><path d="M3 3h18v18H3z"/></svg><span>Settings</span></a></footer></aside><header class="gs26-header-row"><div class="gs26-header-title"><button class="gs26-mobile-sidebar-toggle" aria-controls="gs26-sidebar-navigation" aria-expanded="false">☰</button><span>Mission</span></div></header><section class="gs26-header-secondary">Network time</section><div class="gs26-page-content">Live content</div></div></main>`);
  // The component's two states: the header button and a pick change the pop-out, the column's toggle the column.
  await page.evaluate(()=>{
   const shell=document.querySelector('.gs26-dashboard-shell'),rail=document.querySelector('.gs26-navigation-rail'),toggle=document.querySelector('.gs26-mobile-sidebar-toggle');
   const popout=open=>{shell.dataset.popout=rail.dataset.popout=open?'open':'closed';toggle.setAttribute('aria-expanded',String(open));};
   toggle.onclick=()=>popout(shell.dataset.popout!=='open');
   document.querySelector('.gs26-rail-toggle').onclick=()=>{shell.dataset.railCollapsed=rail.dataset.collapsed=String(rail.dataset.collapsed!=='true');};
   for(const link of rail.querySelectorAll('a'))link.onclick=e=>{e.preventDefault();popout(false);};
  });
  const rail=page.locator('.gs26-navigation-rail'),content=page.locator('.gs26-page-content');
  const closedContent=await content.boundingBox();
  if(width<=900) {
   assert.equal(await rail.isVisible(),false,'mobile rail is fully hidden');
   await page.locator('.gs26-mobile-sidebar-toggle').click();
   assert(await rail.isVisible(),'mobile panel opens');
   const b=await rail.boundingBox(),c=await content.boundingBox();
   assert(b.width>=width-20&&c.width===closedContent.width,'open panel never squeezes content');
   assert.equal(c.y,closedContent.y,'opening the sidebar does not move the page down');
   assert.equal(c.height,closedContent.height,'opening the sidebar does not resize the page');
   assert(b.y<c.y+c.height&&b.y+b.height>c.y,'sidebar overlays content');
   assert(await rail.evaluate(e=>getComputedStyle(e).position==='absolute'),'mobile sidebar is out of document flow');
   assert(await page.evaluate(()=>{const rail=document.querySelector('.gs26-navigation-rail'),r=rail.getBoundingClientRect();return rail.contains(document.elementFromPoint(r.x+20,r.y+20));}),'sidebar is above the covered page');
   for(const label of ['Dashboard','Mission','Map','Checklists','Detailed info','Settings'])assert(await rail.locator('a').getByText(label,{exact:true}).isVisible(),'icons plus text: '+label);
   const labels=await rail.locator('a>span').evaluateAll(es=>es.map(e=>getComputedStyle(e).display));assert(labels.every(x=>x!=='none'));
   assert.equal(await rail.locator('svg').count(),6);
   assert(await rail.locator('a').first().evaluate(e=>e.getBoundingClientRect().height>=44));
   await rail.getByText('Map',{exact:true}).click();
   assert.equal(await rail.isVisible(),false,'selection closes mobile navigation');
   await page.locator('.gs26-mobile-sidebar-toggle').click();
   await page.locator('.gs26-mobile-sidebar-toggle').click();
   assert.equal(await rail.isVisible(),false,'toggle hides entire panel');
  } else {
   assert(await rail.isVisible(),'desktop compact rail remains available');
   assert.equal((await rail.boundingBox()).width,64);
   assert.equal(await rail.getByText('Dashboard',{exact:true}).isVisible(),false,'desktop compact labels hidden');
   await page.locator('.gs26-rail-toggle').click();
   assert.equal((await rail.boundingBox()).width,200);
   await rail.getByText('Map',{exact:true}).click();
   assert(await rail.getByText('Dashboard',{exact:true}).isVisible(),'desktop remains expanded after selection');
  }
  assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth+1));
  console.log(JSON.stringify({width,height,contentWidth:closedContent.width}));
 }
 console.log('PASS mobile full-label/hidden navigation and desktop compact mode');
} finally {await browser.close();}
