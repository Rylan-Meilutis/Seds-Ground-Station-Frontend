// Compare the same synthetic station documents against the sealed old and current apps.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import {launch, navigate} from './fixture.mjs';
import {auditText} from '../lib/text-audit.mjs';
import {decoys, digest, fieldId, fileLabel, grainLabel, headline, openFileCase, optionLabels, refusal} from './refusal-fixture.mjs';

const args = process.argv.slice(2);
assert(args.every(a => ['--before','--current','--quick'].includes(a)));
assert.equal(args.filter(a => a === '--before' || a === '--current').length, 1);
const before = args.includes('--before'), quick = args.includes('--quick');
const {GS_UI_REVISION:revision, GS_UI_BUNDLE:bundle, GS_UI_ARTIFACTS:out} = process.env;
assert(/^[a-f0-9]{40}$/.test(revision) && bundle && out);
if (before) assert.equal(revision, 'b5899c4bc3042787aa182e23dd15b6da595f5de4');
for (const file of ['revision','complete']) {
    assert.equal((await fs.readFile(path.join(path.dirname(path.resolve(bundle)),file),'utf8')).trim(),revision);
}
await fs.mkdir(out,{recursive:true});
assert.deepEqual(await fs.readdir(out),[]);

const main = 'main[aria-label="Shared checklists"]';
const oldPanel = '[data-checklist-file-details]';
const settingsPanel = '[data-station-file-details]';
const choice = '[data-station-select-id="'+fieldId+'"]';
const reasonHook = '[data-file-refusal]', linkHook = '[data-file-settings-link]';
const reports = [], frames = [];
const sizes = [[430,932],[320,800],[375,812],[768,1024],[1280,800]];
const browser = await launch();

function check(report, name, pass) {
    report.checks.push({name, pass:Boolean(pass)});
}

// Recompute the real computed font sizes at each responsive width, like the existing option audit.
function scaleText(root, scale) {
    const nodes = [root,...root.querySelectorAll('*')];
    for (const el of nodes) {
        if (!el.hasAttribute('data-file-fit-original')) continue;
        const size = el.dataset.fileFitOriginal;
        if (size) el.style.setProperty('font-size',size,el.dataset.fileFitPriority);
        else el.style.removeProperty('font-size');
        delete el.dataset.fileFitOriginal;
        delete el.dataset.fileFitPriority;
    }
    if (scale === 1) return;
    const sizes = nodes.map(el => parseFloat(getComputedStyle(el).fontSize));
    nodes.forEach((el,i) => {
        el.dataset.fileFitOriginal = el.style.getPropertyValue('font-size');
        el.dataset.fileFitPriority = el.style.getPropertyPriority('font-size');
        el.style.setProperty('font-size', (sizes[i]*scale)+'px','important');
    });
}

function measure(root) {
    const bounds = root.getBoundingClientRect(), problems = new Set();
    const walker = document.createTreeWalker(root,NodeFilter.SHOW_TEXT);
    const visible = element => element.checkVisibility({opacityProperty:true,visibilityProperty:true});
    const painted = [];
    let words = 0;
    for (let node=walker.nextNode(); node; node=walker.nextNode()) {
        const el = node.parentElement;
        if (!visible(el) || el.closest('svg,option,script,style,[aria-hidden=true]')) continue;
        for (const match of node.textContent.matchAll(/\S+/g)) {
            const range = document.createRange();
            range.setStart(node,match.index);
            range.setEnd(node,match.index+match[0].length);
            const rects = [...range.getClientRects()].filter(r => r.width && r.height);
            if (!rects.length) continue;
            words++;
            if (new Set(rects.map(r => Math.round(r.top))).size > 1) problems.add('split word');
            for (const rect of rects) {
                const owner = el.closest('button,a,dt,dd,p,h3,summary') ?? el;
                for (const prior of painted) {
                    if (owner===prior.owner || owner.contains(prior.owner) || prior.owner.contains(owner)) continue;
                    const overlapX=Math.min(rect.right,prior.rect.right)-Math.max(rect.left,prior.rect.left);
                    const overlapY=Math.min(rect.bottom,prior.rect.bottom)-Math.max(rect.top,prior.rect.top);
                    if (overlapX>2 && overlapY>2) problems.add('adjacent labels overlap');
                }
                painted.push({owner,rect});
                const container = el.closest('button,a,dd,dt')?.getBoundingClientRect() ?? bounds;
                if (rect.left < Math.max(0,bounds.left,container.left)-1 ||
                    rect.right > Math.min(innerWidth,bounds.right,container.right)+1) problems.add('text outside its row');
                if (el.closest('button') && (rect.top < container.top-1 || rect.bottom > container.bottom+1))
                    problems.add('caption outside its button');
            }
        }
    }
    const pageFits = document.documentElement.scrollWidth <= innerWidth+1 && bounds.left >= -1 && bounds.right <= innerWidth+1;
    return {words, pageFits, problems:[...problems], font:parseFloat(getComputedStyle(root).fontSize)};
}

