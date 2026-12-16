// The read-only station serves invented names. Changing a draft never starts a job.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import { reader } from './fixtures/simulator-archive/reader.mjs';
import { large } from './lib/phone-width.mjs';
import { controlOverflow } from './lib/control-overflow.mjs';
import { paintedText } from './lib/painted-control-text.mjs';
import { auditText } from './lib/text-audit.mjs';

const { chromium } = await import(process.env.PLAYWRIGHT_MODULE || 'playwright');
const bundle = path.resolve(process.env.GS_UI_BUNDLE);
const out = process.env.GS_UI_ARTIFACTS;
const root = '[data-simulator-page]';
const form = '[data-sim-run-form]';
const model = '[data-sim-field="motor_model"]';
const fill = '[data-sim-field="fill_by"]';
const cases = [], failures = [], isolation=[];
const catalog = {
    run: { allowed: false, reason: 'Reading room only.', station_mode: 'normal', data_source: 'archive' },
    engines: [{ id: 'flight', label: 'Reading room', available: true }],
    motor_models: [
        { id: 'a', label: 'Table curve: weekly library survey', description: 'An invented reading room example.', default: true },
        { id: 'b', label: 'Desk curve, weekday sample' },
        { id: 'c', label: 'Daily curve (CSV)' },
    ],
    presets: ['East','West','Central','West reading room with the late weekday opening hours'].map((name,i)=>({name,id:'p'+i})),
};

// Check the visual/keyboard choice shape without submitting anything. Collect
// semantic defects alongside geometry so an old select does not abort the matrix.
async function choices(field, expected, tag, identities, selected) {
    const result=await field.evaluate(el=>{
        const visible=node=>node.checkVisibility({checkOpacity:true,checkVisibilityCSS:true}) &&
            node.getBoundingClientRect().width>2 && node.getBoundingClientRect().height>2;
        const select=el.matches('select')?el:el.querySelector('select');
        const chips=[...el.querySelectorAll('button,[role="button"]')].filter(visible);
        const face=select?.parentElement?.querySelector(':scope > .gs26-sim-caption,:scope > .gs26-readout-caption');
        const activeSelect=select && (visible(select) || (face && visible(face))) &&
            select.getAttribute('aria-hidden')!=='true' && (select.tabIndex>=0 || select.matches(':disabled'));
        return {group:el.getAttribute('role')==='group' || el.tagName==='FIELDSET',
            named:!!(el.getAttribute('aria-label') || el.getAttribute('aria-labelledby') || el.querySelector('legend')),
            select:!!activeSelect,options:activeSelect?[...select.options].map(o=>({id:o.value,caption:o.label})):[],
            chips:chips.map(c=>({id:c.value??c.dataset.value,caption:c.innerText.trim(),pressed:c.getAttribute('aria-pressed'),
                tab:c.tabIndex,disabled:c.matches(':disabled,[aria-disabled=true]')}))};
    });
    const defects=[];
    if(expected.length<=3) {
        if(!result.group || !result.named || result.select || result.chips.length!==expected.length ||
            result.chips.some(c=>!['true','false'].includes(c.pressed) || (!c.disabled && c.tab<0)) ||
            result.chips.filter(c=>c.pressed==='true').length!==(selected==='' ? 0 : 1))defects.push('small set needs named toggle chips');
        if(selected!==undefined) {
            const pressed=result.chips.filter(c=>c.pressed==='true').map(c=>c.id);
            if(selected==='') {
                if(pressed.length || result.chips.some(c=>!c.disabled))defects.push('A read-only model with no station default must stay unselected');
            } else if(pressed.length!==1 || pressed[0]!==selected)defects.push('The selected model must be the station default');
        }
    } else if(!result.select || result.chips.length)defects.push('larger set needs an accessible select');
    const items=result.select?result.options:result.chips;
    for(const value of expected)if(!items.some(item=>item.id===value))defects.push('missing choice '+value);
    if(identities) {
        // Match distinctive words from these invented labels. Help below the
        // control may carry the longer prose; a shared "Other" loses identity.
        for(const [value,word] of Object.entries(identities)) {
            const item=items.find(i=>i.id===value);
            if(!item || !word.test(item.caption))defects.push('catalogue identity lost for '+value);
        }
    }
    if(defects.length)failures.push({tag,defects,result});
}
async function selectLocal(field,id) {
    const node = field.first();
    const select=node.locator('select').or(node.and(field.page().locator('select')));
    if(await select.count() && !(await node.locator('button[aria-pressed]:visible').count())) await select.selectOption(id);
    else await node.locator('button[value="'+id+'"]').click();
}
async function readLocal(field) {
    return field.evaluate(el=>el.querySelector('button[aria-pressed=true]')?.value ??
        (el.tagName==='SELECT'?el:el.querySelector('select'))?.value);
}
async function snap(page,selector,tag) {
    if (out) await page.locator(selector).first().screenshot({path:path.join(out,tag+'.png'),animations:'disabled'});
}

