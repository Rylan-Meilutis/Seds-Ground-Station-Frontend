// Real layout controls, a local in-memory recording, and the compiled player under the R1 closed peer.
// GS_REPLAY_WIDTH may select one supported width. The default captures both review widths.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import fs from 'node:fs/promises';
import path from 'node:path';
import {desk} from './fixtures/replay-workspace/peer.mjs';
import {capture, heights, waitFor} from './fixtures/replay-workspace/screens.mjs';
import {atAnchor, millis, notebook, sensors, wetlandFile} from './fixtures/replay-workspace/presets.mjs';
import {replaceFile} from './r1-portable-fixtures.mjs';
import {auditText} from './lib/text-audit.mjs';
import {large} from './lib/phone-width.mjs';

const pin=process.env.GS_UI_REVISION, theme=process.env.GS_REPLAY_THEME, out=process.env.GS_UI_ARTIFACTS;
const widths=process.env.GS_REPLAY_WIDTH?[Number(process.env.GS_REPLAY_WIDTH)]:[430,1280];
assert.ok(/^[0-9a-f]{40}$/.test(pin) && ['light','dark'].includes(theme) && out && process.env.GS_UI_BUNDLE);
assert.ok(widths.every(w=>[430,1280].includes(w)),'Supported widths are 430 and 1280');
assert.deepEqual(await fs.readdir(out),[],'Use an empty artifact directory');
const {chromium}=await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const file=wetlandFile();
const crowdedFile=wetlandFile({crowded:true});
const receipt={pin,theme,fixtureSha256:createHash('sha256').update(file.buffer).digest('hex'),
    crowdedFixtureSha256:createHash('sha256').update(crowdedFile.buffer).digest('hex'),frames:[],states:[]};
const browser=await chromium.launch({headless:true,executablePath:process.env.CHROME_BINARY,
    args:['--use-angle=swiftshader','--enable-unsafe-swiftshader']});
const root='[data-replay-workspace][data-replay-source="file"]', pane='[data-replay-pane]';
const terrain='[data-r1-terrain]', diagram='[data-replay-observations="overview"]';
const values='[data-replay-observations="sensors"]', graph='[data-replay-chart="West water level"]';
const primaryVideo='[data-replay-camera="camera:Bank"] video';
const button=(scope,name)=>scope.getByRole('button',{name,exact:true});
const named='Marsh field review';
const marshMembers=sensors.map(sensor=>sensor.id);
const layouts={
    'terrain-overview':['3D flight','System overview'],
    'cameras-graphs':['Bank','Marsh','Report graphs'],
    'single-sensors':['Sensors'],
    'nested-environment':['3D flight','System overview','Sensors'],
};
const exact = (page, selector, text) => page.locator(selector).getByText(text,{exact:true}).waitFor();

// A separate blank document exercises the shared audit without modifying the real app.
async function checkAuditClipping() {
    const page=await browser.newPage({viewport:{width:430,height:300}});
    try{
        await page.setContent(`<style>
          body{margin:0;font:16px/20px sans-serif}
          main{position:relative;width:220px;height:120px}
          #port{position:relative;overflow:hidden;width:120px;height:40px;border:6px solid}
          button,span{position:absolute;left:15px;width:90px}
          button{height:40px} span{left:22px}
          </style><main><div id="port"><button aria-label="Pane selector"></button></div><span>Tick label</span></main>`);
        async function probe({buttonTop,captionTop,offset=0,escape=false},expected) {
            await page.evaluate(v=>{
                document.querySelector('main').style.marginTop=v.offset+'px';
                document.querySelector('#port').style.position=v.escape?'static':'relative';
                document.querySelector('button').style.top=v.buttonTop+'px';
                document.querySelector('span').style.top=v.captionTop+'px';
            },{buttonTop,captionTop,offset,escape});
            const result=await page.evaluate(auditText,{root:'main'});
            assert.deepEqual(result.overlaps,expected?['"Tick label" overlaps control "Pane selector"']:[],
                'Scrollport audit '+JSON.stringify({buttonTop,captionTop,offset,escape}));
        }
        // The padding edge is y=46 and the border ends at y=52. A row can be completely
        // below it or partly visible. Only its painted portion may overlap the other text.
        await probe({buttonTop:44,captionTop:52},false);
        await probe({buttonTop:24,captionTop:47},false);
        await probe({buttonTop:12,captionTop:23},true);
        await probe({buttonTop:12,captionTop:23,offset:500},true);
        // main is the containing block for this absolute child; #port cannot clip it.
        await probe({buttonTop:50,captionTop:52,escape:true},true);
        // A long text fragment crosses the horizontal clip while remaining visible below
        // the port on its other axis. Check the clipped and the painted end of the same run.
        await page.evaluate(()=>{
            const main=document.querySelector('main'),port=document.querySelector('#port');
            main.style.marginTop='0';port.style.cssText='position:relative;overflow-x:clip;overflow-y:visible';
            const caption=document.querySelector('span'),control=document.querySelector('button');
            main.append(control);port.append(caption);
            caption.textContent='Archived water observations';caption.style.cssText='top:52px;left:14px;white-space:nowrap';
            control.style.cssText='top:58px;left:145px';
        });
        assert.deepEqual((await page.evaluate(auditText,{root:'main'})).overlaps,[],'Clipped end of a text run');
        await page.locator('button').evaluate(el=>el.style.left='45px');
        assert.deepEqual((await page.evaluate(auditText,{root:'main'})).overlaps,
            ['"Archived water observations" overlaps control "Pane selector"'],'Horizontal clipping preserves the visible vertical overflow');
        receipt.auditClippingCases=7;
    }finally{await page.close();}
}

