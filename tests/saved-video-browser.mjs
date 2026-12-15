// Exercise ordinary saved replay through the Recordings page, using an invented desk fixture.
import assert from 'node:assert/strict';
import {execFileSync} from 'node:child_process';
import {openPeer, water, id} from './fixtures/replay-diagrams/peer.mjs';

const deskClip=execFileSync('ffmpeg',['-v','error','-f','lavfi','-i','color=c=blue:s=48x32:r=4:d=11',
    '-an','-c:v','libx264','-threads','1','-pix_fmt','yuv420p','-movflags','frag_keyframe+empty_moov+default_base_moof','-f','mp4','pipe:1']);
const {chromium}=await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const browser=await chromium.launch({headless:true,executablePath:process.env.CHROME_BINARY});
try {
    for (const theme of ['light','dark']) {
        const peer=await openPeer(browser,'station',theme);
        try {
            const {page}=peer;
            const replay=page.getByRole('region',{name:'Saved-data replay (not live)'});
            await replay.getByRole('slider',{name:'Replay position'}).waitFor();
            const toggle=replay.getByRole('button',{name:'Recorded video',exact:true});
            assert.equal(await toggle.count(),1,'Selected recording must expose its saved video');
            const requests=[];
            const t=water.start_ms;
            await page.route('**/replay/video',async route=>{
                requests.push(route.request().method());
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
            await toggle.click();
            const region=replay.getByRole('region',{name:'Recorded video'});
            await region.getByText('No video at this time.').first().waitFor();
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
            assert.equal(assetReads,2);
            assert.deepEqual(requests,['GET']);
            await seek(12000);
            await region.getByText('No video at this time.').first().waitFor();
            assert.equal(await region.locator('video').count(),0);
            await toggle.click();
            assert.equal(await region.count(),0);
            console.log('PASS',theme,'recorded video follows the chosen capture, exact gaps and camera selection');
        } finally {await peer.close();}
    }
} finally {await browser.close();}
