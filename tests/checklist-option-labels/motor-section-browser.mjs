// Local compiled app and a synthetic station. Only two named, explicitly armed edits can be acknowledged.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import {launch, navigate} from './fixture.mjs';
import {auditText} from '../lib/text-audit.mjs';
import {effects, fieldNames, fileHash, fileId, grainId, labels, openMotorCase, readerReason, refusal} from './motor-section-fixture.mjs';

const args=process.argv.slice(2);
assert(args.every(a=>['--current','--before','--quick'].includes(a)));
assert.equal(args.filter(a=>a==='--current'||a==='--before').length,1);
const before=args.includes('--before'), quick=args.includes('--quick');
const {GS_UI_REVISION:revision,GS_UI_BUNDLE:bundle,GS_UI_ARTIFACTS:out}=process.env;
assert(/^[a-f0-9]{40}$/.test(revision) && bundle && out);
if (before) assert.equal(revision,'b5899c4bc3042787aa182e23dd15b6da595f5de4');
for (const name of ['complete','revision']) {
    assert.equal((await fs.readFile(path.join(path.dirname(path.resolve(bundle)),name),'utf8')).trim(),revision);
}
await fs.mkdir(out,{recursive:true});
assert.deepEqual(await fs.readdir(out),[]);
const browser=await launch();
const reports=[],frames=[];
const section='[data-station-section="motor"]';
const list='nav[aria-label="Ground Station settings sections"]';
const group='[data-station-select-group]';
const panel='[data-station-file-details]';
const row=id=>'[data-station-select-id="'+id+'"]';
const question=id=>'[data-setting-confirm="'+id+'"]';

function resize(root,scale) {
    const nodes=[root,...root.querySelectorAll('*')];
    for (const el of nodes) {
        if (!el.hasAttribute('data-motor-font')) continue;
        if (el.dataset.motorFont) el.style.setProperty('font-size',el.dataset.motorFont,el.dataset.motorPriority);
        else el.style.removeProperty('font-size');
        delete el.dataset.motorFont;delete el.dataset.motorPriority;
    }
    if (scale===1) return;
    const sizes=nodes.map(el=>parseFloat(getComputedStyle(el).fontSize));
    nodes.forEach((el,i)=>{
        el.dataset.motorFont=el.style.getPropertyValue('font-size');
        el.dataset.motorPriority=el.style.getPropertyPriority('font-size');
        el.style.setProperty('font-size',sizes[i]*scale+'px','important');
    });
}

// Settings uses an overlay; the shared text audit intentionally skips some dialog descendants.
function bounds(root) {
    const problems=new Set(), painted=[];
    const area=root.getBoundingClientRect(), walker=document.createTreeWalker(root,NodeFilter.SHOW_TEXT);
    for (let node=walker.nextNode();node;node=walker.nextNode()) {
        const el=node.parentElement;
        if (el.closest('svg,option,script,style')||!el.checkVisibility({opacityProperty:true,visibilityProperty:true})) continue;
        for (const word of node.textContent.matchAll(/\S+/g)) {
            const range=document.createRange();
            range.setStart(node,word.index);range.setEnd(node,word.index+word[0].length);
            const rects=[...range.getClientRects()].filter(r=>r.width && r.height);
            if (new Set(rects.map(r=>Math.round(r.top))).size>1) problems.add('split word');
            const owner=el.closest('button,a,dt,dd,p,h2,h3,summary,[data-station-select-id]')??el;
            const box=owner.getBoundingClientRect();
            for (const r of rects) {
                if (r.left<Math.max(0,box.left,area.left)-1 || r.right>Math.min(innerWidth,box.right,area.right)+1)
                    problems.add('text clipped horizontally');
                if (owner.tagName==='BUTTON' && (r.top<box.top-1 || r.bottom>box.bottom+1))
                    problems.add('button text clipped vertically');
                for (const prev of painted) {
                    if (prev.owner===owner || prev.owner.contains(owner) || owner.contains(prev.owner)) continue;
                    if (Math.min(r.right,prev.r.right)-Math.max(r.left,prev.r.left)>2 &&
                        Math.min(r.bottom,prev.r.bottom)-Math.max(r.top,prev.r.top)>2) problems.add('overlapping labels');
                }
                painted.push({owner,r});
            }
        }
    }
    return {problems:[...problems],words:painted.length,pageFits:area.left>=-1&&area.right<=innerWidth+1&&
        document.documentElement.scrollWidth<=innerWidth+1};
}

