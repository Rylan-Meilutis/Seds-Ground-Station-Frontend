// Exercise ordinary saved replay through the Recordings page, using an invented desk fixture.
import assert from 'node:assert/strict';
import {execFileSync} from 'node:child_process';
import fs from 'node:fs/promises';
import path from 'node:path';
import {auditText} from './lib/text-audit.mjs';
import {openPeer, water, zippedWater} from './fixtures/saved-video/peer.mjs';

const id='event.manual.utility-desk.db';
const deskClip=execFileSync('ffmpeg',['-v','error','-f','lavfi','-i','color=c=blue:s=48x32:r=4:d=11',
    '-an','-c:v','libx264','-threads','1','-pix_fmt','yuv420p','-movflags','frag_keyframe+empty_moov+default_base_moof','-f','mp4','pipe:1']);
const {chromium}=await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const browser=await chromium.launch({headless:true,executablePath:process.env.CHROME_BINARY});
async function describePanel(page) {
    return page.evaluate(() => ({
        path: location.pathname,
        replayMounted: !!document.querySelector('[aria-label="Saved-data replay (not live)"]'),
        panelMounted: !!document.querySelector('section[aria-label="Recorded video"]'),
        disclosure: Array.from(document.querySelectorAll('button')).find(button => button.textContent === 'Recorded video')?.getAttribute('aria-expanded'),
        visibleModals: Array.from(document.querySelectorAll('[role="dialog"], dialog')).filter(dialog => dialog.getClientRects().length).length,
        videoElements: document.querySelectorAll('section[aria-label="Recorded video"] video').length,
        position: document.querySelector('[aria-label="Replay position"]')?.value,
        trace: window.videoReadTrace,
        sameReplayNode: window.replayAtOpen === document.querySelector('[aria-label="Saved-data replay (not live)"]'),
        sameToggleNode: window.toggleAtOpen === Array.from(document.querySelectorAll('button')).find(b => b.textContent === 'Recorded video'),
        savedPanelText: document.querySelector('section[aria-label="Recorded video"]')?.textContent.slice(-150),
    }));
}
// Record only the portion of the archive panel visible inside its real scrolling
// ancestors. Scroll again when a camera or its time label falls below the fold.
async function captureVisibleParts(page, region, file) {
    let covered=0;
    for(let part=0;part<10;part++){
        const view=await region.evaluate(async (el,offset)=>{
            const ancestors=[];
            for(let node=el.parentElement;node;node=node.parentElement){
                const style=getComputedStyle(node);
                if(/auto|scroll|hidden|clip/.test(style.overflowY)) ancestors.push(node);
            }
            const scroller=ancestors.find(node=>/auto|scroll/.test(getComputedStyle(node).overflowY)
                && node.scrollHeight>node.clientHeight+2) ?? document.scrollingElement;
            const header=el.closest('[data-replay]')?.querySelector('[data-replay-header]');
            const viewport=()=>{
                let left=0,right=innerWidth,top=0,bottom=innerHeight;
                for(const node of ancestors){
                    const r=node.getBoundingClientRect();
                    left=Math.max(left,r.left);right=Math.min(right,r.right);
                    top=Math.max(top,r.top);bottom=Math.min(bottom,r.bottom);
                }
                if(header)top=Math.max(top,header.getBoundingClientRect().bottom);
                return {left,right,top,bottom};
            };
            const delta=el.getBoundingClientRect().top+offset-viewport().top;
            scroller.scrollTo({top:scroller.scrollTop+delta,behavior:'instant'});
            await new Promise(resolve=>requestAnimationFrame(resolve));
            const v=viewport(), r=el.getBoundingClientRect();
            const left=Math.ceil(Math.max(v.left,r.left)),right=Math.floor(Math.min(v.right,r.right));
            const top=Math.ceil(Math.max(v.top,r.top)),bottom=Math.floor(Math.min(v.bottom,r.bottom));
            return {clip:{x:left+scrollX,y:top+scrollY,width:right-left,height:bottom-top},
                from:top-r.top,to:bottom-r.top,height:r.height};
        },covered);
        assert.ok(view.clip.width>0 && view.clip.height>0,'Saved video must be reachable by scrolling');
        assert.ok(view.from<=covered+3,'Saved video must be fully reachable below the replay header');
        const suffix=part?'-continued-'+part:'';
        await page.screenshot({animations:'disabled',clip:view.clip,path:file+suffix+'.png'});
        if(view.to>=view.height-2)return;
        assert.ok(view.to>covered+3,'Scrolling must reveal additional recorded video');
        covered=Math.max(0,view.to-2);
    }
    assert.fail('Archived camera panel exceeded ten visible pages');
}
async function capture(page,region,state,theme) {
    if(!process.env.GS_UI_ARTIFACTS || process.env.GS_VIDEO_STEADY==='1') return;
    const folder=process.env.GS_UI_ARTIFACTS;
    await fs.mkdir(folder,{recursive:true});
    for(const [width,height] of [[320,800],[375,812],[430,932],[1280,800]]){
        await page.setViewportSize({width,height});
        for(const scale of [1,2]){
            if (await region.count() !== 1) {
                console.log('CAPTURE STATE',state,theme,width,scale,JSON.stringify(await describePanel(page)));
            }
            await region.evaluate((el,factor)=>{
                const all=[el,...el.querySelectorAll('*')];
                for(const n of all) if(n.dataset.videoQaFont){n.style.fontSize=n.dataset.videoQaFont==='inherit-original'?'':n.dataset.videoQaFont;delete n.dataset.videoQaFont;}
                const fonts=all.map(n=>parseFloat(getComputedStyle(n).fontSize));
                if(factor===2) all.forEach((n,i)=>{n.dataset.videoQaFont=n.style.fontSize||'inherit-original';n.style.fontSize=fonts[i]*2+'px';});
            },scale).catch(async error => {
                console.log('CAPTURE FAILURE',state,theme,width,scale,JSON.stringify(await describePanel(page)));
                throw error;
            });
            await region.scrollIntoViewIfNeeded();
            const widthBounds=await region.evaluate(n=>({content:n.scrollWidth,viewport:n.clientWidth}));
            const fits=widthBounds.content<=widthBounds.viewport+2;
            if(state==='before-controls') {
                if(!fits) console.log('LEGACY CONTROL OVERFLOW',theme,width,scale,JSON.stringify(widthBounds));
            } else {
                assert.ok(fits,state+' panel width at '+width+'/'+scale);
            }
            if(await region.getAttribute('aria-label')==='Recorded video'){
                const audit=await page.evaluate(auditText,{root:'section[aria-label="Recorded video"]'});
                assert.equal(audit.overlaps.length,0,state+' optical overlap');
            }
            const file=path.join(folder,[state,theme,width,scale+'x'].join('-'));
            if(state==='before-controls') await region.screenshot({animations:'disabled',path:file+'.png'});
            else await captureVisibleParts(page,region,file);
        }
    }
    await page.setViewportSize({width:1280,height:800});
}
try {
    for (const theme of ['light','dark']) {
        const peer=await openPeer(browser,'station',theme,id,true);
        try {
            const {page}=peer;peer.startChecks();
            page.on('pageerror', err => console.log('SYNTHETIC PAGE ERROR',err.message.slice(0,240)));
            page.on('crash', () => console.log('SYNTHETIC PAGE CRASH'));
            const replay=page.getByRole('region',{name:'Saved-data replay (not live)'});
            await replay.getByRole('slider',{name:'Replay position'}).waitFor();
            const toggle=replay.getByRole('button',{name:'Recorded video',exact:true});
            if(process.env.GS_VIDEO_EXPECT_BEFORE==='1'){
                assert.equal(await toggle.count(),0);
                await capture(page,replay.getByRole('group',{name:'Replay controls'}),'before-controls',theme);
                peer.assertReadOnly();
                console.log('EXPECTED BASELINE MISSING SAVED VIDEO',theme);
                continue;
            }
            assert.equal(await toggle.count(),1,'Selected recording must expose its saved video');
            const requests=[];
            await page.evaluate(() => {
                window.videoReadTrace=[];
                window.replayAtOpen=document.querySelector('[aria-label="Saved-data replay (not live)"]');
                window.toggleAtOpen=Array.from(document.querySelectorAll('button')).find(b => b.textContent === 'Recorded video');
                document.addEventListener('click', event => {
                    if (event.target.closest('button')?.textContent === 'Recorded video') window.videoReadTrace.push([Math.round(performance.now()),'video disclosure click', event.isTrusted]);
                },true);
                const append=(kind,raw)=>{
                    const path=new URL(raw,location.href).pathname;
                    if (path.endsWith('/context') || path.endsWith('/replay/video') || path.endsWith('/auth/session'))
                        window.videoReadTrace.push([Math.round(performance.now()),kind,path.slice(path.lastIndexOf('/')+1)]);
                };
                new PerformanceObserver(entries => entries.getEntries().forEach(e=>append('read',e.name))).observe({type:'resource',buffered:true});
                let last='';
                new MutationObserver(()=>{
                    const scope=document.querySelector('[aria-label="Saved-data replay (not live)"]');
                    const toggle=Array.from(scope?.querySelectorAll('button')??[]).find(b=>b.textContent==='Recorded video');
                    const now=JSON.stringify([!!scope,!!toggle,toggle?.getAttribute('aria-expanded'),scope?.querySelector('[aria-label="Replay position"]')?.value]);
                    if(last!==now){window.videoReadTrace.push([Math.round(performance.now()),now]);last=now;}
                }).observe(document.body,{childList:true,subtree:true,attributes:true,attributeFilter:['aria-expanded','value']});
            });
            const t=water.start_ms;
            let responseMode='normal';
            await page.route('**/replay/video',async route=>{
                requests.push(route.request().method());
                if(responseMode==='denied')return route.fulfill({status:403,json:{reason:'Archive access was denied.'}});
                if(responseMode==='empty')return route.fulfill({json:{recording:id,start_ms:t,end_ms:t+42000,clips:[]}});
                await route.fulfill({json:{recording:id,start_ms:t,end_ms:t+42000,clips:[
                    {stream:'desk',file:'2024-01-01_09-00-00-000000.mp4',role:'camera',start_ms:t+1000,end_ms:t+11000,bytes:deskClip.length},
                    {stream:'program',file:'2024-01-01_09-00-01-000000.mp4',role:'program',start_ms:t+2000,end_ms:t+12000,bytes:deskClip.length}
                ]}});
            });
            let assetReads=0;
            await page.route('**/api/media-assets/recordings/**',async route=>{
                assert.equal(route.request().method(),'GET');
                assert.equal(new URL(route.request().url()).search,'');
                assetReads++;
                await route.fulfill({contentType:'video/mp4',body:deskClip});
            });
            assert.equal(await toggle.getAttribute('aria-expanded'),'false');
            assert.equal(await replay.getByRole('region',{name:'Recorded video'}).count(),0);
            assert.equal(peer.archiveIndexReads(),0,'Opening a saved recording must not request the video index');
            assert.deepEqual(requests,[]);
            await toggle.click();
            const region=replay.getByRole('region',{name:'Recorded video'});
            await region.getByText('No video at this time.').first().waitFor();
            await capture(page,region,'missing-at-cursor',theme);
            const select=region.getByRole('checkbox',{name:'Program',exact:true});
            await select.check();
            const seek=async offset=>{
                const slider=replay.getByRole('slider',{name:'Replay position'});
                await slider.evaluate((el,ms)=>{el.value=String(ms);el.dispatchEvent(new Event('input',{bubbles:true}));},offset);
            };
            await seek(3000);
            await page.waitForFunction(()=>document.querySelectorAll('[aria-label="Recorded video"] video').length===2);
            await page.waitForFunction(()=>Array.from(document.querySelectorAll('[aria-label="Recorded video"] video')).every(v=>v.readyState>=1));
            await page.waitForFunction(()=>{const [a,b]=document.querySelectorAll('[aria-label="Recorded video"] video');return a&&b&&Math.abs(a.currentTime-2)<0.2&&Math.abs(b.currentTime-1)<0.2;});
            if(process.env.GS_VIDEO_STEADY==='1'){
                await page.waitForTimeout(6000);
                assert.equal(await region.count(),1,'Stable viewport must preserve the selected video over ordinary clock refreshes');
                assert.equal(await replay.getByRole('slider',{name:'Replay position'}).inputValue(),'3000');
                await page.setViewportSize({width:430,height:932});
                await page.waitForTimeout(300);
                await page.setViewportSize({width:1280,height:800});
                await page.waitForTimeout(800);
                assert.equal(await region.count(),1,'An ordinary resize must preserve the same saved replay');
            }
            await capture(page,region,'two-sources',theme);
            assert.equal(assetReads,2);
            assert.deepEqual(requests,['GET']);
            await seek(12000);
            await region.getByText('No video at this time.').first().waitFor();
            assert.equal(await region.locator('video').count(),0);
            await toggle.click();
            assert.equal(await region.count(),0);
            for(const [mode,text] of [['empty','No saved video from'],['denied','Recorded video unavailable.']]){
                responseMode=mode;await toggle.click();await region.getByText(text,{exact:false}).waitFor();
                await capture(page,region,mode,theme);await toggle.click();
            }
            responseMode='normal';
            await toggle.click();
            await region.getByText('No video at this time.').first().waitFor();
            await seek(3000);
            await region.locator('video').first().waitFor();
            await page.evaluate(()=>{window.fixtureStationOnline=false;window.dispatchEvent(new Event('offline'));});
            await page.waitForFunction(()=>!document.querySelector('section[aria-label="Recorded video"]'));
            assert.equal(await region.locator('video').count(),0,'A retired station connection cannot keep playing a clip');
            peer.assertReadOnly();
            console.log('PASS',theme,'recorded video follows the chosen capture, exact gaps and camera selection');
        } catch (error) {
            console.log('FINAL FIXTURE STATE',JSON.stringify(await describePanel(peer.page)),'MOCK SOCKETS',JSON.stringify(peer.socketEvents));
            throw error;
        } finally {await peer.close();}
    }
    if(process.env.GS_VIDEO_EXPECT_BEFORE!=='1'){
        const file=await openPeer(browser,'local','light');
        try {
            const {page}=file;
            await page.getByLabel('Open replay file',{exact:true}).first().setInputFiles(zippedWater(deskClip));
            await page.getByText('Replay: utility.gsreplay',{exact:true}).waitFor();
            const toolbar=page.getByRole('toolbar',{name:'Playback'});
            const pause=toolbar.getByRole('button',{name:'Pause',exact:true});
            if(await pause.isVisible()) await pause.click();
            const toggle=page.getByRole('button',{name:'Recorded video',exact:true});
            await toggle.click();
            const region=page.getByRole('region',{name:'Recorded video'});
            const slider=toolbar.getByRole('slider',{name:'Position',exact:true});
            await slider.evaluate(el=>{el.value='4000';el.dispatchEvent(new Event('change',{bubbles:true}));});
            await region.locator('video').waitFor();
            await page.waitForFunction(()=>{const v=document.querySelector('[aria-label="Recorded video"] video');return v&&v.readyState>=1&&Math.abs(v.currentTime-3)<0.2;});
            assert.equal(await toggle.getAttribute('aria-expanded'),'true');
            file.assertReadOnly();
            console.log('PASS local saved camera remains selected across a file seek');
        }finally{await file.close();}
    }
} finally {await browser.close();}