async function pictures(page, selector, state, report, focus, beforeFrame) {
    const root = page.locator(selector);
    await root.waitFor();
    const dimensions = quick ? (report.theme === 'light' ? [[430,932]] : [[320,800]]) : sizes;
    for (const [width,height] of dimensions) {
        await page.setViewportSize({width,height});
        await root.evaluate(scaleText,1);
        const normalFont = await root.evaluate(el => parseFloat(getComputedStyle(el).fontSize));
        for (const scale of (quick ? [report.theme === 'light' ? 1 : 2] : [1,2])) {
            await root.evaluate(scaleText,scale);
            if (beforeFrame) await beforeFrame();
            else await (focus ?? root).evaluate(el => el.scrollIntoView({block:'start', inline:'nearest'}));
            await page.evaluate(() => new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done))));
            const geometry = await root.evaluate(measure);
            const text = await page.evaluate(auditText,{root:selector});
            const file = [state,report.theme,width,scale+'x'].join('-')+'.png';
            await page.screenshot({path:path.join(out,file),animations:'disabled'});
            // The station's required, verbatim refusal may occupy more than three complete lines.
            // Other long prose still fails the shared audit. The word bounds above apply to every line.
            const unexpectedWalls=text.walls.filter(wall=> !wall.endsWith('"'+refusal+'"'));
            const fits = geometry.words>0 && geometry.pageFits && geometry.problems.length===0 &&
                !text.error && !unexpectedWalls.length && !text.overlaps.length && Math.abs(geometry.font-normalFont*scale)<0.2;
            frames.push({file,state,theme:report.theme,width,height,scale,normalFont,geometry,text,fits});
            check(report,'layout/'+file,fits);
        }
    }
    await root.evaluate(scaleText,1);
    await page.setViewportSize({width:1280,height:800});
}

async function openSettings(page) {
    await navigate(page,'Settings');
    await page.getByRole('navigation',{name:'Settings scope'}).getByRole('button',{name:'Ground Station',exact:true}).click();
    // The unmodified app puts these controls inside Fill & launch.
    await page.locator(before ? '[data-station-section="mission"]' : '[data-station-section="motor"]').click();
}

async function openChecklist(page) {
    await navigate(page,'Checklists');
    const list = page.locator(main);
    await list.getByRole('button',{name:'Read only',exact:true}).click();
    await list.getByRole('button',{name:'Desk inventory',exact:true}).click();
    await list.getByRole('heading',{name:'Desk inventory',exact:true}).waitFor();
}

