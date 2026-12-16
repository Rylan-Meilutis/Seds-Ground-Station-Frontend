// This adapter has no server, filesystem, logging or outbound transport.
import {createHmac, pbkdf2Sync, randomBytes, timingSafeEqual} from 'node:crypto';

export const origin = 'https://form-desk.invalid';
export const stationLabel = 'Example desk';

function exactKeys(value, keys) {
    return value && typeof value === 'object' && Object.keys(value).sort().join('|') === keys.slice().sort().join('|');
}

function validProof(body, challenge, form) {
    if (!exactKeys(body, ['username','challenge_id','client_nonce_b64','proof_b64','remember_me'])) return false;
    if (body.username !== form.username || body.challenge_id !== challenge.challenge_id ||
        typeof body.remember_me !== 'boolean' || !/^[a-zA-Z0-9_-]{43}$/.test(body.client_nonce_b64) ||
        !/^[a-zA-Z0-9_-]{43}$/.test(body.proof_b64)) return false;
    const key = pbkdf2Sync(form.password, Buffer.from(challenge.salt_b64, 'base64'), challenge.iterations, 32, 'sha256');
    const message = JSON.stringify({username:form.username.toLowerCase(),challenge_id:challenge.challenge_id,
        server_nonce_b64:challenge.server_nonce_b64,client_nonce_b64:body.client_nonce_b64,remember_me:body.remember_me});
    const expected = createHmac('sha256',key).update(message).digest();
    key.fill(0);
    const proof = Buffer.from(body.proof_b64, 'base64url');
    return proof.length === expected.length && timingSafeEqual(proof, expected);
}

function memoryStorage({origin}) {
    if (location.origin !== origin) return;
    const maps = new WeakMap();
    function values(store) {
        if (!maps.has(store)) maps.set(store, new Map());
        return maps.get(store);
    }
    Object.defineProperties(Storage.prototype, {
        getItem:{value(key){return values(this).get(String(key)) ?? null;}},
        setItem:{value(key,value){values(this).set(String(key),String(value));}},
        removeItem:{value(key){values(this).delete(String(key));}},
        clear:{value(){values(this).clear();}},
        key:{value(index){return Array.from(values(this).keys())[index] ?? null;}},
        length:{get(){return values(this).size;}}
    });
    localStorage.setItem('navigation-style','sidebar');
    localStorage.setItem('navigation-rail-collapsed','false');
    const prefix='gs26_dashboard_customization_v1_'+origin.replace(/[^a-z0-9]/gi,'_');
    localStorage.setItem(prefix+'_active_tab','raw-streams');
}

const profile={label:'Example desk',primary_interlocks:false,action_sections:[],section_labels:[],ground_test:'never',ground_test_settings:[],switch_note:null};
const mode={mode:'normal',mode_profile:profile};
const layout={version:1,branding:{app_name:'Example desk',dashboard_title:'Dashboard'},
    main_tabs:['state'],connection_tab:{sections:[]},actions_tab:{actions:[]},state_tab:{states:[]},data_tab:{tabs:[]}};
const reads=new Map(Object.entries({
    '/api/layout':layout,'/api/definitions/version':{layout:'sample',diagrams:'sample'},
    '/api/station-modes':{modes:[{id:'normal',label:'Example desk',profile}],options:[],permissions:{can_change:false,can_cancel_transition:false}},
    '/api/station_mode':{effective_mode:'normal',mode_profile:profile},'/api/station/simulator':{provider:'station'},
    '/api/station/settings/access':{version:1,settings:[]},'/api/stream/raw/catalog':{streams:[]},
    '/api/network_time':{timestamp_ms:1600000000000}
}));
const mime={html:'text/html',js:'text/javascript',mjs:'text/javascript',css:'text/css',wasm:'application/wasm',svg:'image/svg+xml',
    png:'image/png',ico:'image/x-icon',json:'application/json',woff2:'font/woff2',webp:'image/webp'};

export function newStationCounts() {
    return {challenge:0,login:0,logout:0,expired401:0,guestReads:0,signedReads:0,held:0,delivered:0,cancelled:0,
        blockedReads:0,blockedLookups:0,badAuth:0,otherMutations:0,foreignRequests:0,otherSockets:0,blockedDevSockets:0,blockedForeignSockets:0,blockedPathSockets:0,blockedQuerySockets:0,blockedCredentialSockets:0,guestSockets:0,signedSockets:0,retiredSockets:0,socketWrites:0,pageErrors:0,routeErrors:0};
}

