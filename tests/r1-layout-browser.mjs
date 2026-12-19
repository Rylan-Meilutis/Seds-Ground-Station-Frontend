// Closed archive fixture against a compiled player. Each desk has its own
// device preferences. The fixture itself rejects external requests and writes.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import {desk} from './fixtures/replay-workspace/peer.mjs';
import {first} from './fixtures/replay-workspace/archive.mjs';
import {capture,failurePage,heights,waitFor,textContrast} from './fixtures/replay-workspace/screens.mjs';
import {large} from './lib/phone-width.mjs';

const pin=process.env.GS_UI_REVISION, theme=process.env.GS_REPLAY_THEME;
const out=process.env.GS_UI_ARTIFACTS;
assert.ok(/^[a-f0-9]{40}$/.test(pin) && ['light','dark'].includes(theme) && out);
assert.deepEqual(await fs.readdir(out),[], 'Use an empty artifact directory');
const {chromium}=await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const browser=await chromium.launch({headless:true, executablePath:process.env.CHROME_BINARY});
const opened=[];
const root='.gs26-replay-panes', panes='[data-replay-pane]', modal='dialog.gs26-replay-dialog[open]';
const storage='gs26_replay_layouts_v1', title='Notebook split';
const receipt={pin,theme,width:1280,frames:[],checks:[],readings:[]};
const button=(scope,name)=>scope.getByRole('button',{name,exact:true});
const read=page=>page.evaluate(key=>JSON.parse(localStorage.getItem(key)),storage);
const check=(value,note)=>{assert.ok(value,note);receipt.checks.push(note);};
const option=(dlg,name,label)=>dlg.getByLabel(name,{exact:true}).selectOption({label});
async function openDesk(){
    const peer=await desk(browser,{theme,width:1280,height:800});
    opened.push(peer);
    await peer.open(first.id);
    await peer.page.locator(panes).first().waitFor();
    return peer;
}
async function dialog(page,trigger,name){
    await button(page,trigger).click();
    const dlg=page.getByRole('dialog',{name,exact:true});await dlg.waitFor();return dlg;
}
async function choose(page,name){
    const dlg=await dialog(page,'Choose layout','Choose layout');
    await option(dlg,'Layouts on this device',name);
    await button(dlg,'Use layout').click();
    await dlg.waitFor({state:'hidden'});
}
async function count(page,n){
    await waitFor(async()=>await page.locator(panes).count()===n,'Expected '+n+' mounted panes');
}
async function matched(page,name,selector){
    const stacked=name==='stack'||name==='swipe';
    await capture(page,selector,name,receipt,out,stacked ? async factor=>{
        const boxes=await page.locator('[data-replay-stacked="true"]').evaluate(canvas=>{
            const parent=canvas.getBoundingClientRect();
            const panes=[...canvas.querySelectorAll(':scope > [data-replay-pane]')];
            return panes.map(pane=>{
                const r=pane.getBoundingClientRect();
                return {left:r.left-parent.left,right:parent.right-r.right,top:r.top,bottom:r.bottom,
                    overflow:pane.scrollHeight-pane.clientHeight,beyond:r.bottom-parent.bottom};
            });
        });
        assert.equal(boxes.length,name==='stack'?3:1);
        assert.ok(boxes.every((b,i)=>Math.abs(b.left)<=1 && Math.abs(b.right)<=1 &&
            (!i||boxes[i-1].bottom<=b.top) && b.overflow<=2 && b.beyond<=1),
            name+' at '+receipt.width+' and '+factor+'× must fit after resizing: '+JSON.stringify(boxes));
        receipt.checks.push(name+' fits its column after rotation at '+receipt.width+', '+factor+'×');
    } : undefined);
}
async function dragStart(target,axis,delta){
    // A bounding box can be partly scrolled away or painted under the transport.
    // Only start on a point where the intended surface actually receives input.
    await target.evaluate(el=>el.scrollIntoView({block:'center',inline:'nearest',behavior:'instant'}));
    const point=await target.evaluate((el,{axis,delta})=>{
        const b=el.getBoundingClientRect();
        const left=Math.max(0,b.left), right=Math.min(innerWidth,b.right);
        const top=Math.max(0,b.top), bottom=Math.min(innerHeight,b.bottom);
        for(const fy of [.5,.25,.75,.1,.9])for(const fx of [.5,.25,.75,.1,.9]){
            const x=(1-fx)*left+fx*right, y=(1-fy)*top+fy*bottom;
            const endX=x+(axis==='x'?delta:0), endY=y+(axis==='y'?delta:0);
            if(endX<0||endX>=innerWidth||endY<0||endY>=innerHeight)continue;
            const hit=document.elementFromPoint(x,y);
            if(hit&&el.contains(hit)&&!hit.closest('button,input,select,a,.gs-section-header'))return {x,y};
        }
        return null;
    },{axis,delta});
    assert.ok(point,'An unobscured drag origin must be reachable on '+target);
    return point;
}
async function pointerDrag(page,handle,axis,delta){
    const {x,y}=await dragStart(handle,axis,delta);
    await page.mouse.move(x,y);await page.mouse.down();
    await page.mouse.move(x+(axis==='x'?delta:0),y+(axis==='y'?delta:0),{steps:8});
    await page.mouse.up();
}
async function touchDrag(cdp,target,delta){
    const {x,y}=await dragStart(target,'x',delta);
    const touch=(type,points)=>cdp.send('Input.dispatchTouchEvent',{type,touchPoints:points});
    await touch('touchStart',[{x,y}]);
    for(let i=1;i<=4;i++)await touch('touchMove',[{x:x+delta*i/4,y}]);
    await touch('touchEnd',[]);
}
async function cameraMenu() {
    // Both authorized clips start after the paused cursor. Inspecting the index
    // and showing either gap must not fetch an asset or start any video.
    const peer=await desk(browser,{theme,width:1280,height:800,savedCameraAccess:true});
    opened.push(peer);
    const p=peer.page, origin='http://127.0.0.1:43219';
    const indexURL=origin+'/api/recordings/'+encodeURIComponent(first.id)+'/replay/video';
    const clip=(stream,role,from,to)=>({stream,role,file:'1.mp4',bytes:128,
        timing:'name_local_time_and_last_write',start_ms:first.start_ms+from,end_ms:first.start_ms+to});
    const mediaReads=[];
    let indices=0;
    p.on('request',req=>{if(new URL(req.url()).pathname.startsWith('/api/media-assets/'))mediaReads.push(req.url());});
    await p.route(indexURL,route=>{
        assert.equal(route.request().method(),'GET');indices++;
        return route.fulfill({json:{recording:first.id,start_ms:first.start_ms,end_ms:first.end_ms,
            clips:[clip('Desk','camera',2000,5000),clip('Mix','program',4000,8000)]}});
    });
    await peer.open(first.id);
    const trigger=button(p,'Cameras (2)');await trigger.waitFor();
    await choose(p,'Single view');
    const picker=await dialog(p,'Choose view for pane 1','Choose view');
    await option(picker,'View','Sensors');await button(picker,'Use view').click();
    const original=p.locator(panes).first();
    await original.evaluate(el=>{el.dataset.cameraMenuWitness='retained';});
    const at=await p.locator('[data-replay-workspace]').getAttribute('data-at-ms');
    const dlg=await dialog(p,'Cameras (2)','Cameras');
    const deskRow=dlg.locator('[data-replay-camera-choice="camera:Desk"]');
    const mixRow=dlg.locator('[data-replay-camera-choice="program:Mix"]');
    const range=deskRow.locator('[data-replay-camera-range]');
    // The end of a clip is exclusive. The picker shows the last playable millisecond.
    const times=text=>Array.from(text.matchAll(/\d{1,2}:\d{2}:(\d{2}\.\d{3})/g),m=>m[1]);
    assert.deepEqual(times(await range.innerText()),['02.000','04.999'],'Desk range uses its own recorded start and end');
    assert.deepEqual(times(await mixRow.locator('[data-replay-camera-range]').innerText()),['04.000','07.999']);
    check(await dlg.locator('[data-replay-camera-choice]').count()===2,'Camera manager lists available saved roles');
    await button(deskRow,'Show Desk').press('Enter');await count(p,2);
    await button(deskRow,'Hide Desk').waitFor();
    check(await button(deskRow,'Hide Desk').evaluate(el=>document.activeElement===el),'Toggling a feed keeps keyboard focus on its row');
    await button(mixRow,'Show Main stream · Mix').click();await count(p,3);
    const mixId=await p.locator(panes).filter({has:p.locator('[data-replay-camera="program:Mix"]')}).getAttribute('data-replay-pane');
    await button(deskRow,'Hide Desk').press('Space');await count(p,2);
    check(await p.locator('[data-replay-pane="'+mixId+'"] [data-replay-camera="program:Mix"]').count()===1,
        'Hiding one camera leaves the other feed in its pane');
    await button(mixRow,'Hide Main stream · Mix').click();await count(p,1);
    await p.keyboard.press('Escape');await dlg.waitFor({state:'hidden'});
    await waitFor(()=>trigger.evaluate(el=>el===document.activeElement),'Camera dialog restores keyboard focus');
    check(await original.getAttribute('data-camera-menu-witness')==='retained','Non-camera pane keeps its DOM across Show and Hide');
    check(await p.locator('[data-replay-workspace]').getAttribute('data-at-ms')===at,'Showing saved feeds preserves the paused instant');
    check(indices===1 && mediaReads.length===0,'Camera picker and gap panes use the saved index without media requests');
    check(!JSON.stringify(await read(p)).includes('1.mp4'),'Camera layout preference omits file references');
}

