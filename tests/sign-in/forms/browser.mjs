// Local Playwright form integration test. Persist only the redacted receipt.
import fs from 'node:fs/promises';
import path from 'node:path';
import { networkInterfaces } from 'node:os';
import { createHash } from 'node:crypto';
import { runFormChecks } from './driver.mjs';
import { origin } from './station.mjs';

const scenarios = ['round-trip', 'expiry', 'late-read'];
const countNames = [
    'challenge', 'login', 'logout', 'expired401', 'guestReads', 'signedReads',
    'held', 'delivered', 'cancelled', 'blockedReads', 'blockedLookups', 'badAuth',
    'otherMutations', 'foreignRequests', 'otherSockets', 'blockedDevSockets',
    'blockedForeignSockets', 'blockedPathSockets', 'blockedQuerySockets',
    'blockedCredentialSockets', 'guestSockets', 'signedSockets', 'retiredSockets',
    'socketWrites', 'pageErrors', 'routeErrors',
];

async function loadSealedAssets() {
    const bundle = await fs.realpath(process.env.GS_UI_BUNDLE);
    const manifest = process.env.GS_UI_MANIFEST || path.join(bundle, '..', 'served.sha256');
    const entries = (await fs.readFile(manifest, 'utf8')).trim().split('\n');
    const assets = new Map();
    for (const line of entries) {
        const match = /^([a-f0-9]{64})  \.(\/[A-Za-z0-9._/-]+)$/.exec(line);
        if (!match) throw Error();
        const [, digest, urlPath] = match;
        const parts = urlPath.slice(1).split('/');
        if (parts.some(part => !part || part === '.' || part === '..') || assets.has(urlPath)) throw Error();
        const file = await fs.realpath(path.join(bundle, ...parts));
        if (!file.startsWith(bundle + path.sep)) throw Error();
        const bytes = await fs.readFile(file);
        if (createHash('sha256').update(bytes).digest('hex') !== digest) throw Error();
        assets.set(urlPath, bytes);
    }
    if (!assets.has('/index.html')) throw Error();
    return assets;
}

async function checkCrypto(browser) {
    const context = await browser.newContext({ serviceWorkers: 'block', acceptDownloads: false });
    try {
        await context.routeWebSocket('**/*', socket => socket.close());
        await context.route('**/*', route => route.request().url() === origin + '/'
            ? route.fulfill({ contentType: 'text/html', body: '<!doctype html><title>Preflight</title>' })
            : route.abort('blockedbyclient'));
        const page = await context.newPage();
        await page.goto(origin + '/');
        return await page.evaluate(() => ({
            secureContext: window.isSecureContext,
            getRandomValues: typeof window.crypto?.getRandomValues === 'function',
            subtle: typeof window.crypto?.subtle === 'object',
            webAssembly: typeof WebAssembly === 'object',
        }));
    } finally {
        await context.close();
    }
}

function redact(cases, checks) {
    if (cases.length !== scenarios.length || cases.some((item, i) => item.name !== scenarios[i])) throw Error();
    if (checks.some(({ id, passed }) => !/^[a-z-]+\/[a-z-]+$/.test(id) ||
        !scenarios.includes(id.split('/')[0]) || typeof passed !== 'boolean')) throw Error();
    return {
        cases: cases.map(({ name, counts }) => ({
            name,
            counts: Object.fromEntries(countNames.map(key => {
                if (!Number.isSafeInteger(counts[key]) || counts[key] < 0) throw Error();
                return [key, counts[key]];
            })),
        })),
        checks: checks.map(({ id, passed }) => ({ id, passed })),
        incomplete: checks.filter(({ id }) => id.includes('/incomplete-')).map(({ id }) => id),
        total: checks.length,
        passed: checks.filter(check => check.passed).length,
        failed: checks.filter(check => !check.passed).length,
    };
}

let stage = 'inputs', browser, artifact;
const receipt = {};
try {
    if (process.env.DEBUG || process.env.PWDEBUG || process.env.NODE_DEBUG || process.env.PW_TEST_DEBUG_PROTOCOL) throw Error();
    if (Object.values(networkInterfaces()).flat().some(address => address && !address.internal)) throw Error();
    const output = await fs.realpath(process.env.GS_UI_ARTIFACTS);
    artifact = await fs.open(path.join(output, 'receipt.json'), 'wx', 0o600);
    stage = 'asset-manifest';
    const assets = await loadSealedAssets();
    receipt.assetCount = assets.size;
    stage = 'browser-start';
    const moduleName = process.env.PLAYWRIGHT_MODULE || 'playwright';
    if (/^[a-z][a-z0-9+.-]*:/i.test(moduleName) && !moduleName.startsWith('file:')) throw Error();
    const { chromium } = await import(moduleName);
    browser = await chromium.launch({
        headless: true,
        executablePath: process.env.CHROME_BINARY || undefined,
        args: ['--disable-background-networking', '--disable-sync', '--no-first-run', '--host-resolver-rules=MAP * ~NOTFOUND'],
    });
    receipt.chromium = browser.version().replace(/[^0-9.]/g, '');
    stage = 'browser-crypto-preflight';
    receipt.crypto = await checkCrypto(browser);
    if (Object.values(receipt.crypto).some(value => value !== true)) throw Error();
    stage = 'form-flow';
    const { cases, checks } = await runFormChecks(browser, assets);
    Object.assign(receipt, redact(cases, checks));
    process.exitCode = receipt.incomplete.length ? 2 : receipt.failed ? 1 : 0;
} catch {
    receipt.failureStage = stage;
    process.exitCode = 2;
} finally {
    try { await browser?.close(); } catch { receipt.failureStage = 'browser-close'; process.exitCode = 2; }
    if (artifact) {
        try { await artifact.writeFile(JSON.stringify(receipt, null, 2) + '\n'); }
        catch { process.exitCode = 2; }
        finally { await artifact.close(); }
    }
}