async function rowsAndNotice(panel, kind, report) {
    const configured = kind.startsWith('configured');
    const refused = kind.startsWith('refused-') || kind === 'configured-refused';
    const mismatch = kind.startsWith('different-');
    const terms = await panel.locator('dt').allInnerTexts();
    const rows = await panel.locator('dt').evaluateAll(terms =>
        terms.map(dt => [dt.innerText.trim(),dt.nextElementSibling?.innerText.trim() ?? '']));
    report.terms = terms;
    const visible = await panel.innerText();
    const model = rows.find(([label]) => label==='Motor model')?.[1];
    let expectedModel = headline;
    if (mismatch) expectedModel = 'FlightForge v1.4.0';
    if (kind==='unsafe-build-labels') expectedModel = 'FlightForge';
    if (kind==='provider-only') expectedModel = 'FlightForge v1.4.0 (example-preview, a1b2c3d4)';
    check(report,'provider label and compatible version',model===expectedModel);
    check(report,'no internal diagnostics',!decoys.some(token => visible.includes(token)));
    check(report,'no absent-value placeholders',!rows.some(([,value]) => !value || /Not provided|Not set|^—$/.test(value)));
    check(report,'no Station note popover',!(await panel.getByText('Station note',{exact:true}).count()));
    const notice = panel.locator(reasonHook), action = panel.locator(linkHook);
    if (refused) {
        check(report,'station refusal visible verbatim', await notice.isVisible() && (await notice.innerText()).trim()===refusal);
        check(report,'visible setting destination',await action.isVisible() && (await action.innerText()).trim()==='Motor prediction');
        check(report,'reason precedes data rows',await panel.evaluate((el,hook) => {
            const reason=el.querySelector(hook), first=el.querySelector('dt');
            return reason && (!first || (reason.compareDocumentPosition(first)&Node.DOCUMENT_POSITION_FOLLOWING)!==0);
        },reasonHook));
    } else if (kind==='configured' || kind==='provider-only') {
        check(report,'no spurious refusal or setting action', await notice.count()===0 && await action.count()===0);
    }
    if (configured) {
        for (const [term,value] of [['Grain',grainLabel],['Grain source','Station setting'],['Motor file',fileLabel]]) {
            check(report,'retained '+term,rows.some(([t,v])=>t===term && v===value));
        }
        check(report,'short valid file version',visible.includes(digest.slice(0,12)) && !visible.includes(digest));
        check(report,'full digest available on request',await panel.getByRole('button',{name:'Copy full hash',exact:true}).isVisible());
    } else {
        check(report,'only supplied model row',terms.length===1 && terms[0]==='Motor model');
        check(report,'no hash controls',await panel.getByRole('button',{name:'Copy full hash',exact:true}).count()===0);
    }
    // The actual old UI is recorded as a control. Missing candidate hooks alone must not make a baseline "pass".
    if (before && kind.startsWith('refused-')) {
        assert.equal(rows.filter(([,v])=>v==='Not provided').length,4);
        assert.equal(await panel.getByText('Station note',{exact:true}).count(),1);
        assert(!visible.includes(refusal));
    }
}

async function destination(page, kind, report) {
    const field = page.locator(choice), button = page.locator(settingsPanel).locator(linkHook);
    const originalURL = page.url(), settingsLocation = new URL(originalURL);
    if (before) await openSettings(page);
    await field.waitFor();
    const enabled = kind === 'refused-editor';
    const choices = field.locator('button[aria-pressed],select');
    check(report,'field grant respected',enabled ?
        await choices.count()===2 && (await choices.allInnerTexts()).join('|')===optionLabels.join('|') &&
            await choices.evaluateAll(nodes=>nodes.every(n=>!n.disabled && n.getAttribute('aria-pressed')==='false')) :
        await choices.count()===0 && (await field.innerText()).includes('No selection'));
    const navigateToField = before ? undefined : async () => {
        // Re-focus through the actual control at every size; screenshot scrolling cannot satisfy this check.
        if (enabled) await button.click();
        else {
            await button.focus();
            await button.press('Enter');
        }
        await page.waitForFunction(selector => {
            const field = document.querySelector(selector), active = document.activeElement;
            if (!field || !field.contains(active)) return false;
            const r=active.getBoundingClientRect();
            const x=Math.min(innerWidth-1,Math.max(0,r.left+r.width/2));
            const y=(Math.max(0,r.top)+Math.min(innerHeight,r.bottom))/2;
            const hit=document.elementFromPoint(x,y);
            return r.right>0 && r.left<innerWidth && r.bottom>0 && r.top<innerHeight && field.contains(hit);
        },choice);
        assert.equal(page.url(),originalURL);
        assert.equal(page.context().pages().length,1);
    };
    check(report,'same dashboard origin',new URL(page.url()).origin===settingsLocation.origin);
    await pictures(page,choice,kind+'-destination',report,field,navigateToField);
    check(report,'in-page setting focus',!before && await field.evaluate(el=>el.contains(document.activeElement)));
}