// Enlarging the app header as well leaves less height than enlarging just
// Replay. The sensor value and its sampling time still belong together.
async function enlargedPhoneReading(page, value) {
    const shell = '.gs26-dashboard-shell';
    await large(page, shell, true, 2);
    try {
        await page.evaluate(() => new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done))));
        const result = await value.evaluate(el => {
            el.scrollIntoView({block: 'center', inline: 'nearest', behavior: 'instant'});
            const r = el.getBoundingClientRect();
            const view = el.closest('.gs26-r1-playback').getBoundingClientRect();
            const heading = document.querySelector('[data-replay-banner] .gs26-r1-heading');
            // A text line can extend beyond its box even when the scroll
            // height fits. Check the actual title at the clipped top edge.
            const name = heading.querySelector('.gs26-r1-title > strong');
            const range = document.createRange();
            range.selectNodeContents(name);
            const title = range.getBoundingClientRect();
            const clip = heading.getBoundingClientRect();
            return {
                titleFits: title.height > 0 && title.top >= clip.top - 1 && title.bottom <= clip.bottom + 1,
                headingFits: heading.scrollHeight <= heading.clientHeight + 1 && heading.scrollWidth <= heading.clientWidth + 1,
                readingFits: r.top >= view.top - 1 && r.bottom <= view.bottom + 1 &&
                    r.top >= -1 && r.bottom <= innerHeight + 1 && r.height > 0,
            };
        });
        assert.deepEqual(result, {titleFits: true, headingFits: true, readingFits: true}, 'The banner and full reading fit with the entire phone at 200%');
    } finally {
        await large(page, shell, false);
    }
}

