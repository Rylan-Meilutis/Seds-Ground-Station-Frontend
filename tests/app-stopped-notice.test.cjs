// The "app has stopped" notice (src/app_stopped.rs WATCHDOG_JS,
// docs/app-stopped-notice.md): a page script outside the app's own code shows
// a notice when the app's beat stops while the page is on screen. It only
// shows text: it sends nothing, Abort included.
const {test} = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');

const rust = fs.readFileSync(path.join(__dirname, '../src/app_stopped.rs'), 'utf8');
const start = rust.indexOf('pub(crate) const WATCHDOG_JS: &str = r#"');
assert(start >= 0, 'WATCHDOG_JS in src/app_stopped.rs');
const watchdog = rust.slice(start).split('r#"')[1].split('"#;')[0];

const settle = async () => { for (let i = 0; i < 10; i++) await new Promise(resolve => setImmediate(resolve)); };

function page({native = false} = {}) {
  let clock = 0;
  const timers = new Map();
  let nextTimer = 1;
  const listeners = {};
  const nodes = [];
  const sent = [];
  const network = [];
  let reloads = 0;
  function element(tag) {
    const el = {
      tagName: tag.toUpperCase(), children: [], attributes: {}, style: {}, textContent: '', hidden: false,
      parent: null, onclick: null,
      setAttribute(name, value) { this.attributes[name] = String(value); },
      appendChild(child) { child.parent = this; this.children.push(child); return child; },
      addEventListener(type, fn) { if (type === 'click') this.onclick = fn; },
      remove() { if (this.parent) { this.parent.children = this.parent.children.filter(c => c !== this); this.parent = null; } },
    };
    nodes.push(el);
    return el;
  }
  const body = element('body');
  let state = 'visible';
  const document = {
    body,
    get visibilityState() { return state; },
    get hidden() { return state === 'hidden'; },
    createElement: element,
    getElementById: id => body.children.find(c => c.id === id) || null,
    addEventListener: (type, fn) => { (listeners[type] ||= []).push(fn); },
  };
  const window = {
    __gs26_app_stopped_native: native,
    location: {reload: () => { reloads++; }},
    addEventListener: (type, fn) => { (listeners[type] ||= []).push(fn); },
  };
  const inbox = [];
  let wake = null;
  let closed = false;
  const dioxus = {
    send: value => sent.push(value),
    recv: () => new Promise((resolve, reject) => {
      if (closed) reject(new Error('closed'));
      else if (inbox.length) resolve(inbox.shift());
      else wake = {resolve, reject};
    }),
  };
  const refuse = name => (...args) => { network.push([name, ...args]); throw new Error(`${name} used`); };
  const context = vm.createContext({
    window, document, dioxus, Object, String, Number, Math, Date, Promise,
    performance: {now: () => clock},
    setInterval: (fn, ms) => { const id = nextTimer++; timers.set(id, {fn, ms, due: clock + ms}); return id; },
    clearInterval: id => { timers.delete(id); },
    setTimeout: (fn, ms) => { const id = nextTimer++; timers.set(id, {fn, ms, due: clock + ms, once: true}); return id; },
    clearTimeout: id => { timers.delete(id); },
    fetch: refuse('fetch'), XMLHttpRequest: refuse('XMLHttpRequest'), WebSocket: refuse('WebSocket'),
    navigator: {sendBeacon: refuse('sendBeacon')},
  });
  const say = value => { if (wake) { const w = wake; wake = null; w.resolve(value); } else inbox.push(value); };
  const beat = () => say(true);
  // Runs the page's timers up to `ms` later. `paused` skips them, as a frozen
  // or busy page would, and fires once at the end, late.
  const advance = async (ms, {paused = false} = {}) => {
    const end = clock + ms;
    if (paused) { clock = end; }
    while (true) {
      const due = [...timers.entries()].filter(([, t]) => t.due <= end).sort((a, b) => a[1].due - b[1].due)[0];
      if (!due) break;
      const [id, t] = due;
      clock = Math.max(clock, t.due);
      if (t.once) timers.delete(id); else t.due = paused ? clock + t.ms : t.due + t.ms;
      t.fn();
      await settle();
      if (paused) break;
    }
    clock = end;
    await settle();
  };
  const notice = () => body.children.find(c => c.id === 'gs26-app-stopped') || null;
  const text = el => !el ? '' : [el.textContent, ...el.children.map(text)].join(' ');
  return {
    context, sent, network, beat, say, advance, notice, text: () => text(notice()),
    setVisible: visible => { state = visible ? 'visible' : 'hidden'; for (const fn of listeners.visibilitychange || []) fn({type: 'visibilitychange'}); },
    close: () => { closed = true; if (wake) { const w = wake; wake = null; w.reject(new Error('closed')); } },
    reloads: () => reloads,
    button: () => { const find = el => el.tagName === 'BUTTON' ? el : el.children.map(find).find(Boolean); return notice() && find(notice()); },
    run: () => vm.runInContext(watchdog, context),
  };
}

