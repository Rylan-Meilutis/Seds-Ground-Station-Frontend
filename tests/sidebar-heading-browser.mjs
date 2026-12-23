// Check complete sidebar page names on the real toolbar: a viewer's, and an operator's with ABORT.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import {large} from './lib/phone-width.mjs';
import {openReports,responses} from './fixtures/report-layout/desk.mjs';

const titles = [
    ['simulator','Simulator'],
    ['notifications','Notifications'],
    ['detailed','Archive inventory and reading room details'],
];

function measure(title, {expected, operator}) {
    const row = title.closest('.gs26-header-row');
    const bounds = title.getBoundingClientRect();
    const rowBounds = row.getBoundingClientRect();
    const visible = e => e.checkVisibility() && e.getBoundingClientRect().width>0;
    const buttons = [...row.querySelectorAll('button,summary')].filter(visible);
    const errors = [];
    const safety = [...row.querySelectorAll('[data-safety-control]')].filter(visible);
    if (!operator && safety.length) errors.push('Unexpected toolbar for a viewer');
    if (operator && !safety.length) errors.push('Missing ABORT on the operator toolbar');
    for (const control of safety) {
        const r = control.getBoundingClientRect();
        if (r.left < -.5 || r.right > innerWidth + .5 || r.top < rowBounds.top - .5) errors.push('ABORT outside the toolbar');
    }
    if (title.textContent.trim()!==expected || !visible(title)) errors.push('Missing page title');
    const nodes = document.createTreeWalker(title,NodeFilter.SHOW_TEXT);
    const status = row.closest('.gs26-dashboard-shell').querySelector('.gs26-header-secondary');
    const statusTop = status.getBoundingClientRect().top;
    for (let n=nodes.nextNode(); n; n=nodes.nextNode()) {
        for (const word of n.textContent.matchAll(/\S+/gu)) {
            const range = document.createRange();
            range.setStart(n,word.index);
            range.setEnd(n,word.index+word[0].length);
            const boxes = [...range.getClientRects()].filter(r=>r.width && r.height);
            if (!boxes.length || boxes.some(r=>Math.abs(r.top-boxes[0].top)>1)) errors.push('Split or missing word: '+word[0]);
            for (const r of boxes) {
                if (r.left<bounds.left-1 || r.right>bounds.right+1 || r.left<0 || r.right>innerWidth+.5) errors.push('Clipped word: '+word[0]);
                if (r.top<rowBounds.top-.5 || r.bottom>statusTop+.5) errors.push('Word outside toolbar: '+word[0]);
                if (buttons.some(b=>{const p=b.getBoundingClientRect();return r.left<p.right && r.right>p.left && r.top<p.bottom && r.bottom>p.top;})) errors.push('Word overlaps a control: '+word[0]);
            }
        }
    }
    const neighbors = buttons.map(b=>{
        const {x,y,width,height}=b.getBoundingClientRect();
        return {name:b.getAttribute('aria-label')||b.textContent.trim(),x,y,width,height};
    });
    const names = neighbors.map(button => button.name);
    if (!names.includes('Show navigation sidebar') || !names.includes('Tools')) {
        errors.push('Missing navigation or Tools button');
    }
    return {
        text: title.textContent.trim(), fontPx: parseFloat(getComputedStyle(title).fontSize),
        titleBounds: bounds.toJSON(), statusTop, neighbors, errors: [...new Set(errors)],
    };
}

async function checkSidebarHeadings() {
    const {chromium}=await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
    const out=process.env.GS_UI_ARTIFACTS;
    const bundle=path.resolve(process.env.GS_UI_BUNDLE || 'target/dx/groundstation_frontend/debug/web/public');
    const referenceFile=process.env.GS_UI_TITLE_REFERENCE;
    const reference=referenceFile ? JSON.parse(await fs.readFile(referenceFile,'utf8')).records : [];
    const layout=responses['/api/layout'];
    const session=responses['/api/auth/session'];
    const operatorSession={...session,body:{...session.body,username:'Example operator',roles:['admin']}};
    const stationLayout={...layout.body,main_tabs:['state',...titles.map(([id])=>id)],
        branding:{...layout.body.branding,tab_labels:{detailed:titles[2][1]}}};
    const browser=await chromium.launch({headless:true,executablePath:process.env.CHROME_BINARY});
    const records=[], failures=[];
    try {
        if(out)await fs.mkdir(out,{recursive:true});
        for(const operator of [false,true])for(const theme of ['light','dark']) {
            const extra=operator?{'/api/auth/session':operatorSession}:{};
            const {page,log,close}=await openReports(browser,bundle,theme,{responses:{'/api/layout':{...layout,body:stationLayout},...extra}});
            try {
                for(const [id,expected] of titles) {
                    await page.setViewportSize({width:1280,height:800});
                    await page.getByRole('navigation',{name:'Mission navigation'}).getByRole('link',{name:expected,exact:true}).click();
                    await page.locator('[data-workspace-pane="primary"][data-workspace-tab="'+id+'"]').waitFor({state:'attached'});
                    const shell=page.locator('.gs26-dashboard-shell[data-navigation="sidebar"]');
                    const title=shell.locator('.gs26-header-title > .gs26-desktop-tab-title');
                    await title.filter({hasText:expected}).waitFor();
                    await page.evaluate(()=>document.fonts.ready);
                    for(const [width,height] of [[320,568],[375,667],[430,932],[500,900]]) {
                        await page.setViewportSize({width,height});
                        let normal;
                        for(const scale of [1,2]) {
                            if(scale===2)await large(page,'body',true,2);
                            try {
                                const name=(operator?'operator-':'')+[theme,id,width,scale].join('-');
                                const observation=await title.evaluate(measure,{expected,operator});
                                if(scale===1)normal=observation.fontPx;
                                else assert.equal(observation.fontPx,normal*2,'Heading font must double');
                                if(referenceFile) {
                                    const old=reference.find(r=>r.name===name);
                                    assert(old,'Missing matched original toolbar');
                                    if(JSON.stringify(observation.neighbors)!==JSON.stringify(old.neighbors))observation.errors.push('Neighboring controls changed bounds');
                                }
                                records.push({name,...observation});
                                if(observation.errors.length)failures.push({name,errors:observation.errors});
                                if(out)await page.screenshot({path:path.join(out,name+'.png'),animations:'disabled'});
                            } finally {if(scale===2)await large(page,'body',false);}
                        }
                    }
                }
            } finally {
                await close();assert.deepEqual([log.writes,log.foreign,log.socketWrites,log.errors],[[],[],[],[]]);
            }
        }
        assert.equal(records.length,96);
        assert.deepEqual(failures,[],'Every page name must fit and clear its neighbors');
    } finally {
        await browser.close();
        if(out)await fs.writeFile(path.join(out,'sidebar-headings.json'),JSON.stringify({records,failures},null,2)+'\n');
    }
}
await checkSidebarHeadings();
