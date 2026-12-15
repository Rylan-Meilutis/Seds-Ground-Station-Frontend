// Real application assets served with the existing isolated dashboard fixture.
import fs from 'node:fs';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
const common = fs.readFileSync('tests/dashboard-customization.mjs', 'utf8');
let fixture = common.slice(0, common.indexOf('try{\n  const context='));
fixture = fixture.replace("from './reset-confirmation-owned-shield.mjs'",
    'from ' + JSON.stringify(pathToFileURL(path.resolve('tests/reset-confirmation-owned-shield.mjs')).href));
fixture = fixture.replace("process.env.PLAYWRIGHT_MODULE || 'playwright'",
    JSON.stringify(process.env.PLAYWRIGHT_MODULE ? pathToFileURL(path.resolve(process.env.PLAYWRIGHT_MODULE)).href : import.meta.resolve('playwright')));
fixture += 'export {origin, browser, server, session};';
export const {origin, browser, server, session} = await import('data:text/javascript;base64,' + Buffer.from(fixture).toString('base64'));