async function pick(page,trigger,dialogName,field,label,submit) {
    await button(page,trigger).click();
    const dialog=page.getByRole('dialog',{name:dialogName,exact:true});
    await dialog.getByLabel(field,{exact:true}).selectOption({label});
    await button(dialog,submit).click();
    await dialog.waitFor({state:'hidden'});
}
const choose=(page,name)=>pick(page,'Choose layout','Choose layout','Layouts on this device',name,'Use layout');
async function nested(page) {
    await choose(page,'3D + overview');
    await button(page,'Edit layout').click();
    const dlg=page.getByRole('dialog',{name:'Edit layout',exact:true});
    await button(dlg.getByRole('group',{name:'Choose a pane',exact:true}),'System overview').click();
    await button(dlg,'Left / right').click();
    await dlg.getByLabel('View',{exact:true}).selectOption({label:'Sensors'});
    await dlg.getByLabel('Layout name',{exact:true}).fill(named);
    await button(dlg,'Save layout').click();
    await dlg.waitFor({state:'hidden'});
    await waitFor(async()=>await button(page,'Choose layout').innerText()===named,'Selected locally saved layout');
}
async function seek(page, seconds) {
    const t=millis(seconds);
    await page.getByRole('slider',{name:'Recording time',exact:true}).evaluate((el,t)=>{
        el.value=String(t);el.dispatchEvent(new Event('input',{bubbles:true}));
    },t);
    await page.locator(root+'[data-at-ms="'+t+'"] [data-r1-at-ms="'+t+'"]').waitFor();
}
async function decoded(page, role, offset, colour) {
    await page.waitForFunction(({role,offset,colour})=>{
        const video=document.querySelector('[data-replay-camera="'+role+'"] video');
        if(!video?.currentSrc.startsWith('blob:') || !video.paused || video.seeking ||
            video.readyState<2 || Math.abs(video.currentTime-offset)>.15) return false;
        const c=document.createElement('canvas');
        c.width=c.height=1;
        const ctx=c.getContext('2d');ctx.drawImage(video,0,0,1,1);
        const [r,,b]=ctx.getImageData(0,0,1,1).data;
        return colour==='red'?r>150&&b<70:b>150&&r<70;
    },{role,offset,colour},{timeout:15000});
}
async function content(page, layout, stacked) {
    if(layout==='terrain-overview'||layout==='nested-environment'){
        const ready=page.locator(terrain+'[data-scenery-state="ready"][data-terrain-mode="cached"]');
        await ready.waitFor({timeout:20000});
        assert.equal(await ready.getAttribute('data-recorded-fix'),String(millis(notebook.anchor)));
        assert.equal(await ready.locator('canvas:visible').count(),1);
        const sources=await ready.locator('[data-terrain-sources]').innerText();
        assert.match(sources,/Illustrative marsh relief/);
        assert.match(sources,/Three survey buildings/);
        const art=page.locator(diagram+' .gs26-recorded-art');
        for(const id of ['west-gauge','east-gauge'])await art.locator('svg [data-node="'+id+'"]').waitFor({state:'attached'});
        await art.locator('svg [data-edge="walk"]').waitFor({state:'attached'});
        for(const s of sensors)await exact(page,diagram+' [data-recorded-id="'+s.id+'"]',atAnchor(s));
    }
    if(layout==='cameras-graphs'){
        await decoded(page,'camera:Bank',3,'red');
        if(!stacked)await decoded(page,'camera:Marsh',7,'blue');
        const frames=await page.locator('[data-replay-camera] video').evaluateAll(videos=>videos.map(video=>{
            const box=el=>{
                const {height,width,x,y}=el.getBoundingClientRect();
                return {height,width,x,y};
            };
            return {video:box(video),pane:box(video.closest('[data-replay-pane]')),
                fit:getComputedStyle(video).objectFit,source:[video.videoWidth,video.videoHeight]};
        }));
        assert.equal(frames.length,stacked?1:2);
        for(const {video,pane,fit,source} of frames){
            assert.equal(fit,'contain');
            assert.deepEqual(source,[64,48]);
            assert.ok(video.x>=pane.x-1&&video.y>=pane.y-1&&video.width>=32&&video.height>=32
                && video.x+video.width<=pane.x+pane.width+1 && video.y+video.height<=pane.y+pane.height+1,
                'The entire recorded frame fits its pane '+JSON.stringify({video,pane}));
        }
        for(const s of [sensors[0],sensors[2]]){
            const chart=page.locator('[data-replay-chart="'+s.label+'"]');
            await chart.locator('[data-replay-chart-cursor="'+millis(notebook.anchor)+'"]').waitFor({state:'attached'});
            assert.equal(await chart.locator('[data-replay-chart-value]').innerText(),atAnchor(s));
            const segments=await chart.locator('svg path').evaluateAll(paths=>paths.some(p=>{
                const d=p.getAttribute('d')||'';
                return (d.match(/M/g)||[]).length===2 && d.includes('L');
            }));
            assert.ok(segments,s.label+' has two painted data segments around its archive gap');
        }
    }
    if(layout==='single-sensors'||layout==='nested-environment'){
        for(const s of sensors){
            const row=page.locator(values+' [data-replay-reading-state="recorded"]').filter({has:page.getByText(s.label,{exact:true})});
            const intact=await row.locator('small').evaluate(el=>{
                const text=el.firstChild;
                const time=text?.textContent.match(/\d+:\d{2}:\d{2}\s[AP]M/);
                if(!time)return false;
                const range=document.createRange();
                range.setStart(text,time.index);range.setEnd(text,time.index+time[0].length);
                return new Set([...range.getClientRects()].map(rect=>Math.round(rect.top))).size===1;
            });
            assert.ok(intact,'Sampled time and AM or PM stay together for '+s.label);
            await row.getByText(atAnchor(s),{exact:true}).waitFor();
        }
    }
}

