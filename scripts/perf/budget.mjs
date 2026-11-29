// Regression check for the performance smoke: compares a run against the
// stored baseline (scripts/perf/baseline.json).
//
// Gated metrics are counts per second (what the app asked the browser to do)
// and heap/DOM growth, which hold steady on a busy machine. A metric fails
// when it exceeds baseline * (1 + tolerance) + slack. Idle and hidden windows
// also have absolute ceilings: with nothing changing or nothing visible the
// page must stay near zero work whatever the baseline says. Wall-clock
// durations (task/script/layout ms per second) are reported, and gated only
// when asked (gateTime), with a wider tolerance.

/** Count metrics: absolute slack added to the relative tolerance. Long tasks
 * are reported but not gated: they depend on the machine's speed. */
export const COUNT_SLACK = {
  raf: 3, timers: 4, mutations: 20, gl: 6, canvas2d: 60, layouts: 2, styles: 2,
};
/** Growth metrics over the window (garbage collection timing moves the heap). */
export const GROWTH_SLACK = {heapGrowthMB: 8, nodes: 300};
/** Durations, gated only with gateTime. */
export const TIME_SLACK = {taskMs: 25, scriptMs: 20, layoutMs: 5, styleMs: 5, msPerFrame: 4};

const ALL = {...COUNT_SLACK, ...GROWTH_SLACK, ...TIME_SLACK};

export function limitFor(metric, base, tolerance) {
  const slack = ALL[metric] ?? 0;
  const rel = metric in TIME_SLACK ? tolerance * 2 : tolerance;
  // A window whose heap shrank (garbage collected) is not a budget below zero.
  return Math.max(0, base) * (1 + rel) + slack;
}

/**
 * baseline/current: {scenarios: {name: {windows: {window: {metric: number}}}}}
 * ceilings: {window-kind: {metric: max}} where window-kind matches a window
 * name or its suffix after ':' (e.g. "idle", "hidden").
 * Returns {failures: [string], rows: [{scenario, window, metric, base, value, limit, ok}]}.
 */
export function compare(baseline, current, {tolerance = 0.5, gateTime = false, ceilings = baseline.ceilings || {}} = {}) {
  const failures = [], rows = [];
  for (const [scenario, run] of Object.entries(current.scenarios || {})) {
    const base = baseline.scenarios?.[scenario];
    for (const [window, metrics] of Object.entries(run.windows || {})) {
      const baseWindow = base?.windows?.[window];
      const kind = window.includes(':') ? window.split(':').pop() : window;
      const ceiling = ceilings[window] || ceilings[kind] || {};
      for (const [metric, value] of Object.entries(metrics)) {
        if (typeof value !== 'number' || !Number.isFinite(value)) continue;
        const gated = metric in COUNT_SLACK || metric in GROWTH_SLACK || (gateTime && metric in TIME_SLACK);
        const baseValue = baseWindow?.[metric];
        let limit = Infinity;
        if (gated && typeof baseValue === 'number') limit = limitFor(metric, baseValue, tolerance);
        if (metric in ceiling) limit = Math.min(limit, ceiling[metric]);
        const ok = !(value > limit);
        rows.push({scenario, window, metric, base: baseValue, value, limit, ok});
        if (!ok) failures.push(`${scenario} ${window} ${metric}: ${round(value)} > ${round(limit)} (baseline ${baseValue === undefined ? '—' : round(baseValue)})`);
      }
    }
  }
  return {failures, rows};
}

export const round = v => (Math.abs(v) >= 100 ? Math.round(v) : Math.round(v * 100) / 100);

/** Median of each metric across runs of the same scenario/window. */
export function medianRuns(runs) {
  const out = {scenarios: {}};
  const median = values => { const s = [...values].sort((a, b) => a - b); const m = s.length >> 1; return s.length % 2 ? s[m] : (s[m - 1] + s[m]) / 2; };
  for (const run of runs) for (const [scenario, data] of Object.entries(run.scenarios)) {
    for (const [window, metrics] of Object.entries(data.windows)) {
      for (const [metric, value] of Object.entries(metrics)) {
        const slot = ((out.scenarios[scenario] ||= {windows: {}}).windows[window] ||= {});
        (slot[metric] ||= []).push(value);
      }
    }
  }
  for (const data of Object.values(out.scenarios)) for (const metrics of Object.values(data.windows))
    for (const [metric, values] of Object.entries(metrics)) metrics[metric] = round(median(values));
  return out;
}