function choiceStyle(field) {
    const head=field.querySelector('.gs26-info-heading');
    const label=head.querySelector('.gs-form-label').getBoundingClientRect();
    const info=head.querySelector('button')?.getBoundingClientRect();
    const controls=[...field.querySelectorAll('button[aria-pressed],select')];
    const enabled=controls.map(el=>{
        const css=getComputedStyle(el);
        let opacity=1;
        for (let ancestor=el;ancestor&&field.contains(ancestor);ancestor=ancestor.parentElement)
            opacity*=parseFloat(getComputedStyle(ancestor).opacity);
        return {enabled:!el.disabled,opacity,cursor:css.cursor,pointer:css.pointerEvents};
    });
    const aligned=Boolean(info && info.left>=label.right-1 && info.top<label.bottom &&
        label.top<info.bottom && info.height<=Math.max(28,label.height)+4 && Math.abs(info.width-info.height)<=3);
    return {aligned,enabled};
}

async function capture(page,selector,state,report,focus) {
    const root=page.locator(selector);
    await root.waitFor();
    const sizes=quick?(report.theme==='light'?[[430,932,1]]:[[320,800,2]]):
        [[430,932],[320,800],[375,812],[768,1024],[1280,800]].flatMap(([w,h])=>[[w,h,1],[w,h,2]]);
    for (const [width,height,scale] of sizes) {
        await page.setViewportSize({width,height});
        await root.evaluate(resize,1);
        const normal=await root.evaluate(el=>parseFloat(getComputedStyle(el).fontSize));
        await root.evaluate(resize,scale);
        await (focus??root).evaluate(el=>el.scrollIntoView({block:'start',inline:'nearest'}));
        await page.evaluate(()=>new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve))));
        const geometry=await root.evaluate(bounds);
        const text=await page.evaluate(auditText,{root:selector});
        const font=await root.evaluate(el=>parseFloat(getComputedStyle(el).fontSize));
        const styles=[];
        if (state==='motor-section') for (const id of [fileId,grainId]) {
            styles.push(await page.locator(row(id)).evaluate(choiceStyle));
        }
        const file=[state,report.theme,width,scale+'x'].join('-')+'.png';
        await page.screenshot({path:path.join(out,file),animations:'disabled'});
        const fit=geometry.pageFits&&geometry.words>0&&!geometry.problems.length&&!text.error&&!text.overlaps.length&&
            Math.abs(font-normal*scale)<0.2 && styles.every(s=>s.aligned && s.enabled.length &&
                s.enabled.every(e=>e.enabled&&e.opacity>=0.95&&e.cursor!=='not-allowed'&&e.pointer!=='none'));
        frames.push({file,state,theme:report.theme,width,height,scale,font,normal,geometry,text,styles,fit});
    }
    await root.evaluate(resize,1);
    await page.setViewportSize({width:1280,height:800});
}

async function stationList(page) {
    await navigate(page,'Settings');
    await page.getByRole('navigation',{name:'Settings scope'}).getByRole('button',{name:'Ground Station',exact:true}).click();
    await page.locator(list).waitFor();
}
async function enterMotor(page) {
    await page.locator(section).click();
    await page.locator(row(grainId)).waitFor();
    assert.equal(await page.locator(row(fileId)).count(),1);
    assert.equal(await page.locator(row(grainId)).count(),1);
}
async function checkChoices(page,editor) {
    const file=page.locator(row(fileId)),grain=page.locator(row(grainId));
    assert.doesNotMatch(await page.locator(group).innerText(),/\bNot set\b|\b\d+ options?\b|\bView only\b/i);
    if (editor) {
        const select=file.getByRole('combobox',{name:fieldNames[fileId],exact:true});
        const options=await select.locator('option').allInnerTexts();
        assert.deepEqual(options.map(o=>o.replace(/\s*\(Default\)$/i,'')),labels[fileId]);
        assert.equal(await select.inputValue(),'desk-index.txt','Current file is supplied by setup, despite null saved values');
        assert.equal(await grain.locator('button[aria-pressed]').count(),2);
        const current=grain.locator('button[aria-pressed=true]');
        assert.match(await current.innerText(),/^Star\s*Default$/);
        assert(await current.isEnabled() && await select.isEnabled());
    } else {
        assert.equal(await file.locator('select,button[aria-pressed]').count(),0);
        assert.equal(await grain.locator('select,button[aria-pressed]').count(),0);
        assert.match(await file.innerText(),/Desk index/);
        assert.match(await grain.innerText(),/Star/);
    }
}

