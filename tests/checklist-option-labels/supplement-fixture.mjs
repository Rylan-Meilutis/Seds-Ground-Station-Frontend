// All requests still go through the frozen notebook's local mock and write guards.
import assert from 'node:assert/strict';
import {openDesk, index, paper} from './fixture.mjs';

const origin = 'http://127.0.0.1:43210';
const catalogue = '/api/station/motor-prediction';
const access = '/api/station/settings/access';
export const caption = 'Weekly notebook index for the reference shelf';
const refusal = 'The desk file list is unavailable.';
const choices = (items) => items.map(([id,label]) => ({id,value:id,label,disabled:false,reason:null}));
const rows = [
    {id:paper,label:'Paper style',options:choices([['stock_011','Dotted'],['stock_022','Lined']]),value:'stock_011'},
    {id:index,label:'Index style',options:choices([['tab_000','Pocket'],['tab_001','Daily'],['tab_002',caption],['tab_003','Daily']]),value:'tab_002'}
].map(row => ({...row,section:'mission',group:'Notebook appearance',type:'select',configured:true,default:null,editable:true,edit_permission:'edit_settings'}));

export async function openSupplement(browser, theme, scenario) {
    const administrative = scenario === 'admin';
    const reads = {session:0, access:0, catalogue:0};
    // Keep the frozen shell, bootstrap and traffic guards. This adapter changes only
    // the fake role and these three GET replies, installed just before navigation.
    const adapter = {async newContext(options) {
        const context = await browser.newContext(options);
        let account;
        return {
            close:context.close.bind(context),
            route:context.route.bind(context),
            routeWebSocket:context.routeWebSocket.bind(context),
            async addInitScript(script,arg) {
                if (arg?.session) {
                    account = {...arg.session, roles:administrative ? ['admin'] : [],
                        permissions:{...arg.session.permissions,send_commands:false}};
                    arg = {...arg,session:account};
                }
                return context.addInitScript(script,arg);
            },
            async newPage() {
                assert(account && !account.permissions.send_commands);
                async function readOnly(path, name, response) {
                    await context.route(origin + path, async route => {
                        if (route.request().method() !== 'GET') return route.fallback();
                        reads[name]++;
                        await route.fulfill(response);
                    });
                }
                await readOnly('/api/auth/session','session',{json:account});
                await readOnly(access,'access',{json:{version:1,settings:rows.map(({id,label,section}) =>
                    ({id,label,section,editable:!administrative || id !== paper}))}});
                let response = {json:{version:1,revision:8,settings:rows}};
                if (scenario === 'refused') response = {status:403,json:{reason:refusal}};
                if (scenario === 'absent') response = {json:{version:1,revision:8,settings:[]}};
                await readOnly(catalogue,'catalogue',response);
                return context.newPage();
            }
        };
    }};
    const desk = await openDesk(adapter,theme,'editor');
    return {desk, reads};
}