// The drawing and the values list are independently rendered. Check the four actual
// SVG strings and their placed line boxes, even when the pane requires scrolling.
function readingArtwork(svg,expected) {
    const issues=[], boxes=[];
    const vb=svg.viewBox.baseVal, matrix=svg.getScreenCTM();
    const a=new DOMPoint(vb.x,vb.y).matrixTransform(matrix);
    const b=new DOMPoint(vb.x+vb.width,vb.y+vb.height).matrixTransform(matrix);
    const frames=new Map([...svg.querySelectorAll('rect.pid-frame')].map(el=>[
        el.parentElement.querySelector('.pid-frame-label')?.textContent.trim().toLowerCase(),el.getBoundingClientRect()
    ]));
    const marsh=frames.get('marsh transect'), next=frames.get('field book');
    if(!marsh)issues.push('Missing Marsh transect boundary');
    if(expected.some(s=>s.id==='reference') && (!next||!marsh||next.top<marsh.bottom+1))
        issues.push('The adjoining Field book boundary must remain separate');
    const limits=[];
    for(const [id,caption] of [['west-gauge','West gauge'],['east-gauge','East gauge']]){
        const node=svg.querySelector('[data-node="'+id+'"]');
        const shape=node?.querySelector('.pid-shape');
        const label=node?.querySelector('.pid-node-label[data-inside]');
        if(!shape||label?.textContent.trim()!==caption){
            issues.push('Missing recorded caption '+caption);continue;
        }
        const range=document.createRange();range.selectNodeContents(label);
        const text=range.getBoundingClientRect(),rect=shape.getBoundingClientRect();
        if(text.width<1||text.height<1||text.left<rect.left-1||text.right>rect.right+1||
            text.top<rect.top-1||text.bottom>rect.bottom+1||getComputedStyle(label).visibility!=='visible'){
            issues.push(caption+' escapes its own box '+JSON.stringify({text,rect}));
        }
        limits.push(rect);
    }
    const edge=svg.querySelector('[data-edge="walk"] .pid-link');
    const line=edge?.getBoundingClientRect();
    if(!line||limits.length!==2||limits[1].left-limits[0].right<=2||
        limits.some(r=>line.top>=r.bottom||line.bottom<=r.top)||
        line.left>limits[0].right+1||line.right<limits[1].left-1||
        getComputedStyle(edge).visibility!=='visible'||getComputedStyle(edge).stroke==='none'){
        issues.push('The recorded connection between the two gauges must remain visible');
    }
    for(const {id,label,value} of expected){
        const group=svg.querySelector('[data-reading="'+id+'"]');
        for(const [cls,wanted] of [['pid-reading-label',label],['pid-reading-value',value]]){
            const el=group?.querySelector('.'+cls);
            if(!el||el.textContent.trim()!==wanted){
                issues.push(wanted+' displayed as '+JSON.stringify(el?.textContent.trim()??null));continue;
            }
            const range=document.createRange();range.selectNodeContents(el);
            const rect=range.getBoundingClientRect();
            if(rect.width<1||rect.height<1||rect.left<a.x-1||rect.top<a.y-1||rect.right>b.x+1||rect.bottom>b.y+1)
                issues.push(wanted+' extends outside the saved drawing');
            if(id==='reference'){
                if(!marsh||!next||rect.top<marsh.bottom+1||rect.right>next.left-1)
                    issues.push(wanted+' entered a frame it was recorded outside');
            }else if(marsh&&(rect.left<marsh.left-1||rect.right>marsh.right+1||
                rect.top<marsh.top-1||rect.bottom>marsh.bottom+1)){
                issues.push(wanted+' extends outside the Marsh transect frame');
            }
            for(const prior of boxes){
                const x=Math.min(prior.rect.right,rect.right)-Math.max(prior.rect.left,rect.left);
                const y=Math.min(prior.rect.bottom,rect.bottom)-Math.max(prior.rect.top,rect.top);
                if(x>2&&y>Math.max(2,Math.min(rect.height,prior.rect.height)/3))issues.push(wanted+' overlaps '+prior.wanted);
            }
            boxes.push({rect,wanted});
        }
    }
    return issues;
}

