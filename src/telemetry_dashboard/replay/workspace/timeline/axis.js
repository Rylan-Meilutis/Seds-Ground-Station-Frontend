// Layout of the passive tick and event rails. All seeking belongs to the native range.
(() => {
    function axisTicks(ticks, start, end, width, font) {
        if (![start, end].every(Number.isSafeInteger) || end < start) return [];
        if (start === end) return [start];
        const elapsed = ticks(0, end - start, width, font * 1.7);
        return [start, ...elapsed.map(tick => start + Math.round(tick.ms))
            .filter(stamp => stamp > start && stamp < end), end];
    }

    function networkTick(stamp, clock24, fractions) {
        const date = new Date(stamp);
        if (!Number.isFinite(date.getTime())) return '';
        const two = number => String(number).padStart(2, '0');
        const hour = date.getHours();
        const time = [clock24 ? hour : (hour % 12 || 12), date.getMinutes(), date.getSeconds()]
            .map(two).join(':');
        const fraction = fractions ? '.' + String(date.getMilliseconds()).padStart(3, '0') : '';
        const period = clock24 ? '' : (hour < 12 ? ' AM' : ' PM');
        return time + fraction + period;
    }

    function fitLabel(anchor, length, width, previousRight, gap) {
        if (!(length > 0) || length > width) return null;
        const left = Math.max(0, Math.min(anchor - length / 2, width - length));
        return left >= previousRight + gap ? left : null;
    }

    function layoutLabels(items, width, gap, keepLast = false) {
        let previousRight = -gap;
        const last = keepLast && items.length > 1 ? items.at(-1)[1] : null;
        const lastLeft = last ? width - last.getBoundingClientRect().width : width;
        for (const [anchor, label] of items) {
            const length = label.getBoundingClientRect().width;
            let left = fitLabel(anchor, length, width, previousRight, gap);
            if (left !== null && ((last && label !== last && previousRight >= 0 && left + length + gap > lastLeft)
                || /[\r\n]/.test(label.textContent))) left = null;
            label.style.visibility = left === null ? 'hidden' : 'visible';
            if (left !== null) {
                label.style.left = (left - anchor) + 'px';
                previousRight = left + length;
            }
        }
    }

    function mount(id) {
        const rail = document.getElementById('r1-rail-' + id);
        if (!rail) return;
        dispose(id);
        const ticks = rail.querySelector('[data-r1-ticks]');
        let frame = 0;
        function draw() {
            frame = 0;
            if (!rail.isConnected) return;
            const width = ticks.getBoundingClientRect().width;
            const font = parseFloat(getComputedStyle(ticks).fontSize);
            if (!(width > 0 && font > 0)) return;
            const start = Number(rail.dataset.startMs);
            const end = Number(rail.dataset.endMs);
            const stamps = axisTicks(window.gs26TimeAxis.ticks, start, end, width, font);
            const fraction = stamp => end === start ? 0 : (stamp - start) / (end - start);
            const useFractions = stamps.some((value, i) => i > 0 && value - stamps[i - 1] < 1000);
            const tickLabels = [];
            ticks.replaceChildren();
            for (const stamp of stamps) {
                const tick = document.createElement('span');
                tick.className = 'gs26-r1-mark';
                tick.style.left = (fraction(stamp) * 100) + '%';
                tick.dataset.r1AtEnd = String(stamp === end && start < end);
                const label = document.createElement('span');
                label.textContent = networkTick(stamp, rail.dataset.clock24 === 'true', useFractions);
                tick.append(label);
                ticks.append(tick);
                tickLabels.push([fraction(stamp) * width, label]);
            }
            const markers = Array.from(rail.querySelectorAll('[data-r1-marker-ms]'), mark =>
                [fraction(Number(mark.dataset.r1MarkerMs)) * width, mark.firstElementChild]);
            layoutLabels(tickLabels, width, font / 2, true);
            layoutLabels(markers, width, font / 2);
        }
        function schedule() {
            if (!frame) frame = requestAnimationFrame(draw);
        }
        const changes = new MutationObserver(records => {
            if (records.some(record => !ticks.contains(record.target))) schedule();
        });
        changes.observe(rail, {subtree: true, childList: true, characterData: true,
            attributes: true, attributeFilter: ['data-start-ms', 'data-end-ms', 'data-clock24', 'data-r1-marker-ms']});
        const resize = new ResizeObserver(schedule);
        resize.observe(rail);
        document.fonts?.addEventListener('loadingdone', schedule);
        rail.gs26DisposeTicks = () => {
            changes.disconnect();
            resize.disconnect();
            document.fonts?.removeEventListener('loadingdone', schedule);
            cancelAnimationFrame(frame);
        };
        // Keep cleanup available when the framework removes the element before its drop hook.
        window.gs26ReplayTicks.active.set(id, rail);
        schedule();
    }
    function dispose(id) {
        const active = window.gs26ReplayTicks.active;
        const rail = active.get(id);
        if (!rail) return;
        rail.gs26DisposeTicks();
        active.delete(id);
    }
    if (typeof module === 'object' && module.exports) module.exports = {axisTicks, fitLabel, networkTick, layoutLabels};
    if (typeof window !== 'undefined' && !window.gs26ReplayTicks) {
        window.gs26ReplayTicks = {mount, dispose, active: new Map()};
    }
})();