// The archived diagram and the text-only pane both have to expose the value.
// The initial viewport can contain only the banner on small phones at 200%.
async function readingFrames(p,view){
    const scope='[data-replay-workspace]';
    const target=view==='overview'?'.gs26-recorded-art .pid-reading-value':'[data-replay-observations="sensors"] dd';
    for(const width of [1280,768,430,375,320]){
        receipt.width=width;
        await p.setViewportSize({width,height:heights[width]});
        const value=p.locator(target).filter({hasText:'17 cm'}).first();
        await value.waitFor();
        await capture(p,scope,'reading-'+view,receipt,out,async factor=>{
            await p.evaluate(()=>document.fonts.ready);
            await p.evaluate(()=>new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(done))));
            const report=await value.evaluate(el=>{
                const host=el.closest('.gs26-recorded-art');
                const heading=host?.querySelector('.pid-reading-label');
                const info=node=>{
                    if(!node)return null;
                    const r=node.getBoundingClientRect();
                    return {top:r.top,bottom:r.bottom,x:r.x,w:r.width,h:r.height,visible:node.clientHeight,scroll:node.scrollHeight};
                };
                const art=info(host),label=info(heading),text=info(el);
                return {art,label,text,entries:info(host?.nextElementSibling),pane:info(el.closest('[data-replay-pane]'))};
            });
            receipt.readings.push({view,width,factor,report});
            if(view==='overview'){
                const {art,label,text,entries}=report;
                const contains=rect=>rect.top>=art.top-1 && rect.bottom<=art.bottom+1
                    && rect.x>=art.x-1 && rect.x+rect.w<=art.x+art.w+1;
                const note='The full drawing precedes its text readings at '+width+' '+factor+'×';
                assert.ok(contains(label)&&contains(text)&&entries.top>=art.bottom-1,note+' '+JSON.stringify(report));
                receipt.checks.push(note);
            }
            await value.evaluate(el=>el.scrollIntoView({block:'center',inline:'nearest',behavior:'instant'}));
            const visible=await value.evaluate(el=>{
                const r=el.getBoundingClientRect();
                if(!(r.width>0&&r.height>0&&r.top>=-1&&r.bottom<=innerHeight+1&&r.left>=-1&&r.right<=innerWidth+1))return false;
                for(let parent=el.parentElement;parent;parent=parent.parentElement){
                    const bounds=parent.getBoundingClientRect(),css=getComputedStyle(parent);
                    if(css.overflowY!=='visible'&&(r.top<bounds.top-1||r.bottom>bounds.bottom+1))return false;
                    if(css.overflowX!=='visible'&&(r.left<bounds.left-1||r.right>bounds.right+1))return false;
                }
                return true;
            });
            check(visible,view+' reading is visible when scrolled into view at '+width+' '+factor+'×');
        });
        if (width === 320 && view === 'sensors') await enlargedPhoneReading(p, value);
    }
    receipt.width=1280;
    await p.setViewportSize({width:1280,height:800});
}