async function scenario(theme,kind) {
    const report = {theme,kind,checks:[]};
    reports.push(report);
    const {desk,reads} = await openFileCase(browser,theme,kind);
    try {
        const page=desk.page;
        const oldOrChecklist=before || kind==='refused-reader';
        if (oldOrChecklist) {
            await openChecklist(page);
            if (before) {
                await page.locator(oldPanel).getByRole('button',{name:'Refresh',exact:true}).waitFor();
                if (kind==='refused-reader') check(report,'checklist has summary only',await page.locator(oldPanel).count()===0);
            } else {
                const summary=page.locator('[data-checklist-file-summary]');
                const link=summary.getByRole('link',{name:'View file details',exact:true});
                await link.waitFor();
                check(report,'checklist has summary only',await page.locator(main).locator(oldPanel+','+settingsPanel).count()===0);
                if (!quick) await pictures(page,'[data-checklist-file-summary]','refused-reader-checklist',report);
                await link.click();
            }
        } else await openSettings(page);

        const selector=before ? oldPanel : settingsPanel, panel=page.locator(selector);
        await panel.waitFor();
        if (!before) await page.getByRole('heading',{name:'Motor',level:2,exact:true}).waitFor();
        if (!before) await page.waitForFunction(selector => {
            const section=document.querySelector(selector);
            return section && section.innerText.trim()!=='File details' && !section.innerText.includes('Loading file details');
        },selector);
        if (kind.startsWith('refused-') || kind.startsWith('configured') || kind==='provider-only') {
            await pictures(page,selector,kind,report);
        }
        await rowsAndNotice(panel,kind,report);
        if (before && kind==='refused-reader' && !quick) await pictures(page,oldPanel,'refused-reader-checklist',report);
        if (kind.startsWith('refused-')) await destination(page,kind,report);
        const pageText=await page.locator('body').innerText();
        check(report,'safe visible page text',![...decoys,'?key=synthetic-example-only'].some(token=>pageText.includes(token)));
        assert(reads.catalogue>0,'The station catalogue was read');
        if (!before) {
            assert(reads.simulator>0,'The station simulator metadata was read');
            assert(reads.access>0,'The station setting grant was read');
        }
    } catch (error) {
        report.error=error.message.split('\n').slice(0,3).join(' ');
    } finally {
        report.reads=reads;
        report.traffic=desk.traffic();
        try { assert.equal(desk.puts.length,0); await desk.close(); }
        catch(error) { report.isolationError=error.message.split('\n')[0]; }
    }
}

try {
    for (const theme of ['light','dark']) {
        for (const kind of (quick ? ['refused-reader'] :
            ['refused-reader','refused-editor','provider-only','configured','configured-refused'])) {
            await scenario(theme,kind);
        }
    }
    if (!quick && !before) for (const kind of ['different-provider','different-version','unsafe-build-labels']) await scenario('light',kind);
} finally {
    const version=browser.version();
    await browser.close();
    const failures=reports.flatMap(r=>r.checks.filter(c=>!c.pass).map(c=>[r.theme,r.kind,c.name]));
    const broken=reports.filter(r=>r.error || r.isolationError);
    const expectedFrames=quick ? 4 : 160;
    const pass=broken.length===0 && frames.length===expectedFrames && (before ? failures.length>0 : failures.length===0);
    await fs.writeFile(path.join(out,'refusal.json'),JSON.stringify({
        revision,mode:before?'before':'current',quick,browser:version,pass,expectedFrames,reports,frames,failures
    },null,2)+'\n',{flag:'wx'});
    console.log(JSON.stringify({mode:before?'before':'current',pass,frames:frames.length,expectedFrames,
        failedContractChecks:failures.length,broken:broken.map(({theme,kind,error,isolationError})=>({theme,kind,error,isolationError}))}));
    if (!pass) process.exitCode=1;
}
