// Absolute split panes cannot contribute an intrinsic height to their canvas.
// Measure the visible map controls and full credit at the allocated width.
function watchTerrainLayout(canvas, changed) {
    let maps = [];
    const resize = new ResizeObserver(changed);
    function collect() {
        resize.disconnect();
        maps = Array.from(canvas.querySelectorAll('[data-r1-terrain]'), root => {
            const pane = root.closest('[data-replay-pane]');
            const frame = root.querySelector('[data-terrain-frame]');
            const bar = frame.querySelector('[data-terrain-bar]');
            const box = pane.querySelector('.gs-section-header');
            const follow = pane.querySelector('[data-terrain-follow]');
            for (const part of [pane, box, follow, bar, ...root.children]) {
                if (part) resize.observe(part);
            }
            return {pane, root, frame, bar};
        });
    }
    const membership = new MutationObserver(records => {
        const containsMap = node => node.nodeType === 1 &&
            (node.matches('[data-r1-terrain]') || node.querySelector('[data-r1-terrain]'));
        if (records.some(r => [...r.addedNodes, ...r.removedNodes].some(containsMap))) {
            collect();
            changed();
        } else if (records.some(r => r.target === canvas && r.type === 'attributes')) {
            changed();
        }
    });
    collect();
    membership.observe(canvas, {childList:true, subtree:true, attributes:true, attributeFilter:['data-replay-stacked']});
    return {
        heights(unit) {
            const result = [];
            if (canvas.dataset.replayStacked !== 'false') return result;
            for (const {pane, root, frame, bar} of maps) {
                const paneBox = pane.getBoundingClientRect(), frameBox = frame.getBoundingClientRect();
                const outer = getComputedStyle(pane), inset = getComputedStyle(bar);
                const above = frameBox.top - paneBox.top + pane.scrollTop;
                const hud = bar.getBoundingClientRect().height + parseFloat(inset.marginTop) + parseFloat(inset.marginBottom);
                const mapMinimum = parseFloat(getComputedStyle(frame).minBlockSize) || 0;
                const below = root.getBoundingClientRect().bottom - frameBox.bottom +
                    parseFloat(outer.paddingBottom) + parseFloat(outer.borderBottomWidth);
                // Leave spare map area out: shrinking text or removing a credit restores the split.
                result.push([Number(pane.dataset.replayPane), Math.ceil(above + Math.max(mapMinimum, hud) + below) / unit]);
            }
            return result;
        },
        disconnect() { membership.disconnect(); resize.disconnect(); }
    };
}
