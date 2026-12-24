// Shared Acknowledge/Dismiss across independent clients, and the restart case
// (a Valve Board error restored under the earlier session's authority).
// Synthetic in-memory station only: no hardware, no commands.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import {browser, openArchive, waitFor} from './lib/outage-station.mjs';

const output = process.env.GS_UI_ARTIFACTS;
const sizes = [[1280, 800], [430, 932], [320, 800]];
const now = 1730000000000;
const reviewsPath = '/api/alerts/reviews', notesPath = '/api/alerts/disconnections';
// Avery (administrator) and Morgan hold the Actions permission; Quinn views
// data only and is offered no Acknowledge or Dismiss (the station refuses it).
const admin = 'Avery', viewer = 'Morgan', guest = 'Riley', reader = 'Quinn';

function row(id, key, source, severity, state, message, authority = 'office') {
    return {key, source, authority, occurrence_id: authority + ':' + id, severity, state, message,
        raised_at_ms: now, updated_at_ms: now, resolved_at_ms: state === 'resolved' ? now + 5 : null};
}

// One station shared by every client: conditions, outage notes and reviews.
function station(kind) {
    const peer = {clients: [], reviews: [], notes: null, posts: [], clock: {timestamp_ms: now, utc_synced: true}, revision: 1,
        actions: new Set([admin, viewer])};
    peer.permissionsOf = user => ({view_data: true, send_commands: peer.actions.has(user)});
    if (kind === 'restart') {
        const key = 'tank_overpressure_protection_degraded:VB';
        const error = {...row(8, key, 'VB', 'error', 'unknown', 'Tank pressure not trusted: no fresh reading.', 'session-a'),
            cause_id: 'board_offline:VB'};
        const old = row(7, key, 'VB', 'error', 'resolved', 'Tank pressure trusted again.', 'session-a');
        peer.records = [error, old];
        peer.run = 'session-b';
        peer.conditions = () => ({version: 1, authority: peer.run, revision: peer.revision, complete: false,
            evaluated: [{key: 'station_heartbeat_enqueue', source: 'station'}], awaiting_evidence: [key],
            persistence_error: null, records: peer.records, active_display_occurrence_ids: [],
            outage_ack_targets: [{condition_authority: 'session-a', condition_occurrence_id: 'session-a:8',
                outage_authority: 'session-a', outage_occurrence_id: 'session-a:8', source: 'VB'}]});
    } else {
        peer.records = [
            row(1, 'gateway_low_voltage:GB', 'GB', 'warning', 'active', 'Gateway supply low.'),
            row(2, 'board_abort:DAQ', 'DAQ', 'error', 'resolved', 'DAQ abort latch cleared.'),
        ];
        peer.run = 'office';
        peer.conditions = () => ({version: 1, authority: peer.run, revision: peer.revision, complete: peer.run === 'office' || peer.records.every(r => r.state !== 'unknown'),
            evaluated: peer.records.filter(r => r.state !== 'resolved').map(({key, source}) => ({key, source})),
            awaiting_evidence: peer.records.filter(r => r.state === 'unknown').map(r => r.key), persistence_error: null, records: peer.records,
            active_display_occurrence_ids: peer.records.filter(r => r.state === 'active').map(r => r.occurrence_id),
            outage_ack_targets: []});
    }
    peer.tell = (ty, data) => { for (const send of peer.clients) send(ty, data); };
    peer.tick = () => { peer.revision++; peer.tell('AlertConditions', peer.conditions()); };
    peer.read = (name, user) => {
        if (name === reviewsPath) return {json: {version: 1, can_review: peer.actions.has(user), can_review_outages: user === admin,
            reviews: peer.reviews.filter(r => r.run_authority === peer.conditions().authority
                && peer.records.some(c => c.occurrence_id === r.occurrence_id))}};
        if (name === notesPath && kind === 'restart') {
            const error = peer.records[0];
            return {json: {can_acknowledge: user === admin, boards: error.state === 'resolved' ? [] : [{
                source: 'VB', label: 'Valve Board', authority: error.authority, occurrence_id: error.occurrence_id,
                raised_at_ms: error.raised_at_ms, connected: false, message: error.message,
                acknowledgement: peer.notes?.[peer.run] ?? null,
                earlier_acknowledgement: Object.entries(peer.notes ?? {}).find(([run]) => run !== peer.run)?.[1] ?? null}]}};
        }
    };
    peer.review = (entry, _broadcast, user) => {
        peer.posts.push({...entry, user});
        if (entry.path === notesPath) {
            assert.equal(user, admin, 'only the administrator acknowledges a board outage');
            peer.notes = {...peer.notes, [peer.run]: peer.notes?.[peer.run] ?? {acknowledged_by: user, acknowledged_at_ms: now + 100}};
            peer.tell('DisconnectionNotesChanged');
            return {json: {...entry.body, connected: false, acknowledgement: peer.notes[peer.run]}};
        }
        assert.equal(entry.path, reviewsPath);
        const {authority, occurrence_id, action, change} = entry.body;
        assert.deepEqual(Object.keys(entry.body).sort(), ['action', 'authority', 'change', 'occurrence_id']);
        const record = peer.records.find(r => r.authority === authority && r.occurrence_id === occurrence_id);
        if (!record) return {status: 409, json: {code: 'occurrence_changed', reason: 'This alert is no longer listed by the station.'}};
        // The version the viewer saw must be current (msg361).
        if (change !== (record.change ?? 0)) return {status: 409, json: {code: 'occurrence_changed', reason: 'This alert changed. Check it again before acknowledging.'}};
        if (user === guest) return {status: 403, json: {code: 'sign_in_required', reason: 'Sign in to share.'}};
        if (!peer.actions.has(user)) return {status: 403, json: {code: 'actions_required',
            reason: 'Only accounts with the Actions permission can acknowledge or dismiss alerts for every viewer.'}};
        const run = peer.conditions().authority;
        let review = peer.reviews.find(r => r.run_authority === run && r.occurrence_id === occurrence_id && r.action === action && r.change === change);
        if (!review) {
            review = {run_authority: run, authority, occurrence_id, source: record.source, action, change, reviewed_by: user, reviewed_at_ms: now + 200};
            peer.reviews.push(review);
            peer.tell('AlertReviewsChanged');
        }
        return {json: {review}};
    };
    return peer;
}