// Measure the archived rectangle and the fitted text in the rectangle's own SVG units.
// Glyph bounds are local to their text element; the value and its group can both move.
function marshFrameGeometry(svg,members) {
    const [frame,...adjacent]=svg.querySelectorAll('rect.pid-frame');
    const bounds=rect=>{
        const archived=['x','y','width','height'].map(name=>Number(rect.getAttribute(name)));
        const {x,y,width,height}=rect.getBBox();
        return {archived,fitted:[x,y,width,height]};
    };
    const toFrame=frame.getScreenCTM().inverse();
    // The separate reference reading in the crowded fixture is outside both frames.
    const texts=members.flatMap(id=>[...svg.querySelectorAll('[data-reading="'+id+'"] text')]);
    const bottoms=texts.map(text=>{
        const box=text.getBBox();
        const point=new DOMPoint(box.x,box.y+box.height);
        return point.matrixTransform(text.getScreenCTM()).matrixTransform(toFrame).y;
    });
    return {...bounds(frame),adjacent:adjacent.map(bounds),readingBottom:Math.max(...bottoms)};
}

function assertMarshFrame(frame,roomToGrow) {
    assert.deepEqual(frame.archived,[5,4,550,235],'The archived Marsh rectangle is intact');
    if(!roomToGrow){
        assert.deepEqual(frame.fitted,frame.archived,'The enlarged crowded drawing preserves the full frame footprint');
        return;
    }
    assert.deepEqual(frame.fitted.slice(0,3),frame.archived.slice(0,3),'Only the lower border can move');
    // At regular size, fractional font metrics can need part of the gap even
    // when the same gap is too small for the doubled readings.
    const required=Math.max(frame.archived[3],frame.readingBottom+3-frame.archived[1]);
    assert.ok(Math.abs(frame.fitted[3]-required)<1/64,'Fitted Marsh border follows the last reading '+JSON.stringify(frame));
}

