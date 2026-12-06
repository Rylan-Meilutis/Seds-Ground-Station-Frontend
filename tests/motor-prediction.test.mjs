// The station's motor prediction block as the UI reads it (the backend's
// live-prediction contract fixture): every curve the Motor section charts,
// the transition inside the burn, the overlays with their channel ids from
// the station, and predicted against measured carrying its error.
import assert from 'node:assert/strict';
import fs from 'node:fs';

const status = JSON.parse(fs.readFileSync('tests/fixtures/backend-contract/live-prediction/status.json', 'utf8'));
const block = status.motor_prediction;
assert.equal(block.available, true);
const p = block.prediction;
const ids = p.curves.map((c) => c.id);
for (const id of ['thrust', 'chamber_pressure', 'tank_pressure', 'ox_mass_flow', 'fuel_mass_flow', 'of_ratio', 'ox_remaining']) {
  assert(ids.includes(id), `curve ${id}`);
}
for (const c of p.curves) {
  assert(c.points.length > 10 && c.points.length <= 101, `${c.id}: ${c.points.length} points`);
  assert(typeof c.label === 'string' && c.label && typeof c.unit === 'string', c.id);
  for (let i = 1; i < c.points.length; i++) assert(c.points[i][0] >= c.points[i - 1][0], `${c.id} in time order`);
}
const thrust = p.curves.find((c) => c.id === 'thrust').points;
const transition = p.markers.find((m) => m.kind === 'transition');
assert(transition && transition.t_s > thrust[0][0] && transition.t_s < thrust.at(-1)[0], 'the transition is inside the burn');
const ph = p.phases;
assert(Math.abs(ph.total_burn_s - ph.liquid_burn_s - ph.vapour_burn_s) < 0.02);
assert(p.impulse.required_ns > 0 && p.impulse.available_ns > 0);
assert(Math.abs(p.impulse.margin_ns - (p.impulse.available_ns - p.impulse.required_ns)) <= 1);
assert.deepEqual(p.sensitivities.map((s) => s.per), ['per kg', 'per °C', 'per 10 psi']);
// The summary the Actions line and the watch read.
assert.equal(block.summary.required_impulse_ns, p.impulse.required_ns);
assert.equal(block.summary.liquid_burn_s, ph.liquid_burn_s);
// Run kind and the overlays: display context only, channels from the station.
assert(['flight', 'test_fire'].includes(block.run_kind.effective));
assert(['Flight', 'Apogee if flown'].includes(block.run_kind.flight_heading));
for (const o of block.overlays) {
  assert(o.channel.data_type && typeof o.channel.index === 'number', o.id);
  assert(o.predicted.length > 0, o.id);
}
// Measured: the active source's label and predicted against measured.
const m = block.measured;
assert(['load_cell', 'trajectory_weather', 'none'].includes(m.measured_thrust_source));
assert(m.label.length > 0);
for (const r of m.comparison) {
  if (r.predicted != null && r.measured != null) assert(Math.abs(r.error - (r.measured - r.predicted)) < 0.02 + Math.abs(r.predicted) * 1e-6, r.id);
}
console.log('PASS motor prediction block: curves, transition, impulse budget, overlays, measured comparison');