try{
    const primary=await openDesk(), p=primary.page;
    await readingFrames(p,'overview');
    await choose(p,'Single view');await count(p,1);
    let dlg=await dialog(p,'Choose view for pane 1','Choose view');
    await option(dlg,'View','Sensors');await button(dlg,'Use view').click();
    await dlg.waitFor({state:'detached'});
    await p.evaluate(()=>new Promise(done=>requestAnimationFrame(done)));
    await waitFor(()=>button(p,'Choose view for pane 1').evaluate(el=>el===document.activeElement),
        'Closing the view picker restores focus before seeking');
    await readingFrames(p,'sensors');
    const scrubber=p.locator('[data-r1-scrubber]');
    await scrubber.focus();
    const keyTarget=await p.evaluateHandle(()=>{
        const witness={scrubber:false};
        document.addEventListener('keydown',ev=>{
            witness.scrubber=ev.isTrusted&&ev.key==='End'&&ev.target.matches('[data-r1-scrubber]');
        },{once:true,capture:true});
        return witness;
    });
    await scrubber.press('End');
    check(await keyTarget.evaluate(witness=>witness.scrubber),'End was delivered to the shared scrubber');
    await keyTarget.dispose();
    const identity=p.locator('[data-replay-workspace]');
    await waitFor(async()=>Number(await identity.getAttribute('data-at-ms'))===first.end_ms,'Shared cursor at end');
    const cursorWitness=await identity.evaluateHandle((workspace,end)=>{
        const clock=workspace.querySelector('[data-r1-at-ms]');
        const scrubber=workspace.querySelector('[data-r1-scrubber]');
        const outside=new Set();
        const observe=rows=>{
            for(const row of rows)for(const value of [row.oldValue,row.target.getAttribute(row.attributeName)]){
                if(value!==end)outside.add(value);
            }
        };
        const observer=new MutationObserver(observe);
        observer.observe(workspace,{attributes:true,attributeFilter:['data-at-ms'],attributeOldValue:true});
        observer.observe(clock,{attributes:true,attributeFilter:['data-r1-at-ms'],attributeOldValue:true});
        return ()=>{
            observe(observer.takeRecords());
            observer.disconnect();
            return {outside:[...outside],mounted:workspace.isConnected&&clock.isConnected&&scrubber.isConnected,
                at:workspace.dataset.atMs,clock:clock.dataset.r1AtMs,scrubber:scrubber.value};
        };
    },String(first.end_ms));
    dlg=await dialog(p,'Edit layout','Edit layout');
    await button(dlg,'Top / bottom').click();
    await p.keyboard.press('Escape');await dlg.waitFor({state:'hidden'});
    await count(p,1);
    // PaneDialog waits for its DOM removal before returning focus.
    await waitFor(()=>button(p,'Edit layout').evaluate(el=>el===document.activeElement),
        'Cancel restores editor trigger focus');
    check(await button(p,'Edit layout').evaluate(el=>el===document.activeElement),'Cancel restores editor trigger focus');
    dlg=await dialog(p,'Edit layout','Edit layout');
    await button(dlg,'Left / right').click();
    await button(dlg,'Top / bottom').click();
    await dlg.getByLabel('Layout name',{exact:true}).fill(title);
    await textContrast(button(dlg,'Save layout'));
    await matched(p,'editor',modal);
    // Move focus as soon as the destination exists, before the next paint.
    // A delayed return to the opener must not steal the first divider key.
    await dlg.evaluate(dialog=>{
        const observer=new MutationObserver(()=>{
            if(dialog.isConnected)return;
            const next=document.querySelector('[data-replay-divider][aria-orientation="vertical"]');
            if(!next)return;
            observer.disconnect();
            next.focus();
        });
        observer.observe(document.body,{childList:true,subtree:true});
    });
    await button(dlg,'Save layout').click();
    await count(p,3);
    await p.evaluate(()=>new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(()=>resolve()))));
    check(await p.evaluate(()=>document.activeElement?.matches('[data-replay-divider][aria-orientation="vertical"]')),
        'Closing the editor respects a new focus choice before the return frame');
    const ids=()=>p.locator(panes).evaluateAll(rows=>rows.map(row=>row.dataset.replayPane));
    const original=await ids();
    await p.locator(panes).first().evaluate(el=>el.dataset.continuity='observed');
    const vertical=p.getByRole('separator',{name:'Left and right pane sizes'});
    const horizontal=p.getByRole('separator',{name:'Top and bottom pane sizes'});
    await waitFor(()=>p.locator(root).evaluate(el=>{
        const slot=el.parentElement;
        if(!slot.matches('.gs26-r1-content'))return false;
        const style=getComputedStyle(slot);
        const allocated=slot.clientHeight-parseFloat(style.paddingTop)-parseFloat(style.paddingBottom);
        const available=allocated-el.querySelector('.gs26-replay-layout-tools').getBoundingClientRect().height-
            parseFloat(getComputedStyle(el).rowGap);
        const drawn=el.querySelector('.gs26-replay-canvas').getBoundingClientRect().height;
        const separator=el.querySelector('[role=separator][aria-orientation=horizontal]');
        const atMinimum=separator&&separator.getAttribute('aria-valuemin')===separator.getAttribute('aria-valuemax');
        return Math.abs(drawn-available)<=2||(drawn>available&&atMinimum);
    }),'The desktop grid uses its allocated content slot or its minimum pane heights');
    const val=async handle=>Number(await handle.getAttribute('aria-valuenow'));
    const before=await val(vertical);
    await vertical.focus();await vertical.press('ArrowRight');
    await waitFor(async()=>await val(vertical)>before,'Vertical divider responds to Right');
    const beforeDrag=await val(vertical);
    await pointerDrag(p,vertical,'x',-70);
    await waitFor(async()=>await val(vertical)<beforeDrag,'Pointer updates a vertical divider');
    const beforeHeight=await val(horizontal);
    const minimum=Number(await horizontal.getAttribute('aria-valuemin'));
    const maximum=Number(await horizontal.getAttribute('aria-valuemax'));
    check(minimum<beforeHeight&&beforeHeight<maximum,
        `The desktop heading leaves room to resize both ways (${minimum} < ${beforeHeight} < ${maximum})`);
    await horizontal.focus();await horizontal.press('ArrowDown');
    await waitFor(async()=>await val(horizontal)>beforeHeight,'Horizontal divider responds to Down');
    await horizontal.press('Home');
    await waitFor(async()=>await val(horizontal)===Number(await horizontal.getAttribute('aria-valuemin')),'Keyboard minimum');
    check((await p.locator(panes).first().getAttribute('data-continuity'))==='observed','Same pane DOM survives resizing');
    check(Number(await identity.getAttribute('data-at-ms'))===first.end_ms,'Divider changes preserve the recorded instant');
    await matched(p,'nested-desktop',root);
    dlg=await dialog(p,'Edit layout','Edit layout');
    await button(dlg,'Remove pane').click();
    await button(dlg,'Cancel').click();await count(p,3);
    check(JSON.stringify(original)===JSON.stringify(await ids()),'Cancel restores all three original pane IDs');
    const device=await read(p);
    check(device.selection.Named===title && Object.keys(device.named).length===1,'Named layout resides in this device');
    check(!JSON.stringify(device).includes(first.id),'Preferences omit the recording identity');

    const touch=await p.context().newCDPSession(p);
    await touch.send('Emulation.setTouchEmulationEnabled',{enabled:true,maxTouchPoints:1});
    for(const width of [430,375,320]){
        receipt.width=width;
        await p.setViewportSize({width,height:heights[width]});
        await button(p,'Stack').click();await count(p,3);
        await matched(p,'stack',root);
        await button(p,'Swipe').click();await count(p,1);
        const pager=p.getByRole('navigation',{name:'Replay pages'});
        for(let i=0;i<2 && await button(pager,'Previous').isEnabled();i++)await button(pager,'Previous').click();
        await pager.getByText('Pane 1 of 3',{exact:true}).waitFor();
        check(await button(pager,'Previous').isDisabled(),'First page boundary at '+width);
        await button(pager,'Next').focus();await button(pager,'Next').press('Enter');
        await pager.getByText('Pane 2 of 3',{exact:true}).waitFor();
        // A horizontal gesture originating inside a pane stays with its view.
        const surface=p.locator(panes).first();
        await pointerDrag(p,surface,'x',-60);
        check((await pager.textContent()).includes('Pane 2 of 3'),'Content gesture stays on page at '+width);
        await pointerDrag(p,pager.locator('[role=status]'),'x',-60);
        await pager.getByText('Pane 3 of 3',{exact:true}).waitFor();
        check(await button(pager,'Next').isDisabled(),'Last page boundary at '+width);
        await pager.focus();await pager.press('ArrowLeft');
        await pager.getByText('Pane 2 of 3',{exact:true}).waitFor();
        await touchDrag(touch,surface,60);
        check((await pager.textContent()).includes('Pane 2 of 3'),'Touch inside a pane stays with its view at '+width);
        await touchDrag(touch,pager.locator('[role=status]'),-60);
        await pager.getByText('Pane 3 of 3',{exact:true}).waitFor();
        check(await button(pager,'Next').isDisabled(),'A touch swipe reaches the last page at '+width);
        await matched(p,'swipe',root);
        check(Number(await identity.getAttribute('data-at-ms'))===first.end_ms,'Phone paging preserves the cursor at '+width);
    }
    await touch.send('Emulation.setTouchEmulationEnabled',{enabled:false});await touch.detach();
    const witness=await cursorWitness.evaluate(finish=>finish());
    await cursorWitness.dispose();
    const expected=String(first.end_ms);
    assert.deepEqual(witness,{outside:[],mounted:true,at:expected,clock:expected,scrubber:expected},
        'Workspace, displayed clock and scrubber stay on the selected instant across layout edits');
    receipt.checks.push('No transient cursor change across pane edits, gestures and orientation');
    const layoutBeforeReload=await read(p);
    check(layoutBeforeReload.layout.selected===Number(original[2]),'Last visible pane ID persisted before reload');
    await p.reload();await p.locator('#gs26-sidebar-navigation').waitFor({state:'attached'});
    await primary.tab('Replay');
    const picker=p.locator('[data-replay-picker]');
    await picker.waitFor();
    check(await p.locator(panes).count()===0,'Reload keeps recording identity out of device preferences');
    await picker.locator('[data-replay-pick="'+first.id+'"]').click();
    await p.locator('[data-replay-workspace][data-recording="'+first.id+'"]').locator(panes).first().waitFor();
    check(Number(await identity.getAttribute('data-at-ms'))===first.start_ms,'Reopening the recording starts at its recorded beginning');
    await p.getByText('Pane 3 of 3',{exact:true}).waitFor();
    check((await p.locator(panes).first().getAttribute('data-replay-pane'))===original[2],'Last pane restored after reload');
    await p.setViewportSize({width:1280,height:800});receipt.width=1280;
    await count(p,3);
    check(JSON.stringify((await read(p)).layout)===JSON.stringify(layoutBeforeReload.layout),'Desktop restores saved split fractions after rotation');

    const other=(await openDesk()).page;
    const otherDialog=await dialog(other,'Choose layout','Choose layout');
    check(await otherDialog.getByRole('option',{name:title,exact:true}).count()===0,'Independent device does not inherit the saved layout');
    check((await read(other))===null,'First use makes no preference write');
    await button(otherDialog,'Cancel').click();
    await choose(other,'Cameras + graphs');
    await other.getByText('Saved video needs data and stream access.',{exact:true}).waitFor();
    check(await button(other,'Choose view for pane 1').isVisible(),'Unavailable saved camera retains a replacement picker');

    check(await other.getByRole('button',{name:/^Cameras \(\d+\)$/}).count()===0,'A recording with no available camera has no camera menu');
    await cameraMenu();
    assert.ok(receipt.frames.every(frame=>frame.ok),'Every captured state passes both measured text scales and geometry checks');
} catch(error) {
    const peer=opened.at(-1);
    if(peer)receipt.failure={page:await failurePage(peer.page).catch(()=>null),contextReads:peer.contextReads,socketEvents:peer.socketEvents};
    throw error;
} finally {
    try {for(const peer of opened)await peer.close();}
    finally {await browser.close();await fs.writeFile(path.join(out,'layout-checks.json'),JSON.stringify(receipt,null,2));}
}
console.log('PASS: '+receipt.checks.length+' layout assertions; '+receipt.frames.length+' measured frames.');