async function crowdedFrameCheck(page,width) {
    await button(page,'Close replay').click();
    await page.locator('[data-replay-file]').waitFor({state:'attached'});
    await replaceFile(page,crowdedFile);
    await page.locator(root+'[data-recording="'+notebook.id+'-margin"]').waitFor();
    await seek(page,notebook.anchor);
    await choose(page,'3D + overview');
    const svg=page.locator(diagram+' .gs26-recorded-art svg.gs26-pid');
    const reference=svg.locator('[data-reading="reference"] .pid-reading-value');
    await reference.filter({hasText:/^72 cm$/}).waitFor({state:'attached'});
    const expected=sensors.map(s=>({id:s.id,label:s.label,value:atAnchor(s)}));
    expected.push({id:'reference',label:'Reference level',value:atAnchor(sensors[0])});
    async function inspect(factor){
        await page.evaluate(()=>new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(done))));
        assert.deepEqual(await svg.evaluate(readingArtwork,expected),[],'Adjoining frames and ungrouped reading');
        const frame=await svg.evaluate(marshFrameGeometry,marshMembers);
        assertMarshFrame(frame,factor===1);
        const fieldBook=[330,250,225,65];
        assert.deepEqual(frame.adjacent,[{archived:fieldBook,fitted:fieldBook}],'Field book retains its full archived footprint');
        const heights=[frame.fitted[3],frame.adjacent[0].fitted[3]];
        const glyph=await svg.locator('[data-reading="water"] .pid-reading-value').evaluate(value=>{
            const range=document.createRange();range.selectNodeContents(value);
            return {glyphHeight:range.getBoundingClientRect().height,font:parseFloat(getComputedStyle(value).fontSize)};
        });
        return {heights,frame,...glyph};
    }
    const normal=await inspect(1);
    let enlarged;
    try{
        await large(page,root,true,2);
        enlarged=await inspect(2);
        assert.ok(Math.abs(enlarged.font/normal.font-2)<.015,'True doubled SVG value type');
        if(width===430)assert.ok(enlarged.glyphHeight>=normal.glyphHeight*1.9,'Crowded phone drawing keeps enlarged glyphs legible');
        await seek(page,9);
        await reference.filter({hasText:/^70 cm$/}).waitFor({state:'attached'});
        await seek(page,notebook.anchor);
        await reference.filter({hasText:/^72 cm$/}).waitFor({state:'attached'});
        assert.deepEqual((await inspect(2)).heights,enlarged.heights,'Seeking does not accumulate frame growth at doubled text size');
    }finally{await large(page,root,false);}
    const restored=await inspect(1);
    assert.deepEqual(restored.heights,normal.heights,'Restoring normal text restores the fitted frames');
    assert.ok(Math.abs(restored.glyphHeight-normal.glyphHeight)<1,'Restoring normal text restores reading size');
    return {normal,enlarged,restored};
}
function brokenWords(list) {
    const broken=[];
    for(const label of list.querySelectorAll('dt')){
        const walker=document.createTreeWalker(label,NodeFilter.SHOW_TEXT);
        for(let node=walker.nextNode();node;node=walker.nextNode()){
            for(const match of node.textContent.matchAll(/\S+/gu)){
                const range=document.createRange();range.setStart(node,match.index);range.setEnd(node,match.index+match[0].length);
                const parts=[...range.getClientRects()].filter(r=>r.width>0);
                if(parts.some(r=>Math.abs(r.top-parts[0].top)>2))broken.push(match[0]);
            }
        }
    }
    return broken;
}

// Count complete panes even if the ordinary layout makes the reader scroll. Inspect the
// actual chosen subject separately for each detail image, through every scrolling ancestor.
function visiblePart(el) {
    let {left,top,right,bottom}=el.getBoundingClientRect();
    const clip=(low,high,refLow,refHigh)=>[Math.max(low,refLow),Math.min(high,refHigh)];
    [left,right]=clip(left,right,0,innerWidth);[top,bottom]=clip(top,bottom,0,innerHeight);
    for(let p=el.parentElement;p;p=p.parentElement){
        const r=p.getBoundingClientRect(),s=getComputedStyle(p);
        if(/auto|scroll|hidden|clip/.test(s.overflowX))[left,right]=clip(left,right,r.left,r.right);
        if(/auto|scroll|hidden|clip/.test(s.overflowY))[top,bottom]=clip(top,bottom,r.top,r.bottom);
    }
    const w=Math.max(0,right-left),h=Math.max(0,bottom-top);
    const hit=w&&h?document.elementFromPoint((left+right)/2,(top+bottom)/2):null;
    return {left:Math.ceil(left),top:Math.ceil(top),width:Math.floor(w),height:Math.floor(h),hit:!!hit&&(el.contains(hit)||hit===el.parentElement)};
}
async function geometry(page,layout,width,factor) {
    const tree=page.locator('.gs26-replay-canvas');
    const stacked=await tree.getAttribute('data-replay-stacked')==='true';
    const expected=layouts[layout].filter(name=>!(stacked&&layout==='cameras-graphs'&&name==='Marsh'));
    const boxes=await tree.locator(pane).evaluateAll(nodes=>nodes.map(el=>{
        const {left,top,right,bottom,width,height}=el.getBoundingClientRect();
        return {label:el.querySelector('.gs-section-header button')?.textContent.trim(),left,top,right,bottom,width,height};
    }));
    assert.deepEqual(boxes.map(r=>r.label),expected,layout+' pane captions');
    assert.ok(boxes.every(r=>r.width>0&&r.height>0),'Panes have positive area');
    const above=(a,b)=>a.bottom<=b.top+2, leftOf=(a,b)=>a.right<=b.left+2;
    if(width===430)assert.ok(stacked,'Phone layout stacks the visible panes');
    if(width===1280&&factor===1)assert.ok(!stacked,'Desktop uses its split geometry');
    if(stacked)assert.ok(boxes.slice(1).every((b,i)=>above(boxes[i],b)),'Phone reading order');
    else if(layout==='terrain-overview')assert.ok(above(boxes[0],boxes[1]),'Terrain above the overview');
    else if(layout==='cameras-graphs')assert.ok(above(boxes[0],boxes[1])&&leftOf(boxes[0],boxes[2])&&leftOf(boxes[1],boxes[2]),'Two feeds alongside the graphs');
    else if(layout==='nested-environment')assert.ok(above(boxes[0],boxes[1])&&above(boxes[0],boxes[2])&&leftOf(boxes[1],boxes[2]),'Ground above the two lower panes');
    return {stacked,boxes};
}

