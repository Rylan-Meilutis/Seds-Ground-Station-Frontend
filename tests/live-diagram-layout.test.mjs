// The System overview's layout model (src/telemetry_dashboard/live_diagrams/place.rs,
// exported to tests/fixtures/live-diagrams/layout-model.json by its Rust test):
// in every bundled view, at the dashboard's and the broadcast text size and
// with and without the IGT elements, no text meets another text, a shape or a
// line, and text drawn inside a node stays inside it. Checked at desktop, mid
// and phone widths (half a screen pixel of tolerance, never more than a
// quarter of a view-box unit beyond the strict check), with this file's own
// geometry, not the client's.
import {test} from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import {overlaps} from './lib/diagram-overlap.mjs';

const models = JSON.parse(fs.readFileSync(new URL('./fixtures/live-diagrams/layout-model.json', import.meta.url), 'utf8'));
const WIDTHS = {desktop: 1440, mid: 900, phone: 390};

test('the model covers every bundled view', () => {
  const ids = new Set(models.map((m) => m.id));
  for (const id of ['flight', 'test_fire', 'ground_test', 'network']) assert(ids.has(id), id);
  assert(models.some((m) => m.id === 'ground_test' && m.igt), 'the ground test with its rocket');
  assert(models.some((m) => m.program), 'broadcast size');
  for (const m of models) assert(m.texts.length > 10 && m.shapes.length > 5 && m.lines.length > 3, m.id);
});

for (const m of models) {
  for (const [name, px] of Object.entries(WIDTHS)) {
    test(`${m.id}${m.igt ? ' (IGT)' : ''}${m.program ? ' at broadcast size' : ''}, ${name} width: no text overlaps`, () => {
      const scale = px / m.view_box[2];
      const tolerance = Math.min(0.5 / scale, 0.5);
      const found = overlaps(m, {tolerance});
      assert.deepEqual(found, [], `${found.length} overlaps at ${px} px:\n${found.join('\n')}`);
    });
  }
}

test('the check reports the pair: a status line on a link, a value on a frame line, text out of its shape', () => {
  const m = structuredClone(models.find((x) => x.id === 'flight' && !x.program));
  // GW's status where build 44 drew it: under the board, on the umbilical
  // and the fill box's border.
  const status = m.texts.find((t) => t.id === 'node:gw:status');
  Object.assign(status, {y0: 637.6, y1: 648.6});
  const bottle = m.texts.find((t) => t.inside === 'node:n2o_bottle');
  bottle.x0 -= 40;
  const value = m.texts.find((t) => t.id === 'reading:pyro_drogue:value');
  value.x1 += 80;
  const found = overlaps(m);
  for (const needle of [
    'text node:gw:status "(status)" overlaps line edge:gs_fill',
    'text node:gw:status "(status)" overlaps line frame:ground',
    `text ${bottle.id} "${bottle.text}" leaves its shape node:n2o_bottle`,
    'text reading:pyro_drogue:value "(value)" overlaps line frame:bay',
  ]) assert(found.includes(needle), `${needle}\nin\n${found.join('\n')}`);
});
