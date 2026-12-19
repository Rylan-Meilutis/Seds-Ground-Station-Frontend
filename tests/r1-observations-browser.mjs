// Read sensor, graph and diagram states from the shared synthetic recording. The peer
// rejects command, live-data and write requests and checks that on close.
import assert from 'node:assert/strict';
import {desk} from './fixtures/replay-workspace/peer.mjs';
import {first} from './fixtures/replay-workspace/archive.mjs';
import {heights,waitFor} from './fixtures/replay-workspace/screens.mjs';
import {large} from './lib/phone-width.mjs';

const width=Number(process.env.GS_REPLAY_WIDTH || 430);
const theme=process.env.GS_REPLAY_THEME || 'light';
assert(heights[width] && ['light','dark'].includes(theme));
const {chromium}=await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const browser=await chromium.launch({headless:true,executablePath:process.env.CHROME_BINARY});
let peer;
try {
    peer=await desk(browser,{width,height:heights[width],theme});
    await peer.open(first.id);
    const page=peer.page;
    const cursor=page.locator('[data-r1-scrubber]');
    await cursor.waitFor();
    const choose=async(name,kind)=>{
        await page.getByRole('button',{name:'Choose view for pane 1',exact:true}).click();
        const picker=page.getByRole('dialog',{name:'Choose view'});
        await picker.getByLabel('View',{exact:true}).selectOption({label:name});
        await picker.getByRole('button',{name:'Use view',exact:true}).click();
        const content=page.locator('[data-replay-pane]').filter({has:page.getByRole('button',{name:'Choose view for pane 1',exact:true})})
            .locator('[data-replay-observations="'+kind+'"]');
        await content.waitFor({state:'visible'});
        return content;
    };
    const sensors=await choose('Sensors','sensors');
    const row=sensors.locator('dl > div').filter({hasText:'Shelf depth'});
    await row.getByText('17 cm',{exact:true}).waitFor();
    assert.equal(await row.locator('button,input,a,select').count(),0);
    await cursor.press('ArrowRight');
    await cursor.press('ArrowRight');
    await row.getByText('Sample expired',{exact:true}).waitFor();
    assert(!(await row.textContent()).includes('17 cm'));
    const graphs=await choose('Report graphs','graphs');
    const graph=graphs.locator('[data-replay-chart="Shelf depth"]');
    await graph.getByText('No sample at this time',{exact:true}).waitFor();
    const chartCursor=graph.locator('[data-replay-chart-cursor]');
    const time=async stamp=>waitFor(async()=>Number(await chartCursor.getAttribute('data-replay-chart-cursor'))===stamp,
        'Chart follows the workspace recording cursor');
    await time(first.start_ms+2000);
    assert.equal(await graph.locator('[data-replay-chart-value]').textContent(),'No sample at this time');
    assert.equal(await graph.getByLabel('Recorded network time ticks').locator('span').count(),2);
    assert.equal(await graph.locator('button,input,a,select').count(),0);
    await cursor.press('End');
    await time(first.end_ms);
    await graph.getByText('27 cm',{exact:true}).waitFor();
    await cursor.press('Home');
    await time(first.start_ms);
    await graph.getByText('17 cm',{exact:true}).waitFor();
    const overview=await choose('System overview','overview');
    await overview.locator('[data-recorded-id="depth"]').getByText('17 cm',{exact:true}).waitFor();
    assert.equal(await overview.getByText('Layout saved with the recording',{exact:true}).count(),1);
    const art='[data-replay-observations="overview"] .gs26-recorded-art';
    const field=overview.locator('[data-reading="depth"]');
    const label=field.locator('.pid-reading-label'), value=field.locator('.pid-reading-value');
    await value.filter({hasText:/^17 cm$/}).waitFor();
    const font=()=>label.evaluate(el=>parseFloat(getComputedStyle(el).fontSize));
    const standard=await font();
    for(const scale of [1,2]){
        try{
            if(scale===2)await large(page,art,true,2);
            assert.ok(Math.abs(await font()/standard-scale)<.015,'Recorded SVG label uses the requested font size');
            for(const [key,wanted] of [['End','27 cm'],['Home','17 cm']]){
                await cursor.press(key);
                await waitFor(async()=>await field.evaluate((group,expected)=>{
                    const label=group.querySelector('.pid-reading-label'),value=group.querySelector('.pid-reading-value');
                    if(label.textContent!=='Shelf depth'||value.textContent!==expected)return false;
                    const bounds=el=>{const r=document.createRange();r.selectNodeContents(el);return r.getBoundingClientRect();};
                    const a=bounds(label),b=bounds(value),svg=group.ownerSVGElement.getBoundingClientRect();
                    return a.width>0 && b.width>0 && a.bottom<=b.top+1 &&
                        [a,b].every(r=>r.left>=svg.left-1 && r.right<=svg.right+1 && r.top>=svg.top-1 && r.bottom<=svg.bottom+1);
                },wanted),'Complete on-art label and value after '+key+' at '+scale+'×');
            }
        }finally{if(scale===2)await large(page,art,false);}
    }
    console.log('Saved sensor expiry, graph gaps, rewind, cursor, axes and diagram values passed at '+width+' px in '+theme+'.');
}finally{
    try {await peer?.close();}
    finally {await browser.close();}
}
