// The bundled topology files as the station serves them: `include` expanded
// by the rule of src/telemetry_dashboard/live_diagrams/include.rs and
// GroundStation `diagrams::expand_includes` (docs/live-diagrams.md,
// "Include"). The programme only ever receives expanded views; the tests
// that read the files directly expand them here first.
'use strict';
const fs = require('fs');
const path = require('path');

const DIR = path.join(__dirname, '../../src/telemetry_dashboard/live_diagrams/topologies');
const LISTS = ['fluids', 'frames', 'nodes', 'valves', 'edges', 'readings'];

function expand(list) {
  const sources = JSON.parse(JSON.stringify(list));
  return list.map((view) => {
    if (!view.include || !view.include.length) return view;
    const out = JSON.parse(JSON.stringify(view));
    delete out.include;
    for (const item of view.include) {
      const source = sources.find((s) => s.id === item.view);
      if (!source) throw new Error(`${view.id}: include: unknown view \`${item.view}\``);
      if (source.include && source.include.length) throw new Error(`${view.id}: include: \`${item.view}\` includes other views itself`);
      const frames = item.frames.map((name) => {
        const f = (source.frames || []).find((x) => x.id === name);
        if (!f) throw new Error(`${view.id}: include: \`${item.view}\` has no frame \`${name}\``);
        return f;
      });
      const inside = (x, y) => frames.some((f) => x >= f.x && x <= f.x + f.w && y >= f.y && y <= f.y + f.h);
      const taken = new Set(LISTS.flatMap((l) => (out[l] || []).map((i) => i.id)));
      const push = (list, item) => { if (taken.has(item.id)) return false; taken.add(item.id); (out[list] = out[list] || []).push(item); return true; };
      for (const f of frames) push('frames', f);
      const copied = new Set();
      for (const list of ['nodes', 'valves', 'readings']) {
        for (const item of source[list] || []) if (inside(item.x, item.y) && push(list, item) && list === 'nodes') copied.add(item.id);
      }
      const nodes = new Set((out.nodes || []).map((n) => n.id)), valves = new Set((out.valves || []).map((v) => v.id));
      for (const e of source.edges || []) {
        if ((copied.has(e.from) || copied.has(e.to)) && nodes.has(e.from) && nodes.has(e.to) && (e.through || []).every((v) => valves.has(v))) push('edges', e);
      }
    }
    return out;
  });
}

// Every bundled view, expanded, sorted by file name.
function bundled() {
  return expand(fs.readdirSync(DIR).filter((f) => f.endsWith('.json')).sort().map((f) => JSON.parse(fs.readFileSync(path.join(DIR, f), 'utf8'))));
}

const view = (id) => bundled().find((t) => t.id === id);

module.exports = { expand, bundled, view };
