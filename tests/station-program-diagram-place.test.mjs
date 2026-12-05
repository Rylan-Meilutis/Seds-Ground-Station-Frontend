// The audience programme places diagram text with the System overview's rules
// (station_ui/scripts/program-diagram.js `place`, a port of
// src/telemetry_dashboard/live_diagrams/place.rs; docs/live-diagrams.md,
// "Labels and layout"):
// - in every bundled view, with and without its IGT elements and at both text
//   sizes, it places every text, shape and line exactly where the client's
//   exported model (tests/fixtures/live-diagrams/layout-model.json) has it,
//   so the two renderers cannot drift: a change to place.rs rewrites that
//   model and fails here until the port follows;
// - at broadcast size, drawn 1920 and 1280 px wide, no text meets another
//   text, a shape or a line (tests/lib/diagram-overlap.mjs);
// - changing text is wrapped, drawn smaller, then shortened in its slot.
import {test} from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';
import {overlaps} from './lib/diagram-overlap.mjs';
import expandInclude from './lib/expand-include.cjs';

const read = (rel) => fs.readFileSync(new URL(rel, import.meta.url), 'utf8');
const window = {};
vm.runInNewContext(read('../station_ui/scripts/program-diagram.js'), {window, document: {addEventListener() {}}});
const place = window.gsProgramDiagram.place;
// Values from the script's own realm, compared as plain data.
const plain = (v) => JSON.parse(JSON.stringify(v));
const models = JSON.parse(read('./fixtures/live-diagrams/layout-model.json'));
// The views as the station serves them (include expanded).
const topology = (id) => place.normalize(expandInclude.view(id));
const placed = (m) => { const t = topology(m.id); return JSON.parse(JSON.stringify(place.model(t, m.igt, m.program, place.layout(t, m.igt, m.program)))); };

// Equal but for float noise (place::tests `same`): every difference, by path.
function differences(a, b, path = 'model', out = []) {
  if (typeof a === 'number' && typeof b === 'number') { if (Math.abs(a - b) > 0.15) out.push(`${path}: ${a} != ${b}`); }
  else if (Array.isArray(a) && Array.isArray(b)) {
    if (a.length !== b.length) out.push(`${path}: ${a.length} items != ${b.length}`);
    else a.forEach((x, i) => differences(x, b[i], `${path}[${i}]`, out));
  } else if (a && b && typeof a === 'object' && typeof b === 'object') {
    const keys = [...new Set([...Object.keys(a), ...Object.keys(b)])].sort();
    for (const k of keys) if (!(k in a) || !(k in b)) out.push(`${path}.${k} only in ${k in a ? 'the programme' : 'the client'}`); else differences(a[k], b[k], `${path}.${k}`, out);
  } else if (a !== b) out.push(`${path}: ${JSON.stringify(a)} != ${JSON.stringify(b)}`);
  return out;
}

test('the client model covers every bundled view at broadcast size', () => {
  for (const id of ['flight', 'test_fire', 'ground_test', 'network']) assert(models.some((m) => m.id === id && m.program), id);
  assert(models.some((m) => m.id === 'ground_test' && m.igt && m.program), 'the ground test with its rocket');
});

for (const m of models) {
  const name = `${m.id}${m.igt ? ' (IGT)' : ''}${m.program ? ' at broadcast size' : ' at dashboard size'}`;
  test(`${name}: the programme places every text as the System overview does`, () => {
    const found = differences(placed(m), m);
    assert.deepEqual(found, [], `${found.length} differences from the client's model:\n${found.slice(0, 40).join('\n')}`);
  });
  if (!m.program) continue;
  for (const px of [1920, 1280]) {
    test(`${name}, ${px} px wide: no text overlaps`, () => {
      const model = placed(m), scale = px / model.view_box[2], tolerance = Math.min(0.5 / scale, 0.5);
      const found = overlaps(model, {tolerance});
      assert.deepEqual(found, [], `${found.length} overlaps at ${px} px:\n${found.join('\n')}`);
    });
  }
}

test('the reported overlaps are gone from the broadcast flight view', () => {
  const t = topology('flight'), l = place.layout(t, false, true), texts = place.texts(l);
  const box = (id) => texts.find((x) => x.id === id);
  // The vent's actuator letter is clear of the vehicle frame's heading.
  const heading = box('frame:vehicle:label'), letter = box('valve:vent:actuator');
  assert(letter.x1 <= heading.x0 || letter.x0 >= heading.x1 || letter.y1 <= heading.y0 || letter.y0 >= heading.y1, JSON.stringify({heading, letter}));
  // The N2O bottle's text is drawn inside the bottle, wrapped.
  assert(texts.filter((x) => x.inside === 'node:n2o_bottle').length >= 3);
  // GW's status line is not on the umbilical or the fill box's border.
  const found = overlaps(plain(place.model(t, false, true, l))).filter((x) => x.includes('node:gw:status'));
  assert.deepEqual(found, []);
});

test('a changing text wraps, then shrinks, then shortens within its slot', () => {
  const w = place.textWidth('not heard for', 'status', 11);
  const slot = {x: 0, y: 0, anchor: 'middle', style: 'status', size: 11, w, lines: 2};
  assert.deepEqual(plain(place.fit('no report', slot)), {lines: ['no report'], size: 11, cut: false, changed: false});
  assert.deepEqual(plain(place.fit('not heard for 12 min', slot).lines), ['not heard for', '12 min']);
  const one = {...slot, lines: 1, w: place.textWidth('not heard for 1 s', 'status', 11) * 0.9};
  const smaller = place.fit('not heard for 1 s', one);
  assert(smaller.size < 11 && smaller.size >= 9 && !smaller.cut, JSON.stringify(smaller));
  const cut = place.fit('a station summary far longer than any room it could get', one);
  assert(cut.cut && cut.lines[0].endsWith('…') && place.textWidth(cut.lines[0], 'status', cut.size) <= one.w, JSON.stringify(cut));
});

test('a station topology gets the client defaults (node size, edge kind, reading anchor)', () => {
  const t = place.normalize({id: 'x', title: 'X', view_box: [0, 0, 400, 300], nodes: [{id: 'a', kind: 'board', label: 'Board', x: 20, y: 20}],
    edges: [{id: 'e', from: 'a', to: 'a', points: [[110, 45], [200, 45]]}], readings: [{id: 'r', label: 'Volts', x: 20, y: 120, value: {constant: 1}}]});
  assert.deepEqual(plain([t.nodes[0].w, t.nodes[0].h, t.nodes[0].sublabel, t.edges[0].kind, t.readings[0].anchor, t.readings[0].format]), [90, 50, '', 'pipe', 'start', 'number']);
  const l = place.layout(t, false, true);
  assert.equal(l.nodes.a.lines[0].text, 'Board');
  assert(l.readings.r.value.w > 100, 'the value takes the free width');
});

test('placing a view stays cheap (once per topology and IGT flag)', () => {
  const t = topology('flight');
  place.layout(t, false, true);
  const start = performance.now();
  for (let i = 0; i < 5; i++) place.layout(t, false, true);
  const each = (performance.now() - start) / 5;
  assert(each < 300, `${each.toFixed(0)} ms per layout`);
});