async function dialogFor(page,id,role) {
    const field=page.locator(row(id));
    if (id===fileId) await field.getByRole('combobox',{name:fieldNames[id],exact:true}).selectOption('shelf-index.txt');
    else await field.getByRole('button',{name:labels[id][1],exact:true}).click();
    const dialog=page.locator(question(id));
    await dialog.waitFor();
    assert.equal(await dialog.getByRole('heading').innerText(),'Change '+fieldNames[id]+'?');
    const from=await dialog.locator('[data-setting-from]').innerText();
    const to=await dialog.locator('[data-setting-to]').innerText();
    assert.equal(from,labels[id][0]);assert.equal(to,labels[id][1]);
    const affects=await dialog.locator('[data-setting-affects]').innerText();
    if (role==='editor') assert(affects.includes(effects[id]),'Keep supplied station effect wording');
    for (const context of [/Predicted/i,/burn report/i,/live prediction/i,/reruns/i,/Simulator/i]) assert.match(affects,context);
    await page.waitForFunction(()=>document.activeElement?.hasAttribute('data-setting-cancel'));
    return {dialog,from,to,affects};
}

async function edits(desk,report,pictures) {
    const {page,history}=desk;
    for (const id of [fileId,grainId]) {
        const preceding=history.length;
        let review=await dialogFor(page,id,report.role);
        report.dialogs.push({id,from:review.from,to:review.to,affects:review.affects,cancelFocused:true});
        if (pictures) await capture(page,question(id),id===fileId?'confirm-file':'confirm-grain',report);
        assert.equal(history.length,preceding);
        await review.dialog.getByRole('button',{name:'Cancel',exact:true}).click();
        await review.dialog.waitFor({state:'detached'});
        assert.equal(history.length,preceding,'Cancel cannot save or log a setting');
        if (report.role!=='admin') continue;
        review=await dialogFor(page,id,report.role);
        desk.arm(id,review.from,review.to);
        await review.dialog.getByTestId('setting-confirm-button').click();
        await page.waitForFunction(({id,fileId})=>{
            const field=document.querySelector('[data-station-select-id="'+id+'"]');
            return id===fileId ? field?.querySelector('select:enabled')?.value==='shelf-index.txt' :
                field?.querySelector('button[aria-pressed=true]')?.textContent.trim()==='Lined';
        },{id,fileId});
        const end=Date.now()+6000;
        while (history.length<preceding+2 && Date.now()<end) await page.waitForTimeout(30);
        assert.deepEqual(history.slice(preceding).map(x=>[x.method,x.setting]),[['PUT',id],['POST',id]]);
    }
}

