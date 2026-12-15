// All coordinates refer to the chart's own sample interval.
(() => {
    const clamp = (n, min, max) => Math.max(min, Math.min(n, max));
    const units = span => span >= 240000 ? [60000, 'min'] : span >= 1000 ? [1000, 's'] : [1, 'ms'];
    function label(ms, unit, decimals) {
        const value = Number((ms / unit[0]).toFixed(decimals));
        return String(value).replace('-', '−') + ' ' + unit[1];
    }
    function ticks(start, end, width, font) {
        const span = end - start;
        if (!(span > 0 && Number.isFinite(span) && width > 0 && font > 0)) return [];
        const unit = units(span);
        const intervals = clamp(Math.floor(width / (5.3 * font)), 1, 12);
        const rough = span / (intervals * unit[0]);
        const power = 10 ** Math.floor(Math.log10(rough));
        let step = Math.max(1, ([1, 2, 5, 10].find(n => n * power >= rough) || 10) * power * unit[0]);
        while (step > 1 && Math.floor(end / step) - Math.ceil(start / step) < 1) {
            const magnitude = 10 ** Math.floor(Math.log10(step / unit[0]));
            const previous = [5, 2, 1, .5].find(n => n * magnitude * unit[0] < step);
            step = Math.max(1, previous * magnitude * unit[0]);
        }
        const decimals = clamp(Math.ceil(-Math.log10(step / unit[0])), 0, 3);
        const result = [];
        for (let i = Math.ceil(start / step); i <= Math.floor(end / step); i++) {
            const ms = i * step;
            result.push({ms, label: label(ms, unit, decimals), fraction: (ms - start) / span});
        }
        return result;
    }
    function zoom([low, high], anchor, factor, duration) {
        const size = high - low;
        const next = clamp(size * factor, Math.min(1, 1 / Math.max(1, duration)), 1);
        const left = clamp(low + (size - next) * clamp(anchor, 0, 1), 0, 1 - next);
        return [left, left + next];
    }
    function selection([low, high], a, b) {
        return [Math.min(a, b), Math.max(a, b)].map(n => low + (high - low) * clamp(n, 0, 1));
    }
    function visibleEvents(events, start, end) {
        return events.filter(e => Number.isFinite(e.ms) && typeof e.label === 'string' &&
            e.label && e.ms >= start && e.ms <= end).sort((a, b) => a.ms - b.ms);
    }
    const api = {ticks, zoom, selection, visibleEvents, label, units, clamp};
    if (typeof module === 'object' && module.exports) module.exports = api;
    if (typeof window !== 'undefined') window.gs26TimeAxis = api;
})();