async function join(engine, peer, theme, user, storage = {}) {
    const ui = await openArchive(engine, peer, theme, user);
    peer.clients.push(ui.broadcast);
    if (Object.keys(storage).length) {
        await ui.page.evaluate(items => { for (const [k, v] of Object.entries(items)) localStorage.setItem(k, v); }, storage);
    }
    return ui;
}
const alertOf = (ui, label) => ui.page.locator('#gs26-sidebar-navigation').getByRole('link', {name: label, exact: true}).getAttribute('data-alert');
const occurrence = (ui, id) => ui.page.locator(`[data-occurrence-id="${id}"]`);
const warningCount = ui => ui.page.locator('.gs26-status-count').filter({hasText: /^Warnings: /});

async function shots(ui, theme, name, selector = '.gs26-message-history') {
    if (!output) return;
    await fs.mkdir(output, {recursive: true});
    const region = ui.page.locator(selector).last();
    await region.waitFor();
    for (const [width, height] of sizes) {
        await ui.page.setViewportSize({width, height});
        await region.scrollIntoViewIfNeeded();
        assert(await ui.page.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1), name + ' fits ' + width);
        await ui.page.screenshot({path: path.join(output, `${name}-${theme}-${width}.png`), animations: 'disabled'});
    }
    await ui.page.setViewportSize({width: 1280, height: 800});
}