const browser = await chromium.launch({executablePath:process.env.CHROME_BINARY,headless:true});
try {
    if(out)await fs.mkdir(out,{recursive:true});
    for (const theme of ['light','dark']) {
        const fixture = await reader(browser,bundle,theme);
        const {page} = fixture;
        const loads=[],historyChanges=[],unsupported=[];
        await page.exposeFunction('recordUnsupportedInteraction',(type,element)=>unsupported.push({type,element}));
        await page.addInitScript(()=>{
            function allow(event) {
                const el=event.target;
                if(!(el instanceof Element))return false;
                if(event.type==='submit')return false;
                if(event.type==='click' && (el.closest('a[data-desktop-page][aria-label="Simulator"]') ||
                    (!event.isTrusted && innerWidth>900 && el.matches('.gs26-navigation-backdrop'))))return true;
                const control=el.closest('button,select');
                if(!control || control.matches(':disabled,[aria-disabled=true]'))return false;
                if(control.matches('select[data-sim-preset]'))return true;
                const field=control.closest('[data-sim-field]');
                return !!field && ['motor_model','fill_by'].includes(field.dataset.simField) &&
                    (control.matches('select') || control.matches('button[aria-pressed]'));
            }
            for(const type of ['click','input','change','submit'])document.addEventListener(type,event=>{
                if(allow(event))return;
                event.preventDefault();
                event.stopImmediatePropagation();
                void window.recordUnsupportedInteraction(type,event.target?.localName);
            },true);
        });
        page.on('request',req=>{
            if(req.isNavigationRequest() && req.resourceType()==='document' && req.frame()===page.mainFrame()) {
                const u=new URL(req.url());loads.push([u.origin,u.pathname,u.searchParams.get('fixture')]);
            }
        });
        page.on('framenavigated',frame=>{
            if(frame===page.mainFrame()) {
                const u=new URL(frame.url());historyChanges.push([u.origin,u.pathname,u.searchParams.get('fixture')]);
            }
        });
        let count=3;
        const extended={id:'d',label:'Harbour catalogue'};
        try {
            for (const state of ['loading','denied']) {
                await fixture.visit(state);
                await page.locator('[data-sim-runs="'+(state==='loading'?'loading':'unavailable')+'"]').waitFor();
                if (await page.locator(root+' > header [data-sim-label]').count()) failures.push({theme,state,issue:'header badge'});
            }
            // The plan panel reads a different catalogue from the simulator run form.
            // One read-only fixture has a non-first default, the other deliberately omits it.
            await page.route('**/api/flight_plans',route=>route.request().method()==='GET'
                ? route.fulfill({json:{plans:[],defaults:count===3?{motor_model:'scaling'}:{},limits:{}}})
                : route.fallback());
            await page.route('**/api/sim/catalog',route=>route.request().method()==='GET'
                ? route.fulfill({json:{...catalog,motor_models:count===4?[...catalog.motor_models,extended]:catalog.motor_models}}) : route.fallback());
            for(count of [3,4]) {
                await fixture.visit('list-data');
                await page.locator(form).waitFor();
                await page.locator('[data-sim-row]').first().waitFor();
                const rows = page.locator('[data-sim-row]');
                assert.equal(await rows.count(),2);
                for (const row of await rows.all()) assert.match(await row.locator('[data-sim-label]').innerText(),/SIMULATION/i);
                assert.equal(await page.locator(root+' > header h2').innerText(),'Simulator');
                assert.equal(await page.locator(form+' h3').first().innerText(),'Run a simulation');
                for (const selector of [root+' > header',form])
                    if (await page.locator(selector+' [data-sim-label]').count()) failures.push({theme,selector,issue:'redundant badge'});
                const motor = page.locator(model), mode = page.locator(fill);
                const tag=theme+'-'+count+'models';
                const ids=count===4?['a','b','c','d']:['a','b','c'];
                await choices(motor,ids,tag+' model',Object.fromEntries(ids.map((id,i)=>[id,[/table|weekly/i,/desk|weekday/i,/daily|csv/i,/harbour/i][i]])));
                await choices(mode,['target','fill'],tag+' fill');
                const plan=page.locator('[data-flight-sim]');
                for(const [field,values] of Object.entries({kind:['flight','burn'],motor_model:['physics','scaling'],
                    fill_mode:['fill','target'],weather_source:['planner','manual','cached']})) {
                    const selected=field==='motor_model' ? (count===3?'scaling':'') : undefined;
                    await choices(plan.locator('[data-field="'+field+'"]'),values,tag+' flight '+field,undefined,selected);
                }
                assert.equal(await readLocal(motor),'a');
                assert.equal(await readLocal(mode),'target');
                await selectLocal(motor,'b');
                await selectLocal(mode,'fill');
                assert.equal(await readLocal(motor),'b');
                assert.equal(await readLocal(mode),'fill');
                await selectLocal(motor,'a');
                await selectLocal(mode,'target');
                const preset = page.locator('[data-sim-preset]');
                await choices(preset,['p0','p1','p2','p3'],tag+' preset');
                await preset.selectOption('p3');
                assert.equal(await preset.inputValue(),'p3');
                for (const [width,height] of [[320,800],[375,812],[430,932],[768,1024],[1280,900]]) {
                    await page.setViewportSize({width,height});
                    for (const scale of [1,2]) {
                        const tag = theme+'-'+count+'models-'+width+'-'+scale+'x';
                        if (scale===2) await large(page,'body',true,2);
                        const pane=page.locator('[data-workspace-pane="primary"][data-workspace-tab="simulator"]');
                        assert.equal(await pane.count(),1);
                        await page.keyboard.press('Shift');
                        const fit=await pane.evaluate(controlOverflow);
                        const painted=await pane.evaluate(paintedText);
                        const controls=fit.controls,focused=painted.samples;
                        assert(controls.length && focused.length && painted.paintedFragments,'Expected real visible controls and focus');
                        failures.push(...[...fit.failures,...painted.failures].map(issue=>({tag,...issue})));
                        const audit = await page.evaluate(auditText,{root:form});
                        if (audit.error || audit.walls.length || audit.overlaps.length) failures.push({tag,issue:'form text',audit});
                        const overflow = await page.locator(root).evaluate(el=>el.scrollWidth-el.clientWidth);
                        if (overflow>1) failures.push({tag,issue:'page overflow',overflow});
                        cases.push({tag,controls,focused,overflow,audit});
                        const focusedField=motor.locator('button[aria-pressed=true],select').or(page.locator(model+':is(select)')).first();
                        await focusedField.focus();
                        await snap(page,root+' > header','heading-'+tag);
                        await snap(page,form,'form-'+tag);
                        await snap(page,'[data-flight-sim]','flight-'+tag);
                        await snap(page,'[data-sim-runs=""]','saved-'+tag);
                        if (scale===2) await large(page,'body',false);
                    }
                }
            }
        } finally { await fixture.close(); }
        for (const list of [fixture.mutations,fixture.foreign,fixture.errors,fixture.unhandled,unsupported]) assert.deepEqual(list,[]);
        assert.deepEqual(loads,['loading','denied','list-data','list-data'].map(name=>['http://catalog.invalid','/dashboard',name]));
        const fixtures=new Set([null,'loading','denied','list-data']);
        assert(historyChanges.every(([origin,pathname,name])=>origin==='http://catalog.invalid' && pathname==='/dashboard' && fixtures.has(name)),
            'Document history stayed on the synthetic dashboard route');
        isolation.push({theme,loads,historyChanges,unsupported,writes:fixture.mutations.length,foreign:fixture.foreign.length,errors:fixture.errors.length,
            unhandled:fixture.unhandled.length});
    }
} finally {
    await browser.close();
    if (out) await fs.writeFile(path.join(out,'checks.json'), JSON.stringify({cases,failures,isolation},null,2));
}
console.log(cases.length+' layouts, '+cases.reduce((n,c)=>n+c.controls.length,0)+' controls, '+failures.length+' findings');
const expected=['light','dark'].flatMap(t=>[3,4].flatMap(n=>[320,375,430,768,1280].flatMap(w=>[1,2].map(s=>t+'-'+n+'models-'+w+'-'+s+'x'))));
assert.deepEqual(cases.map(c=>c.tag).sort(),expected.sort());
assert.equal(failures.length,0,JSON.stringify(failures.slice(0,5)));