async function run(theme,role) {
    const report={theme,role,dialogs:[]};reports.push(report);
    const desk=await openMotorCase(browser,theme,role);
    try {
        const {page}=desk;
        await stationList(page);
        if (before) {
            await page.locator('[data-station-section="mission"]').waitFor();
            assert.equal(await page.locator(section).count(),0,'Unmodified baseline has no Motor destination');
            await capture(page,list,'motor-list',report);
            await page.locator('.gs26-settings-dialog').getByRole('button',{name:'Close',exact:true}).click();
            await navigate(page,'Checklists');
            const main=page.getByRole('main',{name:'Shared checklists'});
            await main.getByRole('button',{name:'Read only',exact:true}).click();
            await main.getByRole('button',{name:'Desk inventory',exact:true}).click();
            const old='[data-checklist-file-details]';
            await page.locator(old).getByRole('button',{name:'Refresh',exact:true}).waitFor();
            assert.equal(await page.locator(old+' dd').count(),4);
            await capture(page,old,'old-file-details',report);
        } else {
            const entry=page.locator(section);
            await entry.waitFor();
            assert.equal(await entry.getAttribute('aria-label'),'Motor');
            assert.equal(await entry.locator('small').innerText(),'Motor file, grain, FlightForge version');
            assert(await entry.locator('svg').isVisible());
            if (role==='admin') {
                await capture(page,list,'motor-list',report,entry);
                await page.locator('[data-station-section="mission"]').click();
                await page.getByRole('button',{name:'Back to all Ground Station settings'}).waitFor();
                assert.equal(await page.locator(row(fileId)+','+row(grainId)+','+panel).count(),0);
                await page.getByRole('button',{name:'Back to all Ground Station settings'}).click();
            }
            await enterMotor(page);
            const details=page.locator(panel);
            await details.waitFor();
            assert.equal((await details.innerText()).split('FlightForge v1.4.0 (a1b2c3d4)').length,2);
            if (role==='refused') {
                assert.equal(await details.locator('[data-file-refusal]').innerText(),refusal);
                assert.equal(await details.locator('dt').count(),1);
                const offered=page.locator(row(grainId));
                assert.equal(await offered.locator('.gs26-choice-default').count(),1);
                assert.equal(await offered.locator('[aria-pressed=true]').count(),0,
                    'A file default is not an active choice when setup was refused');
                assert.equal(await details.getByRole('button',{name:'Motor prediction',exact:true}).count(),0,
                    'The Motor page must not link back to itself');
                assert(await details.evaluate(el=>el.parentElement.lastElementChild===el),
                    'File details follow the choices even when the station refuses the prediction');
                await capture(page,panel,'refusal',report);
            } else if (role==='no-alternatives') {
                const file=page.locator(row(fileId)),grain=page.locator(row(grainId));
                assert.match(await file.innerText(),/desk-index\.txt/);
                assert.match(await grain.innerText(),/Star/);
                assert.match(await page.locator(group).innerText(),/No alternatives available\./);
                assert.equal(await page.locator(group).locator('select,button[aria-pressed]').count(),0);
            } else {
                const editor=role!=='reader';
                await checkChoices(page,editor);
                if (editor) {
                    if (role==='admin') {
                        assert.equal(await details.locator('[data-file-short-hash]').innerText(),fileHash.slice(0,12));
                        await capture(page,group,'motor-section',report,page.locator(row(fileId)));
                        await details.getByRole('button',{name:'Copy full hash'}).click();
                        assert.equal(await page.evaluate(()=>window.__notebookClipboard),fileHash);
                    }
                    if (role==='editor') {
                        const offered=page.locator(row(fileId)).getByRole('combobox').locator('option:checked');
                        assert.match(await offered.innerText(),/Desk index\s*\(Default\)/);
                    }
                    await edits(desk,report,role==='admin');
                } else {
                    await page.getByText(readerReason,{exact:true}).waitFor();
                    assert.equal(await page.getByText(readerReason,{exact:true}).count(),1);
                    await capture(page,group,'read-only',report,page.getByText(readerReason,{exact:true}));
                }
            }
            assert(desk.reads.catalogue>0 && desk.reads.catalogue===desk.reads.authenticatedCatalogue,
                'Every catalogue GET used the signed-in synthetic session');
            assert(desk.reads.grants>0 && desk.reads.session>0);
            if (role==='admin') assert(desk.reads.actionsInhibited>0,'The synthetic inhibited Actions policy was read');
        }
        assert.equal(desk.history.length,!before&&role==='admin'?4:0);
        report.pass=true;
    } catch (error) {
        report.pass=false;report.error=error.message.split('\n').slice(0,3).join(' ');
    } finally {
        report.traffic=desk.stats();
        try {await desk.close();} catch(error) {report.pass=false;report.isolation=error.message.split('\n')[0];}
    }
}

try {
    for (const theme of ['light','dark']) {
        if (before) await run(theme,'refused');
        else {
            for (const role of ['admin','refused','reader']) await run(theme,role);
            if (theme==='light') for (const role of ['editor','no-alternatives']) await run(theme,role);
        }
    }
} finally {
    const version=browser.version();
    await browser.close();
    const expectedFrames=(before?2:6)*(quick?2:20);
    const pass=frames.length===expectedFrames && reports.every(r=>r.pass) && (before||frames.every(f=>f.fit));
    await fs.writeFile(path.join(out,'motor-section.json'),JSON.stringify({
        mode:before?'before':'current',revision,browser:version,quick,pass,expectedFrames,reports,frames
    },null,2)+'\n',{flag:'wx'});
    console.log(JSON.stringify({pass,expectedFrames,actualFrames:frames.length,
        errors:reports.filter(r=>!r.pass).map(r=>({role:r.role,theme:r.theme,error:r.error,isolation:r.isolation})),
        fitFailures:frames.filter(f=>!f.fit).map(f=>f.file)}));
    if (!pass) process.exitCode=1;
}
