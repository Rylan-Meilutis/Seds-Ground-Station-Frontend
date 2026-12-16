import {dateSegments, nativeDateSize} from './painted-control-text.mjs';

// An unconstrained native input can reserve extra space even when its value and icon
// fit. Compare a date's actual native fields against those of the same unconstrained
// input, including its value, locale, font, punctuation spacing and icon dimensions.
export async function dateFitProof(input, session, selector, type, size, native) {
    if (type !== 'date' || !size.clipped || size.viewportClipped || size.clips.length) return null;
    const original = await input.elementHandle();
    let reference;
    try {
        await original.evaluate(nativeDateSize, true);
        reference = await dateSegments(session, selector + ' + [data-native-date-reference]', type);
    } finally {
        await original.evaluate(el => {
            const sibling = el.nextElementSibling;
            if (sibling?.hasAttribute('data-native-date-reference')) sibling.remove();
        });
        await original.dispose();
    }

    const close = (a, b) => Math.abs(a - b) < 0.5;
    const sameSize = (a, b) => a && b && b.right > b.left && b.bottom > b.top &&
        close(a.right - a.left, b.right - b.left) && close(a.bottom - a.top, b.bottom - b.top);
    const inside = (r, box) => r.left >= box.left - 0.5 && r.right <= box.right + 0.5 &&
        r.top >= box.top - 0.5 && r.bottom <= box.bottom + 0.5;
    const fields = native.fields, refs = reference.fields;
    const expected = new Set(['year', 'month', 'day'].map(name => '-webkit-datetime-edit-' + name + '-field'));
    const complete = fields.length === 3 && refs.length === 3 && fields.every((f, i) =>
        expected.delete(f.field) && f.field === refs[i].field && f.text && f.text === refs[i].text &&
        !f.clipped && !refs[i].clipped && sameSize(f, refs[i]) && inside(f, native.host) &&
        f.left >= size.visibleBounds.left && f.right <= size.visibleBounds.right &&
        close(f.left - fields[0].left, refs[i].left - refs[0].left));
    const icon = native.indicator;
    const right = Math.max(...fields.map(f => f.right)), left = Math.min(...fields.map(f => f.left));
    const gap = icon && Math.max(icon.left - right, left - icon.right);
    const fits = Boolean(complete && sameSize(icon, reference.indicator) && inside(icon, native.host) &&
        icon.left >= size.visibleBounds.left && icon.right <= size.visibleBounds.right && gap >= 2);
    return {fits, gap, reference};
}

// Scroll the two existing controls into view without activating them. Check the
// text against its padded button and verify it is actually exposed under hit testing.
export async function checklistExportGeometry(region) {
    const result = [];
    for (const label of ['Export checklists', 'Export sign-offs CSV']) {
        const button = region.getByRole('button', {name: label, exact: true});
        const measurement = await button.evaluate(el => {
            el.scrollIntoView({block: 'center', behavior: 'instant'});
            const s = getComputedStyle(el), b = el.getBoundingClientRect();
            const left = b.left + el.clientLeft + parseFloat(s.paddingLeft);
            const top = b.top + el.clientTop + parseFloat(s.paddingTop);
            const right = b.left + el.clientLeft + el.clientWidth - parseFloat(s.paddingRight);
            const bottom = b.top + el.clientTop + el.clientHeight - parseFloat(s.paddingBottom);
            const range = document.createRange();
            range.selectNodeContents(el);
            const lines = [...range.getClientRects()].filter(r => r.width && r.height);
            const exposed = lines.length > 0 && lines.every(r =>
                el.contains(document.elementFromPoint((r.left + r.right) / 2, (r.top + r.bottom) / 2)));
            const padded = lines.every(r => r.left >= left - 2 && r.right <= right + 2 &&
                r.top >= top - 2 && r.bottom <= bottom + 2);
            const overlaps = lines.some((a, i) => lines.slice(i + 1).some(b =>
                Math.abs(a.top - b.top) > 2 && Math.min(a.right,b.right) - Math.max(a.left,b.left) > 2 &&
                Math.min(a.bottom,b.bottom) - Math.max(a.top,b.top) > Math.min(a.height,b.height) / 3));
            return {exposed, padded, overlaps, lines: lines.length};
        });
        result.push({label, ...measurement, fits: measurement.exposed && measurement.padded && !measurement.overlaps});
    }
    return result;
}
