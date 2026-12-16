// Only these exact in-memory fixture URLs may receive an armed notebook change or its audit.
import assert from 'node:assert/strict';
import {deferred} from '../lib/generic-settings-station.mjs';
import {openDesk, paper, index} from './fixture.mjs';

const origin = 'http://127.0.0.1:43210';
const catalogue = origin + '/api/station/motor-prediction';
const access = origin + '/api/station/settings/access';
export const refusal = 'This desk is closed for filing.';
const option = (id,label,is_default = false) => ({id,value:id,label,is_default,disabled:false,reason:null});
const options = {
    [paper]: [option('stock_011','Dotted',true),option('stock_022','Lined')],
    [index]: [option('tab_000','Pocket',true),option('tab_001','Daily'),option('tab_002','Weekly'),option('tab_003','Daily')]
};
const fields = [[paper,'Paper style'],[index,'Index style']];

export const indexAudit = {
    setting:index, from:'Choice 2 of 4 (Daily)', to:'Choice 4 of 4 (Daily)',
    device:"Example reviewer's browser"
};
export const consequence = 'Changes how this notebook is displayed at the desk.';

export async function openTransactions(browser, {indexLevel = 'required', paperLevel = 'none'} = {}) {
    const desk = await openDesk(browser,'light','editor');
    const ctx = desk.page.context();
    let revision = 8, editable = true, armed, reads = 0, accessReads = 0;
    const values = {[paper]:'stock_011',[index]:'tab_001'};
    const attempts = [], unexpected = [], pending = new Set();

    const audits = [];
    let readyAudit;
    const descriptors = () => fields.map(([id,label]) => ({id, label, editable, section:'mission'}));
    const document = () => ({version:1, revision, settings:descriptors().map(row => ({
        ...row, group:'Notebook appearance', type:'select', help:'How this notebook is displayed.',
        options:options[row.id], configured:true, value:values[row.id], default:options[row.id][0].value,
        edit_permission:'edit_settings'
    }))});
    async function block(route, message) {
        unexpected.push(message);
        await route.abort('blockedbyclient');
    }
    await ctx.route(access, async route => {
        if (route.request().method() !== 'GET') return block(route,'Unexpected access write');
        accessReads++;
        const legacy = indexLevel === null;
        const settings = legacy ? descriptors() : descriptors().map(row => ({
            ...row, affects:consequence, confirm:row.id === index ? indexLevel : paperLevel
        }));
        await route.fulfill({json:{version:legacy ? 1 : 2,settings}});
    });
    await ctx.route(origin + '/api/station/settings/confirmations', async route => {
        const req = route.request();
        if (req.method() !== 'POST' || !readyAudit) return block(route,'Unexpected confirmation audit');
        try { assert.deepEqual(req.postDataJSON(),readyAudit.expected); }
        catch { return block(route,'Unexpected notebook confirmation body'); }
        const accepted = readyAudit;
        readyAudit = undefined;
        audits.push(req.postDataJSON());
        await route.fulfill({status:204});
        accepted.receipt.resolve();
    });
    await ctx.route(catalogue, async route => {
        const req = route.request();
        if (req.method() === 'GET') {
            reads++;
            return route.fulfill({json:document()});
        }
        if (req.method() !== 'PUT' || !editable || !armed) return block(route,'Unrequested catalogue write');
        const turn = armed;
        armed = undefined;
        const expected = {expected_revision:revision,values:{[turn.field]:turn.value}};
        try { assert.deepEqual(req.postDataJSON(),expected); }
        catch { return block(route,'Mismatched revision or stationery choice'); }
        attempts.push(expected);
        // Freeze the reply when the transaction is accepted. A reviewer can then
        // mount a newer read-only view before the already-issued reply arrives.
        if (turn.outcome === 'accept') { values[turn.field] = turn.value; revision++; }
        const response = turn.outcome === 'refuse' ? {status:403,json:{reason:refusal}} : {json:document()};
        turn.started.resolve();
        await turn.gate.promise;
        try {
            if (turn.audit && !turn.retired) readyAudit = turn.audit;
            await route.fulfill(response);
            turn.completed.resolve('delivered');
        } catch (error) {
            if (turn.retired && /closed|cancell?ed|not found|invalid interception/i.test(error.message)) turn.completed.resolve('cancelled');
            else { unexpected.push('Could not deliver a fixture reply'); turn.completed.resolve('failed'); }
        } finally { pending.delete(turn); }
    });
    return {
        page:desk.page, attempts, audits,
        stats:() => ({...desk.traffic(),catalogueReads:reads,accessReads,edits:attempts.length,audits:audits.length,unexpected:unexpected.length}),
        arm(field, value, outcome, expectedAudit) {
            assert(!armed && pending.size === 0 && editable);
            assert(['accept','refuse','unacknowledged'].includes(outcome));
            assert(!expectedAudit || (outcome === 'accept' && field === index));
            const audit = expectedAudit ? {expected:expectedAudit, receipt:deferred()} : null;
            assert((field === paper && value === 'stock_022') || (field === index && value === 'tab_003'));
            const turn = {field,value,outcome,audit,started:deferred(),gate:deferred(),completed:deferred(),retired:false};
            armed = turn;
            pending.add(turn);
            return {started:turn.started.promise, complete:turn.completed.promise, release:turn.gate.resolve, audited:audit?.receipt.promise};
        },
        replaceWithViewer() {
            for (const turn of pending) turn.retired = true;
            editable = false;
            values[paper] = 'stock_011';
            revision++;
        },
        async close() {
            for (const turn of pending) turn.gate.resolve();
            try { assert.deepEqual(unexpected,[]); assert.deepEqual(desk.puts,[]); }
            finally { await desk.close(); }
        }
    };
}