// Beats every second for `seconds`.
async function beating(p, seconds) {
  for (let i = 0; i < seconds; i++) { p.beat(); await p.advance(1000); }
}

test('no notice while the app beats', async () => {
  const p = page(); p.run(); await settle();
  await beating(p, 60);
  assert.equal(p.notice(), null);
});

test('the notice shows once the beat stops, and says Abort cannot be sent from here', async () => {
  const p = page(); p.run(); await settle();
  await beating(p, 5);
  await p.advance(5000);
  assert.equal(p.notice(), null, 'a few missed beats are not a stop');
  await p.advance(5000);
  const n = p.notice();
  assert(n, 'the notice is on screen after the beat stopped');
  assert.equal(n.attributes.role, 'alert');
  assert.match(p.text(), /stopped/i);
  assert.match(p.text(), /Abort/);
  assert.match(p.text(), /another device/i);
});

test('the web notice reloads the page; it sends nothing', async () => {
  const p = page(); p.run(); await settle();
  await p.advance(15000);
  const button = p.button();
  assert(button, 'a Reload button on the web');
  assert.match(button.textContent, /Reload/);
  button.onclick();
  assert.equal(p.reloads(), 1);
  assert.deepEqual(p.sent, [], 'nothing goes to the app');
  assert.deepEqual(p.network, [], 'nothing goes to the station');
});

test('the native notice says to reopen the app and has no reload button', async () => {
  const p = page({native: true}); p.run(); await settle();
  await p.advance(15000);
  assert(p.notice());
  assert.match(p.text(), /close the app/i);
  assert.equal(p.button(), undefined);
});

test('the notice goes away when the beat comes back', async () => {
  const p = page(); p.run(); await settle();
  await p.advance(15000);
  assert(p.notice());
  p.beat(); await settle();
  assert.equal(p.notice(), null);
});

test('a closed channel from the app counts as stopped', async () => {
  const p = page(); p.run(); await settle();
  await beating(p, 3);
  p.close(); await settle();
  await p.advance(15000);
  assert(p.notice());
  assert.deepEqual(p.network, []);
});

test('a hidden page never shows it; coming back gives the app time to beat', async () => {
  const p = page(); p.run(); await settle();
  await beating(p, 3);
  p.setVisible(false);
  await p.advance(120000);
  assert.equal(p.notice(), null, 'hidden: no judgement');
  p.setVisible(true);
  await p.advance(3000);
  assert.equal(p.notice(), null, 'back on screen: a grace period first');
  p.beat(); await p.advance(1000);
  assert.equal(p.notice(), null);
});

test('a page that was itself paused (background, long task) does not blame the app', async () => {
  const p = page(); p.run(); await settle();
  await beating(p, 3);
  await p.advance(60000, {paused: true});
  assert.equal(p.notice(), null, 'the late tick restarts the count');
  p.beat(); await p.advance(1000);
  assert.equal(p.notice(), null);
});

test('a newer watchdog (new document) retires the older one', async () => {
  const p = page(); p.run(); await settle();
  p.run(); await settle();
  await beating(p, 30);
  assert.equal(p.notice(), null, 'the older one stops judging once replaced');
});

test('the script itself names no transport', () => {
  for (const word of ['fetch', 'XMLHttpRequest', 'WebSocket', 'sendBeacon', 'dioxus.send', '/api/', 'Abort"', "'Abort'"]) {
    assert(!watchdog.includes(word), `WATCHDOG_JS must not contain ${word}`);
  }
});

// The native panic hook (src/app_stopped.rs note_panic) sends "stopped" at
// once instead of waiting for the beat to go missing.
test('a panic report shows the notice at once, and later beats do not hide it', async () => {
  const p = page({native: true}); p.run(); await settle();
  await beating(p, 3);
  p.say('stopped'); await settle();
  assert(p.notice(), 'shown without waiting 8 s');
  assert.match(p.text(), /close the app/i);
  await beating(p, 30);
  assert(p.notice(), 'still shown: the app has to be reopened');
  assert.deepEqual(p.sent, []);
  assert.deepEqual(p.network, []);
});

test('a panic report on a hidden page shows once the page is on screen', async () => {
  const p = page({native: true}); p.run(); await settle();
  p.setVisible(false);
  p.say('stopped'); await settle();
  p.setVisible(true);
  await p.advance(1000);
  assert(p.notice());
});
