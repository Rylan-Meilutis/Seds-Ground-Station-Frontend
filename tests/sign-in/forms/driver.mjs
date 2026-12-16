// Import and call runFormChecks with a fresh governed browser and sealed assets in memory.
import {createStation,newStationCounts,origin} from './station.mjs';

const shell='.gs26-dashboard-shell',rail='#gs26-sidebar-navigation';
const wait=ms=>new Promise(resolve=>setTimeout(resolve,ms));
async function until(test,ms=10000){
    const end=Date.now()+ms;
    while(Date.now()<end){if(await test())return true;await wait(60);}
    return false;
}
function link(panel,name){
    return panel.getByRole('link',{name,exact:true}).or(panel.getByRole('button',{name,exact:true})).first();
}
function accountEntry(desk){
    const panel=desk.page.locator(rail);
    return link(panel, /^Account$/i);
}
function viewInput(page){return page.getByRole('textbox',{name:'Filter streams',exact:true});}
function allowedView(page){return page.locator('[data-workspace-pane="primary"][data-workspace-tab="raw-streams"]');}
function grantedLink(page){return page.locator(rail+' a[aria-label="Voice Chat"]');}

async function openAccount(desk,signed){
    const {page}=desk,panel=page.locator(rail);
    const entry=signed?accountEntry(desk):link(panel,/^Sign in$/i);
    if(await entry.isVisible()){await entry.click();return true;}
    // The old checkout has no account entry. Use its actual Settings UI to reach
    // the same form, while keeping the missing expected entry a separate failure.
    await link(panel,'Settings').click();
    const account=page.getByTestId('account-settings');
    if(!await account.isVisible()){
        const client=page.getByRole('navigation',{name:'Settings scope'}).getByRole('button',{name:'Client',exact:true});
        if(await client.isVisible())await client.click();
        await page.locator('[data-settings-tab="account"]').click();
    }
    if(!signed)await account.getByRole('button',{name:/^sign in$/i}).click();
    return false;
}
async function backToView(page){
    if(!await page.locator(shell).isVisible())return false;
    const dialog=page.getByRole('dialog').filter({has:page.getByTestId('account-settings')});
    const close=dialog.getByRole('button',{name:/^close$/i});
    if(await close.isVisible())await close.click();
    if(!await viewInput(page).isVisible()){
        const raw=link(page.locator(rail),'Raw streams');
        if(!await raw.isVisible())return false;
        await raw.click();
    }
    return await until(()=>viewInput(page).isVisible(),2000);
}

