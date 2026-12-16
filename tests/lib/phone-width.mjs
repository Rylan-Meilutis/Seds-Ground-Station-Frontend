// Does a page fit a phone? Used by the *-phone-width-browser tests.
// Everything that reaches past the box it scrolls in, and text a box cuts off.
export const measure=(page,selector)=>page.evaluate(selector=>{
  const root=document.querySelector(selector),out=[];let inner=0;
  let box=root;while(getComputedStyle(box).overflowX==='visible'&&box.parentElement)box=box.parentElement;
  const name=e=>e.tagName.toLowerCase()+[...e.attributes].filter(a=>a.name.startsWith('data-')||a.name==='class').map(a=>a.name==='class'?'.'+a.value.trim().replace(/\s+/g,'.'):'['+a.name+(a.value?'='+a.value.slice(0,24):'')+']').join('');
  const scroller=e=>{for(let p=e.parentElement;p;p=p.parentElement)if(getComputedStyle(p).overflowX!=='visible')return p;return document.documentElement;};
  const edge=box.getBoundingClientRect().left+box.clientLeft+box.clientWidth;
  for(const e of root.querySelectorAll('*')){
   if(!e.getClientRects().length||e.closest('svg')&&e.tagName!=='svg'||e.closest('option'))continue;
   const over=e.getBoundingClientRect().right-edge;
   if(over>0.5&&scroller(e)===box)out.push(name(e)+' +'+over.toFixed(1)+' px');
   const before=box.getBoundingClientRect().left+box.clientLeft-e.getBoundingClientRect().left;
   if(before>0.5&&scroller(e)===box)out.push('past the left edge: '+name(e)+' '+before.toFixed(1)+' px');
   const style=getComputedStyle(e);
   if(e.tagName==='BUTTON'&&e.scrollHeight>e.clientHeight+2)out.push('text outside its button: '+name(e)+' '+e.scrollHeight+'>'+e.clientHeight);
   // A box with its own sideways scrolling must reach the end of its content.
   if(e.scrollWidth>e.clientWidth+1&&['auto','scroll'].includes(style.overflowX)&&!['INPUT','SELECT','TEXTAREA'].includes(e.tagName)){
    const was=e.scrollLeft,end=e.scrollWidth-e.clientWidth;inner++;
    e.scrollLeft=end;if(Math.abs(e.scrollLeft-end)>1.5)out.push('does not scroll to its end: '+name(e)+' '+e.scrollLeft+' of '+end);e.scrollLeft=was;
   }
   if(['hidden','clip'].includes(style.overflowX)&&e.clientWidth&&e.scrollWidth>e.clientWidth+1&&!['INPUT','SELECT','TEXTAREA'].includes(e.tagName))out.push('cut off: '+name(e)+' '+e.scrollWidth+'>'+e.clientWidth);
  }
  // A page that can move takes the position; it must stay where it was.
  box.scrollLeft=200;const moved=box.scrollLeft;box.scrollLeft=0;
  const doc=document.documentElement;
  return {scroll:box.scrollWidth,client:box.clientWidth,moved,inner,doc:doc.scrollWidth-doc.clientWidth,out};
},selector);
// Large text: every font size times 1.35 (as a phone's text size setting does).
export const large=(page,selector,on,scale=1.35)=>page.evaluate(({selector,on,scale})=>{
  const all=[...document.querySelectorAll(selector+','+selector+' *')];
  if(on){const sizes=all.map(e=>parseFloat(getComputedStyle(e).fontSize));all.forEach((e,i)=>{e.__size=[e.style.getPropertyValue('font-size'),e.style.getPropertyPriority('font-size')];e.style.setProperty('font-size',sizes[i]*scale+'px','important');});}
  else all.forEach(e=>{if(!e.__size)return;e.style.removeProperty('font-size');if(e.__size[0])e.style.setProperty('font-size',...e.__size);delete e.__size;});
},{selector,on,scale});

// A real sideways touch drag across the box (Chromium only): how far it moved.
export async function drag(page,context,selector){
  const at=await page.evaluate(selector=>{let b=document.querySelector(selector);while(getComputedStyle(b).overflowX==='visible'&&b.parentElement)b=b.parentElement;b.scrollLeft=0;window.__phoneWidthBox=b;const r=b.getBoundingClientRect();return {x:r.right-30,y:r.top+r.height/2,to:r.left+20};},selector);
  const cdp=await context.newCDPSession(page);
  await cdp.send('Input.dispatchTouchEvent',{type:'touchStart',touchPoints:[{x:at.x,y:at.y}]});
  for(let i=1;i<=12;i++)await cdp.send('Input.dispatchTouchEvent',{type:'touchMove',touchPoints:[{x:at.x+(at.to-at.x)*i/12,y:at.y}]});
  await cdp.send('Input.dispatchTouchEvent',{type:'touchEnd',touchPoints:[]});await page.waitForTimeout(250);
  return page.evaluate(()=>window.__phoneWidthBox.scrollLeft);
}

// Keyboard focus on every control in turn: its focus ring is drawn and no box
// around it cuts it off.
export async function focusRings(page,selector){
  await page.keyboard.press('Tab'); // focus from here on is keyboard focus
  return page.evaluate(selector=>{
   const out=[];let rings=0;
   const name=e=>e.tagName.toLowerCase()+[...e.attributes].filter(a=>/^data-(?!dioxus)/.test(a.name)||a.name==='class').map(a=>'['+a.name+'='+a.value.slice(0,40)+']').join('');
   for(const e of document.querySelector(selector).querySelectorAll('button,input,select,textarea,summary,a[href],[tabindex]:not([tabindex="-1"])')){
    if(e.disabled||!e.getClientRects().length)continue;
    e.focus();if(document.activeElement!==e)continue;
    const s=getComputedStyle(e);
    if(!e.matches(':focus-visible')||s.outlineStyle==='none'||!parseFloat(s.outlineWidth)){out.push('no focus ring: '+name(e));continue;}
    rings++;
    const ring=Math.max(0,parseFloat(s.outlineWidth)+parseFloat(s.outlineOffset)),b=e.getBoundingClientRect();
    for(let p=e.parentElement;p;p=p.parentElement){
     const ps=getComputedStyle(p);if(ps.overflowX==='visible'&&ps.overflowY==='visible')continue;
     const q=p.getBoundingClientRect(),left=q.left+p.clientLeft,top=q.top+p.clientTop;
     // The page itself scrolls up and down, so only its sides can cut a ring off.
     const page=p.contains(document.querySelector(selector));
     const cut=Math.max(left-(b.left-ring),b.right+ring-(left+p.clientWidth),...(page?[]:[top-(b.top-ring),b.bottom+ring-(top+p.clientHeight)]));
     if(cut>0.5){out.push('focus ring cut off by '+cut.toFixed(1)+' px: '+name(e)+' in '+name(p));break;}
     if(page)break;
    }
   }
   document.activeElement?.blur();
   return {rings,out};
  },selector);
}
