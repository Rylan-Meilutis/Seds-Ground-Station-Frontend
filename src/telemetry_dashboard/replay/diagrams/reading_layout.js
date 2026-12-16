// Recorded drawings have fixed anchor points, while the user's label and value fonts can grow.
(() => {
    if (window.gs26RecordedLabels) return;
    const active = new Map();
    const gap = 3; // SVG user units between adjacent glyph bounds

    function measure(node) {
        const {x, y, width, height} = node.getBBox();
        return {left:x, top:y, right:x+width, bottom:y+height};
    }

    function readingText(node, content) {
        // Keep the framework-owned text node for later cursor updates.
        const text = node.firstChild;
        if (text?.nodeType === Node.TEXT_NODE && text.data !== content) text.data = content;
    }

    function mount(id) {
        active.get(id)?.();
        const art = document.getElementById('recorded-art-' + id);
        if (!art) return;
        let original = '', fitted = '', lastSvg, pending = 0;
        const target = art.parentElement;
        function draw() {
            pending = 0;
            const svg = art.querySelector('svg.gs26-pid');
            if (!svg || !art.isConnected || !art.clientWidth) return;
            const current = svg.getAttribute('viewBox');
            if (svg !== lastSvg || current !== fitted) original = current;
            lastSvg = svg;
            const [left, top, width, height] = original.split(/[ ,]+/).map(Number);
            if (!(width > 0 && height > 0)) return;
            const values = new Map();
            // Recorded reading rows precede other kinds of observation, which may reuse an ID.
            for (const row of art.nextElementSibling?.querySelectorAll('[data-drawing-value]') || [])
                if (!values.has(row.dataset.recordedId)) values.set(row.dataset.recordedId, row);
            const groups = Array.from(svg.querySelectorAll('[data-reading]'));
            if (!groups.length && !fitted) return;

            changes.disconnect(); // Ignore our own text, transforms and viewport adjustment.
            try {
                const blocks = [];
                for (const group of groups) {
                    const row = values.get(group.dataset.reading);
                    const label = group.querySelector('.pid-reading-label'), value = group.querySelector('.pid-reading-value');
                    if (!row || !label || !value) continue;
                    readingText(label, row.querySelector('dt').textContent);
                    readingText(value, row.dataset.drawingValue);
                    const a = measure(label), b = measure(value);
                    const drop = Math.max(0, a.bottom + gap - b.top);
                    blocks.push({group, value, drop, left:Math.min(a.left,b.left), top:Math.min(a.top,b.top+drop),
                        right:Math.max(a.right,b.right), bottom:Math.max(a.bottom,b.bottom+drop)});
                }
                // Positions in the archived drawing determine order. Move a readout down only where its full text
                // would cover another readout or a node. Its original column remains the horizontal anchor.
                blocks.sort((a,b) => a.top - b.top || a.left - b.left);
                const occupied = Array.from(svg.querySelectorAll('text,.pid-shape,.pid-body'))
                    .filter(el => !el.closest('[data-reading]')).map(measure).sort((a,b) => a.top-b.top);
                let right = left + width, bottom = top + height;
                for (const block of blocks) {
                    const dx = Math.max(left+gap-block.left, Math.min(0, left+width-gap-block.right));
                    const x = block.left + dx, end = block.right + dx;
                    let dy = Math.max(0, top + gap - block.top);
                    for (const prior of occupied) {
                        if (x < prior.right+gap && end > prior.left-gap &&
                            block.bottom+dy > prior.top-gap && block.top+dy < prior.bottom+gap)
                            dy = prior.bottom + gap - block.top;
                    }
                    block.group.setAttribute('transform', 'translate(' + dx + ' ' + dy + ')');
                    block.value.style.setProperty('--recorded-value-drop', block.drop + 'px');
                    const placed = {left:x, right:end, top:block.top+dy, bottom:block.bottom+dy};
                    const next = occupied.findIndex(other => other.top > placed.top);
                    occupied.splice(next < 0 ? occupied.length : next, 0, placed);
                    right = Math.max(right,end+gap);
                    bottom = Math.max(bottom,block.bottom+dy+gap);
                }
                const newWidth = right-left, newHeight = bottom-top;
                fitted = [left,top,newWidth,newHeight].join(' ');
                svg.setAttribute('viewBox', fitted);
                // One extra-wide name can be panned inside its drawing without reducing every other font.
                svg.style.minWidth = newWidth > width ? (100*newWidth/width) + '%' : '';
                const readableHeight = parseFloat(svg.style.getPropertyValue('--pid-readable-h'));
                if (Number.isFinite(readableHeight))
                    svg.style.setProperty('--recorded-readable-height', (readableHeight*newHeight/height) + 'px');
            } finally {
                observe();
            }
        }
        function schedule() {
            if (!pending) pending = requestAnimationFrame(draw);
        }
        const changes = new MutationObserver(schedule);
        function observe() {
            changes.observe(target, {childList:true, subtree:true, characterData:true, attributes:true,
                attributeFilter:['style','class','viewBox','x','y','data-drawing-value']});
        }
        const resize = new ResizeObserver(schedule);
        resize.observe(art);
        document.fonts?.addEventListener('loadingdone', schedule);
        active.set(id, () => {
            changes.disconnect();
            resize.disconnect();
            cancelAnimationFrame(pending);
            document.fonts?.removeEventListener('loadingdone', schedule);
            active.delete(id);
        });
        observe();
        draw();
    }
    window.gs26RecordedLabels = {mount, dispose:id => active.get(id)?.()};
})();
