// Synthetic stationery preferences and document metadata. Every byte is answered locally.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {capture, deferred, launch, navigate, openStation} from '../lib/generic-settings-station.mjs';
export {capture, launch, navigate};
const origin = 'http://127.0.0.1:43210';
const catalogue = '/api/station/motor-prediction';
export const paper = 'notebook_paper';
export const index = 'notebook_index';
export const hash = createHash('sha256').update('Invented desk index, edition three').digest('hex');
const file = 'example-notebook.txt';
const choice = (id, label, is_default = false) => ({value:id, id, label, is_default, disabled:false, reason:null});
const dotted = choice('stock_011', 'Dotted', true);
const lined = choice('stock_022', 'Lined');
const stamped = {...choice('stock_033', 'Stamped'), disabled:true, reason:'This desk has no stamp.'};
const indexOptions = ['Pocket', 'Daily', 'Weekly', 'Daily'].map((v, i) => choice('tab_00' + i, v, i === 0));

const lists = {
    revision: 3, enforce_before_launch: false, signoffs: [],
    checklists: [
        {id:'north', title:'Library inventory', required_before_launch:false, items:[{id:'paper', text:'Read the label', checked:false}]},
        {id:'south', title:'Desk inventory', required_before_launch:true, items:[{id:'shelf', text:'Read the label', checked:false}]}
    ]
};

export async function openDesk(browser, theme, variant = 'viewer') {
    let revision = 8, saved = null, permitNext = null;
    const editable = variant === 'editor';
    const violations = [];
    let blockedDevelopmentChannels = 0;
    const gate = deferred();
    const puts = [];
    const field = (id, label, options, value) => ({
        id, label, section:'mission', group:'Notebook appearance', type:'select', help:'How this notebook is displayed.',
        options, value, default:options[0].value, configured:value !== null, editable,
        edit_permission:'edit_settings', disabled_reason:editable ? null : 'This library is read only.'
    });
    function document() {
        const short = field(paper, 'Paper style', [dotted, lined, stamped], saved);
        const long = field(index, 'Index style', indexOptions, indexOptions[2].id);
        return {
            version:1, revision, settings:[short, long],
            setup:{grain:dotted.id, grain_label:dotted.label, grain_source:'motor_file_default',
                motor:{name:file, label:'Notebook file', sha256:hash}}
        };
    }
    async function catalogueReply(request) {
        if (request.method() !== 'GET') return null;
        if (variant === 'empty') return {json:{version:1, revision, settings:[]}};
        if (variant === 'denied') return {status:403, json:{reason:'This desk catalogue is private.'}};
        if (variant === 'offline') return {status:503, json:{reason:'The desk catalogue is unavailable.'}};
        if (variant === 'loading') await gate.promise;
        const data = document();
        if (variant === 'stale') Object.assign(data.settings[0], {configured:true, value:'retired_stock'});
        if (variant === 'legacy') {
            for (const row of data.settings) {
                row.configured = true;
                row.value = row.options[0].value;
                row.options = row.options.map(({id, value, disabled, reason}, position) =>
                    position === 0 ? {id, value, disabled, reason} : {value, disabled, reason});
            }
        }
        return {json:data};
    }
    function reject(route, reason) {
        violations.push(reason);
        return route.abort('blockedbyclient');
    }
    // Keep the shared helper's synthetic shell, local assets, locale echo and clock.
    // Intercept the sole allowed write before its read-only catalogue handler.
    const confined = {
        async newContext(options) {
            const ctx = await browser.newContext({...options, serviceWorkers:'block'});
            await ctx.addInitScript(() => {
                // This writes to the fresh page's memory, including on Linux headless.
                Object.defineProperty(navigator, 'clipboard', {configurable:true, value:{
                    writeText: async text => { window.__notebookClipboard = text; }
                }});
            });
            return {
                addInitScript:ctx.addInitScript.bind(ctx), newPage:ctx.newPage.bind(ctx), close:ctx.close.bind(ctx),
                routeWebSocket(pattern) {
                    return ctx.routeWebSocket(pattern, socket => {
                        const u = new URL(socket.url());
                        if (u.origin !== origin.replace('http:', 'ws:') || !['/ws','/_dioxus'].includes(u.pathname)) {
                            violations.push('Unexpected socket destination');
                            return socket.close();
                        }
                        // The debug bundle may open its development log channel. Close it at
                        // the handshake; only the synthetic station clock has an open socket.
                        if (u.pathname === '/_dioxus') {
                            blockedDevelopmentChannels++;
                            return socket.close({code:1000});
                        }
                        socket.onMessage(message => {
                            if (!['ping','pong'].includes(String(message).toLowerCase())) violations.push('Unexpected station socket write');
                        });
                        if (u.pathname === '/ws') {
                            const timer = setInterval(() => socket.send(JSON.stringify({ty:'NetworkTime',data:{timestamp_ms:Date.now()}})), 800);
                            socket.onClose(() => clearInterval(timer));
                        }
                    });
                },
                route(pattern, serveSynthetic) {
                    return ctx.route(pattern, async route => {
                        const req = route.request(), url = new URL(req.url());
                        if (url.origin !== origin) return reject(route, 'External HTTP destination (' + req.resourceType() + ', ' + url.protocol + ')');
                        if (['GET','HEAD'].includes(req.method())) return serveSynthetic(route);
                        if (url.pathname === '/api/i18n/translate' && req.method() === 'POST') return serveSynthetic(route);
                        if (req.method() !== 'PUT' || url.pathname !== catalogue || url.search || !permitNext || !editable) {
                            return reject(route, 'Unrequested write (' + req.method() + ', ' + (url.pathname.startsWith('/api/') ? 'api' : 'asset') + ')');
                        }
                        const expected = {expected_revision:revision, values:{[paper]:lined.id}};
                        try { assert.deepEqual(req.postDataJSON(), expected); }
                        catch { return reject(route, 'Unexpected preference body'); }
                        permitNext = null;
                        puts.push(expected);
                        saved = lined.id;
                        revision++;
                        return route.fulfill({json:document()});
                    });
                }
            };
        }
    };
    const station = await openStation(confined, {theme, allowed:false, reply:async (request, endpoint) => {
        if (endpoint === catalogue) return catalogueReply(request);
        if (endpoint === '/api/checklists') return {json:lists};
        if (endpoint === '/api/station/settings/access') return {json:{version:2, settings:(['empty','loading','denied','offline'].includes(variant) ? [] : [paper,index]).map(id =>
            ({id, section:'mission', label:'Notebook display', editable, confirm:'none', affects:'How this notebook is displayed.', reason:editable ? null : 'This library is read only.'}))}};
        if (endpoint === '/api/station/parameters') return {json:{version:1, revision:0, parameters:[], warnings:[]}};
        return null;
    }});
    return {page:station.page, puts, release:gate.resolve,
        traffic() { return {syntheticReads:station.gets.length, accessReads:station.gets.filter(p=>p==='/api/station/settings/access').length, catalogueReads:station.gets.filter(p=>p===catalogue).length, notebookUpdates:puts.length, unexpectedRequests:violations.length, otherWrites:station.puts.length + station.records.length, blockedDevelopmentChannels, blockedReasons:[...new Set(violations)].map(reason=>[reason,violations.filter(x=>x===reason).length])}; },
        allowLined() { assert(editable && !permitNext && !puts.length); permitNext = true; },
        async close() {
            try { station.assertIsolated(); assert.deepEqual([violations,station.puts,station.records], [[],[],[]]); }
            finally { gate.resolve(); await station.close(); }
        }
    };
}
