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

    function contains(outer, inner) {
        return outer.left <= inner.left && outer.right >= inner.right &&
            outer.top <= inner.top && outer.bottom >= inner.bottom;
    }

    function touches(a, b) {
        return a.left <= b.right + gap && a.right >= b.left - gap &&
            a.top <= b.bottom + gap && a.bottom >= b.top - gap;
    }

    // An archived link ends at the original box. Its line is painted behind the
    // box, so the box can grow into clear space without moving either endpoint.
    function fitNodeBoxes(svg, occupied, viewport) {
        let magnification = 1;
        const frames = Array.from(svg.querySelectorAll('rect.pid-frame'), measure);
        const links = Array.from(svg.querySelectorAll('[data-edge] > polyline:first-of-type'), measure);
        for (const box of svg.querySelectorAll('.pid-node > rect.pid-shape')) {
            const node = box.parentElement;
            const labels = Array.from(node.querySelectorAll('text[data-inside]'));
            if (!labels.length) continue;
            const body = occupied.get(box);
            const halfWidth = (body.right - body.left) / 2;
            const halfHeight = (body.bottom - body.top) / 2;
            if (!(halfWidth > 0 && halfHeight > 0)) continue;
            const cx = body.left + halfWidth, cy = body.top + halfHeight;
            let neededWidth = halfWidth, neededHeight = halfHeight;
            for (const label of labels) {
                const bounds = occupied.get(label);
                neededWidth = Math.max(neededWidth, cx - bounds.left + gap, bounds.right - cx + gap);
                neededHeight = Math.max(neededHeight, cy - bounds.top + gap, bounds.bottom - cy + gap);
                label.removeAttribute('transform');
            }
            box.removeAttribute('transform');
            if (neededWidth === halfWidth && neededHeight === halfHeight) continue;
            const wanted = {left:cx-neededWidth, right:cx+neededWidth, top:cy-neededHeight, bottom:cy+neededHeight};
            const clear = contains(viewport, wanted) &&
                !frames.some(frame => contains(frame, body) && !contains(frame, wanted)) &&
                !links.some(link => touches(link, wanted) && !touches(link, body)) &&
                !node.matches('.kind-bottle,.kind-tank') &&
                !node.querySelector('.pid-level,.pid-decor') &&
                !Array.from(occupied).some(([mark, bounds]) => !node.contains(mark) && touches(bounds, wanted));
            if (clear) {
                box.setAttribute('transform', `translate(${cx} ${cy}) scale(${neededWidth/halfWidth} ${neededHeight/halfHeight}) translate(${-cx} ${-cy})`);
                occupied.set(box, wanted);
            } else {
                // Preserve the clearance between neighbouring symbols. Give the SVG
                // enough screen space that fitting the text here preserves glyph size.
                const factor = Math.max(neededWidth/halfWidth, neededHeight/halfHeight);
                for (const label of labels) {
                    label.setAttribute('transform', `translate(${cx} ${cy}) scale(${1/factor}) translate(${-cx} ${-cy})`);
                }
                magnification = Math.max(magnification, factor);
            }
        }
        return magnification;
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
            if (!groups.length && !fitted && !svg.querySelector('.pid-node > rect.pid-shape ~ text[data-inside]')) return;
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
                const markings = new Map(Array.from(svg.querySelectorAll('text,.pid-shape,.pid-body'))
                    .filter(el => !el.closest('[data-reading]')).map(el => [el, measure(el)]));
                const magnification = fitNodeBoxes(svg, markings, {left, top, right:left+width, bottom:top+height});
                const occupied = Array.from(markings.values()).sort((a,b) => a.top-b.top);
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
                svg.style.minHeight = '';
                const readableHeight = parseFloat(svg.style.getPropertyValue('--pid-readable-h'));
                if (Number.isFinite(readableHeight))
                    svg.style.setProperty('--recorded-readable-height', (readableHeight*newHeight/height) + 'px');
                if (magnification > 1) {
                    const scale = svg.getCTM()?.a;
                    if (scale > 0) {
                        svg.style.minWidth = (scale*newWidth*magnification) + 'px';
                        svg.style.minHeight = (scale*newHeight*magnification) + 'px';
                    }
                }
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
                attributeFilter:['style','class','viewBox','x','y','width','height','data-drawing-value']});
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