// Read the actual composited viewport, with native map chips masked out. WebGL's
// drawing buffer may be discarded after presentation, so canvas.readPixels is insufficient.
async function paintedGround(page) {
    const frame=page.locator('[data-terrain-frame]');
    const roi=await frame.evaluate(visiblePart);
    assert.ok(roi.width>=80&&roi.height>=40,'A reviewable area of archived ground is in frame');
    const chips=await frame.locator('[data-terrain-chip]:visible').evaluateAll(items=>items.map(e=>{
        const {left,top,right,bottom}=e.getBoundingClientRect();
        return {left,top,right,bottom};
    }));
    const screenshot=(await page.screenshot({animations:'disabled'})).toString('base64');
    const colours=await page.evaluate(async({screenshot,roi,chips})=>{
        const img=new Image();img.src='data:image/png;base64,'+screenshot;await img.decode();
        const canvas=document.createElement('canvas');canvas.width=img.width;canvas.height=img.height;
        const ctx=canvas.getContext('2d');ctx.drawImage(img,0,0);
        const pixels=ctx.getImageData(0,0,img.width,img.height).data;
        const sx=img.width/innerWidth,sy=img.height/innerHeight;
        let sampled=0,water=0,land=0,warm=0;
        for(let y=roi.top+4;y<roi.top+roi.height-4;y+=3){
            for(let x=roi.left+4;x<roi.left+roi.width-4;x+=3){
                if(chips.some(r=>x>=r.left-2&&x<=r.right+2&&y>=r.top-2&&y<=r.bottom+2))continue;
                const i=4*(Math.floor(y*sy)*img.width+Math.floor(x*sx));
                const r=pixels[i],g=pixels[i+1],b=pixels[i+2];sampled++;
                if(b>g+4&&g>r+10)water++;
                if(g>b+12&&g>r+3)land++;
                if(r>g+12&&g>b+7)warm++;
            }
        }
        return {sampled,water,land,warm};
    },{screenshot,roi,chips});
    assert.ok(colours.water>colours.sampled*.01&&colours.land>colours.sampled*.05&&colours.warm>0,
        'Rendered map must show water, vegetation and warm shoreline or architecture: '+JSON.stringify(colours));
    const credits=page.locator('[data-terrain-sources]');
    const creditView=await credits.evaluate(visiblePart);
    // Check every glyph box against scrollports and the screen. A font can
    // extend past a non-clipping line box, especially at double text size.
    const {lines,clip}=await credits.evaluate(el=>{
        const text=document.createRange();text.selectNodeContents(el);
        const lines=[...text.getClientRects()].filter(r=>r.width&&r.height).map(r=>({top:r.top,bottom:r.bottom,left:r.left,right:r.right}));
        const clip={left:0,top:0,right:innerWidth,bottom:innerHeight};
        for(let p=el;p;p=p.parentElement){
            const r=p.getBoundingClientRect(),s=getComputedStyle(p);
            if(s.overflowY!=='visible'){
                clip.top=Math.max(clip.top,r.top+p.clientTop);
                clip.bottom=Math.min(clip.bottom,r.top+p.clientTop+p.clientHeight);
            }
            if(s.overflowX!=='visible'){
                clip.left=Math.max(clip.left,r.left+p.clientLeft);
                clip.right=Math.min(clip.right,r.left+p.clientLeft+p.clientWidth);
            }
        }
        return {lines,clip};
    });
    assert.ok(creditView.hit&&lines.length&&lines.every(r=>r.top>=clip.top-1&&r.bottom<=clip.bottom+1&&
        r.left>=clip.left-1&&r.right<=clip.right+1),'Complete map attribution is visible '+JSON.stringify({roi,creditView,lines,clip}));
    return {roi,colours,creditView,credit:await credits.innerText()};
}

