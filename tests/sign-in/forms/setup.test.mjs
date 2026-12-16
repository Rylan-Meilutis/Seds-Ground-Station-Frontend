import assert from 'node:assert/strict';
import test from 'node:test';
import {runFormChecks} from './driver.mjs';

test('partial form setup closes every context and preserves each case in the receipt', async t => {
    const timers = new Set();
    const started = t.mock.method(globalThis, 'setInterval', () => {
        const timer = {};
        timers.add(timer);
        return timer;
    });
    t.mock.method(globalThis, 'clearInterval', timer => timers.delete(timer));

    const failures = ['navigation', 'route', 'newPage'];
    const closed = [];
    let blockedSockets = 0;
    const diagnostic = 'synthetic setup diagnostic excluded from the receipt';
    const browser = {
        async newContext() {
            const failure = failures.shift();
            return {
                async addInitScript() {},
                async routeWebSocket(pattern, handleSocket) {
                    assert.equal(pattern, '**/*');
                    if (failure === 'newPage') {
                        handleSocket({
                            url: () => 'wss://outside.invalid/ws',
                            close: () => { blockedSockets++; },
                        });
                    }
                },
                async route() {
                    if (failure === 'route') throw Error(diagnostic);
                },
                async newPage() {
                    if (failure === 'newPage') throw Error(diagnostic);
                    return {on() {}, setDefaultTimeout() {}, async goto() { throw Error(diagnostic); }};
                },
                async close() { closed.push(failure); },
            };
        },
    };
    const result = await runFormChecks(browser, new Map([['/index.html', Buffer.alloc(0)]]));
    assert.equal(result.passed, false);
    assert.deepEqual(closed, ['navigation', 'route', 'newPage']);
    assert.equal(started.mock.callCount(), 1);
    assert.equal(timers.size, 0);
    assert.deepEqual(result.cases.map(c => c.name), ['round-trip', 'expiry', 'late-read']);
    assert.deepEqual(result.checks.filter(c => !c.passed).map(c => c.id), [
        'round-trip/incomplete-guest-view', 'expiry/incomplete-setup', 'late-read/incomplete-setup',
    ]);
    assert.ok(result.checks.some(c => c.id === 'round-trip/no-adapter-errors' && c.passed));
    assert.equal(blockedSockets, 1);
    assert.deepEqual(result.cases.map(c => c.counts.blockedForeignSockets), [0, 0, 1]);
    assert.ok(!JSON.stringify(result).includes(diagnostic));
});