async function exercise(name,browser,assets,checks,cases){
    let desk,stage='setup';
    const counts=newStationCounts();
    function expect(id,condition){checks.push({id:name+'/'+id,passed:Boolean(condition)});}
    function requireSetup(valid,id){if(!valid){stage=id;throw Error();}}
    try{
        desk=await createStation(browser,assets,counts);
        const {page}=desk;
        stage='guest-view';
        await page.goto(origin+'/dashboard');
        await viewInput(page).waitFor();
        const oldShell=await page.locator(shell).elementHandle();
        const stillMounted=()=>page.evaluate(el=>el.isConnected,oldShell).catch(()=>false);
        const filter='sample display filter';
        await viewInput(page).fill(filter);
        expect('guest-can-browse',await allowedView(page).isVisible());
        expect('guest-has-no-voice-grant',await grantedLink(page).count()===0);
        expect('web-change-station-before',await link(page,/^change station$/i).count()===0);

        stage='login-form';
        expect('guest-sidebar-sign-in',await openAccount(desk,false));
        const form=page.locator('form').filter({has:page.getByLabel('Password',{exact:true})});
        await form.getByLabel('Username',{exact:true}).fill(desk.form.username);
        await form.getByLabel('Password',{exact:true}).fill(desk.form.password);
        expect('opening-form-kept-shell',await stillMounted());
        desk.armLogin();
        await form.getByRole('button',{name:/^sign in$/i}).click();
        requireSetup(await until(()=>counts.login===1),'login-response');
        requireSetup(await until(async()=>await page.locator(shell).isVisible()&&await form.count()===0),'post-login-view');
        expect('verified-one-local-login',counts.challenge===1&&counts.login===1);
        expect('signed-in-sidebar-account',await accountEntry(desk).isVisible());
        expect('new-grant-visible',await until(async()=>await grantedLink(page).count()===1,2200));
        expect('signed-in-shell-retained',await stillMounted());
        const reached=await backToView(page);
        expect('signed-in-can-return-to-read-only-view',reached);
        expect('guest-read-only-filter-retained',reached&&await viewInput(page).inputValue()===filter);
        requireSetup(reached,'authenticated-read-only-view');

        if(name==='expiry'){
            stage='expiry';
            const expiredFrom=await page.locator(shell).elementHandle();
            await viewInput(page).focus();
            const focused=await viewInput(page).elementHandle(),before=counts.guestReads;
            desk.expire();
            requireSetup(await until(()=>counts.expired401>0&&counts.guestReads>before,16000),'anonymous-session-after-expiry');
            await until(()=>grantedLink(page).count().then(n=>n===0),2300);
            expect('expiry-read-in-current-context',await page.evaluate(el=>el.isConnected,expiredFrom));
            expect('expiry-notice',await page.getByText(/signed out\s*[—–-]\s*sign in again/i).isVisible());
            expect('expiry-read-only-view',await allowedView(page).isVisible());
            expect('expiry-preserved-focus',await page.evaluate(el=>el.isConnected&&document.activeElement===el,focused));
            expect('expiry-revoked-voice',await grantedLink(page).count()===0);
            expect('expiry-has-sign-in-entry',await link(page.locator(rail),/^sign in$/i).isVisible());
            expect('expiry-no-login-gate',await page.getByRole('heading',{name:/sign in required/i}).count()===0);
            expect('expiry-no-logout-post',counts.logout===0);
        }else{
            stage='account-sign-out';
            expect('sidebar-account-opens',await openAccount(desk,true));
            const out=page.getByRole('button',{name:/^sign out$/i}).last();
            await out.waitFor();
            if(name==='late-read'){
                stage='hold-authorized-read';
                desk.holdSession();
                requireSetup(await until(()=>counts.held===1,16000),'in-flight-authorized-read');
            }
            desk.armLogout();await out.click();
            requireSetup(await until(()=>counts.logout===1),'logout-response');
            // A removed native-only control is a separate browser observation.
            expect('explicit-logout-post',counts.logout===1);
            await until(()=>grantedLink(page).count().then(n=>n===0),2000);
            if(name==='late-read'){
                stage='deliver-stale-read';
                // Observe only reappearance of a formerly allowed link. Never
                // capture DOM text, account identifiers, forms or request bodies.
                const startGuest=await grantedLink(page).count()===0;
                expect('guest-before-late-response',startGuest);
                const observed=await page.evaluateHandle(()=>{
                    const selector='#gs26-sidebar-navigation a[aria-label="Voice Chat"]';
                    const result={resurrected:false};const observer=new MutationObserver(mutations=>{
                        if(document.querySelector(selector))result.resurrected=true;
                        for(const mutation of mutations)for(const node of mutation.addedNodes){
                            if(node.nodeType===1&&(node.matches('a[aria-label="Voice Chat"]')||node.querySelector('a[aria-label="Voice Chat"]')))result.resurrected=true;
                        }
                    });observer.observe(document.documentElement,{subtree:true,childList:true,attributes:true,attributeFilter:['aria-label']});
                    return {result,observer};
                });
                desk.release();
                requireSetup(await until(()=>counts.delivered+counts.cancelled===1),'stale-response-completion');
                expect('stale-response-actually-delivered',counts.delivered===1);
                await wait(1000);
                const resurrected=await page.evaluate(({result,observer})=>{observer.disconnect();return result.resurrected;},observed);
                expect('stale-snapshot-did-not-restore-grant',startGuest&&!resurrected&&await grantedLink(page).count()===0);
                expect('stale-snapshot-did-not-restore-account',!await accountEntry(desk).isVisible());
                expect('late-response-allows-browsing',await page.locator(shell).isVisible());
            }else{
                await wait(350);
            }
            expect('logout-browsable',await page.locator(shell).isVisible());
            expect('logout-keeps-original-shell',await stillMounted());
            expect('logout-revoked-voice',await grantedLink(page).count()===0);
            expect('logout-offers-sign-in',await link(page.locator(rail),/^sign in$/i).isVisible());
            expect('logout-no-expiry-notice',!await page.getByText(/signed out\s*[—–-]\s*sign in again/i).isVisible());
            const returned=await backToView(page);
            expect('logout-read-only-view',returned&&await allowedView(page).isVisible());
        }
        expect('web-change-station-after',await link(page,/^change station$/i).count()===0);
    }catch{
        // Playwright call errors can include a typed argument. Keep only the
        // fixed stage name. No console, screenshots, traces or HAR are attached.
        expect('incomplete-'+stage,false);
    }finally{
        if(desk){
            desk.release();
            try{await desk.close();}catch{expect('clean-context-close',false);}
            const c=desk.counts;
            expect('only-expected-auth-posts',c.badAuth===0&&c.otherMutations===0);
            expect('isolated-origin-and-socket',c.foreignRequests===0&&c.otherSockets===0&&c.socketWrites===0);
            expect('no-browser-exceptions',c.pageErrors===0);
            expect('no-adapter-errors',c.routeErrors===0);
        }
        cases.push({name,counts:{...counts}});
    }
}

export async function runFormChecks(browser,assets) {
    if(process.env.DEBUG||process.env.PWDEBUG||process.env.NODE_DEBUG)throw Error('Disable diagnostic logging before this fixture.');
    if(!(assets instanceof Map)||!assets.has('/index.html'))throw Error('Supply sealed public assets keyed by URL path.');
    const checks=[],cases=[];
    for(const name of ['round-trip','expiry','late-read'])await exercise(name,browser,assets,checks,cases);
    return {checks,cases,passed:checks.every(check=>check.passed)};
}
