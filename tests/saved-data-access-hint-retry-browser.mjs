// A field-only revocation survives one failed session GET and a normal, unchanged-session poll.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import {isDeepStrictEqual} from 'node:util';
import {openDeletion,recording} from './fixtures/saved-data-desk.mjs';

const {chromium}=await import(process.env.PLAYWRIGHT_MODULE||'playwright');
const bundle=path.resolve(process.env.GS_UI_BUNDLE);
const output=path.resolve(process.env.GS_UI_ARTIFACTS);
const browser=await chromium.launch({headless:true,executablePath:process.env.CHROME_BINARY});
const origin='http://127.0.0.1:43718';
const session=origin+'/api/auth/session';
const access=origin+'/api/station/settings/access';
const ids=['cap-a','cap-b'];
const frames=page=>page.evaluate(()=>new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(done))));
const cases=[];

async function sample(theme){
    const d=await openDeletion(browser,bundle,theme,{admin:false,grant:true});
    const {page,log}=d;
    const result={theme,checks:{},session:[],access:[]};
    cases.push(result);
    const check=(name,condition)=>{result.checks[name]=Boolean(condition);};
    const started=performance.now();
    const now=()=>Math.round(performance.now()-started);
    const requestLabels=new WeakMap();
    let phase='setup',hintSent=false;
    const sessionResponse=label=>page.waitForResponse(r=>requestLabels.get(r.request())===label,{timeout:15000});
    const accessParsers=[];
    const onResponse=r=>{
        if(!hintSent||r.url()!==access||r.request().method()!=='GET')return;
        const event={ms:now(),status:r.status(),denied:false};
        result.access.push(event);
        accessParsers.push((async()=>{
            if(r.status()===200){
                const doc=await r.json();
                const rows=doc.settings.filter(s=>s.id==='delete_saved_data'&&s.section==='flight');
                event.denied=rows.length===1&&rows[0].editable===false;
            }
        })().catch(()=>{event.unreadable=true;}));
    };
    try{
        await d.tab('data-export');
        const store=page.locator('.gs26-recording-store');
        const section=await store.elementHandle();
        const row=id=>store.locator('[data-delete-pick="'+id+'"]');
        for(const id of ids)await row(id).check();
        d.preview(ids.map(recording));
        await store.locator('[data-delete-selected]').click();
        const review=page.locator('[data-delete-review]');
        for(const id of ids)await review.locator('[data-delete-plan="'+id+'"]').waitFor();
        const originalReview=await review.elementHandle();
        check('two selected recordings in one open preview',await row(ids[0]).isChecked()&&await row(ids[1]).isChecked()
              && await review.getByRole('dialog').count()===1);
        d.verify();

        // Synchronize just after a real poll, without changing the browser clock.
        // Fallback serves the existing synthetic account on both successful GETs.
        phase='anchor';
        const anchorReply=sessionResponse('anchor');
        anchorReply.catch(()=>{});
        await page.route(session,async route=>{
            const request=route.request();
            const label=phase;
            requestLabels.set(request,label);
            const event={label,ms:now(),method:request.method()};
            result.session.push(event);
            if(request.method()!=='GET')return route.fulfill({status:405,json:{}});
            if(label==='hint'){
                phase='recovery';
                return route.fulfill({status:503,json:{reason:'Temporary synthetic session read failure.'}});
            }
            if(label==='anchor')phase='waiting-for-hint';
            if(label==='recovery')phase='finished';
            return route.fallback();
        });
        const anchor=await anchorReply;
        assert.equal(anchor.status(),200,'A normal read must establish the public session');
        const originalSession=await anchor.json();
        const socketCount=log.socketOpened,ticks=log.ticks;
        const failed=sessionResponse('hint');
        // Install the recovery observer before injecting the failure, so an immediate
        // extra retry is captured and distinguished from the five-second ordinary poll.
        const recovered=sessionResponse('recovery');
        // Observe both promises immediately in case a setup failure interrupts collection.
        recovered.catch(()=>{});failed.catch(()=>{});
        page.on('response',onResponse);
        d.revoke();
        hintSent=true;
        phase='hint';
        result.hintAt=now();
        d.sessionChanged();
        const failure=await failed;
        assert.equal(await failure.finished(),null);
        result.failedStatus=failure.status();
        await frames(page);
        result.reviewAfter503=await review.count();
        const recovery=await recovered;
        assert.equal(await recovery.finished(),null);
        result.recoveryStatus=recovery.status();
        const publicSession=await recovery.json();
        check('ordinary poll returns the same public session',recovery.status()===200&&isDeepStrictEqual(originalSession,publicSession));

        // Old code can leave both controls and dialog mounted. End before the next
        // poll and retain all three product observations even for that red case.
        const deadline=performance.now()+2000;
        while(performance.now()<deadline){
            if(result.access.some(e=>e.denied)&&await review.count()===0&&await store.locator('[data-delete-kind]').count()===0)break;
            await frames(page);
        }
        page.off('response',onResponse);
        await Promise.all(accessParsers);
        const [first,hinted,ordinary]=result.session;
        check('exactly one hinted failure and one ordinary recovery',
              result.session.length===3&&first.label==='anchor'&&hinted.label==='hint'&&ordinary.label==='recovery'
              &&result.session.every(e=>e.method==='GET')&&failure.status()===503&&recovery.status()===200
              &&hinted.ms>=result.hintAt&&hinted.ms-first.ms<3500&&ordinary.ms-first.ms>=4000);
        check('denied saved-data field reread',result.access.some(e=>e.denied)&&!result.access.some(e=>e.unreadable));
        check('old bulk review withdrawn',await review.count()===0&&await originalReview.evaluate(n=>!n.isConnected));
        check('recording selection controls withdrawn',await store.locator('[data-delete-kind]').count()===0);
        check('same recording page',await section.evaluate(n=>n.isConnected&&n===document.querySelector('.gs26-recording-store')));
        check('socket stayed live',socketCount===1&&log.socketOpened===1&&log.socketClosed===0&&log.ticks>ticks);
        check('only the original two-item preview',d.calls.length===1&&d.calls[0].path==='/api/data/delete/preview'
              &&isDeepStrictEqual(d.calls[0].items.map(x=>[x.kind,x.id]).sort(),ids.map(id=>['recording',id])));
    }catch(error){result.error=error.message;}
    finally{
        page.off('response',onResponse);
        result.traffic=Object.fromEntries(['foreign','writes','socketWrites','errors'].map(key=>[key,log[key].length]));
        try{await d.finish();}catch(error){result.isolationError=error.message;}
    }
}
try{
    for(const theme of ['light','dark'])await sample(theme);
}finally{
    await browser.close();
    await fs.mkdir(output,{recursive:true});
    await fs.writeFile(path.join(output,'hint-retry.json'),JSON.stringify(cases,null,2)+'\n');
}
const failures=cases.flatMap(c=>[...(c.error?[c.theme+' setup: '+c.error]:[]),...(c.isolationError?[c.theme+' isolation: '+c.isolationError]:[]),
    ...Object.entries(c.checks).filter(([,ok])=>!ok).map(([name])=>c.theme+' '+name)]);
assert.equal(cases.length,2);
assert.deepEqual(failures,[]);
