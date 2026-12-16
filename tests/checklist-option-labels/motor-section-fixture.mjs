// Station wire shape at 6309bf84. The catalogue consists entirely of invented stationery records.
import assert from 'node:assert/strict';
import {openDesk} from './fixture.mjs';

const origin = 'http://127.0.0.1:43210';
const catalogue = '/api/station/motor-prediction';
const access = '/api/station/settings/access';
const audit = '/api/station/settings/confirmations';
export const fileId = 'flightforge_motor', grainId = 'motor_grain';
export const fileHash = '0123456789abcdef'.repeat(4);
export const refusal = 'Choose the FlightForge motor in Settings > Ground Station > Motor prediction.';
export const readerReason = 'You need permission to edit motor settings.';
export const labels = {[fileId]:['Desk index','Shelf index','Reading index','Pocket index'],
    [grainId]:['Star','Lined']};
const ids = {[fileId]:['desk-index.txt','shelf-index.txt','reading-index.txt','pocket-index.txt'],
    [grainId]:['Star','Lined']};
const fieldNames = {[fileId]:'FlightForge motor',[grainId]:'Motor grain'};
const effects = {[fileId]:"The FlightForge motor the station's predictions use, for every user.",
    [grainId]:"The motor grain the station's predictions use, for every user."};
export {fieldNames, effects};
const fields = [fileId,grainId];

export async function openMotorCase(browser, theme, kind) {
    const admin = kind==='admin', reader = kind==='reader', refused = kind==='refused';
    const editable = !reader;
    const values = {[fileId]:null,[grainId]:null};
    let revision=5, pending, pendingAudit, account;
    const history=[], blocked=[];
    const reads={catalogue:0, authenticatedCatalogue:0, grants:0, session:0, actionsInhibited:0};
    const hasFixtureSession = async req => (await req.headerValue('authorization')) === 'Bearer fixture';
    function document(granted) {
        const settings=fields.map(id=>{
            const options=ids[id].map((value,i)=>{
                let label=labels[id][i];
                // This station revision marks the grain default in its label.
                if (id===grainId && i===0) label+=" (the motor file's default)";
                const option={value,label,disabled:false,reason:null};
                // Also exercise the additive structured default when a station supplies it.
                if (kind==='editor' && i===0) Object.assign(option,{label:labels[id][i],is_default:true});
                return option;
            });
            return {id,label:fieldNames[id],section:'mission',group:'Motor prediction',type:'select',
                options:kind==='no-alternatives'?[]:options,value:values[id],default:null,configured:values[id]!==null,
                help:'Select a catalogue entry.',edit_permission:'send_commands',editable:granted,
                updated_at_ms:null,updated_by:null};
        });
        const provider={id:'flightforge',label:reader?'FlightForge v1.4.0':'FlightForge',
            program_version:'1.4.0',program_release:'v1.4.0',program_commit:'a1b2c3d4e5f6',
            api_version:1,inactive_reason:null,unavailable:null};
        return {version:1,revision,provider,settings,setup:{
            provider:provider.id,provider_label:provider.label,
            motor:refused?null:{name:values[fileId]??ids[fileId][0],sha256:fileHash},
            grain:refused?null:(values[grainId]??ids[grainId][0]),
            grain_source:refused?null:(values[grainId]?'setting':'motor_file_default'),
            refusal:refused?refusal:null
        }};
    }
    const adapter={async newContext(options) {
        const ctx=await browser.newContext(options);
        const block=(route,reason)=>{blocked.push(reason);return route.abort('blockedbyclient');};
        return {close:ctx.close.bind(ctx),route:ctx.route.bind(ctx),routeWebSocket:ctx.routeWebSocket.bind(ctx),
            async addInitScript(script,arg) {
                if (arg?.session) {
                    account={...arg.session,roles:admin?['admin']:[],permissions:{
                        ...arg.session.permissions,view_data:true,send_commands:editable}};
                    arg={...arg,session:account};
                }
                return ctx.addInitScript(script,arg);
            },
            async newPage() {
                assert(account);
                const get=(endpoint,build)=>ctx.route(origin+endpoint,async route=>{
                    if (route.request().method()!=='GET') return block(route,'Unexpected method on a read route');
                    return route.fulfill({json:build()});
                });
                await get('/api/auth/session',()=>{reads.session++;return account;});
                await get('/api/action_policy',()=>{
                    reads.actionsInhibited++;
                    return {key_enabled:false,software_buttons_enabled:false,controls:[]};
                });
                await get(access,()=>{
                    reads.grants++;
                    // An unrelated grant keeps the original station section available for a duplicate check.
                    const settings=[{id:'reference_label',section:'mission',label:'Reference label',editable,
                        confirm:'none',requires:[['send_commands']]}];
                    if (!admin) for (const id of fields) settings.push({
                        id,label:fieldNames[id],section:'mission',editable,confirm:'required',
                        requires:[['send_commands']],affects:effects[id]
                    });
                    return {version:2,settings};
                });
                await ctx.route(origin+catalogue,async route=>{
                    const req=route.request(), authenticated=await hasFixtureSession(req);
                    if (req.method()==='GET') {
                        reads.catalogue++;
                        if (authenticated) reads.authenticatedCatalogue++;
                        return route.fulfill({json:document(authenticated && editable)});
                    }
                    if (req.method()!=='PUT' || !authenticated || !editable || !pending || pendingAudit)
                        return block(route,'Unarmed settings write');
                    const {id,from,to}=pending;
                    const expected={expected_revision:revision,values:{[id]:ids[id][1]}};
                    try { assert.deepEqual(req.postDataJSON(),expected); }
                    catch {return block(route,'Unexpected field, opaque value or revision');}
                    pending=null;
                    pendingAudit={setting:id,from,to,device:"Example reviewer's browser"};
                    history.push({method:'PUT',setting:id,revision});
                    values[id]=ids[id][1]; revision++;
                    return route.fulfill({json:document(true)});
                });
                await ctx.route(origin+audit,async route=>{
                    const req=route.request();
                    if (req.method()!=='POST' || !pendingAudit || !await hasFixtureSession(req))
                        return block(route,'Unarmed confirmation audit');
                    try {assert.deepEqual(req.postDataJSON(),pendingAudit);}
                    catch {return block(route,'Audit did not name the confirmed setting and displayed change');}
                    history.push({method:'POST',setting:pendingAudit.setting,from:pendingAudit.from,to:pendingAudit.to});
                    pendingAudit=null;
                    return route.fulfill({status:204});
                });
                return ctx.newPage();
            }
        };
    }};
    const desk=await openDesk(adapter,theme,'viewer');
    return {page:desk.page,reads,history,arm(id,from,to) {
        assert(admin && fields.includes(id) && !pending && !pendingAudit && !values[id]);
        assert.equal(from,labels[id][0]); assert.equal(to,labels[id][1]);
        pending={id,from,to};
    },stats:()=>({...desk.traffic(),reads:{...reads},history:[...history],blocked:[...blocked]}),
    async close() {
        try {assert.deepEqual(blocked,[]);assert(!pending && !pendingAudit);assert.equal(desk.puts.length,0);}
        finally {await desk.close();}
    }};
}
