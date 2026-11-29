// The native apps' page visibility bridge (src/app_visibility.rs BRIDGE_JS):
// the app tells the page when it is backgrounded or minimized, the page tells
// the app what its webview reports.
const {test} = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');

const rust = fs.readFileSync(path.join(__dirname, '../src/app_visibility.rs'), 'utf8');
const start = rust.indexOf('pub(crate) const BRIDGE_JS: &str = r#"');
assert(start >= 0, 'BRIDGE_JS in src/app_visibility.rs');
const bridge = rust.slice(start).split('r#"')[1].split('"#;')[0];

const settle = async () => { for (let i = 0; i < 10; i++) await new Promise(resolve => setImmediate(resolve)); };

function page() {
  const listeners = {document: {}, window: {}};
  const on = target => (type, fn) => { (listeners[target][type] ||= []).push(fn); };
  let webviewState = 'visible';
  class Document {
    get visibilityState() { return webviewState; }
    get hidden() { return webviewState === 'hidden'; }
  }
  const document = new Document();
  document.addEventListener = on('document');
  const events = [];
  document.dispatchEvent = event => { events.push(event.type); for (const fn of listeners.document[event.type] || []) fn(event); return true; };
  const window = {addEventListener: on('window')};
  const sent = [];
  const inbox = [];
  let wake = null;
  const dioxus = {
    send: value => sent.push(value),
    recv: () => new Promise(resolve => { if (inbox.length) resolve(inbox.shift()); else wake = resolve; }),
  };
  const context = vm.createContext({window, document, Document, dioxus, Event: class { constructor(type) { this.type = type; } }, Object, String});
  const app = value => { if (wake) { const w = wake; wake = null; w(value); } else inbox.push(value); };
  const webview = state => {
    webviewState = state;
    // The browser's own event, as the webview fires it.
    for (const fn of listeners.document.visibilitychange || []) fn({type: 'visibilitychange'});
  };
  return {context, document, sent, events, app, webview, run: () => vm.runInContext(bridge, context)};
}

test('reports the webview visibility once, then only changes', async () => {
  const p = page(); p.run(); await settle();
  assert.deepEqual(p.sent, [true]);
  p.webview('hidden'); p.webview('hidden'); p.webview('visible');
  assert.deepEqual(p.sent, [true, false, true]);
});

test('the app backgrounded or minimized hides the page for its scripts', async () => {
  const p = page(); p.run(); await settle();
  assert.equal(p.document.visibilityState, 'visible');
  assert.equal(p.document.hidden, false);
  p.app(true); await settle();
  assert.equal(p.document.visibilityState, 'hidden');
  assert.equal(p.document.hidden, true);
  assert.deepEqual(p.events, ['visibilitychange'], 'scripts that pause for hidden tabs are told');
  p.app(true); await settle();
  assert.deepEqual(p.events, ['visibilitychange'], 'no repeat for the same state');
  p.app(false); await settle();
  assert.equal(p.document.visibilityState, 'visible');
  assert.deepEqual(p.events, ['visibilitychange', 'visibilitychange']);
  assert.deepEqual(p.sent, [true], 'the app is not echoed its own state');
});

test('the webview hiding by itself still shows through, and no extra event fires', async () => {
  const p = page(); p.run(); await settle();
  p.webview('hidden');
  assert.equal(p.document.visibilityState, 'hidden');
  p.app(true); await settle();
  assert.deepEqual(p.events, [], 'already hidden for the page');
  p.app(false); await settle();
  assert.equal(p.document.visibilityState, 'hidden', 'the webview still hides it');
  assert.deepEqual(p.events, []);
});

test('a newer bridge (after the app remounts) retires the old one', async () => {
  const p = page(); p.run(); await settle();
  p.run(); await settle();
  assert.deepEqual(p.sent, [true, true], 'each bridge reports once');
  p.webview('hidden');
  assert.deepEqual(p.sent, [true, true, false], 'only the current bridge reports');
});