async function reachableControls(workspace) {
    const speed=await workspace.locator('[data-r1-speed]').evaluate(el=>{
        const css=getComputedStyle(el);
        const luminance=value=>value.match(/[.0-9]+/g).slice(0,3)
            .map(x=>Number(x)/255).map(x=>x<=.04045?x/12.92:((x+.055)/1.055)**2.4)
            .reduce((sum,x,i)=>sum+x*[.2126,.7152,.0722][i],0);
        const pair=[css.color,css.backgroundColor].map(luminance).sort((a,b)=>a-b);
        const context=document.createElement('canvas').getContext('2d');
        context.font=css.fontWeight+' '+css.fontSize+' '+css.fontFamily;
        const widest=Math.max(...[...el.options].map(o=>context.measureText(o.text).width));
        return {appearance:css.appearance,contrast:(pair[1]+.05)/(pair[0]+.05),
            available:el.clientWidth-parseFloat(css.paddingLeft)-parseFloat(css.paddingRight),widest};
    });
    assert.equal(speed.appearance,'none','A platform menu skin must not replace the themed field');
    assert.ok(speed.contrast>=4.5 && speed.available+1>=speed.widest,
        'All speed labels fit with normal text contrast '+JSON.stringify(speed));
    const controls=workspace.locator('[data-r1-timeline] :is(button,select,input[type=range])');
    const positions=[];
    for(const control of await controls.all()){
        await control.evaluate(el=>el.scrollIntoView({block:'center',inline:'nearest',behavior:'instant'}));
        const frame=await control.evaluate(visiblePart);
        const size=await control.boundingBox();
        assert.ok(frame.hit&&frame.width>=size.width-2&&frame.height>=size.height-2,
            'Every playback control must scroll completely into view '+JSON.stringify({frame,size}));
        positions.push(frame);
    }
    assert.equal(positions.length,4,'Play, speed, events and the scrubber');
    return positions;
}

