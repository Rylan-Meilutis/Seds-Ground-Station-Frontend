// The performance smoke's regression check (scripts/perf/budget.mjs) and its
// stored baseline: counts gate with a tolerance plus slack, idle and hidden
// windows have absolute ceilings, durations gate only when asked.
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import {compare, limitFor, medianRuns} from '../scripts/perf/budget.mjs';

const base = {scenarios: {dashboard: {windows: {live: {raf: 10, timers: 20, taskMs: 50, nodes: 1000}, hidden: {timers: 5, raf: 0}}}},
  ceilings: {hidden: {raf: 0.5, timers: 8}}};

test('counts within tolerance plus slack pass, beyond fail', () => {
  assert.equal(limitFor('raf', 10, 0.5), 18);
  assert.equal(limitFor('heapGrowthMB', -6, 0.5), 8, 'a shrinking heap still allows the slack');
  const ok = compare(base, {scenarios: {dashboard: {windows: {live: {raf: 18, timers: 33, taskMs: 500, nodes: 1700}}}}});
  assert.deepEqual(ok.failures, []);
  const bad = compare(base, {scenarios: {dashboard: {windows: {live: {raf: 19, timers: 20, taskMs: 50, nodes: 1000}}}}});
  assert.equal(bad.failures.length, 1);
  assert.match(bad.failures[0], /dashboard live raf: 19 > 18/);
});

test('durations gate only with gateTime', () => {
  const run = {scenarios: {dashboard: {windows: {live: {raf: 10, timers: 20, taskMs: 500, nodes: 1000}}}}};
  assert.deepEqual(compare(base, run).failures, []);
  assert.equal(compare(base, run, {gateTime: true}).failures.length, 1);
});

test('hidden windows obey absolute ceilings whatever the baseline', () => {
  const run = {scenarios: {dashboard: {windows: {hidden: {raf: 1, timers: 7}}}}};
  const {failures} = compare(base, run);
  assert.deepEqual(failures, ['dashboard hidden raf: 1 > 0.5 (baseline 0)']);
  // A scenario without a baseline is still held to the ceilings.
  const fresh = compare(base, {scenarios: {other: {windows: {hidden: {timers: 9}}}}});
  assert.equal(fresh.failures.length, 1);
});

test('medians across runs', () => {
  const run = v => ({scenarios: {s: {windows: {w: {raf: v}}}}});
  assert.equal(medianRuns([run(1), run(9), run(3)]).scenarios.s.windows.w.raf, 3);
  assert.equal(medianRuns([run(2), run(4)]).scenarios.s.windows.w.raf, 3);
});

test('the stored baseline covers every scenario window and is internally within budget', () => {
  const baseline = JSON.parse(fs.readFileSync(new URL('../scripts/perf/baseline.json', import.meta.url), 'utf8'));
  for (const name of ['dashboard', 'data-charts', 'map-2d', 'map-3d', 'network-topology', 'layout-editor', 'live-diagrams'])
    assert(baseline.scenarios[name]?.windows, 'baseline has ' + name);
  assert(baseline.ceilings?.hidden && baseline.ceilings?.idle, 'idle and hidden ceilings');
  assert.deepEqual(compare(baseline, baseline).failures, [], 'the baseline passes its own ceilings');
});
