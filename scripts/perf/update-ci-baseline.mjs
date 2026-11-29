// Builds scripts/perf/baseline-ci.json, the baseline the perf-smoke CI job
// checks against, from the job's own results.
//
//   node scripts/perf/update-ci-baseline.mjs [--out FILE] RESULTS...
//
// RESULTS are perf-results.json files written by perf-smoke.mjs --out (the
// perf-smoke artifact of a CI run), or directories searched for them. The
// baseline is the median of each scenario/window/metric across the files. The
// CI runner draws WebGL in software and its Chrome is not the local one, so
// GL-heavy windows cost differently there than on a developer machine;
// scripts/perf/baseline.json stays the local baseline.
//
// The absolute ceilings are copied from scripts/perf/baseline.json: they hold on
// any machine. A median above a ceiling (a run from before a fix) is recorded
// as the ceiling, which gates that metric anyway.
//
// Refresh after an intended change in cost, once a few CI runs of it are in:
//   gh run download RUN_ID -R OWNER/REPO -n perf-smoke -D ci-perf/RUN_ID   (per run)
//   node scripts/perf/update-ci-baseline.mjs ci-perf
// and commit scripts/perf/baseline-ci.json with the change.
import fs from 'node:fs';
import path from 'node:path';
import {fileURLToPath, pathToFileURL} from 'node:url';
import {medianRuns} from './budget.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));

/** The ceiling that applies to a window (by name, or its suffix after ':'). */
function ceilingFor(ceilings, window) {
  const kind = window.includes(':') ? window.split(':').pop() : window;
  return ceilings[window] || ceilings[kind] || {};
}

/**
 * results: perf-results.json contents ({meta, scenarios}); local: the local
 * baseline (for its ceilings). Returns the CI baseline object.
 */
export function buildCiBaseline(results, local) {
  if (!results.length) throw new Error('no perf results given');
  const ceilings = local.ceilings || {};
  const {scenarios} = medianRuns(results);
  for (const data of Object.values(scenarios)) for (const [window, metrics] of Object.entries(data.windows)) {
    const ceiling = ceilingFor(ceilings, window);
    for (const [metric, value] of Object.entries(metrics)) if (metric in ceiling && value > ceiling[metric]) metrics[metric] = ceiling[metric];
  }
  const first = results[0].meta || {};
  return {
    meta: {
      seconds: first.seconds, rate: first.rate, results: results.length,
      runs: results.map(r => r.meta?.runs ?? null),
      from: results.map(r => r.meta?.at ?? null),
      note: `medians of ${results.length} CI perf-smoke results (ubuntu-24.04, the runner's Google Chrome, software WebGL); ceilings copied from baseline.json; refresh with node scripts/perf/update-ci-baseline.mjs <downloaded perf-smoke artifacts>`,
    },
    ceilings,
    scenarios,
  };
}

/** perf-results.json files under each argument (a file or a directory). */
export function findResults(args) {
  const out = [];
  const walk = p => {
    if (fs.statSync(p).isDirectory()) for (const e of fs.readdirSync(p).sort()) walk(path.join(p, e));
    else if (path.basename(p) === 'perf-results.json' || args.includes(p)) out.push(p);
  };
  for (const a of args) walk(a);
  return out;
}

if (process.argv[1] && import.meta.url === pathToFileURL(path.resolve(process.argv[1])).href) {
  const argv = process.argv.slice(2);
  let out = path.join(here, 'baseline-ci.json');
  const inputs = [];
  for (let i = 0; i < argv.length; i++) {
    if (argv[i] === '--out') out = path.resolve(argv[++i]);
    else if (argv[i] === '-h' || argv[i] === '--help') { console.log(fs.readFileSync(fileURLToPath(import.meta.url), 'utf8').split('\nimport ')[0]); process.exit(0); }
    else inputs.push(argv[i]);
  }
  const files = findResults(inputs);
  if (!files.length) { console.error('no perf-results.json given or found; see --help'); process.exit(2); }
  const local = JSON.parse(fs.readFileSync(path.join(here, 'baseline.json'), 'utf8'));
  const baseline = buildCiBaseline(files.map(f => JSON.parse(fs.readFileSync(f, 'utf8'))), local);
  const missing = Object.keys(local.scenarios || {}).filter(s => !baseline.scenarios[s]);
  if (missing.length) console.error(`warning: no CI results for ${missing.join(', ')}`);
  fs.writeFileSync(out, JSON.stringify(baseline, null, 1) + '\n');
  console.log(`${path.relative(process.cwd(), out) || out}: medians of ${files.length} results`);
}