async function photograph(page,width,layout,label,subject) {
    const local={theme,width,frames:[]};
    const measured=[];
    let regularFrameHeight;
    await capture(page,root,label,local,out,async factor=>{
        const workspace=page.locator(root);
        await waitFor(async()=>Number(await workspace.getAttribute('data-at-ms'))===millis(notebook.anchor),'Paused observation time');
        assert.equal(await workspace.getAttribute('data-playing'),'false');
        assert.equal(await workspace.locator('[data-r1-timeline]').count(),1);
        assert.equal(await workspace.locator('[data-replay-banner]').count(),1);
        assert.equal(await workspace.locator('[data-r1-scrubber]').inputValue(),String(millis(notebook.anchor)));
        assert.equal(await workspace.locator('[data-r1-at-ms]').getAttribute('data-r1-at-ms'),String(millis(notebook.anchor)));
        const controls=await reachableControls(workspace);
        const result=await geometry(page,layout,width,factor);
        await content(page,layout,result.stacked);
        const target=workspace.locator(subject||'[data-replay-banner]').first();
        if(!subject)await workspace.locator('.gs26-r1-content').evaluate(el=>el.scrollTo({top:0,behavior:'instant'}));
        await target.evaluate((el,detail)=>el.scrollIntoView({block:detail?'center':'start',inline:'nearest',behavior:'instant'}),!!subject);
        const checkGround=label==='terrain-detail'||(width===1280&&factor===1&&
            (layout==='terrain-overview'||layout==='nested-environment'));
        if(checkGround)await workspace.locator('[data-terrain-sources]').evaluate(el=>el.scrollIntoView({block:'nearest',inline:'nearest',behavior:'instant'}));
        await page.evaluate(()=>new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(done))));
        const map=checkGround?await paintedGround(page):null;
        const view=await target.evaluate(visiblePart);
        assert.ok(view.width>=30&&view.height>=20&&view.hit,label+' screenshot must show its subject at '+factor+'×: '+JSON.stringify(view));
        const svg=workspace.locator(diagram+' .gs26-recorded-art svg.gs26-pid');
        const sensorList=workspace.locator(values+' dl');
        const artworkIssues=await svg.count()?await svg.evaluate(readingArtwork,sensors.map(s=>({
            id:s.id,label:s.label,value:atAnchor(s),
        }))):[];
        assert.deepEqual(artworkIssues,[],'The drawing keeps its labels inside their own shapes');
        const frame=await svg.count()?await svg.evaluate(marshFrameGeometry,marshMembers):null;
        if(frame){
            assertMarshFrame(frame,true);
            assert.deepEqual(frame.adjacent,[],'The open drawing has one frame');
            const height=frame.fitted[3];
            if(factor===1)regularFrameHeight=height;
            else assert.ok(height>regularFrameHeight,'Free space accommodates the enlarged Marsh readings');
        }
        const splitSensorWords=await sensorList.count()?await sensorList.evaluate(brokenWords):[];
        measured.push({...result,controls,artworkIssues,frame,splitSensorWords,subject:subject||'[data-replay-banner]',viewportSubject:view,map,
            banner:await workspace.locator('[data-replay-banner]').evaluate(visiblePart),
            timeline:await workspace.locator('[data-r1-timeline]').evaluate(visiblePart)});
    });
    receipt.frames.push(...local.frames.map((f,i)=>({...f,width,layout,...measured[i],
        ok:f.ok&&!measured[i].artworkIssues.length&&!measured[i].splitSensorWords.length})));
}
async function run(width) {
    const peer=await desk(browser,{theme,width,height:heights[width]});
    const page=peer.page;
    try{
        await peer.open();await peer.tab('Replay');
        await page.locator('[data-replay-file]').waitFor({state:'attached'});
        const start=peer.state.reads.length, initialCacheMisses=peer.state.cacheMisses;
        await replaceFile(page,file);
        await exact(page,root+' [data-replay-banner]',notebook.title);
        await exact(page,root+' [data-replay-banner]','Replay · Read only');
        assert.equal(await page.locator(root).getAttribute('data-recording'),notebook.id);
        await seek(page,notebook.anchor);

        await choose(page,'3D + overview');
        await photograph(page,width,'terrain-overview','terrain-overview');
        if(width===430)await photograph(page,width,'terrain-overview','terrain-detail','[data-terrain-frame]');

        await choose(page,'Cameras + graphs');
        await photograph(page,width,'cameras-graphs','cameras-graphs');
        if(width===430){
            await photograph(page,width,'cameras-graphs','camera-detail',primaryVideo);
            await photograph(page,width,'cameras-graphs','graphs-detail',graph);
        }
        await seek(page,notebook.gap);
        await exact(page,graph,'No sample at this time');
        await choose(page,'Single view');
        await pick(page,'Choose view for pane 1','Choose view','View','Sensors','Use view');
        for(const s of sensors){
            const row=page.locator(values+' [data-replay-reading-state="stale"]').filter({has:page.getByText(s.label,{exact:true})});
            await row.getByText('Sample expired',{exact:true}).waitFor();
        }
        assert.equal(await page.locator(root).getAttribute('data-at-ms'),String(millis(notebook.gap)));
        await seek(page,notebook.anchor);
        await photograph(page,width,'single-sensors','single-sensors',values+' dl');

        await nested(page);
        await photograph(page,width,'nested-environment','nested-environment');
        if(width===430){
            await photograph(page,width,'nested-environment','nested-diagram',diagram+' .gs26-recorded-art');
            await photograph(page,width,'nested-environment','replay-time','[data-r1-timeline]');
        }
        const crowdedFrames=await crowdedFrameCheck(page,width);
        const archiveTraffic=peer.state.reads.slice(start).filter(p=>/\/replay(?:\/|$)|\/media-assets\/|\/terrain\/heightmap|^\/api\/buildings|^\/tiles\//.test(p));
        assert.deepEqual(archiveTraffic,[],'Local file resolves its own readings, saved media, overlays and scenery');
        assert.equal(peer.state.cacheMisses,initialCacheMisses,'Opening the embedded ground never probes tile providers');
        receipt.states.push({width,layouts:Object.keys(layouts),at:millis(notebook.anchor),gap:millis(notebook.gap),
            crowdedFrames,localArchiveRequests:archiveTraffic.length,tileProbes:peer.state.cacheMisses-initialCacheMisses});
    }catch(error){
        await page.screenshot({path:path.join(out,'failure-'+theme+'-'+width+'.png'),animations:'disabled'}).catch(()=>{});
        throw error;
    }finally{await peer.close();}
}
try{
    await checkAuditClipping();
    for(const width of widths)await run(width);
    assert.equal(receipt.frames.length,widths.reduce((n,w)=>n+(w===430?18:8),0));
    assert.deepEqual(receipt.frames.filter(f=>!f.ok).map(f=>f.file),[],'Screenshot geometry and text audits');
    console.log(receipt.frames.length+' checked preset frames in '+theme+' on '+pin);
}finally{
    try{await fs.writeFile(path.join(out,'presets.json'),JSON.stringify(receipt,null,2)+'\n');}
    finally{await browser.close();}
}