const engine = await browser();
try {
    for (const theme of ['light', 'dark']) {
        // 1. The restart case from the station: one acknowledgeable item, no separate warning.
        {
            const peer = station('restart');
            const a = await join(engine, peer, theme, admin), b = await join(engine, peer, theme, viewer);
            try {
                for (const ui of [a, b]) {
                    await ui.tab('Errors');
                    await occurrence(ui, 'session-a:8').waitFor();
                    await waitFor(async () => await alertOf(ui, 'Errors') === 'error', 'unacknowledged error blinks');
                    assert.equal(await alertOf(ui, 'Warnings'), 'none', 'the awaited evidence is not a second (warning) item');
                    assert.equal(await ui.page.getByText('Condition history is not confirmed yet', {exact: false}).count(), 0);
                }
                // Both read the station's outage note for the row; only the administrator may record it.
                const offer = a.page.locator('[data-board-notice="true"]').getByRole('button', {name: /^Acknowledge/});
                await offer.first().waitFor();
                await b.page.locator('[data-board-notice="true"]').first().waitFor();
                const stray = occurrence(b, 'session-a:8').getByRole('button', {name: /^Acknowledge/});
                assert.equal(await stray.count(), 0, 'a viewer cannot acknowledge an outage');
                await shots(a, theme, 'restart-errors-before');
                await offer.first().click();
                await a.page.getByRole('button', {name: 'Confirm acknowledgement'}).click();
                for (const ui of [a, b]) {
                    await ui.page.getByText(`Acknowledged by ${admin}`, {exact: false}).first().waitFor();
                    await waitFor(async () => await alertOf(ui, 'Errors') === 'none', 'blinking stops on every client');
                    await occurrence(ui, 'session-a:8').waitFor();
                    // msg358/359: acknowledged, it leaves the count (the Errors block
                    // hides at 0) and the status returns to its normal label.
                    await waitFor(async () => await ui.page.locator('.gs26-status-value').first().textContent() === 'Nominal',
                        'only acknowledged items: the normal status label');
                    // The acknowledged error leaves the count; the block stays only for the
                    // resolved history this viewer has not dismissed (session-a:7).
                    assert.equal((await ui.page.locator('.gs26-status-count').filter({hasText: /^Errors: /}).textContent()).trim(), 'Errors: 0',
                        'an acknowledged error is not counted');
                }
                await shots(b, theme, 'restart-errors-acknowledged');
                // Another restart: the note from the earlier run is history and
                // quiets nothing; the row alerts until the administrator notes it again.
                peer.run = 'session-c';
                peer.tick();
                peer.tell('DisconnectionNotesChanged');
                for (const ui of [a, b]) {
                    await ui.page.locator('[data-earlier-note="true"]').getByText(`Acknowledged before the station restarted by ${admin}`, {exact: false}).first().waitFor();
                    await waitFor(async () => await alertOf(ui, 'Errors') === 'error', 'an earlier-run note quiets nothing');
                }
                await shots(a, theme, 'restart-earlier-note');
                await offer.first().click();
                await a.page.getByRole('button', {name: 'Confirm acknowledgement'}).click();
                for (const ui of [a, b]) await waitFor(async () => await alertOf(ui, 'Errors') === 'none', 'a fresh note in this run quiets it');
                assert.deepEqual(Object.keys(peer.notes), ['session-b', 'session-c']);
                console.log('PASS', theme, 'restored VB error: one item, acknowledged by the admin, shown on both clients');
            } finally { await a.close(); await b.close(); }
        }
        // 2. Shared reviews of ordinary conditions; keep-local; recurrence.
        {
            const peer = station('shared');
            const a = await join(engine, peer, theme, admin), b = await join(engine, peer, theme, viewer);
            const c = await join(engine, peer, theme, viewer, {gs26_keep_alert_reviews_local: 'on'});
            try {
                for (const ui of [a, b, c]) {
                    await ui.tab('Warnings');
                    await occurrence(ui, 'office:1').waitFor();
                    await waitFor(async () => await alertOf(ui, 'Warnings') === 'warning', 'warning blinks');
                }
                await shots(b, theme, 'warnings-before');
                // C keeps its own: nothing is sent, only C stops.
                await occurrence(c, 'office:1').getByRole('button', {name: 'Acknowledge', exact: true}).click();
                await occurrence(c, 'office:1').getByText('Acknowledged on this device', {exact: false}).waitFor();
                await waitFor(async () => await alertOf(c, 'Warnings') === 'none', 'local review stops this client');
                assert.equal(peer.posts.length, 0, 'keep-local sends nothing');
                assert.equal(await alertOf(a, 'Warnings'), 'warning');
                // B shares: every client shows it.
                await occurrence(b, 'office:1').getByRole('button', {name: 'Acknowledge', exact: true}).click();
                for (const ui of [a, b]) {
                    await occurrence(ui, 'office:1').getByText(`Acknowledged by ${viewer}`, {exact: false}).waitFor();
                    await waitFor(async () => await alertOf(ui, 'Warnings') === 'none', 'shared review stops blinking everywhere');
                }
                assert.equal(peer.posts.length, 1);
                assert.deepEqual(peer.posts[0].body, {authority: 'office', occurrence_id: 'office:1', action: 'acknowledge', change: 0});
                for (const ui of [a, b]) {
                    assert.equal(await warningCount(ui).count(), 0, 'an acknowledged warning leaves the count; the block hides at 0');
                    await occurrence(ui, 'office:1').waitFor();
                }
                await shots(a, theme, 'warnings-acknowledged');
                // Dismiss a resolved error from B: it leaves A's list too.
                for (const ui of [a, b]) { await ui.tab('Errors'); await occurrence(ui, 'office:2').waitFor(); }
                await shots(a, theme, 'errors-resolved');
                await occurrence(b, 'office:2').getByRole('button', {name: 'Dismiss', exact: true}).click();
                for (const ui of [a, b]) await waitFor(async () => await occurrence(ui, 'office:2').count() === 0, 'dismissed everywhere');
                // A recurrence is a new occurrence: it alerts again on every client.
                peer.records[0] = {...peer.records[0], state: 'resolved', resolved_at_ms: now + 300};
                peer.records.push(row(3, 'gateway_low_voltage:GB', 'GB', 'warning', 'active', 'Gateway supply low.'));
                peer.tick();
                for (const ui of [a, b, c]) {
                    await ui.tab('Warnings');
                    await occurrence(ui, 'office:3').getByRole('button', {name: 'Acknowledge', exact: true}).waitFor();
                    await waitFor(async () => await alertOf(ui, 'Warnings') === 'warning', 'recurrence alerts again');
                }
                // A station restart: the active warning comes back State unknown
                // under its earlier authority. Its acknowledgement from the
                // earlier run does not count; it blinks until acknowledged again.
                await occurrence(b, 'office:3').getByRole('button', {name: 'Acknowledge', exact: true}).click();
                for (const ui of [a, b]) await waitFor(async () => await alertOf(ui, 'Warnings') === 'none', 'acknowledged before the restart');
                peer.run = 'office-2';
                peer.records[2] = {...peer.records[2], state: 'unknown'};
                peer.tick();
                for (const ui of [a, b]) {
                    await occurrence(ui, 'office:3').getByRole('button', {name: 'Acknowledge', exact: true}).waitFor();
                    await waitFor(async () => await alertOf(ui, 'Warnings') === 'warning', 'restored row blinks again after a restart');
                }
                await shots(a, theme, 'warnings-restored-after-restart');
                await occurrence(a, 'office:3').getByRole('button', {name: 'Acknowledge', exact: true}).click();
                for (const ui of [a, b]) {
                    await occurrence(ui, 'office:3').getByText(`Acknowledged by ${admin}`, {exact: false}).waitFor();
                    await waitFor(async () => await alertOf(ui, 'Warnings') === 'none', 'a fresh acknowledgement in this run stops it');
                }
                assert.equal(peer.reviews.filter(r => r.occurrence_id === 'office:3').length, 2, 'both runs stay in the history');
                // The reason escalates (msg361): a new version of the same
                // occurrence counts and blinks again everywhere.
                peer.records[2] = {...peer.records[2], state: 'active', message: 'Gateway supply very low.', change: 1};
                peer.tick();
                for (const ui of [a, b]) {
                    await occurrence(ui, 'office:3').getByRole('button', {name: 'Acknowledge', exact: true}).waitFor();
                    await waitFor(async () => await alertOf(ui, 'Warnings') === 'warning', 'an escalation alerts again');
                }
                // It changes again before A's screen hears of it: A's request
                // names the version it shows and is refused; nothing is stored.
                peer.records[2] = {...peer.records[2], message: 'Gateway supply critical.', change: 2};
                const stored = peer.reviews.length;
                await occurrence(a, 'office:3').getByRole('button', {name: 'Acknowledge', exact: true}).click();
                await occurrence(a, 'office:3').getByText('This alert changed. Check it again before acknowledging.', {exact: false}).waitFor();
                assert.equal(peer.reviews.length, stored, 'a stale acknowledgement stores nothing');
                assert.equal(await alertOf(b, 'Warnings'), 'warning', 'nobody stops counting it');
                peer.tick();
                await occurrence(a, 'office:3').getByText('Gateway supply critical.', {exact: false}).waitFor();
                await occurrence(a, 'office:3').getByRole('button', {name: 'Acknowledge', exact: true}).click();
                for (const ui of [a, b]) {
                    await occurrence(ui, 'office:3').getByText(`Acknowledged by ${admin}`, {exact: false}).waitFor();
                    await waitFor(async () => await alertOf(ui, 'Warnings') === 'none', 'acknowledged at the new version');
                }
                assert.deepEqual(peer.reviews.filter(r => r.occurrence_id === 'office:3').map(r => r.change), [0, 0, 2]);
                assert.deepEqual([a, b, c].flatMap(ui => ui.errors), []);
                assert(peer.posts.every(p => p.path === reviewsPath), 'reviews only: no command');
                console.log('PASS', theme, 'shared acknowledge and dismiss on every client, keep-local stays local, recurrence alerts again, restart needs a fresh acknowledgement');
                // The client setting: Settings → Client → Telemetry → alerts.
                await a.tab('Settings');
                await a.page.locator('[data-settings-scope=client],'+'[data-settings-tab="telemetry"]').first().waitFor();if(await a.page.locator('[data-settings-scope=client]').count())await a.page.locator('[data-settings-scope=client]').click();await a.page.locator('[data-settings-tab="telemetry"]').click();
                const setting = a.page.locator('.gs26-alert-review-setting');
                await setting.waitFor();
                const off = setting.getByRole('button', {name: 'Off', exact: true});
                assert.equal(await off.getAttribute('aria-pressed'), 'true', 'default: shared');
                await shots(a, theme, 'client-setting', '.gs26-alert-review-setting');
                await setting.getByRole('button', {name: 'On', exact: true}).click();
                assert.equal(await a.page.evaluate(() => localStorage.getItem('gs26_keep_alert_reviews_local')), 'on');
                console.log('PASS', theme, 'client setting "Keep my own dismissals local" defaults off and saves');
            } finally { await a.close(); await b.close(); await c.close(); }
        }
        // 3. Only the Actions permission offers Acknowledge and Dismiss; a
        // viewer with viewing data alone sees the same rows without them, and
        // a permission change shows or hides them without a reload.
        {
            const peer = station('shared');
            const a = await join(engine, peer, theme, viewer), q = await join(engine, peer, theme, reader);
            const offers = async (ui, tab, id, name) => {
                // A permission change remounts the dashboard; come back to the tab.
                if (!await occurrence(ui, id).isVisible()) await ui.tab(tab);
                return occurrence(ui, id).getByRole('button', {name, exact: true}).count();
            };
            try {
                for (const ui of [a, q]) { await ui.tab('Warnings'); await occurrence(ui, 'office:1').waitFor(); }
                await occurrence(a, 'office:1').getByRole('button', {name: 'Acknowledge', exact: true}).waitFor();
                assert.equal(await offers(q, 'Warnings', 'office:1', 'Acknowledge'), 0, 'a viewer is offered no Acknowledge');
                assert.equal(await q.page.getByRole('button', {name: 'Clear warnings', exact: true}).count(), 0);
                await waitFor(async () => await alertOf(q, 'Warnings') === 'warning', 'the warning still needs attention for the viewer');
                await shots(a, theme, 'alerts-actions-user');
                await shots(q, theme, 'alerts-viewdata-user');
                for (const ui of [a, q]) { await ui.tab('Errors'); await occurrence(ui, 'office:2').waitFor(); }
                await occurrence(a, 'office:2').getByRole('button', {name: 'Dismiss', exact: true}).waitFor();
                assert.equal(await offers(q, 'Errors', 'office:2', 'Dismiss'), 0, 'a viewer is offered no Dismiss');
                assert.equal(await q.page.locator('.gs26-message-history').getByRole('button', {name: 'Acknowledge', exact: true}).count(), 0,
                    'no Errors tab Acknowledge for a viewer');
                await shots(q, theme, 'errors-viewdata-user');
                // Granted in place: the controls appear after the next session read.
                peer.actions.add(reader);
                await waitFor(async () => await offers(q, 'Errors', 'office:2', 'Dismiss') === 1, 'Dismiss appears once granted');
                await shots(q, theme, 'errors-viewdata-user-granted');
                peer.actions.delete(reader);
                await waitFor(async () => await offers(q, 'Errors', 'office:2', 'Dismiss') === 0, 'Dismiss disappears once revoked');
                assert.equal(peer.posts.length, 0, 'a viewer sent nothing');
                assert.deepEqual([a, q].flatMap(ui => ui.errors), []);
                console.log('PASS', theme, 'Acknowledge and Dismiss only with the Actions permission, refreshed in place');
            } finally { await a.close(); await q.close(); }
        }
    }
} finally { await engine.close(); }