export async function createStation(browser, assets, counts = newStationCounts()) {
    const form={username:'reader-'+randomBytes(6).toString('hex'),password:randomBytes(24).toString('base64url')};
    let armed=null,challenge=null,sessionToken=null,expiredToken=null,retiredToken=null,holdNext=false,releaseRead=null;
    const sockets=new Set();
    const snapshot=signed=>({authenticated:signed,anonymous:!signed,username:signed?form.username:null,session_type:signed?'session':'anonymous',
        roles:[],permissions:{view_data:true,voice_transmit:signed,send_commands:false,sign_checklists:false,camera_publish:false},
        station_name:stationLabel,operating_mode:mode});
    const reject=(route,status)=>route.fulfill({status,json:{reason:'Unavailable in this fixture.'}});
    const invalid=route=>{counts.badAuth++;return reject(route,403);};
    async function authPost(route,pathname) {
        const request=route.request();
        if (pathname==='/api/auth/logout') {
            if(armed!=='logout'||!sessionToken||request.headers().authorization!=='Bearer '+sessionToken||request.postData())return invalid(route);
            armed=null;retiredToken=sessionToken;sessionToken=null;counts.logout++;
            return route.fulfill({status:200,json:{ok:true}});
        }
        let body;
        try {body=request.postDataJSON();}catch{return invalid(route);}
        if(pathname==='/api/auth/challenge'){
            if(armed!=='login'||challenge||!exactKeys(body,['username'])||body.username!==form.username)return invalid(route);
            challenge={challenge_id:randomBytes(15).toString('hex'),algorithm:'pbkdf2_sha256',iterations:4096,
                salt_b64:randomBytes(24).toString('base64'),server_nonce_b64:randomBytes(24).toString('base64url')};
            counts.challenge++;
            return route.fulfill({json:challenge});
        }
        const issued=challenge;challenge=null;
        if(armed!=='login'||!issued||!validProof(body,issued,form))return invalid(route);
        armed=null;sessionToken=randomBytes(32).toString('base64url');counts.login++;
        return route.fulfill({json:{token:sessionToken,session:snapshot(true)}});
    }
    function handleSocket(socket) {
        const u=new URL(socket.url());
        const blocked=reason=>{counts[reason]++;counts.otherSockets++;return socket.close();};
        // Dioxus Web 0.7 builds this exact reload URL from window.location.
        // Close it locally and keep every other origin, path or query a failure.
        if (u.href === 'wss://form-desk.invalid/_dioxus?build_id=0') {
            counts.blockedDevSockets++;
            return socket.close();
        }
        if (u.origin !== 'wss://form-desk.invalid' || u.username || u.password || u.hash) {
            return blocked('blockedForeignSockets');
        }
        if(u.pathname!=='/ws')return blocked('blockedPathSockets');
        if(u.search){
            const fields=[...u.searchParams.keys()];
            const supplied=u.searchParams.get('token');
            if(fields.length!==1||fields[0]!=='token'||!supplied)return blocked('blockedQuerySockets');
            if(supplied!==sessionToken){
                if(supplied===expiredToken||supplied===retiredToken)counts.retiredSockets++;
                else return blocked('blockedCredentialSockets');
                return socket.close();
            }
            counts.signedSockets++;
        }else counts.guestSockets++;
        sockets.add(socket);socket.onClose(()=>sockets.delete(socket));
        socket.onMessage(message=>{if(!/^(ping|pong)$/i.test(String(message))){counts.socketWrites++;socket.close();}});
    }
    async function handleRequest(route) {
        const request=route.request(),u=new URL(request.url());
        if(u.origin!==origin||u.username||u.password){counts.foreignRequests++;return route.abort('blockedbyclient');}
        const name=u.pathname;
        if(request.method()==='POST'&&!u.search&&['/api/auth/challenge','/api/auth/login','/api/auth/logout'].includes(name))return authPost(route,name);
        if(!['GET','HEAD'].includes(request.method())){
            if(name==='/api/i18n/translate'&&!u.search&&request.method()==='POST')counts.blockedLookups++;
            else counts.otherMutations++;
            return reject(route,405);
        }
        if(name==='/api/auth/session'&&!u.search){
            const bearer=request.headers().authorization;
            if(bearer&&(!sessionToken||bearer!=='Bearer '+sessionToken)){
                if(expiredToken&&bearer==='Bearer '+expiredToken)counts.expired401++;
                return reject(route,401);
            }
            const signed=Boolean(sessionToken&&bearer),result=snapshot(signed);
            if(signed)counts.signedReads++;else counts.guestReads++;
            if(signed&&holdNext){
                holdNext=false;counts.held++;
                await new Promise(resolve=>{releaseRead=resolve;});releaseRead=null;
                try{await route.fulfill({json:result});counts.delivered++;}
                catch{counts.cancelled++;}
                return;
            }
            return route.fulfill({json:result});
        }
        if(!u.search&&reads.has(name))return route.fulfill({json:reads.get(name)});
        if(name.startsWith('/api/')){counts.blockedReads++;return reject(route,404);}
        const assetName=['/','/dashboard','/login'].includes(name)?'/index.html':name;
        if(!assets.has(assetName))return reject(route,404);
        const ext=assetName.split('.').pop();
        return route.fulfill({body:assets.get(assetName),contentType:mime[ext]||'application/octet-stream'});
    }
    const context=await browser.newContext({viewport:{width:1280,height:800},locale:'en-US',timezoneId:'UTC',
        serviceWorkers:'block',acceptDownloads:false,permissions:[]});
    let timer;
    async function close() {
        if (timer !== undefined) clearInterval(timer);
        holdNext=false;
        releaseRead?.();
        form.password='';form.username='';armed=null;challenge=null;sessionToken=null;expiredToken=null;retiredToken=null;
        await context.close();
    }
    try {
        await context.addInitScript(memoryStorage,{origin});
        await context.routeWebSocket('**/*',handleSocket);
        await context.route('**/*',route=>handleRequest(route).catch(async()=>{
            counts.routeErrors++;
            try {await route.abort('blockedbyclient');} catch { /* Request already ended. */ }
        }));
        const page=await context.newPage();
        page.on('pageerror',()=>counts.pageErrors++);
        page.setDefaultTimeout(6500);
        timer=setInterval(()=>{for(const ws of sockets)ws.send(JSON.stringify({ty:'NetworkTime',data:{timestamp_ms:Date.now()}}));},350);
        return {page,counts,form,close,
            armLogin(){armed='login';},armLogout(){armed='logout';},holdSession(){holdNext=true;},
            expire(){expiredToken=sessionToken;sessionToken=null;},
            release(){releaseRead?.();}
        };
    } catch (error) {
        await close();
        throw error;
    }
}
